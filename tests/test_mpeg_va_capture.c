/* QA only. Observe one FFmpeg VA decode context, forwarding to either the
 * host or a no-device sink. The original file is never read here. The B
 * test supplies only a display-position sidecar. No VA pixels are used. */
#define _GNU_SOURCE
#include "jpeg_decode.h"
#include "mpeg_decode.h"

#include <dlfcn.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAX_SLICES 256
static VAPictureParameterBufferJPEGBaseline jpg_pic;
static VAIQMatrixBufferJPEGBaseline jpg_iq;
static VAHuffmanTableBufferJPEGBaseline jpg_huff;
static struct cc_jpeg_slice jpg_slices[MAX_SLICES];
static VAPictureParameterBufferMPEG2 mp_pic;
static VAIQMatrixBufferMPEG2 mp_iq;
static struct cc_mpeg2_slice mp_slices[MAX_SLICES];
static unsigned have_pic, have_iq, have_huff, params, spans, pictures, tr;
static struct cc_mpeg2_gop gop;
static VASurfaceID target = VA_INVALID_SURFACE;
static FILE *display_positions;

static void fail(const char *why)
{
    fprintf(stderr, "JPEG/MPEG2 VA test: %s (picture %u)\n", why, pictures);
    exit(1);
}

static int jpeg(void)
{
    return !strcmp(getenv("CC_TEST_CODEC"), "jpeg");
}

static int main_b(void)
{
    return !strcmp(getenv("CC_TEST_CODEC"), "main-b");
}

static void capture(void *dst, size_t cap, unsigned old, unsigned size,
                    unsigned count, const void *data)
{
    if (old || size != cap || count != 1 || !data)
        fail("unexpected parameter buffer");
    memcpy(dst, data, cap);
}

VAStatus vaCreateBuffer(VADisplay display, VAContextID context, VABufferType type,
                        unsigned size, unsigned count, void *data, VABufferID *id)
{
    static __typeof__(&vaCreateBuffer) real;
    if (!real)
        real = (__typeof__(real))dlsym(RTLD_NEXT, "vaCreateBuffer");
    if (!real)
        fail("vaCreateBuffer unavailable");
    VAStatus status = real(display, context, type, size, count, data, id);
    if (status != VA_STATUS_SUCCESS)
        return status;

    int j = jpeg();
    switch (type) {
    case VAPictureParameterBufferType:
        capture(j ? (void *)&jpg_pic : (void *)&mp_pic,
                j ? sizeof(jpg_pic) : sizeof(mp_pic), have_pic++, size, count, data);
        break;
    case VAIQMatrixBufferType:
        capture(j ? (void *)&jpg_iq : (void *)&mp_iq,
                j ? sizeof(jpg_iq) : sizeof(mp_iq), have_iq++, size, count, data);
        break;
    case VAHuffmanTableBufferType:
        capture(&jpg_huff, sizeof(jpg_huff), have_huff++, size, count, data);
        break;
    case VASliceParameterBufferType:
        if (params != spans || params >= MAX_SLICES)
            fail("expected alternating parameter and slice data buffers");
        if (j)
            capture(&jpg_slices[params].param, sizeof(jpg_slices[0].param),
                    0, size, count, data);
        else
            capture(&mp_slices[params].param, sizeof(mp_slices[0].param),
                    0, size, count, data);
        ++params;
        break;
    case VASliceDataBufferType: {
        if (params != spans + 1 || count != 1 || !data)
            fail("unexpected slice data buffer");
        unsigned off = j ? jpg_slices[spans].param.slice_data_offset :
                           mp_slices[spans].param.slice_data_offset;
        unsigned len = j ? jpg_slices[spans].param.slice_data_size :
                           mp_slices[spans].param.slice_data_size;
        if (off > size || !len || len > size - off)
            fail("slice lies outside VA buffer");
        uint8_t *copy = malloc(len);
        if (!copy)
            fail("out of memory");
        memcpy(copy, (const uint8_t *)data + off, len);
        if (j) {
            jpg_slices[spans].data = copy;
            jpg_slices[spans].size = len;
        } else {
            mp_slices[spans].data = copy;
            mp_slices[spans].size = len;
        }
        ++spans;
        break;
    }
    default:
        break;
    }
    return status;
}

VAStatus vaBeginPicture(VADisplay display, VAContextID context, VASurfaceID surface)
{
    static __typeof__(&vaBeginPicture) real;
    if (!real)
        real = (__typeof__(real))dlsym(RTLD_NEXT, "vaBeginPicture");
    if (!real)
        fail("vaBeginPicture unavailable");
    VAStatus status = real(display, context, surface);
    if (status == VA_STATUS_SUCCESS)
        target = surface;
    return status;
}

