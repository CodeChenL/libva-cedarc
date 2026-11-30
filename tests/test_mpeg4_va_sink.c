/* Test-only libva sink for one FFmpeg context. No hardware or pixels. */
#include "mpeg4_decode.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static struct cc_mpeg4_stream stream;
static VAProfile config_profile = VAProfileNone;
static VAPictureParameterBufferMPEG4 pic;
static struct cc_mpeg4_slice slice;
static VASurfaceID target, next_surface;
static unsigned have_pic, have_slice, submitted, frames;
static unsigned pool_width, pool_height;
static int context_width, context_height;
static uint8_t *packet;

static void fail(const char *msg)
{
    fprintf(stderr, "mpeg4 test sink, frame %u: %s\n", frames, msg);
    exit(EXIT_FAILURE);
}

static VAProfile test_profile(void)
{
    const char *asp = getenv("CC_TEST_MPEG4_ASP");
    return asp && strcmp(asp, "1") == 0 ? VAProfileMPEG4AdvancedSimple : VAProfileMPEG4Simple;
}

VADisplay vaGetDisplayDRM(int fd)
{
    return fd < 0 ? NULL : &stream;
}

VAStatus vaInitialize(VADisplay dpy, int *major, int *minor)
{
    (void)dpy;
    *major = VA_MAJOR_VERSION;
    *minor = VA_MINOR_VERSION;
    return VA_STATUS_SUCCESS;
}

VAStatus vaTerminate(VADisplay dpy)
{
    (void)dpy;
    return VA_STATUS_SUCCESS;
}

const char *vaQueryVendorString(VADisplay dpy)
{
    (void)dpy;
    return "test-only MPEG4 sink";
}

int vaMaxNumImageFormats(VADisplay dpy)
{
    (void)dpy;
    return 1;
}

VAStatus vaQueryImageFormats(VADisplay dpy, VAImageFormat *formats, int *num)
{
    (void)dpy;
    *formats = (VAImageFormat){ .fourcc = VA_FOURCC_NV12, .bits_per_pixel = 12 };
    *num = 1;
    return VA_STATUS_SUCCESS;
}

int vaMaxNumProfiles(VADisplay dpy)
{
    (void)dpy;
    return 1;
}

