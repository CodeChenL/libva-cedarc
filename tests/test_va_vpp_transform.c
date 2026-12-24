#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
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

struct transform_case {
    const char *name;
    unsigned rotation;
    unsigned mirror;
};

static const struct transform_case transform_cases[] = {
    {"none", VA_ROTATION_NONE, VA_MIRROR_NONE},
    {"rot90", VA_ROTATION_90, VA_MIRROR_NONE},
    {"rot180", VA_ROTATION_180, VA_MIRROR_NONE},
    {"rot270", VA_ROTATION_270, VA_MIRROR_NONE},
    {"hflip", VA_ROTATION_NONE, VA_MIRROR_HORIZONTAL},
    {"vflip", VA_ROTATION_NONE, VA_MIRROR_VERTICAL},
    {"rot90+hflip", VA_ROTATION_90, VA_MIRROR_HORIZONTAL},
    {"rot90+vflip", VA_ROTATION_90, VA_MIRROR_VERTICAL},
};

static uint8_t source_luma(unsigned x, unsigned y)
{
    return (uint8_t)((x * 37u + y * 53u + (x >> 3) * 11u +
                      (y >> 3) * 17u + (x ^ y)) &
                     0xffu);
}

static uint8_t source_cb(unsigned x, unsigned y)
{
    return (uint8_t)(32u + x * 3u + y * 5u);
}

static uint8_t source_cr(unsigned x, unsigned y)
{
    return (uint8_t)(224u - x * 5u - y * 3u);
}

static void transform_point(unsigned x, unsigned y, unsigned output_width,
                            unsigned output_height, unsigned source_width,
                            unsigned source_height, unsigned rotation,
                            unsigned mirror, unsigned *source_x,
                            unsigned *source_y)
{
    unsigned transform_x = x;
    unsigned transform_y = y;
    if (mirror == VA_MIRROR_HORIZONTAL)
        transform_x = output_width - 1 - transform_x;
    if (mirror == VA_MIRROR_VERTICAL)
        transform_y = output_height - 1 - transform_y;
    switch (rotation) {
    case VA_ROTATION_90:
        *source_x = transform_y;
        *source_y = source_height - 1 - transform_x;
        break;
    case VA_ROTATION_180:
        *source_x = source_width - 1 - transform_x;
        *source_y = source_height - 1 - transform_y;
        break;
    case VA_ROTATION_270:
        *source_x = source_width - 1 - transform_y;
        *source_y = transform_x;
        break;
    default:
        *source_x = transform_x;
        *source_y = transform_y;
        break;
    }
}