static int pack_b_test(uint8_t **out, size_t *len)
{
    if (!display_positions) {
        const char *path = getenv("CC_TEST_DISPLAY_POSITIONS");
        display_positions = path ? fopen(path, "r") : NULL;
        if (!display_positions)
            fail("missing display-position sidecar");
    }
    int type, last;
    unsigned display_index;
    if (fscanf(display_positions, "%d %u %d", &type, &display_index, &last) != 3 ||
        type != mp_pic.picture_coding_type)
        fail("VA decode order does not match sidecar");

    if (type == 3) {
        if (cc_mpeg2_gop_finish(&gop) != -EINVAL)
            fail("GOP was incorrectly reported complete before B picture");
        VASurfaceID backward = mp_pic.backward_reference_picture;
        mp_pic.backward_reference_picture = mp_pic.forward_reference_picture;
        int rc = cc_mpeg2_gop_au(&gop, target, display_index, &mp_pic, &mp_iq,
                                mp_slices, spans, out, len);
        if (rc != -EINVAL || *out || *len)
            fail("B with wrong backward reference was not rejected");
        mp_pic.backward_reference_picture = backward;
        rc = cc_mpeg2_gop_au(&gop, target, display_index + 1, &mp_pic, &mp_iq,
                             mp_slices, spans, out, len);
        if (rc != -EINVAL || *out || *len)
            fail("B with wrong display index was not rejected");
        int fcode = mp_pic.f_code;
        mp_pic.f_code &= ~15;
        rc = cc_mpeg2_gop_au(&gop, target, display_index, &mp_pic, &mp_iq,
                             mp_slices, spans, out, len);
        if (rc != -EINVAL || *out || *len)
            fail("B with invalid backward f_code was not rejected");
        mp_pic.f_code = fcode;
    }

    int rc = cc_mpeg2_gop_au(&gop, target, display_index, &mp_pic, &mp_iq,
                            mp_slices, spans, out, len);
    if (!rc && last) {
        if (cc_mpeg2_gop_finish(&gop))
            fail("incomplete GOP at EOF");
        fclose(display_positions);
        display_positions = NULL;
    }
    return rc;
}

static void check_end_suffix(const char *expected, unsigned temporal_reference,
                              const uint8_t *au, size_t au_size)
{
    const uint8_t end[] = {0, 0, 1, 0xb7};
    const struct cc_mpeg2_slice *last = &mp_slices[spans - 1];
    size_t zeros = 0;
    while (zeros < last->size && !last->data[last->size - zeros - 1])
        ++zeros;
    int has_end = last->size - zeros >= sizeof(end) &&
                  !memcmp(last->data + last->size - zeros - sizeof(end), end, sizeof(end));
    if (has_end != (strcmp(expected, "none") != 0))
        fail("unexpected sequence_end_code in final submitted span");
    fprintf(stderr, "VA last slice: row %u, %zu bytes, end=%d, trailing zeros=%zu\n",
            last->param.slice_vertical_position, last->size, has_end, zeros);
    if (strcmp(expected, "end"))
        return;

    /* Replay exact captured VA input with altered suffixes. The FFmpeg
     * parser can drop trailing zeros or split pictures before submitting. */
    const uint8_t tails[][8] = {
        {0, 0, 1, 0xb7, 0, 0, 0, 0},    /* legal padding after end */
        {0, 0, 1, 0xb7, 0, 0, 1, 0x00}, /* end followed by another picture */
        {0, 0, 1, 0xb7, 0, 0, 0, 0x02}, /* nonzero trailing bytes */
        {0, 0, 1, 0xb3, 0, 0, 0, 0x00}, /* arbitrary start code */
    };
    size_t payload = last->size - zeros - sizeof(end);
    uint8_t *mutated = malloc(payload + sizeof(tails[0]));
    if (!mutated)
        fail("allocation of negative test span");
    memcpy(mutated, last->data, payload);
    struct cc_mpeg2_slice *s = &mp_slices[spans - 1], saved = *s;
    s->data = mutated;
    s->size = s->param.slice_data_size = payload + sizeof(tails[0]);
    for (size_t i = 0; i < sizeof(tails) / sizeof(tails[0]); ++i) {
        memcpy(mutated + payload, tails[i], sizeof(tails[i]));
        uint8_t sentinel, *out = &sentinel;
        size_t len = 1;
        int rc = cc_mpeg2_au(VAProfileMPEG2Simple, temporal_reference, &mp_pic, &mp_iq,
                              mp_slices, spans, &out, &len);
        if (!i) {
            if (rc || len != au_size || memcmp(out, au, len))
                fail("padding after end changed the packed picture");
            free(out);
        } else if (rc != -EINVAL || out || len) {
            fail("invalid sequence-end suffix was not rejected");
        }
    }
    *s = saved;
    free(mutated);

    /* The same terminating code on a non-final span is invalid. */
    if (spans < 2)
        fail("sequence-end fixture must have multiple slices");
    s = &mp_slices[0];
    saved = *s;
    mutated = malloc(s->size + sizeof(end));
    if (!mutated)
        fail("allocation of non-final test span");
    memcpy(mutated, s->data, s->size);
    memcpy(mutated + s->size, end, sizeof(end));
    s->data = mutated;
    s->size += sizeof(end);
    s->param.slice_data_size = s->size;
    uint8_t sentinel, *out = &sentinel;
    size_t len = 1;
    if (cc_mpeg2_au(VAProfileMPEG2Simple, temporal_reference, &mp_pic, &mp_iq,
                   mp_slices, spans, &out, &len) != -EINVAL || out || len)
        fail("non-final sequence_end_code was not rejected");
    *s = saved;
    free(mutated);
}

