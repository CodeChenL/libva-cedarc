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

#define WIDTH 64
#define HEIGHT 64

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

static VAProcColorProperties properties(unsigned matrix, unsigned range)
{
    VAProcColorProperties result;
    memset(&result, 0, sizeof(result));
    result.colour_primaries = 1;
    result.transfer_characteristics = 1;
    result.matrix_coefficients = (uint8_t)matrix;
    result.color_range = (uint8_t)range;
    return result;
}

static int fill_pattern(VADisplay display, VAImage *image)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    memset(mapped, 128, image->data_size);
    for (unsigned quadrant = 0; quadrant < 4; ++quadrant) {
        static const uint8_t y_values[4] = {16, 235, 81, 41};
        static const uint8_t u_values[4] = {128, 128, 90, 240};
        static const uint8_t v_values[4] = {128, 128, 240, 110};
        const unsigned x0 = (quadrant & 1) * WIDTH / 2;
        const unsigned y0 = (quadrant >> 1) * HEIGHT / 2;
        for (unsigned y = 0; y < HEIGHT / 2; ++y) {
            memset(mapped + (y0 + y) * image->pitches[0] + x0,
                   y_values[quadrant], WIDTH / 2);
            unsigned char *uv = mapped + image->offsets[1] +
                                (y0 / 2 + y / 2) * image->pitches[1] + x0;
            for (unsigned x = 0; x < WIDTH / 4; ++x) {
                uv[x * 2] = u_values[quadrant];
                uv[x * 2 + 1] = v_values[quadrant];
            }
        }
    }
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int clear_image(VADisplay display, VAImage *image)
{
    void *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, &mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    memset(mapped, 0, image->data_size);
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static VAStatus execute_pipeline(
    VADisplay display,
    VAContextID context,
    VASurfaceID source,
    VASurfaceID target,
    VAProcColorProperties input,
    VAProcColorProperties output,
    unsigned rotation,
    unsigned mirror,
    VAStatus *end_status
) {
    VAProcPipelineParameterBuffer param;
    memset(&param, 0, sizeof(param));
    param.surface = source;
    param.surface_color_standard = VAProcColorStandardExplicit;
    param.output_color_standard = VAProcColorStandardExplicit;
    param.input_color_properties = input;
    param.output_color_properties = output;
    param.rotation_state = rotation;
    param.mirror_state = mirror;

    VABufferID pipeline = VA_INVALID_ID;
    VAStatus status = vaCreateBuffer(
        display,
        context,
        VAProcPipelineParameterBufferType,
        sizeof(param),
        1,
        &param,
        &pipeline
    );
    if (status != VA_STATUS_SUCCESS) {
        *end_status = status;
        return status;
    }
    int begun = 0;
    status = vaBeginPicture(display, context, target);
    if (status == VA_STATUS_SUCCESS) {
        begun = 1;
        status = vaRenderPicture(display, context, &pipeline, 1);
    }
    VAStatus render_status = status;
    if (begun)
        *end_status = vaEndPicture(display, context);
    else
        *end_status = status;
    (void)vaDestroyBuffer(display, pipeline);
    return render_status;
}

static int in_range(unsigned value, unsigned low, unsigned high)
{
    return value >= low && value <= high;
}

static int verify_quadrant_order(
    VADisplay display,
    VAImage *image,
    const char *label,
    unsigned range,
    unsigned width,
    unsigned height,
    const unsigned order[4]
) {
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    unsigned y[4];
    unsigned u[4];
    unsigned v[4];
    for (unsigned quadrant = 0; quadrant < 4; ++quadrant) {
        unsigned x = (quadrant & 1) * width / 2 + width / 4;
        unsigned row = (quadrant >> 1) * height / 2 + height / 4;
        y[quadrant] = mapped[row * image->pitches[0] + x];
        const unsigned char *uv = mapped + image->offsets[1] +
                                  (row / 2) * image->pitches[1] +
                                  (x / 2) * 2;
        u[quadrant] = uv[0];
        v[quadrant] = uv[1];
    }
    printf("%s order=%u,%u,%u,%u Y=%u,%u,%u,%u "
           "UV=(%u,%u),(%u,%u),(%u,%u),(%u,%u)\n",
           label, order[0], order[1], order[2], order[3], y[0], y[1], y[2],
           y[3], u[0], v[0], u[1], v[1], u[2], v[2], u[3], v[3]);
    (void)vaUnmapBuffer(display, image->buf);
    for (unsigned quadrant = 0; quadrant < 4; ++quadrant) {
        switch (order[quadrant]) {
        case 0:
            if (range == VA_SOURCE_RANGE_REDUCED) {
                if (!in_range(y[quadrant], 14, 18))
                    return 1;
            } else if (!in_range(y[quadrant], 0, 4)) {
                return 1;
            }
            break;
        case 1:
            if (range == VA_SOURCE_RANGE_REDUCED) {
                if (!in_range(y[quadrant], 231, 237))
                    return 1;
            } else if (!in_range(y[quadrant], 250, 255)) {
                return 1;
            }
            break;
        case 2:
            if (!in_range(y[quadrant], 55, 85) || u[quadrant] >= 130 ||
                v[quadrant] <= 200)
                return 1;
            break;
        case 3:
            if (!in_range(y[quadrant], 20, 50) || u[quadrant] <= 200 ||
                v[quadrant] >= 150)
                return 1;
            break;
        default:
            return 1;
        }
    }
    return 0;
}

static int verify_output(
    VADisplay display,
    VAImage *image,
    const char *label,
    unsigned range,
    unsigned width,
    unsigned height
) {
    static const unsigned order[4] = {0, 1, 2, 3};
    return verify_quadrant_order(
        display, image, label, range, width, height, order
    );
}

static int verify_bt2020_output(
    VADisplay display,
    VAImage *image,
    unsigned width,
    unsigned height
) {
    static const unsigned expected_y[4] = {16, 234, 87, 51};
    static const unsigned expected_u[4] = {128, 128, 87, 234};
    static const unsigned expected_v[4] = {128, 128, 236, 102};
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;

    unsigned y[4];
    unsigned u[4];
    unsigned v[4];
    for (unsigned quadrant = 0; quadrant < 4; ++quadrant) {
        unsigned x = (quadrant & 1) * width / 2 + width / 4;
        unsigned row = (quadrant >> 1) * height / 2 + height / 4;
        y[quadrant] = mapped[row * image->pitches[0] + x];
        const unsigned char *uv = mapped + image->offsets[1] +
                                  (row / 2) * image->pitches[1] +
                                  (x / 2) * 2;
        u[quadrant] = uv[0];
        v[quadrant] = uv[1];
    }
    printf("bt2020-limited-to-601-limited Y=%u,%u,%u,%u "
           "UV=(%u,%u),(%u,%u),(%u,%u),(%u,%u)\n",
           y[0], y[1], y[2], y[3], u[0], v[0], u[1], v[1], u[2], v[2],
           u[3], v[3]);
    (void)vaUnmapBuffer(display, image->buf);

    for (unsigned quadrant = 0; quadrant < 4; ++quadrant) {
        if (abs((int)y[quadrant] - (int)expected_y[quadrant]) > 2 ||
            abs((int)u[quadrant] - (int)expected_u[quadrant]) > 2 ||
            abs((int)v[quadrant] - (int)expected_v[quadrant]) > 2)
            return 1;
    }
    return 0;
}

int main(void)
{
    int rc = 1;
    int drm_fd = -1;
    int initialized = 0;
    VADisplay display = NULL;
    VAConfigID config = VA_INVALID_ID;
    VAContextID context = VA_INVALID_ID;
    VASurfaceID source_surface = VA_INVALID_SURFACE;
    VASurfaceID target_surface = VA_INVALID_SURFACE;
    VASurfaceID scaled_surface = VA_INVALID_SURFACE;
    VASurfaceID rotated_surface = VA_INVALID_SURFACE;
    VAImage source_image;
    VAImage target_image;
    VAImage scaled_image;
    VAImage rotated_image;
    memset(&source_image, 0, sizeof(source_image));
    memset(&target_image, 0, sizeof(target_image));
    memset(&scaled_image, 0, sizeof(scaled_image));
    memset(&rotated_image, 0, sizeof(rotated_image));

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
    VAConfigAttrib rt = {
        .type = VAConfigAttribRTFormat,
        .value = VA_RT_FORMAT_YUV420,
    };
    CHECK_VA(vaCreateConfig(display, VAProfileNone, VAEntrypointVideoProc,
                            &rt, 1, &config),
             "vaCreateConfig");
    CHECK_VA(vaCreateContext(display, config, 0, 0, 0, NULL, 0, &context),
             "vaCreateContext");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, WIDTH, HEIGHT,
                              &source_surface, 1, NULL, 0),
             "vaCreateSurfaces source");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, WIDTH, HEIGHT,
                              &target_surface, 1, NULL, 0),
             "vaCreateSurfaces target");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, WIDTH / 2,
                              HEIGHT / 2, &scaled_surface, 1, NULL, 0),
             "vaCreateSurfaces scaled target");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, WIDTH / 2,
                              HEIGHT / 4, &rotated_surface, 1, NULL, 0),
             "vaCreateSurfaces rotated target");

    VAImageFormat format;
    memset(&format, 0, sizeof(format));
    format.fourcc = VA_FOURCC_NV12;
    format.byte_order = VA_LSB_FIRST;
    format.bits_per_pixel = 12;
    CHECK_VA(vaCreateImage(display, &format, WIDTH, HEIGHT, &source_image),
             "vaCreateImage source");
    CHECK_VA(vaCreateImage(display, &format, WIDTH, HEIGHT, &target_image),
             "vaCreateImage target");
    CHECK_VA(vaCreateImage(display, &format, WIDTH / 2, HEIGHT / 2,
                           &scaled_image),
             "vaCreateImage scaled target");
    CHECK_VA(vaCreateImage(display, &format, WIDTH / 2, HEIGHT / 4,
                           &rotated_image),
             "vaCreateImage rotated target");
    if (fill_pattern(display, &source_image) ||
        clear_image(display, &target_image) ||
        clear_image(display, &scaled_image) ||
        clear_image(display, &rotated_image))
        goto cleanup;
    CHECK_VA(vaPutImage(display, source_surface, source_image.image_id, 0, 0,
                        WIDTH, HEIGHT, 0, 0, WIDTH, HEIGHT),
             "vaPutImage source");
    CHECK_VA(vaPutImage(display, target_surface, target_image.image_id, 0, 0,
                        WIDTH, HEIGHT, 0, 0, WIDTH, HEIGHT),
             "vaPutImage target");
    CHECK_VA(vaPutImage(display, scaled_surface, scaled_image.image_id, 0, 0,
                        WIDTH / 2, HEIGHT / 2, 0, 0, WIDTH / 2, HEIGHT / 2),
             "vaPutImage scaled target");
    CHECK_VA(vaPutImage(display, rotated_surface, rotated_image.image_id, 0, 0,
                        WIDTH / 2, HEIGHT / 4, 0, 0, WIDTH / 2, HEIGHT / 4),
             "vaPutImage rotated target");

    VAStatus end_status = VA_STATUS_SUCCESS;
    VAStatus status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        properties(5, VA_SOURCE_RANGE_REDUCED),
        properties(1, VA_SOURCE_RANGE_REDUCED),
        VA_ROTATION_NONE,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "601-limited to 709-limited failed: %d/%d\n",
                status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, target_surface, 0, 0, WIDTH, HEIGHT,
                        target_image.image_id),
             "vaGetImage 601-to-709");
    if (verify_output(display, &target_image, "601-limited-to-709-limited",
                      VA_SOURCE_RANGE_REDUCED, WIDTH, HEIGHT))
        goto cleanup;

    status = execute_pipeline(
        display,
        context,
        source_surface,
        scaled_surface,
        properties(5, VA_SOURCE_RANGE_REDUCED),
        properties(1, VA_SOURCE_RANGE_REDUCED),
        VA_ROTATION_NONE,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "601-limited to 709-limited scale failed: %d/%d\n",
                status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, scaled_surface, 0, 0, WIDTH / 2, HEIGHT / 2,
                        scaled_image.image_id),
             "vaGetImage scaled CSC");
    if (verify_output(display, &scaled_image, "601-to-709-with-2x-downscale",
                      VA_SOURCE_RANGE_REDUCED, WIDTH / 2, HEIGHT / 2))
        goto cleanup;

    status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        properties(5, VA_SOURCE_RANGE_REDUCED),
        properties(5, VA_SOURCE_RANGE_FULL),
        VA_ROTATION_NONE,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "601-limited to 601-full failed: %d/%d\n",
                status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, target_surface, 0, 0, WIDTH, HEIGHT,
                        target_image.image_id),
             "vaGetImage limited-to-full");
    if (verify_output(display, &target_image, "601-limited-to-601-full",
                      VA_SOURCE_RANGE_FULL, WIDTH, HEIGHT))
        goto cleanup;

    VAProcColorProperties rejected_input = properties(
        5, VA_SOURCE_RANGE_REDUCED
    );
    VAProcColorProperties rejected_output = properties(
        1, VA_SOURCE_RANGE_REDUCED
    );
    rejected_output.colour_primaries = 6;
    status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        rejected_input,
        rejected_output,
        VA_ROTATION_NONE,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_ERROR_INVALID_PARAMETER ||
        end_status != VA_STATUS_ERROR_INVALID_PARAMETER) {
        fprintf(stderr, "primaries conversion was not rejected: %d/%d\n",
                status, end_status);
        goto cleanup;
    }

    status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        properties(9, VA_SOURCE_RANGE_REDUCED),
        properties(5, VA_SOURCE_RANGE_REDUCED),
        VA_ROTATION_NONE,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "BT.2020 to 601 CSC failed: %d/%d\n",
                status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, target_surface, 0, 0, WIDTH, HEIGHT,
                        target_image.image_id),
             "vaGetImage BT.2020 to 601");
    if (verify_bt2020_output(display, &target_image, WIDTH, HEIGHT))
        goto cleanup;

    rejected_input = properties(10, VA_SOURCE_RANGE_REDUCED);
    rejected_output = properties(5, VA_SOURCE_RANGE_REDUCED);
    status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        rejected_input,
        rejected_output,
        VA_ROTATION_NONE,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_ERROR_INVALID_PARAMETER ||
        end_status != VA_STATUS_ERROR_INVALID_PARAMETER) {
        fprintf(stderr, "BT.2020 constant-luminance CSC was not rejected: %d/%d\n",
                status, end_status);
        goto cleanup;
    }

    status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        properties(5, VA_SOURCE_RANGE_REDUCED),
        properties(1, VA_SOURCE_RANGE_REDUCED),
        VA_ROTATION_90,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "rotation plus CSC failed: %d/%d\n",
                status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, target_surface, 0, 0, WIDTH, HEIGHT,
                        target_image.image_id),
             "vaGetImage rotation plus CSC");
    static const unsigned rot90_order[4] = {2, 0, 3, 1};
    if (verify_quadrant_order(
            display,
            &target_image,
            "601-to-709-rot90",
            VA_SOURCE_RANGE_REDUCED,
            WIDTH,
            HEIGHT,
            rot90_order
        ))
        goto cleanup;

    status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        properties(5, VA_SOURCE_RANGE_REDUCED),
        properties(1, VA_SOURCE_RANGE_REDUCED),
        VA_ROTATION_180,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "rot180 plus CSC failed: %d/%d\n", status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, target_surface, 0, 0, WIDTH, HEIGHT,
                        target_image.image_id),
             "vaGetImage rot180 plus CSC");
    static const unsigned rot180_order[4] = {3, 2, 1, 0};
    if (verify_quadrant_order(
            display,
            &target_image,
            "601-to-709-rot180",
            VA_SOURCE_RANGE_REDUCED,
            WIDTH,
            HEIGHT,
            rot180_order
        ))
        goto cleanup;

    status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        properties(5, VA_SOURCE_RANGE_REDUCED),
        properties(1, VA_SOURCE_RANGE_REDUCED),
        VA_ROTATION_NONE,
        VA_MIRROR_VERTICAL,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "vflip plus CSC failed: %d/%d\n", status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, target_surface, 0, 0, WIDTH, HEIGHT,
                        target_image.image_id),
             "vaGetImage vflip plus CSC");
    static const unsigned vflip_order[4] = {2, 3, 0, 1};
    if (verify_quadrant_order(
            display,
            &target_image,
            "601-to-709-vflip",
            VA_SOURCE_RANGE_REDUCED,
            WIDTH,
            HEIGHT,
            vflip_order
        ))
        goto cleanup;

    status = execute_pipeline(
        display,
        context,
        source_surface,
        target_surface,
        properties(5, VA_SOURCE_RANGE_REDUCED),
        properties(1, VA_SOURCE_RANGE_REDUCED),
        VA_ROTATION_90,
        VA_MIRROR_HORIZONTAL,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "rotation plus mirror plus CSC failed: %d/%d\n",
                status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, target_surface, 0, 0, WIDTH, HEIGHT,
                        target_image.image_id),
             "vaGetImage rotation plus mirror plus CSC");
    static const unsigned rot90_h_order[4] = {0, 2, 1, 3};
    if (verify_quadrant_order(
            display,
            &target_image,
            "601-to-709-rot90-hflip",
            VA_SOURCE_RANGE_REDUCED,
            WIDTH,
            HEIGHT,
            rot90_h_order
        ))
        goto cleanup;

    status = execute_pipeline(
        display,
        context,
        source_surface,
        rotated_surface,
        properties(5, VA_SOURCE_RANGE_REDUCED),
        properties(1, VA_SOURCE_RANGE_REDUCED),
        VA_ROTATION_90,
        VA_MIRROR_NONE,
        &end_status
    );
    if (status != VA_STATUS_SUCCESS || end_status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "rotated scaled CSC failed: %d/%d\n",
                status, end_status);
        goto cleanup;
    }
    CHECK_VA(vaGetImage(display, rotated_surface, 0, 0, WIDTH / 2, HEIGHT / 4,
                        rotated_image.image_id),
             "vaGetImage rotated scaled CSC");
    if (verify_quadrant_order(
            display,
            &rotated_image,
            "601-to-709-rot90-32x16",
            VA_SOURCE_RANGE_REDUCED,
            WIDTH / 2,
            HEIGHT / 4,
            rot90_order
        ))
        goto cleanup;

    printf("VA G2D matrix/range CSC: PASS\n");
    printf("VA G2D CSC rotation/mirror composition: PASS\n");
    printf("VA G2D CSC rejection gates: PASS\n");
    rc = 0;

cleanup:
    if (rotated_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, rotated_image.image_id);
    if (scaled_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, scaled_image.image_id);
    if (target_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, target_image.image_id);
    if (source_image.image_id != VA_INVALID_ID)
        (void)vaDestroyImage(display, source_image.image_id);
    if (rotated_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &rotated_surface, 1);
    if (scaled_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &scaled_surface, 1);
    if (target_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &target_surface, 1);
    if (source_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &source_surface, 1);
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
