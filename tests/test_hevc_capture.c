/* QA only: pass captured VA calls to the next library (a fake VA sink in
 * test_hevc_reorder.sh). Capture initialized buffers from FFmpeg's single-context
 * HEVC decode. The converter never reads the source file or decoded pixels. */
#define _GNU_SOURCE
#include "hevc.h"

#include <dlfcn.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static VAPictureParameterBufferHEVC pic;
static VAIQMatrixBufferHEVC iq;
static struct cc_hevc_slice slices[128];
static size_t count, data_count, pictures, span_p, contiguous, rejected;
static int have_pic, have_iq;

static void fail(const char *reason)
{
    fprintf(stderr, "HEVC VA capture: %s\n", reason);
    exit(1);
}

/* Compare from the same captured VA long-format buffers, not decoded data. */
static void check_length4_spans(VAProfile profile)
{
    const VAIQMatrixBufferHEVC *matrix = have_iq ? &iq : NULL;
    uint8_t *whole = NULL, *prefix = NULL;
    size_t bytes = 0, prefix_bytes = 0;
    if (cc_hevc_au_length4(profile, &pic, matrix, slices, count, &whole, &bytes))
        fail("old length4 path rejected fixture");
    if (count == 1 && slices[0].param.LongSliceFlags.fields.slice_type == 1) {
        if (cc_hevc_au_length4_p_prefix(profile, &pic, matrix, &slices[0], &prefix, &prefix_bytes) ||
            prefix_bytes >= bytes || bytes - prefix_bytes != slices[0].size ||
            memcmp(whole, prefix, prefix_bytes) ||
            memcmp(whole + prefix_bytes, slices[0].data, slices[0].size))
            fail("length4 spans differ from the contiguous AU");
        free(prefix);
        span_p++;
        if (!rejected) {
            struct cc_hevc_slice bad = slices[0];
            for (unsigned i = 0; i < 2; ++i) {
                bad = slices[0];
                if (i == 0)
                    bad.param.slice_data_size--;
                else
                    bad.param.LongSliceFlags.fields.LastSliceOfPic = 0;
                uint8_t *a = NULL, *b = NULL;
                size_t na = 0, nb = 0;
                int ra = cc_hevc_au_length4(profile, &pic, matrix, &bad, 1, &a, &na);
                int rb = cc_hevc_au_length4_p_prefix(profile, &pic, matrix, &bad, &b, &nb);
                if (ra != -EINVAL || ra != rb || a || b || na || nb)
                    fail("short or non-final slice no longer rejected");
                rejected++;
            }
        }
    } else {
        contiguous++;
        if (count == 1 &&
            (cc_hevc_au_length4_p_prefix(profile, &pic, matrix, &slices[0], &prefix, &prefix_bytes) != -ENOTSUP ||
             prefix || prefix_bytes))
            fail("non-P incorrectly accepted by the prefix-only packer");
    }
    free(whole);
    if (pictures == 119)
        fprintf(stderr, "length4 equivalence: pictures=120 span_p=%zu contiguous=%zu rejected=%zu\n",
                span_p, contiguous, rejected);
}

static void reject_b(const VAPictureParameterBufferHEVC *bad_pic,
                     const struct cc_hevc_slice *bad_slice)
{
    uint8_t sentinel, *out = &sentinel;
    size_t bytes = 1;
    int ret = cc_hevc_au_reordered(VAProfileHEVCMain, bad_pic, have_iq ? &iq : NULL,
                                   bad_slice, 1, &out, &bytes);
    if (ret != -EINVAL || out || bytes)
        fail("bad B reference parameters were not rejected");
}

