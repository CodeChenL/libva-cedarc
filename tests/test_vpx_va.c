/* Capture FFmpeg's real VA decode buffers using an inert in-process VA
 * shim. No actual VA driver, DRM device, or hardware output is involved. */
#include "vpx_decode.h"
#include <va/va_drm.h>

#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static union {
    VAPictureParameterBufferVP8 vp8;
    VADecPictureParameterBufferVP9 vp9;
} pic;
static union {
    VASliceParameterBufferVP8 vp8;
    VASliceParameterBufferVP9 vp9;
} slice;
static VAProfile profile;
static unsigned have_pic, have_slice, frame;
static FILE *ivf, *normalized;
static uint8_t packet_header[12];

static uint8_t *read_frame(size_t *size)
{
    uint8_t header[32];
    if (!ivf) {
        ivf = fopen(getenv("CC_TEST_VPX_IVF"), "rb");
        assert(ivf && fread(header, 1, 32, ivf) == 32 && !memcmp(header, "DKIF", 4));
        const char *path = getenv("CC_TEST_VPX_NORMALIZED");
        if (path) {
            normalized = fopen(path, "wb");
            assert(normalized && fwrite(header, 1, 32, normalized) == 32);
        }
    }
    assert(fread(packet_header, 1, 12, ivf) == 12);
    *size = packet_header[0] | (uint32_t)packet_header[1] << 8 |
            (uint32_t)packet_header[2] << 16 | (uint32_t)packet_header[3] << 24;
    assert(*size > 10 && *size < 0x1000000);
    uint8_t *p = malloc(*size);
    assert(p && fread(p, 1, *size, ivf) == *size);
    return p;
}

