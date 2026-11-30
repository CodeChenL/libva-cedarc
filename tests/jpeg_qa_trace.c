/* QA only. Link into an owned debug copy, never the installed driver.
 * Wrap cc_va_enc_add, cc_encode_open, GetOneBitstreamFrame and
 * cc_va_enc_validate_packet. Set CC_JPEG_QA_DIR to a fresh absolute 0700
 * directory owned by the effective UID. Use only with encode_prime mjpeg. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <unistd.h>

#include <va/va.h>
#include <va/va_enc_jpeg.h>
#include <vencoder.h>
#include "va_encode.h"

static int capture_dir = -1;
static FILE *metadata;
static int started, jpeg, captured;

static void start(void)
{
    if (started++)
        return;
    const char *dir = getenv("CC_JPEG_QA_DIR");
    if (!dir || dir[0] != '/')
        return;
    int fd = open(dir, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
    struct stat st;
    if (fd < 0)
        return;
    if (fstat(fd, &st) || st.st_uid != geteuid() || (st.st_mode & 0777) != 0700) {
        close(fd);
        return;
    }
    int log = openat(fd, "request.tsv", O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (log < 0) {
        close(fd);
        return;
    }
    metadata = fdopen(log, "w");
    if (!metadata) {
        close(log);
        close(fd);
        return;
    }
    capture_dir = fd;
}

static void hex(const unsigned char *p, size_t n)
{
    for (size_t i = 0; i < n; i++)
        fprintf(metadata, "%02x", p[i]);
}

static unsigned count_codes(const unsigned char *p)
{
    unsigned sum = 0;
    for (unsigned i = 0; i < 16; i++)
        sum += p[i];
    return sum;
}

VAStatus __real_cc_va_enc_add(struct cc_va_enc *, VABufferType, unsigned, unsigned, const void *);
VAStatus __wrap_cc_va_enc_add(struct cc_va_enc *enc, VABufferType type,
                             unsigned size, unsigned count, const void *data)
{
    VAStatus st = __real_cc_va_enc_add(enc, type, size, count, data);
    start();
    if (!metadata || captured || st || count != 1 || !data)
        return st;
    if (type == VAEncPictureParameterBufferType && size == sizeof(VAEncPictureParameterBufferJPEG)) {
        const VAEncPictureParameterBufferJPEG *p = data;
        fprintf(metadata, "PIC\t%u\t%u\t%u\t%u\t%u\t%u\t%u\n", p->picture_width,
                p->picture_height, p->quality, p->sample_bit_depth, p->num_components,
                p->num_scan, p->pic_flags.value);
        for (unsigned i = 0; i < p->num_components && i < 4; i++)
            fprintf(metadata, "COMP\t%u\t%u\n", p->component_id[i], p->quantiser_table_selector[i]);
    } else if (type == VAEncSliceParameterBufferType && size == sizeof(VAEncSliceParameterBufferJPEG)) {
        const VAEncSliceParameterBufferJPEG *p = data;
        fprintf(metadata, "SLICE\t%u\t%u\n", p->restart_interval, p->num_components);
        for (unsigned i = 0; i < p->num_components && i < 4; i++)
            fprintf(metadata, "SEL\t%u\t%u\t%u\n", p->components[i].component_selector,
                    p->components[i].dc_table_selector, p->components[i].ac_table_selector);
    } else if (type == VAQMatrixBufferType && size == sizeof(VAQMatrixBufferJPEG)) {
        const VAQMatrixBufferJPEG *p = data;
        if (p->load_lum_quantiser_matrix) {
            fputs("DQT\t0\t", metadata);
            hex(p->lum_quantiser_matrix, 64);
            fputc('\n', metadata);
        }
        if (p->load_chroma_quantiser_matrix) {
            fputs("DQT\t1\t", metadata);
            hex(p->chroma_quantiser_matrix, 64);
            fputc('\n', metadata);
        }
    } else if (type == VAHuffmanTableBufferType && size == sizeof(VAHuffmanTableBufferJPEGBaseline)) {
        const VAHuffmanTableBufferJPEGBaseline *p = data;
        for (unsigned t = 0; t < 2; t++) {
            if (!p->load_huffman_table[t])
                continue;
            const unsigned char *counts[] = {p->huffman_table[t].num_dc_codes,
                                             p->huffman_table[t].num_ac_codes};
            const unsigned char *values[] = {p->huffman_table[t].dc_values,
                                             p->huffman_table[t].ac_values};
            for (unsigned ac = 0; ac < 2; ac++) {
                unsigned n = count_codes(counts[ac]);
                if (n > (ac ? 162u : 12u))
                    continue;
                fprintf(metadata, "DHT\t%u\t%u\t", ac, t);
                hex(counts[ac], 16);
                hex(values[ac], n);
                fputc('\n', metadata);
            }
        }
    }
    fflush(metadata);
    return st;
}

int __real_cc_encode_open(struct cc_encoder **, const struct cc_encode_config *);
int __wrap_cc_encode_open(struct cc_encoder **out, const struct cc_encode_config *cfg)
{
    int result = __real_cc_encode_open(out, cfg);
    start();
    jpeg = cfg && cfg->profile == CC_ENCODE_JPEG_BASELINE;
    if (metadata && jpeg && !captured) {
        fprintf(metadata, "CEDAR\t%u\t%u\t%u\t%u\t%d\n",
                cfg->width, cfg->height, cfg->pitch, cfg->jpeg_quality, result);
        fflush(metadata);
    }
    return result;
}

int __real_GetOneBitstreamFrame(VideoEncoder *, VencOutputBuffer *);
int __wrap_GetOneBitstreamFrame(VideoEncoder *enc, VencOutputBuffer *out)
{
    int st = __real_GetOneBitstreamFrame(enc, out);
    if (!metadata || !jpeg || captured || st)
        return st;
    captured = 1;
    const unsigned char *ptr[] = {out->pData0, out->pData1, out->pData2};
    unsigned n[] = {out->nSize0, out->nSize1, out->nSize2};
    fprintf(metadata, "SPANS\t%u\t%u\t%u\t%u\t%u\n", n[0], n[1], n[2],
            out->nExSize0, out->nExSize1);
    if ((uint64_t)n[0] + n[1] + n[2] > 16 * 1024 * 1024)
        goto done;
    for (unsigned i = 0; i < 3; i++)
        if (n[i] && !ptr[i])
            goto done;
    int fd = openat(capture_dir, "cedar.raw.jpg", O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (fd >= 0) {
        int good = 1;
        for (unsigned i = 0; i < 3 && good; i++) {
            for (unsigned at = 0; at < n[i];) {
                ssize_t nw = write(fd, ptr[i] + at, n[i] - at);
                if (nw < 0 && errno == EINTR)
                    continue;
                if (nw <= 0) {
                    good = 0;
                    break;
                }
                at += nw;
            }
        }
        if (close(fd) || !good)
            unlinkat(capture_dir, "cedar.raw.jpg", 0);
    }
done:
    fflush(metadata);
    return st;
}

VAStatus __real_cc_va_enc_validate_packet(struct cc_va_enc *, const struct cc_encode_packet *);
VAStatus __wrap_cc_va_enc_validate_packet(struct cc_va_enc *enc, const struct cc_encode_packet *p)
{
    VAStatus st = __real_cc_va_enc_validate_packet(enc, p);
    if (metadata && jpeg && captured == 1) {
        fprintf(metadata, "VA_VALIDATE\t%d\n", st);
        fclose(metadata);
        metadata = NULL;
        close(capture_dir);
        capture_dir = -1;
    }
    return st;
}