static int fill_source(VADisplay display, VAImage *image)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    for (unsigned y = 0; y < image->height; ++y)
        for (unsigned x = 0; x < image->width; ++x)
            mapped[y * image->pitches[0] + x] = source_luma(x, y);
    for (unsigned y = 0; y < image->height / 2; ++y) {
        for (unsigned x = 0; x < image->width / 2; ++x) {
            unsigned char *pair =
                mapped + image->offsets[1] + y * image->pitches[1] + 2 * x;
            pair[0] = source_cb(x, y);
            pair[1] = source_cr(x, y);
        }
    }
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int fill_quadrant_source(VADisplay display, VAImage *image)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    for (unsigned y = 0; y < image->height; ++y) {
        for (unsigned x = 0; x < image->width; ++x) {
            unsigned left = x < image->width / 2;
            unsigned top = y < image->height / 2;
            unsigned value = top ? (left ? 32 : 160) : (left ? 96 : 224);
            mapped[y * image->pitches[0] + x] = (uint8_t)value;
        }
    }
    for (unsigned y = 0; y < image->height / 2; ++y)
        for (unsigned x = 0; x < image->width; ++x)
            mapped[image->offsets[1] + y * image->pitches[1] + x] = 128;
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int clear_image(VADisplay display, VAImage *image)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    memset(mapped, 0, image->data_size);
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int verify_transform(VADisplay display, VAImage *image,
                            unsigned width, unsigned height,
                            unsigned rotation, unsigned mirror,
                            unsigned source_origin_x,
                            unsigned source_origin_y,
                            const char *label)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    unsigned source_width =
        (rotation == VA_ROTATION_90 || rotation == VA_ROTATION_270)
            ? height
            : width;
    unsigned source_height =
        (rotation == VA_ROTATION_90 || rotation == VA_ROTATION_270)
            ? width
            : height;
    for (unsigned y = 0; y < height; ++y) {
        for (unsigned x = 0; x < width; ++x) {
            unsigned source_x;
            unsigned source_y;
            transform_point(x, y, width, height, source_width, source_height,
                            rotation, mirror, &source_x, &source_y);
            unsigned expected =
                source_luma(source_origin_x + source_x,
                            source_origin_y + source_y);
            unsigned actual = mapped[y * image->pitches[0] + x];
            if (actual != expected) {
                fprintf(stderr, "%s Y mismatch at %u,%u: %u != %u\n", label,
                        x, y, actual, expected);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    for (unsigned y = 0; y < height / 2; ++y) {
        for (unsigned x = 0; x < width / 2; ++x) {
            unsigned source_x;
            unsigned source_y;
            transform_point(x, y, width / 2, height / 2, source_width / 2,
                            source_height / 2, rotation, mirror, &source_x,
                            &source_y);
            source_x += source_origin_x / 2;
            source_y += source_origin_y / 2;
            const unsigned char *pair =
                mapped + image->offsets[1] + y * image->pitches[1] + 2 * x;
            if (pair[0] != source_cb(source_x, source_y) ||
                pair[1] != source_cr(source_x, source_y)) {
                fprintf(stderr, "%s UV mismatch at %u,%u: %u,%u != %u,%u\n",
                        label, x, y, pair[0], pair[1],
                        source_cb(source_x, source_y),
                        source_cr(source_x, source_y));
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    printf("%s: PASS\n", label);
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int verify_zero_padding(VADisplay display, VAImage *image,
                               unsigned width, unsigned visible_height,
                               const char *label)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    for (unsigned y = visible_height; y < image->height; ++y) {
        for (unsigned x = 0; x < width; ++x) {
            unsigned actual = mapped[y * image->pitches[0] + x];
            if (actual != 0) {
                fprintf(stderr, "%s Y padding mismatch at %u,%u: %u\n", label,
                        x, y, actual);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    for (unsigned y = visible_height / 2; y < image->height / 2; ++y) {
        for (unsigned x = 0; x < width / 2; ++x) {
            unsigned actual =
                mapped[image->offsets[1] + y * image->pitches[1] + 2 * x];
            if (actual != 0) {
                fprintf(stderr, "%s UV padding mismatch at %u,%u: %u\n",
                        label, x, y, actual);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int verify_scaled_quadrants(VADisplay display, VAImage *image,
                                   unsigned width, unsigned height,
                                   const char *label)
{
    static const unsigned expected[4] = {32, 96, 160, 224};
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    unsigned values[4] = {0, 0, 0, 0};
    unsigned quadrant_width = width / 2;
    unsigned quadrant_height = height / 2;
    unsigned sample_width = quadrant_width / 2;
    unsigned sample_height = quadrant_height / 2;
    for (unsigned qy = 0; qy < 2; ++qy) {
        for (unsigned qx = 0; qx < 2; ++qx) {
            unsigned sum = 0;
            for (unsigned y = 0; y < sample_height; ++y) {
                for (unsigned x = 0; x < sample_width; ++x) {
                    unsigned actual =
                        mapped[(qy * quadrant_height + sample_height / 2 + y) *
                                   image->pitches[0] +
                               qx * quadrant_width + sample_width / 2 + x];
                    sum += actual;
                }
            }
            values[qy * 2 + qx] =
                (sum + sample_width * sample_height / 2) /
                (sample_width * sample_height);
        }
    }
    for (unsigned i = 0; i < 4; ++i) {
        if (values[i] + 24 < expected[i] || values[i] > expected[i] + 24) {
            fprintf(stderr, "%s quadrant %u value %u outside %u+/-24\n",
                    label, i, values[i], expected[i]);
            (void)vaUnmapBuffer(display, image->buf);
            return 1;
        }
    }
    if (!(values[1] > values[0] + 40 && values[2] > values[0] + 20 &&
          values[3] > values[1] + 15 && values[3] > values[2] + 40)) {
        fprintf(stderr, "%s quadrant order is corrupt: %u %u %u %u\n", label,
                values[0], values[1], values[2], values[3]);
        (void)vaUnmapBuffer(display, image->buf);
        return 1;
    }
    for (unsigned y = 0; y < height / 2; ++y) {
        for (unsigned x = 0; x < width; ++x) {
            unsigned actual =
                mapped[image->offsets[1] + y * image->pitches[1] + x];
            if (actual < 127 || actual > 129) {
                fprintf(stderr, "%s quadrant UV mismatch at %u,%u: %u\n",
                        label, x, y, actual);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    printf("%s: PASS quadrants=%u,%u,%u,%u\n", label, values[0], values[1],
           values[2], values[3]);
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int run_transform(VADisplay display, VAContextID context,
                         VASurfaceID source, VASurfaceID target,
                         const VARectangle *source_region,
                         const VARectangle *output_region,
                         unsigned rotation, unsigned mirror,
                         VABufferID *pipeline)
{
    VAProcPipelineParameterBuffer param;
    memset(&param, 0, sizeof(param));
    param.surface = source;
    param.surface_region = source_region;
    param.surface_color_standard = VAProcColorStandardNone;
    param.output_region = output_region;
    param.output_color_standard = VAProcColorStandardNone;
    param.rotation_state = rotation;
    param.mirror_state = mirror;

    VAStatus status = vaCreateBuffer(
        display, context, VAProcPipelineParameterBufferType, sizeof(param), 1,
        &param, pipeline);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    status = vaBeginPicture(display, context, target);
    if (status == VA_STATUS_SUCCESS)
        status = vaRenderPicture(display, context, pipeline, 1);
    if (status == VA_STATUS_SUCCESS)
        status = vaEndPicture(display, context);
    return status != VA_STATUS_SUCCESS;
}

int main(void)
{
    int rc = 1;
    int drm_fd = -1;
    int initialized = 0;
    VADisplay display = NULL;
    VAConfigID config = VA_INVALID_ID;
    VAContextID context = VA_INVALID_ID;
    VABufferID pipeline = VA_INVALID_ID;
    VABufferID rejected_pipeline = VA_INVALID_ID;
    VASurfaceID source_surface = VA_INVALID_SURFACE;
    VASurfaceID square_surface = VA_INVALID_SURFACE;
    VASurfaceID tall_surface = VA_INVALID_SURFACE;
    VASurfaceID portrait_surface = VA_INVALID_SURFACE;
    VASurfaceID small_surface = VA_INVALID_SURFACE;
    VASurfaceID uhd_source_surface = VA_INVALID_SURFACE;
    VASurfaceID uhd_target_surface = VA_INVALID_SURFACE;
    VAImage source_image;
    VAImage square_image;
    VAImage tall_image;
    VAImage small_image;
    VAImage uhd_source_image;
    VAImage uhd_target_image;

    memset(&source_image, 0, sizeof(source_image));
    memset(&square_image, 0, sizeof(square_image));
    memset(&tall_image, 0, sizeof(tall_image));
    memset(&small_image, 0, sizeof(small_image));
    memset(&uhd_source_image, 0, sizeof(uhd_source_image));
    memset(&uhd_target_image, 0, sizeof(uhd_target_image));
    uhd_source_image.image_id = VA_INVALID_ID;
    uhd_target_image.image_id = VA_INVALID_ID;
    small_image.image_id = VA_INVALID_ID;
    drm_fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    if (drm_fd < 0) {
        fprintf(stderr, "open renderD128 failed: %s\n", strerror(errno));
        goto cleanup;
    }
    display = vaGetDisplayDRM(drm_fd);
    if (display == NULL)
        goto cleanup;
    int major = 0;
    int minor = 0;
    CHECK_VA(vaInitialize(display, &major, &minor), "vaInitialize");
    initialized = 1;

    VAConfigAttrib rt = {
        .type = VAConfigAttribRTFormat,
        .value = VA_RT_FORMAT_YUV420,
    };
    CHECK_VA(vaCreateConfig(display, VAProfileNone, VAEntrypointVideoProc, &rt,
                            1, &config),
             "vaCreateConfig VPP");
    CHECK_VA(vaCreateContext(display, config, 0, 0, 0, NULL, 0, &context),
             "vaCreateContext VPP");

    VAProcPipelineCaps caps;
    memset(&caps, 0, sizeof(caps));
    CHECK_VA(vaQueryVideoProcPipelineCaps(display, context, NULL, 0, &caps),
             "vaQueryVideoProcPipelineCaps");
    if ((caps.rotation_flags & 0xf) != 0xf ||
        (caps.mirror_flags & VA_MIRROR_HORIZONTAL) == 0 ||
        (caps.mirror_flags & VA_MIRROR_VERTICAL) == 0) {
        fprintf(stderr, "G2D transforms are not advertised: rot=%#x mirror=%#x\n",
                caps.rotation_flags, caps.mirror_flags);
        goto cleanup;
    }

    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, 64, 64,
                              &source_surface, 1, NULL, 0),
             "vaCreateSurfaces source");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, 64, 64,
                              &square_surface, 1, NULL, 0),
             "vaCreateSurfaces square target");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, 32, 64,
                              &tall_surface, 1, NULL, 0),
             "vaCreateSurfaces tall target");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, 1080, 1920,
                              &portrait_surface, 1, NULL, 0),
             "vaCreateSurfaces 1080x1920 VPP target");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, 32, 16,
                              &small_surface, 1, NULL, 0),
             "vaCreateSurfaces combined transform target");

    VAImageFormat format;
    memset(&format, 0, sizeof(format));
    format.fourcc = VA_FOURCC_NV12;
    format.byte_order = VA_LSB_FIRST;
    format.bits_per_pixel = 12;
    CHECK_VA(vaCreateImage(display, &format, 64, 64, &source_image),
             "vaCreateImage source");
    CHECK_VA(vaCreateImage(display, &format, 64, 64, &square_image),
             "vaCreateImage square target");
    CHECK_VA(vaCreateImage(display, &format, 32, 64, &tall_image),
             "vaCreateImage tall target");
    CHECK_VA(vaCreateImage(display, &format, 32, 16, &small_image),
             "vaCreateImage combined transform target");
    if (fill_source(display, &source_image) != 0 ||
        clear_image(display, &square_image) != 0 ||
        clear_image(display, &tall_image) != 0 ||
        clear_image(display, &small_image) != 0)
        goto cleanup;
    CHECK_VA(vaPutImage(display, source_surface, source_image.image_id, 0, 0,
                        64, 64, 0, 0, 64, 64),
             "vaPutImage source");
    CHECK_VA(vaPutImage(display, square_surface, square_image.image_id, 0, 0,
                        64, 64, 0, 0, 64, 64),
             "vaPutImage square target");
    CHECK_VA(vaPutImage(display, tall_surface, tall_image.image_id, 0, 0, 32,
                        64, 0, 0, 32, 64),
             "vaPutImage tall target");
    CHECK_VA(vaPutImage(display, small_surface, small_image.image_id, 0, 0,
                        32, 16, 0, 0, 32, 16),
             "vaPutImage combined transform target");

    for (unsigned i = 0;
         i < sizeof(transform_cases) / sizeof(transform_cases[0]); ++i) {
        if (run_transform(display, context, source_surface, square_surface,
                          NULL, NULL, transform_cases[i].rotation,
                          transform_cases[i].mirror, &pipeline) != 0) {
            fprintf(stderr, "transform %s failed\n", transform_cases[i].name);
            goto cleanup;
        }
        CHECK_VA(vaGetImage(display, square_surface, 0, 0, 64, 64,
                            square_image.image_id),
                 "vaGetImage transformed target");
        char label[96];
        snprintf(label, sizeof(label), "VA G2D transform %s",
                 transform_cases[i].name);
        if (verify_transform(display, &square_image, 64, 64,
                             transform_cases[i].rotation,
                             transform_cases[i].mirror, 0, 0, label) != 0)
            goto cleanup;
        CHECK_VA(vaDestroyBuffer(display, pipeline), "vaDestroyBuffer");
        pipeline = VA_INVALID_ID;
    }

    VARectangle crop = {
        .x = 0,
        .y = 0,
        .width = 64,
        .height = 32,
    };
    if (run_transform(display, context, source_surface, tall_surface, &crop,
                      NULL, VA_ROTATION_90, VA_MIRROR_NONE, &pipeline) != 0) {
        fprintf(stderr, "non-square rotation failed\n");
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, tall_surface, 0, 0, 32, 64,
                        tall_image.image_id),
             "vaGetImage tall target");
    if (verify_transform(display, &tall_image, 32, 64, VA_ROTATION_90,
                         VA_MIRROR_NONE, 0, 0,
                         "VA G2D non-square rotation") != 0)
        goto cleanup;
    CHECK_VA(vaDestroyBuffer(display, pipeline), "vaDestroyBuffer");
    pipeline = VA_INVALID_ID;

    if (clear_image(display, &tall_image) != 0)
        goto cleanup;
    CHECK_VA(vaPutImage(display, tall_surface, tall_image.image_id, 0, 0, 32,
                        64, 0, 0, 32, 64),
             "vaPutImage cleared tall target");
    VARectangle offset_crop = {
        .x = 16,
        .y = 16,
        .width = 32,
        .height = 32,
    };
    VARectangle partial_output = {
        .x = 0,
        .y = 0,
        .width = 32,
        .height = 32,
    };
    if (run_transform(display, context, source_surface, tall_surface,
                      &offset_crop, &partial_output, VA_ROTATION_90,
                      VA_MIRROR_HORIZONTAL, &pipeline) != 0) {
        fprintf(stderr, "offset crop with rotation and padding failed\n");
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, tall_surface, 0, 0, 32, 64,
                        tall_image.image_id),
             "vaGetImage offset crop target");
    if (verify_transform(display, &tall_image, 32, 32, VA_ROTATION_90,
                         VA_MIRROR_HORIZONTAL, 16, 16,
                         "VA G2D offset crop rotation") != 0 ||
        verify_zero_padding(display, &tall_image, 32, 32,
                            "VA G2D offset crop") != 0)
        goto cleanup;
    CHECK_VA(vaDestroyBuffer(display, pipeline), "vaDestroyBuffer");
    pipeline = VA_INVALID_ID;

    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, 3840, 2160,
                              &uhd_source_surface, 1, NULL, 0),
             "vaCreateSurfaces UHD rotation source");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, 2160, 3840,
                              &uhd_target_surface, 1, NULL, 0),
             "vaCreateSurfaces UHD rotation target");
    CHECK_VA(vaCreateImage(display, &format, 3840, 2160, &uhd_source_image),
             "vaCreateImage UHD rotation source");
    CHECK_VA(vaCreateImage(display, &format, 2160, 3840, &uhd_target_image),
             "vaCreateImage UHD rotation target");
    if (fill_source(display, &uhd_source_image) != 0 ||
        clear_image(display, &uhd_target_image) != 0)
        goto cleanup;
    CHECK_VA(vaPutImage(display, uhd_source_surface,
                        uhd_source_image.image_id, 0, 0, 3840, 2160, 0, 0,
                        3840, 2160),
             "vaPutImage UHD rotation source");
    CHECK_VA(vaPutImage(display, uhd_target_surface,
                        uhd_target_image.image_id, 0, 0, 2160, 3840, 0, 0,
                        2160, 3840),
             "vaPutImage UHD rotation target");
    if (run_transform(display, context, uhd_source_surface,
                      uhd_target_surface, NULL, NULL, VA_ROTATION_90,
                      VA_MIRROR_NONE, &pipeline) != 0) {
        fprintf(stderr, "UHD rotation failed\n");
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, uhd_target_surface, 0, 0, 2160, 3840,
                        uhd_target_image.image_id),
             "vaGetImage UHD rotation target");
    if (verify_transform(display, &uhd_target_image, 2160, 3840,
                         VA_ROTATION_90, VA_MIRROR_NONE, 0, 0,
                         "VA G2D UHD rotation") != 0)
        goto cleanup;
    CHECK_VA(vaDestroyBuffer(display, pipeline), "vaDestroyBuffer");
    pipeline = VA_INVALID_ID;

    if (fill_quadrant_source(display, &source_image) != 0 ||
        clear_image(display, &small_image) != 0)
        goto cleanup;
    CHECK_VA(vaPutImage(display, source_surface, source_image.image_id, 0, 0,
                        64, 64, 0, 0, 64, 64),
             "vaPutImage quadrant source");
    CHECK_VA(vaPutImage(display, small_surface, small_image.image_id, 0, 0,
                        32, 16, 0, 0, 32, 16),
             "vaPutImage combined transform target");
    VARectangle combined_output = {
        .x = 0,
        .y = 0,
        .width = 32,
        .height = 16,
    };
    if (run_transform(display, context, source_surface, small_surface,
                      &offset_crop, &combined_output, VA_ROTATION_90,
                      VA_MIRROR_HORIZONTAL, &pipeline) != 0) {
        fprintf(stderr, "combined rotation+scale failed\n");
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, small_surface, 0, 0, 32, 16,
                        small_image.image_id),
             "vaGetImage combined transform target");
    if (verify_scaled_quadrants(display, &small_image, 32, 16,
                                "VA G2D rotation+scale") != 0)
        goto cleanup;
    CHECK_VA(vaDestroyBuffer(display, pipeline), "vaDestroyBuffer");
    pipeline = VA_INVALID_ID;

    VAProcPipelineParameterBuffer rejected;
    memset(&rejected, 0, sizeof(rejected));
    rejected.surface = source_surface;
    rejected.surface_region = &offset_crop;
    rejected.surface_color_standard = VAProcColorStandardNone;
    rejected.output_region = &combined_output;
    rejected.output_color_standard = VAProcColorStandardNone;
    rejected.mirror_state = 3;
    CHECK_VA(vaCreateBuffer(display, context,
                            VAProcPipelineParameterBufferType,
                            sizeof(rejected), 1, &rejected,
                            &rejected_pipeline),
             "vaCreateBuffer rejected transform");
    CHECK_VA(vaBeginPicture(display, context, tall_surface),
             "vaBeginPicture invalid mirror");
    VAStatus rejected_status =
        vaRenderPicture(display, context, &rejected_pipeline, 1);
    if (rejected_status != VA_STATUS_ERROR_INVALID_PARAMETER) {
        fprintf(stderr, "invalid mirror rejection returned %d (%s)\n",
                rejected_status, vaErrorStr(rejected_status));
        goto cleanup;
    }
    rejected_status = vaEndPicture(display, context);
    if (rejected_status != VA_STATUS_ERROR_INVALID_PARAMETER) {
        fprintf(stderr, "rejected transform end returned %d (%s)\n",
                rejected_status, vaErrorStr(rejected_status));
        goto cleanup;
    }
    printf("VA G2D invalid mirror rejection: PASS\n");
    rc = 0;

cleanup:
    if (rejected_pipeline != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, rejected_pipeline);
    if (pipeline != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, pipeline);
    if (source_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, source_image.image_id);
    if (square_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, square_image.image_id);
    if (tall_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, tall_image.image_id);
    if (uhd_source_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, uhd_source_image.image_id);
    if (uhd_target_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, uhd_target_image.image_id);
    if (small_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, small_image.image_id);
    if (source_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &source_surface, 1);
    if (square_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &square_surface, 1);
    if (tall_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &tall_surface, 1);
    if (portrait_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &portrait_surface, 1);
    if (uhd_source_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &uhd_source_surface, 1);
    if (uhd_target_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &uhd_target_surface, 1);
    if (small_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &small_surface, 1);
    if (context != VA_INVALID_ID)
        (void)vaDestroyContext(display, context);
    if (config != VA_INVALID_ID)
        (void)vaDestroyConfig(display, config);
    if (initialized)
        (void)vaTerminate(display);
    if (drm_fd >= 0)
        close(drm_fd);
    return rc;
}