static void check_b(const char *trace)
{
    struct cc_hevc_slice bad = slices[0];
    unsigned l0 = bad.param.RefPicList[0][0], l1 = bad.param.RefPicList[1][0];
    if (l0 < 15 && l1 < 15 && l0 != l1 &&
        (pic.ReferenceFrames[l0].flags & VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE) &&
        (pic.ReferenceFrames[l1].flags & VA_PICTURE_HEVC_RPS_ST_CURR_AFTER)) {
        bad.param.RefPicList[0][0] = l1;
        reject_b(&pic, &bad);
        bad = slices[0];
        bad.param.RefPicList[1][0] = l0;
        reject_b(&pic, &bad);
        VAPictureParameterBufferHEVC wrong = pic;
        wrong.ReferenceFrames[l1].flags ^= VA_PICTURE_HEVC_RPS_ST_CURR_AFTER;
        reject_b(&wrong, slices);
        wrong = pic;
        wrong.ReferenceFrames[l1].pic_order_cnt++;
        reject_b(&wrong, slices);
        FILE *f = fopen(trace, "a");
        if (!f || fprintf(f, "%d %d %d\n", pic.CurrPic.pic_order_cnt,
                          pic.ReferenceFrames[l0].pic_order_cnt,
                          pic.ReferenceFrames[l1].pic_order_cnt) < 0 || fclose(f))
            fail("failed to log checked POC groups");
    }
}

VAStatus vaCreateBuffer(VADisplay dpy, VAContextID context, VABufferType type,
                        unsigned size, unsigned num, void *data, VABufferID *id)
{
    static __typeof__(&vaCreateBuffer) next;
    if (!next)
        next = (__typeof__(next))dlsym(RTLD_NEXT, "vaCreateBuffer");
    if (!next)
        fail("missing vaCreateBuffer");
    VAStatus status = next(dpy, context, type, size, num, data, id);
    if (status != VA_STATUS_SUCCESS)
        return status;
    switch (type) {
    case VAPictureParameterBufferType:
        if (!data || have_pic || size != sizeof(pic) || num != 1)
            fail("unrecognized picture buffer");
        memcpy(&pic, data, sizeof(pic));
        have_pic = 1;
        break;
    case VAIQMatrixBufferType:
        if (!data || have_iq || size != sizeof(iq) || num != 1)
            fail("unrecognized IQ buffer");
        memcpy(&iq, data, sizeof(iq));
        have_iq = 1;
        break;
    case VASliceParameterBufferType:
        if (!data || size != sizeof(slices[0].param) || num != 1 ||
            count != data_count || count == sizeof(slices) / sizeof(slices[0]))
            fail("unrecognized slice parameter buffer");
        memcpy(&slices[count++].param, data, size);
        break;
    case VASliceDataBufferType: {
        if (!data || num != 1 || count != data_count + 1)
            fail("unrecognized slice data buffer");
        struct cc_hevc_slice *s = &slices[data_count++];
        unsigned offset = s->param.slice_data_offset;
        s->size = s->param.slice_data_size;
        if (offset > size || s->size > size - offset)
            fail("bad slice span");
        uint8_t *copy = malloc(s->size);
        if (!copy)
            fail("out of memory");
        memcpy(copy, (uint8_t *)data + offset, s->size);
        s->data = copy;
        break;
    }
    default:
        break;
    }
    return status;
}

static void a1_ref_list(char *text, size_t capacity, unsigned list)
{
    unsigned type = slices[0].param.LongSliceFlags.fields.slice_type;
    text[0] = '\0';
    if (type == 2 || (type == 1 && list == 1))
        return;
    unsigned active = list ? slices[0].param.num_ref_idx_l1_active_minus1
                           : slices[0].param.num_ref_idx_l0_active_minus1;
    if (active >= sizeof(slices[0].param.RefPicList[list]) / sizeof(slices[0].param.RefPicList[list][0]))
        fail("invalid A1 reference count");
    size_t used = 0;
    for (unsigned i = 0; i <= active; ++i) {
        unsigned index = slices[0].param.RefPicList[list][i];
        if (index >= 15)
            fail("invalid A1 reference index");
        int n = snprintf(text + used, capacity - used, "%s%d", used ? "," : "",
                         pic.ReferenceFrames[index].pic_order_cnt);
        if (n < 0 || (size_t)n >= capacity - used)
            fail("A1 reference list truncated");
        used += (size_t)n;
    }
}