static void check_vp8(const uint8_t *data, size_t len, const uint8_t *original, size_t size)
{
    struct cc_vpx_frame out;
    unsigned tag_size = (original[0] & 1) ? 3 : 10;
    assert((original[0] & 1) == (frame != 0));
    assert(((original[0] >> 1) & 7) == (unsigned)atoi(getenv("CC_TEST_VPX_VERSION")));
    assert(len + tag_size == size && !memcmp(data, original + tag_size, len));
    assert(slice.vp8.slice_data_offset == 0 && slice.vp8.slice_data_size == len);
    if (!normalized)
        assert(slice.vp8.num_of_partitions == 5);
    const struct cc_vp8_tag tag = {
        .show_frame = (original[0] >> 4) & 1,
        .horizontal_scale = tag_size == 10 ? original[7] >> 6 : 0,
        .vertical_scale = tag_size == 10 ? original[9] >> 6 : 0,
    };
    assert(cc_vp8_frame(&pic.vp8, &slice.vp8, data, len, &tag, &out) == 0);
    assert(out.prefix_size == tag_size && !memcmp(out.prefix, original, tag_size));
    assert(out.data == data && out.size == len && out.key_frame == !frame &&
           out.show_frame == tag.show_frame);
    assert(cc_vp8_frame(&pic.vp8, &slice.vp8, data, len, NULL, &out) == -EINVAL);
    assert(!out.data && !out.size && !out.prefix_size);

    assert(cc_vp8_frame_normalize(&pic.vp8, &slice.vp8, data, len, &out) == 0);
    assert(out.prefix_size == tag_size && out.data == data && out.size == len);
    assert(out.show_frame && out.key_frame == !frame);
    if (!frame)
        assert(out.vp8_refs.refresh_last && out.vp8_refs.refresh_golden &&
               out.vp8_refs.refresh_alt && !out.vp8_refs.copy_to_golden &&
               !out.vp8_refs.copy_to_alt);
    if (!tag.show_frame)
        assert(out.vp8_refs.refresh_alt && !out.vp8_refs.copy_to_alt);
    for (unsigned i = 0; i < tag_size; i++) {
        uint8_t expected = original[i];
        if (i == 0)
            expected |= 0x10;
        else if (i == 7 || i == 9)
            expected &= 0x3f;
        assert(out.prefix[i] == expected);
    }
    if (normalized) {
        assert(fwrite(packet_header, 1, sizeof(packet_header), normalized) == sizeof(packet_header));
        assert(fwrite(out.prefix, 1, out.prefix_size, normalized) == out.prefix_size);
        assert(fwrite(out.data, 1, out.size, normalized) == out.size);
    }
    assert(cc_vp8_frame_normalize(&pic.vp8, &slice.vp8, data, len - 1, &out) == -EINVAL);
    assert(!out.data && !out.size && !out.prefix_size);

    VASliceParameterBufferVP8 s = slice.vp8;
    s.slice_data_size = size;
    assert(cc_vp8_frame_normalize(&pic.vp8, &s, original, size, &out) == -EINVAL);
    assert(cc_vp8_frame(&pic.vp8, &s, original, size, NULL, &out) == 0);
    assert(!out.prefix_size && out.data == original && out.size == size);
    s.partition_size[1]++;
    assert(cc_vp8_frame(&pic.vp8, &s, original, size, NULL, &out) == -EINVAL);

    /* Complete AU: size counts the tag, offset points at the control partition. */
    s = slice.vp8;
    s.slice_data_size = size;
    s.slice_data_offset = tag_size;
    assert(cc_vp8_frame_normalize(&pic.vp8, &s, original, size, &out) == 0);
    assert(!out.prefix_size && out.data == original && out.size == size &&
           out.key_frame == !frame && out.show_frame == tag.show_frame);
    assert(cc_vp8_frame_normalize(&pic.vp8, &s, original, size - 1, &out) == -EINVAL);
    s.slice_data_offset--;
    assert(cc_vp8_frame_normalize(&pic.vp8, &s, original, size, &out) == -EINVAL);
    s.slice_data_offset = tag_size;
    s.partition_size[0]++;
    assert(cc_vp8_frame_normalize(&pic.vp8, &s, original, size, &out) == -EINVAL);
    assert(!out.data && !out.size && !out.prefix_size);

    s = slice.vp8;
    s.slice_data_offset = tag_size;
    assert(cc_vp8_frame(&pic.vp8, &s, original, size, &tag, &out) == 0);
    assert(out.data == original + tag_size);
    assert(cc_vp8_frame(&pic.vp8, &s, original, size - 1, &tag, &out) == -EINVAL);

    if (frame) {
        VAPictureParameterBufferVP8 p = pic.vp8;
        p.pic_fields.bits.sign_bias_alternate ^= 1;
        assert(cc_vp8_frame(&p, &s, original, size, &tag, &out) == -EINVAL);
        p = pic.vp8;
        p.alt_ref_frame = VA_INVALID_SURFACE;
        assert(cc_vp8_frame(&p, &s, original, size, &tag, &out) == -EINVAL);
    }
}

