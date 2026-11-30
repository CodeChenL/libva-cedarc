/* FFmpeg VA calls terminate here. Only a regular file can back this fake display. */
#include <va/va.h>
#include <va/va_drm.h>

#include <stdlib.h>
#include <sys/stat.h>

static int display;
static VAProfile test_profile(void)
{
    return getenv("CC_TEST_HEVC_MAIN10") ? VAProfileHEVCMain10 : VAProfileHEVCMain;
}

VADisplay vaGetDisplayDRM(int fd)
{
    struct stat st;
    return fstat(fd, &st) == 0 && S_ISREG(st.st_mode) ? &display : NULL;
}

VAStatus vaInitialize(VADisplay dpy, int *major, int *minor)
{
    if (dpy != &display)
        return VA_STATUS_ERROR_INVALID_DISPLAY;
    *major = VA_MAJOR_VERSION;
    *minor = VA_MINOR_VERSION;
    return VA_STATUS_SUCCESS;
}

VAStatus vaTerminate(VADisplay dpy) { (void)dpy; return VA_STATUS_SUCCESS; }
const char *vaQueryVendorString(VADisplay dpy) { (void)dpy; return "HEVC test sink"; }
int vaMaxNumImageFormats(VADisplay dpy) { (void)dpy; return 1; }
int vaMaxNumProfiles(VADisplay dpy) { (void)dpy; return 1; }

VAStatus vaQueryImageFormats(VADisplay dpy, VAImageFormat *f, int *num)
{
    (void)dpy;
    *f = (VAImageFormat){.fourcc = VA_FOURCC_NV12, .bits_per_pixel = 12};
    *num = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaQueryConfigProfiles(VADisplay dpy, VAProfile *p, int *num)
{
    (void)dpy;
    *p = test_profile();
    *num = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateConfig(VADisplay dpy, VAProfile p, VAEntrypoint e,
                        VAConfigAttrib *a, int num, VAConfigID *id)
{
    (void)dpy; (void)a; (void)num;
    if (p != test_profile() || e != VAEntrypointVLD)
        return VA_STATUS_ERROR_UNSUPPORTED_PROFILE;
    *id = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaQuerySurfaceAttributes(VADisplay dpy, VAConfigID id,
                                  VASurfaceAttrib *a, unsigned *num)
{
    (void)dpy; (void)id;
    if (a)
        *a = (VASurfaceAttrib){.type = VASurfaceAttribPixelFormat,
            .flags = VA_SURFACE_ATTRIB_GETTABLE | VA_SURFACE_ATTRIB_SETTABLE,
            .value = {.type = VAGenericValueTypeInteger, .value.i = VA_FOURCC_NV12}};
    *num = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateSurfaces(VADisplay dpy, unsigned format, unsigned w, unsigned h,
                          VASurfaceID *ids, unsigned num, VASurfaceAttrib *a, unsigned na)
{
    static VASurfaceID next_id = 1;
    (void)dpy; (void)w; (void)h; (void)a; (void)na;
    if (format != VA_RT_FORMAT_YUV420)
        return VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT;
    for (unsigned i = 0; i < num; i++)
        ids[i] = next_id++;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateContext(VADisplay dpy, VAConfigID config, int w, int h, int flags,
                         VASurfaceID *ids, int num, VAContextID *id)
{
    (void)dpy; (void)config; (void)w; (void)h; (void)flags; (void)ids; (void)num;
    *id = 1;
    return VA_STATUS_SUCCESS;
}

VAStatus vaCreateBuffer(VADisplay dpy, VAContextID ctx, VABufferType type,
                        unsigned size, unsigned num, void *data, VABufferID *id)
{
    static VABufferID next_id = 1;
    (void)dpy; (void)ctx; (void)type; (void)size; (void)num; (void)data;
    *id = next_id++;
    return VA_STATUS_SUCCESS;
}

#define SINK_OK(name, type) \
    VAStatus name(VADisplay dpy, type id) { (void)dpy; (void)id; return VA_STATUS_SUCCESS; }
SINK_OK(vaDestroyConfig, VAConfigID)
SINK_OK(vaDestroyContext, VAContextID)
SINK_OK(vaDestroyBuffer, VABufferID)
SINK_OK(vaEndPicture, VAContextID)

VAStatus vaDestroySurfaces(VADisplay dpy, VASurfaceID *ids, int num)
{
    (void)dpy; (void)ids; (void)num;
    return VA_STATUS_SUCCESS;
}

VAStatus vaBeginPicture(VADisplay dpy, VAContextID ctx, VASurfaceID id)
{
    (void)dpy; (void)ctx; (void)id;
    return VA_STATUS_SUCCESS;
}

VAStatus vaRenderPicture(VADisplay dpy, VAContextID ctx, VABufferID *ids, int num)
{
    (void)dpy; (void)ctx; (void)ids; (void)num;
    return VA_STATUS_SUCCESS;
}