VAStatus vaEndPicture(VADisplay display, VAContextID context)
{
    static __typeof__(&vaEndPicture) real;
    if (!real)
        real = (__typeof__(real))dlsym(RTLD_NEXT, "vaEndPicture");
    if (!real)
        fail("vaEndPicture unavailable");
    VAStatus status = real(display, context);
    if (status != VA_STATUS_SUCCESS)
        return status;
    if (!have_pic || !have_iq || !spans || params != spans)
        fail("incomplete VA picture");

    int j = jpeg(), rc;
    uint8_t sentinel, *out = &sentinel;
    size_t len = 42;
    if (j) {
        if (!have_huff)
            fail("missing Huffman tables");
        VASliceParameterBufferJPEGBaseline *p = &jpg_slices[0].param;
        ++p->num_mcus;
        rc = cc_jpeg_au(&jpg_pic, &jpg_iq, &jpg_huff, jpg_slices, spans, &out, &len);
        if (rc != -EINVAL || out || len)
            fail("wrong MCU count was not rejected");
        --p->num_mcus;
        rc = cc_jpeg_au(&jpg_pic, &jpg_iq, &jpg_huff, jpg_slices, spans, &out, &len);
    } else if (main_b()) {
        rc = pack_b_test(&out, &len);
    } else {
        VAProfile profile = !strcmp(getenv("CC_TEST_CODEC"), "simple")
                          ? VAProfileMPEG2Simple : VAProfileMPEG2Main;
        if (mp_pic.picture_coding_type == 1)
            tr = 0;
        else
            ++tr;
        VASliceParameterBufferMPEG2 *p = &mp_slices[0].param;
        ++p->macroblock_offset;
        rc = cc_mpeg2_au(profile, tr, &mp_pic, &mp_iq, mp_slices, spans, &out, &len);
        if (rc != -EINVAL || out || len)
            fail("wrong macroblock offset was not rejected");
        --p->macroblock_offset;
        int type = mp_pic.picture_coding_type;
        mp_pic.picture_coding_type = 3;
        rc = cc_mpeg2_au(profile, tr, &mp_pic, &mp_iq, mp_slices, spans, &out, &len);
        if (rc != -ENOTSUP || out || len)
            fail("B picture was not rejected");
        mp_pic.picture_coding_type = type;
        const char *expected_end = getenv("CC_TEST_MPEG2_EOS");
        rc = cc_mpeg2_au(profile, tr, &mp_pic, &mp_iq, mp_slices, spans, &out, &len);
        if (!rc && expected_end)
            check_end_suffix(expected_end, tr, out, len);
    }
    if (rc) {
        fprintf(stderr, "packing returned %d (%u spans)\n", rc, spans);
        fail("reconstruction failed");
    }
    FILE *f = fopen(getenv("CC_TEST_AU_OUT"), pictures ? "ab" : "wb");
    if (!f || fwrite(out, 1, len, f) != len || fclose(f))
        fail("cannot write reconstructed picture");
    ++pictures;
    free(out);
    for (unsigned i = 0; i < spans; ++i)
        free((void *)(j ? jpg_slices[i].data : mp_slices[i].data));
    have_pic = have_iq = have_huff = params = spans = 0;
    target = VA_INVALID_SURFACE;
    return status;
}