static void check_vp9(const uint8_t *data, size_t len, const uint8_t *original, size_t size)
{
    struct cc_vpx_frame out;
    assert(len == size && !memcmp(data, original, len));
    assert(slice.vp9.slice_data_offset == 0 && slice.vp9.slice_data_size == len);
    assert(pic.vp9.profile == (unsigned)atoi(getenv("CC_TEST_VPX_VERSION")));
    assert(pic.vp9.bit_depth == (pic.vp9.profile == 2 ? 10 : 8));
    if (pic.vp9.profile == 0)
        assert(pic.vp9.log2_tile_columns == 1 && pic.vp9.log2_tile_rows == 1);
    if (!frame)
        fprintf(stderr, "VP9 picture: profile=%u bit_depth=%u %ux%u\n",
                pic.vp9.profile, pic.vp9.bit_depth, pic.vp9.frame_width, pic.vp9.frame_height);
    assert(cc_vp9_frame(profile, &pic.vp9, &slice.vp9, data, len, &out) == 0);
    assert(!out.prefix_size && out.data == data && out.size == len &&
           out.key_frame == !frame && out.show_frame);
    VADecPictureParameterBufferVP9 p = pic.vp9;
    p.first_partition_size++;
    assert(cc_vp9_frame(profile, &p, &slice.vp9, data, len, &out) == -EINVAL);
    p = pic.vp9;
    p.frame_header_length_in_bytes--;
    assert(cc_vp9_frame(profile, &p, &slice.vp9, data, len, &out) == -EINVAL);
    assert(cc_vp9_frame(profile, &pic.vp9, &slice.vp9, data, len - 1, &out) == -EINVAL);
    assert(!out.data && !out.size && !out.prefix_size);
    if (frame) {
        p = pic.vp9;
        p.pic_fields.bits.last_ref_frame_sign_bias ^= 1;
        assert(cc_vp9_frame(profile, &p, &slice.vp9, data, len, &out) == -EINVAL);
        p = pic.vp9;
        p.reference_frames[p.pic_fields.bits.last_ref_frame] = VA_INVALID_SURFACE;
        assert(cc_vp9_frame(profile, &p, &slice.vp9, data, len, &out) == -EINVAL);
    }
    VASliceParameterBufferVP9 s = slice.vp9;
    s.slice_data_flag = VA_SLICE_DATA_FLAG_BEGIN;
    assert(cc_vp9_frame(profile, &pic.vp9, &s, data, len, &out) == -ENOTSUP);
    s = slice.vp9;
    s.slice_data_size = 1;
    uint8_t existing = data[0] | 8;
    assert(cc_vp9_frame(profile, &pic.vp9, &s, &existing, 1, &out) == -ENOTSUP);

    /* A valid one-frame superframe index must also be removed upstream. */
    uint8_t *super = malloc(len + 5);
    assert(super);
    memcpy(super, data, len);
    super[len] = super[len + 4] = 0xd0;
    for (unsigned i = 0; i < 3; i++)
        super[len + 1 + i] = len >> (8 * i);
    s.slice_data_size = len + 5;
    assert(cc_vp9_frame(profile, &pic.vp9, &s, super, len + 5, &out) == -ENOTSUP);
    free(super);
}

static int nv12_only(void)
{
    const char *mode = getenv("CC_TEST_VPX_NV12_ONLY");
    return mode && !strcmp(mode, "1");
}

static unsigned surface_fourcc(void)
{
    return profile == VAProfileVP9Profile2 && !nv12_only() ? VA_FOURCC_P010 : VA_FOURCC_NV12;
}

VADisplay vaGetDisplayDRM(int fd) { static char display; return fd < 0 ? NULL : &display; }
VAMessageCallback vaSetErrorCallback(VADisplay d, VAMessageCallback cb, void *ctx) { return NULL; }
VAMessageCallback vaSetInfoCallback(VADisplay d, VAMessageCallback cb, void *ctx) { return NULL; }
VAStatus vaInitialize(VADisplay d, int *major, int *minor) { *major = 1; *minor = 22; return 0; }
VAStatus vaTerminate(VADisplay d) { return 0; }
const char *vaQueryVendorString(VADisplay d) { return "cedarc syntax-test shim"; }
int vaMaxNumImageFormats(VADisplay d) { return nv12_only() ? 1 : 2; }
VAStatus vaQueryImageFormats(VADisplay d, VAImageFormat *f, int *n)
{
    f[0] = (VAImageFormat){ .fourcc = VA_FOURCC_NV12 };
    *n = vaMaxNumImageFormats(d);
    if (*n == 2)
        f[1] = (VAImageFormat){ .fourcc = VA_FOURCC_P010 };
    return 0;
}
int vaMaxNumProfiles(VADisplay d) { return 3; }
VAStatus vaQueryConfigProfiles(VADisplay d, VAProfile *p, int *n)
{
    p[0] = VAProfileVP8Version0_3;
    p[1] = VAProfileVP9Profile0;
    p[2] = VAProfileVP9Profile2;
    *n = 3;
    return 0;
}
VAStatus vaCreateConfig(VADisplay d, VAProfile p, VAEntrypoint e, VAConfigAttrib *at, int n, VAConfigID *id)
{
    assert(e == VAEntrypointVLD);
    profile = p;
    *id = 1;
    return 0;
}
VAStatus vaDestroyConfig(VADisplay d, VAConfigID id) { return 0; }
VAStatus vaQuerySurfaceAttributes(VADisplay d, VAConfigID id, VASurfaceAttrib *a, unsigned int *n)
{
    if (a)
        *a = (VASurfaceAttrib){
            .type = VASurfaceAttribPixelFormat,
            .flags = VA_SURFACE_ATTRIB_GETTABLE | VA_SURFACE_ATTRIB_SETTABLE,
            .value = { .type = VAGenericValueTypeInteger,
                       .value.i = surface_fourcc() },
        };
    *n = 1;
    return 0;
}
VAStatus vaCreateSurfaces(VADisplay d, unsigned fmt, unsigned w, unsigned h, VASurfaceID *s,
                          unsigned n, VASurfaceAttrib *a, unsigned na)
{
    static VASurfaceID next = 1;
    unsigned fourcc = surface_fourcc();
    assert(fmt == (fourcc == VA_FOURCC_NV12 ? VA_RT_FORMAT_YUV420 : VA_RT_FORMAT_YUV420_10));
    unsigned actual = 0;
    for (unsigned i = 0; i < na; ++i)
        if (a[i].type == VASurfaceAttribPixelFormat) {
            assert(a[i].value.type == VAGenericValueTypeInteger);
            actual = a[i].value.value.i;
        }
    assert(actual == fourcc);
    if (next == 1)
        fprintf(stderr, "VPx surface check: VA profile=%d surface=%s %ux%u\n", profile,
                fourcc == VA_FOURCC_NV12 ? "NV12" : "P010", w, h);
    while (n--)
        *s++ = next++;
    return 0;
}
VAStatus vaDestroySurfaces(VADisplay d, VASurfaceID *s, int n) { return 0; }
VAStatus vaDeriveImage(VADisplay d, VASurfaceID s, VAImage *image) { return VA_STATUS_ERROR_OPERATION_FAILED; }
/* stream_decode can reach export after passing the frame guards, but the
 * capture has no real backing storage and must not fabricate a PRIME frame. */
