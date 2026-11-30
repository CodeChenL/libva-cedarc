/* No-device libva plumbing for test_mpeg_va_capture.c. Order the capture
 * library before this one in LD_PRELOAD. No surface storage or decoding. */
#include <string.h>
#include <va/va.h>
#include <va/va_drm.h>

static int display;
static unsigned next_id;

VADisplay vaGetDisplayDRM(int fd) { return fd < 0 ? NULL : &display; }

VAStatus vaInitialize(VADisplay dpy, int *major, int *minor)
{
    (void)dpy;
    *major = VA_MAJOR_VERSION;
    *minor = VA_MINOR_VERSION;
    return VA_STATUS_SUCCESS;
}

const char *vaQueryVendorString(VADisplay dpy) { (void)dpy; return "test-only capture sink"; }
VAStatus vaTerminate(VADisplay dpy) { (void)dpy; return VA_STATUS_SUCCESS; }
int vaMaxNumImageFormats(VADisplay dpy) { (void)dpy; return 1; }
int vaMaxNumProfiles(VADisplay dpy) { (void)dpy; return 3; }

VAStatus vaQueryImageFormats(VADisplay dpy, VAImageFormat *formats, int *num)
{
    (void)dpy;
    *formats = (VAImageFormat){ .fourcc = VA_FOURCC_NV12, .bits_per_pixel = 12 };
    *num = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaQueryConfigProfiles(VADisplay dpy, VAProfile *profiles, int *num)
{
    (void)dpy;
    const VAProfile supported[] = { VAProfileMPEG2Simple, VAProfileMPEG2Main, VAProfileJPEGBaseline };
    memcpy(profiles, supported, sizeof(supported));
    *num = sizeof(supported) / sizeof(supported[0]);
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateConfig(VADisplay dpy, VAProfile profile, VAEntrypoint entry,
                        VAConfigAttrib *attrs, int num, VAConfigID *id)
{
    (void)dpy; (void)profile; (void)attrs; (void)num;
    if (entry != VAEntrypointVLD)
        return VA_STATUS_ERROR_UNSUPPORTED_ENTRYPOINT;
    *id = ++next_id;
    return VA_STATUS_SUCCESS;
}

VAStatus vaQuerySurfaceAttributes(VADisplay dpy, VAConfigID id, VASurfaceAttrib *attrs, unsigned *num)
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
    (void)dpy; (void)format; (void)width; (void)height; (void)attrs; (void)nattrs;
    for (unsigned i = 0; i < num; ++i)
        ids[i] = ++next_id;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateContext(VADisplay dpy, VAConfigID config, int w, int h, int flags,
                         VASurfaceID *ids, int num, VAContextID *context)
{
    (void)dpy; (void)config; (void)w; (void)h; (void)flags; (void)ids; (void)num;
    *context = ++next_id;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateBuffer(VADisplay dpy, VAContextID context, VABufferType type,
                        unsigned size, unsigned num, void *data, VABufferID *id)
{
    (void)dpy; (void)context; (void)type; (void)size; (void)num; (void)data;
    *id = ++next_id;
    return VA_STATUS_SUCCESS;
}

VAStatus vaDestroySurfaces(VADisplay dpy, VASurfaceID *ids, int num)
{ (void)dpy; (void)ids; (void)num; return VA_STATUS_SUCCESS; }
VAStatus vaDestroyConfig(VADisplay dpy, VAConfigID id)
{ (void)dpy; (void)id; return VA_STATUS_SUCCESS; }
VAStatus vaDestroyContext(VADisplay dpy, VAContextID id)
{ (void)dpy; (void)id; return VA_STATUS_SUCCESS; }
VAStatus vaDestroyBuffer(VADisplay dpy, VABufferID id)
{ (void)dpy; (void)id; return VA_STATUS_SUCCESS; }
VAStatus vaBeginPicture(VADisplay dpy, VAContextID id, VASurfaceID target)
{ (void)dpy; (void)id; (void)target; return VA_STATUS_SUCCESS; }
VAStatus vaRenderPicture(VADisplay dpy, VAContextID id, VABufferID *ids, int num)
{ (void)dpy; (void)id; (void)ids; (void)num; return VA_STATUS_SUCCESS; }
VAStatus vaEndPicture(VADisplay dpy, VAContextID id)
{ (void)dpy; (void)id; return VA_STATUS_SUCCESS; }
