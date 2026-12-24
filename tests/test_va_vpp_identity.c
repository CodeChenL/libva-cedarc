#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include <va/va.h>
#include <va/va_drm.h>
#include <va/va_vpp.h>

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

static void summarize_image(VADisplay display, VAImage *image, const char *label)
{
    unsigned char *mapped = NULL;
    if (vaMapBuffer(display, image->buf, (void **)&mapped) != VA_STATUS_SUCCESS)
        return;
    unsigned min = 255;
    unsigned max = 0;
    unsigned long long sum = 0;
    for (unsigned y = 0; y < image->height; ++y) {
        for (unsigned x = 0; x < image->width; ++x) {
            unsigned value = mapped[y * image->pitches[0] + x];
            min = value < min ? value : min;
            max = value > max ? value : max;
            sum += value;
        }
    }
    printf("%s Y=%u..%u mean=%.2f samples:", label, min, max,
           (double)sum / (double)(image->width * image->height));
    for (unsigned x = 0; x < 16 && x < image->width; ++x)
        printf(" %u", mapped[x]);
    printf("\n");
    (void)vaUnmapBuffer(display, image->buf);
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
        parsed_width > UINT16_MAX) {
        fprintf(stderr, "invalid width: %s\n", argv[1]);
        return 2;
    }
    unsigned long parsed_height = strtoul(argv[2], &end, 10);
    if (end == argv[2] || *end != '\0' || parsed_height == 0 ||
        parsed_height > UINT16_MAX) {
        fprintf(stderr, "invalid height: %s\n", argv[2]);
        return 2;
    }
    const unsigned width = (unsigned)parsed_width;
    const unsigned height = (unsigned)parsed_height;
    int rc = 1;
    int drm_fd = -1;
    VADisplay display = NULL;
    VAConfigID decode_config = VA_INVALID_ID;
    VAContextID decode_context = VA_INVALID_ID;
    VABufferID decode_buffer = VA_INVALID_ID;
    VAConfigID config = VA_INVALID_ID;
    VAContextID context = VA_INVALID_ID;
    VABufferID pipeline = VA_INVALID_ID;
    VASurfaceID surfaces[2] = {VA_INVALID_SURFACE, VA_INVALID_SURFACE};
    VAImage image;
    VABufferID image_buffer = VA_INVALID_ID;
    int initialized = 0;
    int decode_context_created = 0;
    int surfaces_created = 0;
    int context_created = 0;

    memset(&image, 0, sizeof(image));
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
    initialized = 1;

    int profiles_num = vaMaxNumProfiles(display);
    VAProfile *profiles =
        calloc((size_t)profiles_num, sizeof(*profiles));
    if (profiles == NULL) {
        perror("calloc profiles");
        goto cleanup;
    }
    CHECK_VA(vaQueryConfigProfiles(display, profiles, &profiles_num),
             "vaQueryConfigProfiles");
    int have_none = 0;
    for (int i = 0; i < profiles_num; ++i) {
        if (profiles[i] == VAProfileNone)
            have_none = 1;
    }
    free(profiles);
    if (!have_none) {
        fprintf(stderr, "VAProfileNone is not advertised\n");
        goto cleanup;
    }

    int entries_num = vaMaxNumEntrypoints(display);
    VAEntrypoint *entries =
        calloc((size_t)entries_num, sizeof(*entries));
    if (entries == NULL) {
        perror("calloc entrypoints");
        goto cleanup;
    }
    CHECK_VA(vaQueryConfigEntrypoints(display, VAProfileNone, entries,
                                      &entries_num),
             "vaQueryConfigEntrypoints");
    int have_vpp = 0;
    for (int i = 0; i < entries_num; ++i) {
        if (entries[i] == VAEntrypointVideoProc)
            have_vpp = 1;
    }
    free(entries);
    if (!have_vpp) {
        fprintf(stderr, "VAEntrypointVideoProc is not advertised\n");
        goto cleanup;
    }

    CHECK_VA(vaCreateConfig(display, VAProfileH264High, VAEntrypointVLD,
                            NULL, 0, &decode_config),
             "vaCreateConfig decode");
    CHECK_VA(vaCreateContext(display, decode_config, (int)width, (int)height,
                             VA_PROGRESSIVE, NULL, 0, &decode_context),
             "vaCreateContext decode");
    decode_context_created = 1;
    CHECK_VA(vaCreateBuffer(display, decode_context, VASliceDataBufferType,
                            4, 1, NULL, &decode_buffer),
             "vaCreateBuffer decode");

    VAConfigAttrib queried[] = {
        {.type = VAConfigAttribRTFormat},
        {.type = VAConfigAttribMaxPictureWidth},
        {.type = VAConfigAttribMaxPictureHeight},
    };
    CHECK_VA(vaGetConfigAttributes(display, VAProfileNone,
                                   VAEntrypointVideoProc, queried,
                                   (int)(sizeof(queried) / sizeof(queried[0]))),
             "vaGetConfigAttributes");
    if ((queried[0].value & VA_RT_FORMAT_YUV420) == 0 ||
        queried[1].value < width || queried[2].value < height) {
        fprintf(stderr, "VideoProc config attributes are incomplete\n");
        goto cleanup;
    }

    VAConfigAttrib config_attr = {
        .type = VAConfigAttribRTFormat,
        .value = VA_RT_FORMAT_YUV420,
    };
    CHECK_VA(vaCreateConfig(display, VAProfileNone, VAEntrypointVideoProc,
                            &config_attr, 1, &config),
             "vaCreateConfig");
    CHECK_VA(vaCreateContext(display, config, 0, 0, 0, NULL, 0, &context),
             "vaCreateContext");
    context_created = 1;

    unsigned filters_num = 0;
    CHECK_VA(vaQueryVideoProcFilters(display, context, NULL, &filters_num),
             "vaQueryVideoProcFilters");
    if (filters_num != 0) {
        fprintf(stderr, "identity VideoProc unexpectedly advertises filters\n");
        goto cleanup;
    }
    VAProcPipelineCaps caps;
    memset(&caps, 0, sizeof(caps));
    CHECK_VA(vaQueryVideoProcPipelineCaps(display, context, NULL, 0, &caps),
             "vaQueryVideoProcPipelineCaps");
    if (caps.max_input_width < width || caps.max_input_height < height ||
        caps.max_output_width < width || caps.max_output_height < height) {
        fprintf(stderr, "VideoProc pipeline dimensions are incomplete\n");
        goto cleanup;
    }

    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, width, height,
                              surfaces, 2, NULL, 0),
             "vaCreateSurfaces");
    surfaces_created = 1;

    VAImageFormat format;
    memset(&format, 0, sizeof(format));
    format.fourcc = VA_FOURCC_NV12;
    format.byte_order = VA_LSB_FIRST;
    format.bits_per_pixel = 12;
    CHECK_VA(vaCreateImage(display, &format, width, height, &image),
             "vaCreateImage");
    image_buffer = image.buf;
    unsigned char *mapped = NULL;
    CHECK_VA(vaMapBuffer(display, image.buf, (void **)&mapped),
             "vaMapBuffer source");
    memset(mapped, 0xee, image.data_size);
    for (unsigned y = 0; y < height; ++y) {
        for (unsigned x = 0; x < width; ++x)
            mapped[y * image.pitches[0] + x] = y_value(x, y);
    }
    for (unsigned y = 0; y < height / 2; ++y) {
        for (unsigned x = 0; x < width; ++x)
            mapped[image.offsets[1] + y * image.pitches[1] + x] =
                uv_value(x, y);
    }
    CHECK_VA(vaUnmapBuffer(display, image.buf), "vaUnmapBuffer source");
    mapped = NULL;
    CHECK_VA(vaPutImage(display, surfaces[0], image.image_id, 0, 0, width,
                        height, 0, 0, width, height),
             "vaPutImage source");
    CHECK_VA(vaGetImage(display, surfaces[0], 0, 0, width, height,
                        image.image_id),
             "vaGetImage source check");
    if (verify_image(display, &image, width, height) != 0)
        goto cleanup;

    VARectangle source_rect = {
        .x = 0,
        .y = 0,
        .width = (uint16_t)width,
        .height = (uint16_t)height,
    };
    VARectangle output_rect = source_rect;
    VAProcPipelineParameterBuffer pipeline_param;
    memset(&pipeline_param, 0, sizeof(pipeline_param));
    pipeline_param.surface = surfaces[0];
    pipeline_param.surface_region = &source_rect;
    pipeline_param.surface_color_standard = VAProcColorStandardNone;
    pipeline_param.output_region = &output_rect;
    pipeline_param.output_color_standard = VAProcColorStandardNone;
    CHECK_VA(vaCreateBuffer(display, context,
                            VAProcPipelineParameterBufferType,
                            sizeof(pipeline_param), 1, &pipeline_param,
                            &pipeline),
             "vaCreateBuffer pipeline");
    CHECK_VA(vaBeginPicture(display, context, surfaces[1]),
             "vaBeginPicture");
    CHECK_VA(vaRenderPicture(display, context, &pipeline, 1),
             "vaRenderPicture");
    CHECK_VA(vaEndPicture(display, context), "vaEndPicture");
    CHECK_VA(vaSyncSurface(display, surfaces[1]), "vaSyncSurface");
    CHECK_VA(vaGetImage(display, surfaces[1], 0, 0, width, height,
                        image.image_id),
             "vaGetImage destination");
    summarize_image(display, &image, "destination");
    if (verify_image(display, &image, width, height) != 0)
        goto cleanup;

    void *retained_decode_buffer = NULL;
    CHECK_VA(vaMapBuffer(display, decode_buffer, &retained_decode_buffer),
             "vaMapBuffer decode after VPP context destroy");
    if (retained_decode_buffer == NULL) {
        fprintf(stderr, "decode buffer ownership changed\n");
        goto cleanup;
    }
    CHECK_VA(vaUnmapBuffer(display, decode_buffer),
             "vaUnmapBuffer retained decode buffer");

    printf("VideoProc identity exact NV12 %ux%u: PASS\n", width, height);
    rc = 0;

cleanup:
    if (pipeline != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, pipeline);
    if (context_created)
        (void)vaDestroyContext(display, context);
    if (decode_buffer != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, decode_buffer);
    if (decode_context_created)
        (void)vaDestroyContext(display, decode_context);
    if (surfaces_created)
        (void)vaDestroySurfaces(display, surfaces, 2);
    if (image_buffer != VA_INVALID_ID)
        (void)vaDestroyImage(display, image.image_id);
    if (config != VA_INVALID_ID)
        (void)vaDestroyConfig(display, config);
    if (decode_config != VA_INVALID_ID)
        (void)vaDestroyConfig(display, decode_config);
    if (initialized)
        (void)vaTerminate(display);
    if (drm_fd >= 0)
        (void)close(drm_fd);
    return rc;
}
