#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include <va/va.h>
#include <va/va_drm.h>
#include <va/va_drmcommon.h>

#define CHECK_VA(call, what)                                                   \
    do {                                                                       \
        VAStatus status_ = (call);                                             \
        if (status_ != VA_STATUS_SUCCESS) {                                    \
            fprintf(stderr, "%s failed: %d (%s)\n", (what), status_,           \
                    vaErrorStr(status_));                                      \
            rc = 1;                                                            \
            goto cleanup;                                                      \
        }                                                                      \
    } while (0)

static uint8_t y_value(unsigned x, unsigned y)
{
    return (uint8_t)((x * 3 + y * 5 + 11) & 0xff);
}

static uint8_t uv_value(unsigned x, unsigned y)
{
    return (uint8_t)((x * 7 + y * 3 + 17) & 0xff);
}

static int verify_image(VADisplay display, VAImage *image, unsigned width,
                        unsigned height)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "vaMapBuffer verify failed: %d (%s)\n", status,
                vaErrorStr(status));
        return 1;
    }
    for (unsigned y = 0; y < height; ++y) {
        for (unsigned x = 0; x < width; ++x) {
            uint8_t expected = y_value(x, y);
            uint8_t actual = mapped[y * image->pitches[0] + x];
            if (actual != expected) {
                fprintf(stderr, "Y mismatch at %u,%u: %u != %u\n", x, y,
                        actual, expected);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    for (unsigned y = 0; y < height / 2; ++y) {
        for (unsigned x = 0; x < width; ++x) {
            uint8_t expected = uv_value(x, y);
            uint8_t actual =
                mapped[image->offsets[1] + y * image->pitches[1] + x];
            if (actual != expected) {
                fprintf(stderr, "UV mismatch at %u,%u: %u != %u\n", x, y,
                        actual, expected);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    status = vaUnmapBuffer(display, image->buf);
    if (status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "vaUnmapBuffer verify failed: %d (%s)\n", status,
                vaErrorStr(status));
        return 1;
    }
    return 0;
}

static uint64_t now_us(void)
{
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return 0;
    return (uint64_t)ts.tv_sec * 1000000u + (uint64_t)ts.tv_nsec / 1000u;
}

int main(int argc, char **argv)
{
    if (argc != 3) {
        fprintf(stderr, "usage: %s WIDTH HEIGHT\n", argv[0]);
        return 2;
    }
    char *end = NULL;
    unsigned long parsed_width = strtoul(argv[1], &end, 10);
    if (end == argv[1] || *end != '\0' || parsed_width == 0 ||
        parsed_width > UINT32_MAX) {
        fprintf(stderr, "invalid width: %s\n", argv[1]);
        return 2;
    }
    unsigned long parsed_height = strtoul(argv[2], &end, 10);
    if (end == argv[2] || *end != '\0' || parsed_height == 0 ||
        parsed_height > UINT32_MAX) {
        fprintf(stderr, "invalid height: %s\n", argv[2]);
        return 2;
    }
    const unsigned width = (unsigned)parsed_width;
    const unsigned height = (unsigned)parsed_height;
    int rc = 1;
    int drm_fd = -1;
    VADisplay display = NULL;
    VAConfigID config = VA_INVALID_ID;
    VAConfigID enc_config = VA_INVALID_ID;
    VAContextID enc_context = VA_INVALID_ID;
    VABufferID copy_buffers[2] = {VA_INVALID_ID, VA_INVALID_ID};
    VASurfaceID surfaces[2] = {VA_INVALID_SURFACE, VA_INVALID_SURFACE};
    VASurfaceID imported_surface = VA_INVALID_SURFACE;
    VAImage image;
    unsigned char *mapped = NULL;
    int image_created = 0;
    VADisplayAttribute *display_attrs = NULL;
    VADRMPRIMESurfaceDescriptor prime_desc;

    memset(&image, 0, sizeof(image));
    memset(&prime_desc, 0, sizeof(prime_desc));
    drm_fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    if (drm_fd < 0) {
        fprintf(stderr, "open renderD128 failed: %s\n", strerror(errno));
        goto cleanup;
    }
    display = vaGetDisplayDRM(drm_fd);
    if (display == NULL) {
        fprintf(stderr, "vaGetDisplayDRM failed\n");
        goto cleanup;
    }
    int major = 0;
    int minor = 0;
    CHECK_VA(vaInitialize(display, &major, &minor), "vaInitialize");
    int display_attrs_num = vaMaxNumDisplayAttributes(display);
    if (display_attrs_num <= 0) {
        fprintf(stderr, "no display attributes\n");
        goto cleanup;
    }
    display_attrs =
        calloc((size_t)display_attrs_num, sizeof(*display_attrs));
    if (display_attrs == NULL) {
        perror("calloc display attributes");
        goto cleanup;
    }
    CHECK_VA(
        vaQueryDisplayAttributes(display, display_attrs, &display_attrs_num),
        "vaQueryDisplayAttributes"
    );
    int copy_attr = -1;
    for (int i = 0; i < display_attrs_num; ++i) {
        if (display_attrs[i].type == VADisplayAttribCopy) {
            copy_attr = i;
            break;
        }
    }
    if (copy_attr < 0 ||
        !(display_attrs[copy_attr].flags & VA_DISPLAY_ATTRIB_GETTABLE)) {
        fprintf(stderr, "VADisplayAttribCopy is not advertised as gettable\n");
        goto cleanup;
    }
    CHECK_VA(
        vaGetDisplayAttributes(display, display_attrs, display_attrs_num),
        "vaGetDisplayAttributes"
    );
    const int copy_modes =
        (1 << VA_EXEC_MODE_DEFAULT) | (1 << VA_EXEC_MODE_POWER_SAVING) |
        (1 << VA_EXEC_MODE_PERFORMANCE);
    if ((display_attrs[copy_attr].flags & VA_DISPLAY_ATTRIB_GETTABLE) == 0 ||
        (display_attrs[copy_attr].value & copy_modes) != copy_modes) {
        fprintf(stderr, "copy display attribute is incomplete\n");
        goto cleanup;
    }
    CHECK_VA(
        vaCreateConfig(
            display,
            VAProfileH264High,
            VAEntrypointVLD,
            NULL,
            0,
            &config
        ),
        "vaCreateConfig"
    );
    CHECK_VA(
        vaCreateSurfaces(
            display,
            VA_RT_FORMAT_YUV420,
            width,
            height,
            surfaces,
            2,
            NULL,
            0
        ),
        "vaCreateSurfaces"
    );

    int formats_num = vaMaxNumImageFormats(display);
    if (formats_num <= 0) {
        fprintf(stderr, "no image formats\n");
        goto cleanup;
    }
    VAImageFormat *formats = calloc((size_t)formats_num, sizeof(*formats));
    if (formats == NULL) {
        perror("calloc formats");
        goto cleanup;
    }
    CHECK_VA(
        vaQueryImageFormats(display, formats, &formats_num),
        "vaQueryImageFormats"
    );
    int nv12 = 0;
    for (int i = 0; i < formats_num; ++i) {
        if (formats[i].fourcc == VA_FOURCC_NV12) {
            nv12 = 1;
            break;
        }
    }
    free(formats);
    formats = NULL;
    if (!nv12) {
        fprintf(stderr, "NV12 image format not advertised\n");
        goto cleanup;
    }

    VAImageFormat format;
    memset(&format, 0, sizeof(format));
    format.fourcc = VA_FOURCC_NV12;
    format.byte_order = VA_LSB_FIRST;
    format.bits_per_pixel = 12;
    CHECK_VA(
        vaCreateImage(display, &format, width, height, &image),
        "vaCreateImage"
    );
    image_created = 1;
    CHECK_VA(vaMapBuffer(display, image.buf, (void **)&mapped), "vaMapBuffer");
    memset(mapped, 0xee, image.data_size);
    for (unsigned y = 0; y < height; ++y) {
        for (unsigned x = 0; x < width; ++x)
            mapped[y * image.pitches[0] + x] = y_value(x, y);
    }
    for (unsigned y = 0; y < height / 2; ++y) {
        for (unsigned x = 0; x < width; ++x)
            mapped[image.offsets[1] + y * image.pitches[1] + x] = uv_value(x, y);
    }
    CHECK_VA(vaUnmapBuffer(display, image.buf), "vaUnmapBuffer");
    mapped = NULL;

    CHECK_VA(
        vaPutImage(
            display,
            surfaces[0],
            image.image_id,
            0,
            0,
            width,
            height,
            0,
            0,
            width,
            height
        ),
        "vaPutImage source"
    );

    VACopyObject dst;
    VACopyObject src;
    VACopyOption option;
    memset(&dst, 0, sizeof(dst));
    memset(&src, 0, sizeof(src));
    memset(&option, 0, sizeof(option));
    dst.obj_type = VACopyObjectSurface;
    src.obj_type = VACopyObjectSurface;
    dst.object.surface_id = surfaces[1];
    src.object.surface_id = surfaces[0];
    uint64_t copy_start = now_us();
    CHECK_VA(vaCopy(display, &dst, &src, option), "vaCopy surface");
    uint64_t copy_end = now_us();

    CHECK_VA(
        vaGetImage(
            display,
            surfaces[1],
            0,
            0,
            width,
            height,
            image.image_id
        ),
        "vaGetImage destination"
    );
    if (verify_image(display, &image, width, height) != 0)
        goto cleanup;
    printf("vaCopy exact NV12 %ux%u: PASS copy_us=%llu\n", width, height,
           (unsigned long long)(copy_end - copy_start));

    CHECK_VA(vaMapBuffer(display, image.buf, (void **)&mapped),
             "vaMapBuffer async surface clear");
    memset(mapped, 0, image.data_size);
    CHECK_VA(vaUnmapBuffer(display, image.buf),
             "vaUnmapBuffer async surface clear");
    mapped = NULL;
    CHECK_VA(
        vaPutImage(
            display,
            surfaces[1],
            image.image_id,
            0,
            0,
            width,
            height,
            0,
            0,
            width,
            height
        ),
        "vaPutImage async destination clear"
    );
    VACopyOption surface_async;
    memset(&surface_async, 0, sizeof(surface_async));
    surface_async.bits.va_copy_sync = VA_EXEC_ASYNC;
    copy_start = now_us();
    CHECK_VA(
        vaCopy(display, &dst, &src, surface_async),
        "vaCopy surface async"
    );
    CHECK_VA(vaSyncSurface(display, surfaces[1]), "vaSyncSurface surface async");
    copy_end = now_us();
    CHECK_VA(
        vaGetImage(
            display,
            surfaces[1],
            0,
            0,
            width,
            height,
            image.image_id
        ),
        "vaGetImage async destination"
    );
    if (verify_image(display, &image, width, height) != 0)
        goto cleanup;
    printf("vaCopy async NV12 %ux%u: PASS copy_us=%llu\n", width, height,
           (unsigned long long)(copy_end - copy_start));

    if (width == 3840 && height == 2160) {
        CHECK_VA(
            vaExportSurfaceHandle(
                display,
                surfaces[1],
                VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                VA_EXPORT_SURFACE_READ_ONLY,
                &prime_desc
            ),
            "vaExportSurfaceHandle destination"
        );
        VASurfaceAttrib attrs[2];
        memset(attrs, 0, sizeof(attrs));
        attrs[0].type = VASurfaceAttribMemoryType;
        attrs[0].flags = VA_SURFACE_ATTRIB_SETTABLE;
        attrs[0].value.type = VAGenericValueTypeInteger;
        attrs[0].value.value.i =
            VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2;
        attrs[1].type =
            (VASurfaceAttribType)VASurfaceAttribExternalBufferDescriptor;
        attrs[1].flags = VA_SURFACE_ATTRIB_SETTABLE;
        attrs[1].value.type = VAGenericValueTypePointer;
        attrs[1].value.value.p = &prime_desc;
        VAStatus import_status = vaCreateSurfaces(
            display,
            VA_RT_FORMAT_YUV420,
            width,
            height,
            &imported_surface,
            1,
            attrs,
            2
        );
        for (unsigned i = 0; i < prime_desc.num_objects; ++i) {
            close(prime_desc.objects[i].fd);
            prime_desc.objects[i].fd = -1;
        }
        if (import_status != VA_STATUS_SUCCESS) {
            fprintf(stderr, "import destination failed: %d (%s)\n",
                    import_status, vaErrorStr(import_status));
            goto cleanup;
        }

        dst.object.surface_id = imported_surface;
        src.object.surface_id = surfaces[0];
        copy_start = now_us();
        CHECK_VA(vaCopy(display, &dst, &src, option), "vaCopy imported surface");
        copy_end = now_us();
        CHECK_VA(
            vaGetImage(
                display,
                imported_surface,
                0,
                0,
                width,
                height,
                image.image_id
            ),
            "vaGetImage imported destination"
        );
        if (verify_image(display, &image, width, height) != 0)
            goto cleanup;
        printf("vaCopy imported NV12 %ux%u: PASS copy_us=%llu\n", width, height,
               (unsigned long long)(copy_end - copy_start));
        CHECK_VA(
            vaDestroySurfaces(display, &imported_surface, 1),
            "vaDestroySurfaces imported"
        );
        imported_surface = VA_INVALID_SURFACE;
    }

    CHECK_VA(
        vaCreateConfig(
            display,
            VAProfileH264High,
            VAEntrypointEncSlice,
            NULL,
            0,
            &enc_config
        ),
        "vaCreateConfig copy buffers"
    );
    CHECK_VA(
        vaCreateContext(
            display,
            enc_config,
            1920,
            1080,
            VA_PROGRESSIVE,
            NULL,
            0,
            &enc_context
        ),
        "vaCreateContext copy buffers"
    );
    VAEncSequenceParameterBufferH264 sequence;
    memset(&sequence, 0, sizeof(sequence));
    for (unsigned i = 0; i < 2; ++i) {
        CHECK_VA(
            vaCreateBuffer(
                display,
                enc_context,
                VAEncSequenceParameterBufferType,
                sizeof(sequence),
                1,
                &sequence,
                &copy_buffers[i]
            ),
            "vaCreateBuffer copy"
        );
    }
    unsigned char *buffer_map = NULL;
    CHECK_VA(
        vaMapBuffer(display, copy_buffers[0], (void **)&buffer_map),
        "vaMapBuffer copy source"
    );
    for (unsigned i = 0; i < sizeof(sequence); ++i)
        buffer_map[i] = (unsigned char)(i * 13u + 7u);
    CHECK_VA(
        vaUnmapBuffer(display, copy_buffers[0]),
        "vaUnmapBuffer copy source"
    );
    buffer_map = NULL;

    VACopyObject copy_dst;
    VACopyObject copy_src;
    memset(&copy_dst, 0, sizeof(copy_dst));
    memset(&copy_src, 0, sizeof(copy_src));
    copy_dst.obj_type = VACopyObjectBuffer;
    copy_src.obj_type = VACopyObjectBuffer;
    copy_dst.object.buffer_id = copy_buffers[1];
    copy_src.object.buffer_id = copy_buffers[0];
    const unsigned modes[] = {
        VA_EXEC_MODE_DEFAULT,
        VA_EXEC_MODE_POWER_SAVING,
        VA_EXEC_MODE_PERFORMANCE,
    };
    for (unsigned i = 0; i < sizeof(modes) / sizeof(modes[0]); ++i) {
        CHECK_VA(
            vaMapBuffer(display, copy_buffers[1], (void **)&buffer_map),
            "vaMapBuffer copy destination clear"
        );
        memset(buffer_map, 0, sizeof(sequence));
        CHECK_VA(
            vaUnmapBuffer(display, copy_buffers[1]),
            "vaUnmapBuffer copy destination clear"
        );
        buffer_map = NULL;
        VACopyOption mode_option;
        memset(&mode_option, 0, sizeof(mode_option));
        mode_option.bits.va_copy_mode = modes[i];
        CHECK_VA(
            vaCopy(display, &copy_dst, &copy_src, mode_option),
            "vaCopy buffer mode"
        );
        CHECK_VA(
            vaMapBuffer(display, copy_buffers[1], (void **)&buffer_map),
            "vaMapBuffer copy destination"
        );
        for (unsigned j = 0; j < sizeof(sequence); ++j) {
            unsigned char expected = (unsigned char)(j * 13u + 7u);
            if (buffer_map[j] != expected) {
                fprintf(stderr, "buffer copy mode %u mismatch at %u\n",
                        modes[i], j);
                rc = 1;
                goto cleanup;
            }
        }
        CHECK_VA(
            vaUnmapBuffer(display, copy_buffers[1]),
            "vaUnmapBuffer copy destination"
        );
        buffer_map = NULL;
    }
    VACopyOption async_option;
    memset(&async_option, 0, sizeof(async_option));
    async_option.bits.va_copy_sync = VA_EXEC_ASYNC;
    CHECK_VA(
        vaMapBuffer(display, copy_buffers[1], (void **)&buffer_map),
        "vaMapBuffer async destination clear"
    );
    memset(buffer_map, 0, sizeof(sequence));
    CHECK_VA(
        vaUnmapBuffer(display, copy_buffers[1]),
        "vaUnmapBuffer async destination clear"
    );
    buffer_map = NULL;
    CHECK_VA(
        vaCopy(display, &copy_dst, &copy_src, async_option),
        "vaCopy buffer async"
    );
    CHECK_VA(
        vaSyncBuffer(display, copy_buffers[1], VA_TIMEOUT_INFINITE),
        "vaSyncBuffer async destination"
    );
    CHECK_VA(
        vaMapBuffer(display, copy_buffers[1], (void **)&buffer_map),
        "vaMapBuffer async destination"
    );
    for (unsigned j = 0; j < sizeof(sequence); ++j) {
        unsigned char expected = (unsigned char)(j * 13u + 7u);
        if (buffer_map[j] != expected) {
            fprintf(stderr, "buffer async copy mismatch at %u\n", j);
            rc = 1;
            goto cleanup;
        }
    }
    CHECK_VA(
        vaUnmapBuffer(display, copy_buffers[1]),
        "vaUnmapBuffer async destination"
    );
    buffer_map = NULL;
    VACopyOption invalid_mode;
    memset(&invalid_mode, 0, sizeof(invalid_mode));
    invalid_mode.bits.va_copy_mode = 3;
    if (vaCopy(display, &copy_dst, &copy_src, invalid_mode) !=
        VA_STATUS_ERROR_INVALID_PARAMETER) {
        fprintf(stderr, "invalid vaCopy mode was not rejected\n");
        goto cleanup;
    }
    printf("vaCopy buffer execution modes and async flag: PASS\n");
    rc = 0;

cleanup:
    free(display_attrs);
    if (display != NULL && mapped != NULL)
        (void)vaUnmapBuffer(display, image.buf);
    if (display != NULL && image_created)
        (void)vaDestroyImage(display, image.image_id);
    for (unsigned i = 0; i < prime_desc.num_objects; ++i) {
        if (prime_desc.objects[i].fd >= 0)
            close(prime_desc.objects[i].fd);
    }
    if (display != NULL && imported_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &imported_surface, 1);
    for (unsigned i = 0; i < 2; ++i) {
        if (display != NULL && copy_buffers[i] != VA_INVALID_ID)
            (void)vaDestroyBuffer(display, copy_buffers[i]);
    }
    if (display != NULL && enc_context != VA_INVALID_ID)
        (void)vaDestroyContext(display, enc_context);
    if (display != NULL && enc_config != VA_INVALID_ID)
        (void)vaDestroyConfig(display, enc_config);
    if (display != NULL &&
        (surfaces[0] != VA_INVALID_SURFACE || surfaces[1] != VA_INVALID_SURFACE))
        (void)vaDestroySurfaces(display, surfaces, 2);
    if (display != NULL && config != VA_INVALID_ID)
        (void)vaDestroyConfig(display, config);
    if (display != NULL)
        (void)vaTerminate(display);
    if (drm_fd >= 0)
        close(drm_fd);
    return rc;
}