VAStatus vaQueryConfigProfiles(VADisplay dpy, VAProfile *profile, int *num)
{
    (void)dpy;
    *profile = test_profile();
    *num = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateConfig(VADisplay dpy, VAProfile profile, VAEntrypoint entry,
                        VAConfigAttrib *attrs, int num, VAConfigID *id)
{
    (void)dpy; (void)attrs; (void)num;
    if (profile != test_profile() || entry != VAEntrypointVLD)
        fail("expected the configured FFmpeg MPEG-4 profile and VLD entrypoint");
    config_profile = profile;
    *id = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaDestroyConfig(VADisplay dpy, VAConfigID id)
{
    (void)dpy; (void)id;
    return VA_STATUS_SUCCESS;
}

VAStatus vaQuerySurfaceAttributes(VADisplay dpy, VAConfigID id,
                                  VASurfaceAttrib *attrs, unsigned *num)
{
    (void)dpy; (void)id;
    if (attrs)
        *attrs = (VASurfaceAttrib){ .type = VASurfaceAttribPixelFormat,
            .flags = VA_SURFACE_ATTRIB_GETTABLE | VA_SURFACE_ATTRIB_SETTABLE,
            .value = { .type = VAGenericValueTypeInteger, .value.i = VA_FOURCC_NV12 } };
    *num = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateSurfaces(VADisplay dpy, unsigned format, unsigned width,
                          unsigned height, VASurfaceID *ids, unsigned num,
                          VASurfaceAttrib *attrs, unsigned nattrs)
{
    (void)dpy; (void)format; (void)attrs; (void)nattrs;
    pool_width = width;
    pool_height = height;
    for (unsigned i = 0; i < num; ++i)
        ids[i] = ++next_surface;
    return VA_STATUS_SUCCESS;
}

VAStatus vaDestroySurfaces(VADisplay dpy, VASurfaceID *ids, int num)
{
    (void)dpy; (void)ids; (void)num;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateContext(VADisplay dpy, VAConfigID config, int width,
                         int height, int flags, VASurfaceID *ids, int num,
                         VAContextID *context)
{
    (void)dpy; (void)config; (void)flags; (void)ids; (void)num;
    context_width = width;
    context_height = height;
    *context = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaDestroyContext(VADisplay dpy, VAContextID context)
{
    (void)dpy; (void)context;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateBuffer(VADisplay dpy, VAContextID context, VABufferType type,
                        unsigned size, unsigned num, void *data, VABufferID *id)
{
    (void)dpy; (void)context;
    if (!data || num != 1)
        fail("unexpected buffer layout");
    switch (type) {
    case VAPictureParameterBufferType:
        if (have_pic++ || size != sizeof(pic))
            fail("unexpected picture params");
        memcpy(&pic, data, size);
        break;
    case VASliceParameterBufferType:
        if (have_slice++ || size != sizeof(slice.param))
            fail("unexpected slice params");
        memcpy(&slice.param, data, size);
        break;
    case VASliceDataBufferType: {
        unsigned off = slice.param.slice_data_offset, len = slice.param.slice_data_size;
        if (packet || !have_slice || off > size || !len || len > size - off)
            fail("unexpected slice data span");
        packet = malloc(len);
        if (!packet)
            fail("out of memory");
        memcpy(packet, (uint8_t *)data + off, len);
        slice.data = packet;
        slice.size = len;
        break;
    }
    default:
        fail("unexpected VA buffer type");
    }
    *id = type + 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaDestroyBuffer(VADisplay dpy, VABufferID id)
{
    (void)dpy; (void)id;
    return VA_STATUS_SUCCESS;
}

VAStatus vaBeginPicture(VADisplay dpy, VAContextID context, VASurfaceID surface)
{
    (void)dpy; (void)context;
    target = surface;
    return VA_STATUS_SUCCESS;
}

VAStatus vaRenderPicture(VADisplay dpy, VAContextID context, VABufferID *ids, int num)
{
    (void)dpy; (void)context;
    for (int i = 0; i < num; ++i)
        submitted |= 1u << ids[i];
    return VA_STATUS_SUCCESS;
}

VAStatus vaEndPicture(VADisplay dpy, VAContextID context)
{
    (void)dpy; (void)context;
    if (!have_pic || !have_slice || !packet ||
        submitted != ((1u << (VAPictureParameterBufferType + 1)) |
                      (1u << (VASliceParameterBufferType + 1)) |
                      (1u << (VASliceDataBufferType + 1))))
        fail("incomplete VLD submission");
    const char *output = getenv("CC_TEST_MPEG4_OUTPUT");
    const char *trace = getenv("CC_TEST_MPEG4_TRACE");
    if (!output || !trace)
        fail("missing test paths");
    if (getenv("CC_TEST_MPEG4_EXPECT_HD")) {
        if (!frames)
            fprintf(stderr, "VA context %dx%d pool %ux%u VOP %ux%u\n",
                    context_width, context_height, pool_width, pool_height,
                    pic.vop_width, pic.vop_height);
        if (context_width != 1920 || context_height != 1080 ||
            pool_width != 1920 || (pool_height != 1080 && pool_height != 1088) ||
            pic.vop_width != 1920 || pic.vop_height != 1080)
            fail("expected visible 1080p context/VOP and a visible or padded HD pool");
    }
    uint8_t sentinel, *au = &sentinel;
    size_t len = 1;
    unsigned resync_disabled = pic.vol_fields.bits.resync_marker_disable;
    pic.vol_fields.bits.resync_marker_disable = 0;
    int rc = cc_mpeg4_au(&stream, config_profile, target, &pic, &slice, &au, &len);
    if (rc != -ENOTSUP || au || len)
        fail("resync-enabled stream not rejected");
    pic.vol_fields.bits.resync_marker_disable = resync_disabled;
    if (pic.vop_fields.bits.vop_coding_type == 1) {
        VASurfaceID forward = pic.forward_reference_picture;
        pic.forward_reference_picture = VA_INVALID_SURFACE;
        rc = cc_mpeg4_au(&stream, config_profile, target, &pic, &slice, &au, &len);
        if (rc != -EINVAL || au || len)
            fail("missing reference not rejected");
        pic.forward_reference_picture = forward;
    }
    rc = cc_mpeg4_au(&stream, config_profile, target, &pic, &slice, &au, &len);
    if (getenv("CC_TEST_MPEG4_EXPECT_RESYNC")) {
        if (resync_disabled || rc != -ENOTSUP || au || len)
            fail("actual resync-enabled VA submission was not rejected");
        fail("rejected actual resync-enabled VA submission");
    }
    if (rc) {
        fprintf(stderr, "err=%d VOL=%x VOP=%x precision=%u first MB offset=%u tail=%02x\n",
                rc, pic.vol_fields.value, pic.vop_fields.value, pic.quant_precision,
                slice.param.macroblock_offset, packet[slice.size - 1]);
        fail("packer rejected actual VA submission");
    }
    FILE *f = fopen(output, frames ? "ab" : "wb");
    if (!f || fwrite(au, 1, len, f) != len || fclose(f))
        fail("writing packed VOP");
    f = fopen(trace, frames ? "a" : "w");
    if (!f || fprintf(f, "%u %u %u %u %zu %02x\n", pic.vop_fields.bits.vop_coding_type,
                      pic.vop_time_increment_resolution, slice.param.macroblock_offset,
                      slice.param.quant_scale, slice.size, packet[slice.size - 1]) < 0 ||
        fclose(f))
        fail("writing VA trace");
    free(au);
    free(packet);
    packet = NULL;
    have_pic = have_slice = submitted = 0;
    ++frames;
    return VA_STATUS_SUCCESS;
}