VAStatus vaSyncSurface(VADisplay d, VASurfaceID s) { return VA_STATUS_SUCCESS; }
VAStatus vaExportSurfaceHandle(VADisplay d, VASurfaceID s, uint32_t type, uint32_t flags, void *desc)
{
    return VA_STATUS_ERROR_UNIMPLEMENTED;
}
VAStatus vaCreateContext(VADisplay d, VAConfigID c, int w, int h, int flags,
                         VASurfaceID *s, int n, VAContextID *id) { *id = 1; return 0; }
VAStatus vaDestroyContext(VADisplay d, VAContextID c) { return 0; }
VAStatus vaDestroyBuffer(VADisplay d, VABufferID b) { return 0; }
VAStatus vaBeginPicture(VADisplay d, VAContextID c, VASurfaceID s) { return 0; }
VAStatus vaRenderPicture(VADisplay d, VAContextID c, VABufferID *b, int n) { return 0; }
VAStatus vaEndPicture(VADisplay d, VAContextID c) { return 0; }

VAStatus vaCreateBuffer(VADisplay d, VAContextID c, VABufferType type,
                        unsigned nbytes, unsigned num, void *data, VABufferID *id)
{
    static VABufferID next = 1;
    int vp8 = profile == VAProfileVP8Version0_3;
    *id = next++;
    switch (type) {
    case VAPictureParameterBufferType:
        assert(!have_pic && num == 1 && data && nbytes == (vp8 ? sizeof(pic.vp8) : sizeof(pic.vp9)));
        memcpy(&pic, data, nbytes);
        have_pic = 1;
        break;
    case VASliceParameterBufferType:
        assert(!have_slice && num == 1 && data && nbytes == (vp8 ? sizeof(slice.vp8) : sizeof(slice.vp9)));
        memcpy(&slice, data, nbytes);
        have_slice = 1;
        break;
    case VASliceDataBufferType: {
        assert(have_pic && have_slice && num == 1 && data);
        size_t size;
        uint8_t *original = read_frame(&size);
        if (vp8)
            check_vp8(data, nbytes, original, size);
        else
            check_vp9(data, nbytes, original, size);
        free(original);
        fprintf(stderr, "VPx syntax check: %u %s\n", frame, frame ? "P" : "I");
        frame++;
        have_pic = have_slice = 0;
        break;
    }
    default:
        break;
    }
    return 0;
}