/* Record the real VA picture and packed length stream for the A1 replay. */
static void a1_report(size_t au, int status, const uint8_t *out, size_t bytes)
{
    unsigned type = count ? slices[0].param.LongSliceFlags.fields.slice_type : 99;
    char l0[256], l1[256];
    a1_ref_list(l0, sizeof(l0), 0);
    a1_ref_list(l1, sizeof(l1), 1);
    fprintf(stderr, "HEVC A1: au %zu status %d POC %d type %u L0 [%s] L1 [%s]\n",
            au, status, pic.CurrPic.pic_order_cnt, type, l0, l1);
    if (status) {
        fprintf(stderr, "HEVC A1: AU %zu rejected by cc_hevc_au_length4: %d\n", au, status);
        return;
    }
    const char *out_path = getenv("CC_TEST_HEVC_A1_OUT");
    if (!out_path)
        fail("CC_TEST_HEVC_A1_OUT is not set");
    FILE *file = fopen(out_path, pictures ? "ab" : "wb");
    if (!file || fwrite(out, 1, bytes, file) != bytes || fclose(file))
        fail("failed to append packed A1 AU");
}

VAStatus vaEndPicture(VADisplay dpy, VAContextID context)
{
    static __typeof__(&vaEndPicture) next;
    if (!next)
        next = (__typeof__(next))dlsym(RTLD_NEXT, "vaEndPicture");
    if (!next)
        fail("missing vaEndPicture");
    VAStatus status = next(dpy, context);
    if (status != VA_STATUS_SUCCESS)
        return status;
    if (!have_pic || !data_count || data_count != count)
        fail("incomplete picture");
    uint8_t *out = NULL;
    size_t bytes = 0;
    VAProfile profile = pic.bit_depth_luma_minus8 ? VAProfileHEVCMain10 : VAProfileHEVCMain;
    if (getenv("CC_TEST_HEVC_MAIN10")) {
        if (pic.bit_depth_luma_minus8 != 2 || pic.bit_depth_chroma_minus8 != 2 ||
            pic.pic_width_in_luma_samples != 3840 || pic.pic_height_in_luma_samples != 2160)
            fail("expected true UHD Main10 picture parameters");
        fprintf(stderr, "HEVC Main10 VA picture: POC=%d depth=10/10 size=3840x2160 slices=%zu\n",
                pic.CurrPic.pic_order_cnt, count);
    }
    if (getenv("CC_TEST_HEVC_A1_LENGTH4")) {
        if (profile != VAProfileHEVCMain10 || count != 1)
            fail("A1 replay expects one Main10 slice per AU");
        int a1_ret = cc_hevc_au_length4(profile, &pic, have_iq ? &iq : NULL,
                                        slices, count, &out, &bytes);
        a1_report(pictures + 1, a1_ret, out, bytes);
        if (a1_ret)
            exit(1);
        pictures++;
        free(out);
        for (size_t i = 0; i < count; i++)
            free((void *)slices[i].data);
        have_pic = have_iq = count = data_count = 0;
        return status;
    }
    const char *trace = getenv("CC_TEST_HEVC_B_TRACE");
    int ret = trace
        ? cc_hevc_au_reordered(profile, &pic, have_iq ? &iq : NULL, slices, count, &out, &bytes)
        : cc_hevc_au(profile, &pic, have_iq ? &iq : NULL, slices, count, &out, &bytes);
    if (ret) {
        fprintf(stderr, "HEVC VA capture: pack error %d on picture %zu (POC %d, %zu slices)\n",
                ret, pictures, pic.CurrPic.pic_order_cnt, count);
        exit(1);
    }
    if (getenv("CC_TEST_HEVC_LENGTH4_SPANS"))
        check_length4_spans(profile);
    if (trace) {
        static const uint8_t start[] = {0, 0, 0, 1};
        size_t size = slices[0].size;
        if (bytes <= size + sizeof(start) ||
            memcmp(out + bytes - size - sizeof(start), start, sizeof(start)) ||
            memcmp(out + bytes - size, slices[0].data, size))
            fail("reconstructed EBSP differs from original VA data");
        if (slices[0].param.LongSliceFlags.fields.slice_type == 0)
            check_b(trace);
    }
    const char *path = getenv("CC_TEST_HEVC_OUT");
    if (!getenv("CC_TEST_HEVC_LENGTH4_SPANS") || path) {
        FILE *f = path ? fopen(path, pictures ? "ab" : "wb") : NULL;
        if (!f || fwrite(out, 1, bytes, f) != bytes || fclose(f))
            fail("failed to write converted AU");
    }
    pictures++;
    free(out);
    for (size_t i = 0; i < count; i++)
        free((void *)slices[i].data);
    have_pic = have_iq = count = data_count = 0;
    return status;
}
