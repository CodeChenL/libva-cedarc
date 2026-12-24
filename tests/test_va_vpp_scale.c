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

static int fill_image(VADisplay display, VAImage *image)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    memset(mapped, 0xa5, image->data_size);
    for (unsigned y = 0; y < image->height; ++y) {
        for (unsigned x = 0; x < image->width; ++x)
            mapped[y * image->pitches[0] + x] =
                x < image->width / 2
                    ? (uint8_t)(x * 255u / (image->width / 2u - 1u))
                    : 0;
    }
    for (unsigned y = 0; y < image->height / 2; ++y) {
        for (unsigned x = 0; x < image->width; ++x)
            mapped[image->offsets[1] + y * image->pitches[1] + x] = 128;
    }
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int fill_quadrant_image(VADisplay display, VAImage *image)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    for (unsigned y = 0; y < image->height; ++y) {
        for (unsigned x = 0; x < image->width; ++x) {
            unsigned left = x < image->width / 2;
            unsigned top = y < image->height / 2;
            unsigned value;
            if (left && top)
                value = 32;
            else if (!left && top)
                value = 64;
            else if (left)
                value = 96;
            else
                value = (x - image->width / 2) * 255u /
                        (image->width / 2u - 1u);
            mapped[y * image->pitches[0] + x] = (uint8_t)value;
        }
    }
    for (unsigned y = 0; y < image->height / 2; ++y) {
        for (unsigned x = 0; x < image->width; ++x)
            mapped[image->offsets[1] + y * image->pitches[1] + x] = 128;
    }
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

static int verify_scaled_region(VADisplay display, VAImage *image,
                                unsigned width, unsigned height,
                                int check_padding)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    unsigned min = 255;
    unsigned max = 0;
    unsigned long long left = 0;
    unsigned long long right = 0;
    unsigned left_count = 0;
    unsigned right_count = 0;
    for (unsigned y = 0; y < height; ++y) {
        for (unsigned x = 0; x < width; ++x) {
            unsigned actual = mapped[y * image->pitches[0] + x];
            min = actual < min ? actual : min;
            max = actual > max ? actual : max;
            if (x < width / 4) {
                left += actual;
                ++left_count;
            } else if (x >= width * 3 / 4) {
                right += actual;
                ++right_count;
            }
        }
    }
    for (unsigned y = 0; y < height / 2; ++y) {
        for (unsigned x = 0; x < width / 2; ++x) {
            unsigned actual =
                mapped[image->offsets[1] + y * image->pitches[1] + x];
            if (actual < 127 || actual > 129) {
                fprintf(stderr, "scaled UV mismatch at %u,%u: %u\n", x, y,
                        actual);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    if (check_padding) {
        for (unsigned y = 0; y < image->height; ++y) {
            for (unsigned x = width; x < image->width; ++x) {
                unsigned actual = mapped[y * image->pitches[0] + x];
                if (actual != 0) {
                    fprintf(stderr, "scaled Y padding mismatch at %u,%u: %u\n",
                            x, y, actual);
                    (void)vaUnmapBuffer(display, image->buf);
                    return 1;
                }
            }
        }
        for (unsigned y = height; y < image->height; ++y) {
            for (unsigned x = 0; x < width; ++x) {
                unsigned actual = mapped[y * image->pitches[0] + x];
                if (actual != 0) {
                    fprintf(stderr, "scaled Y padding mismatch at %u,%u: %u\n",
                            x, y, actual);
                    (void)vaUnmapBuffer(display, image->buf);
                    return 1;
                }
            }
        }
        for (unsigned y = 0; y < image->height / 2; ++y) {
            unsigned x_start = y < height / 2 ? width / 2 : 0;
            for (unsigned x = x_start; x < image->width / 2; ++x) {
                unsigned actual =
                    mapped[image->offsets[1] + y * image->pitches[1] + x];
                if (actual != 0) {
                    fprintf(stderr,
                            "scaled UV padding mismatch at %u,%u: %u\n",
                            x, y, actual);
                    (void)vaUnmapBuffer(display, image->buf);
                    return 1;
                }
            }
        }
    }
    if (max - min < 200 || right / right_count <= left / left_count + 150) {
        fprintf(stderr, "scaled gradient looks corrupt: Y=%u..%u left=%llu "
                        "right=%llu\n",
                min, max, left / left_count, right / right_count);
        (void)vaUnmapBuffer(display, image->buf);
        return 1;
    }
    printf("scaled gradient Y=%u..%u left=%llu right=%llu\n", min, max,
           left / left_count, right / right_count);
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static int verify_source_image(VADisplay display, VAImage *image)
{
    unsigned char *mapped = NULL;
    VAStatus status = vaMapBuffer(display, image->buf, (void **)&mapped);
    if (status != VA_STATUS_SUCCESS)
        return 1;
    for (unsigned y = 0; y < image->height; ++y) {
        for (unsigned x = 0; x < image->width; ++x) {
            unsigned expected =
                x < image->width / 2
                    ? x * 255u / (image->width / 2u - 1u)
                    : 0;
            unsigned actual = mapped[y * image->pitches[0] + x];
            if (actual != expected) {
                fprintf(stderr, "source Y mismatch at %u,%u: %u != %u\n", x, y,
                        actual, expected);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    for (unsigned y = 0; y < image->height / 2; ++y) {
        for (unsigned x = 0; x < image->width; ++x) {
            unsigned actual =
                mapped[image->offsets[1] + y * image->pitches[1] + x];
            if (actual != 128) {
                fprintf(stderr, "source UV mismatch at %u,%u: %u\n", x, y,
                        actual);
                (void)vaUnmapBuffer(display, image->buf);
                return 1;
            }
        }
    }
    return vaUnmapBuffer(display, image->buf) != VA_STATUS_SUCCESS;
}

static void sample_image(VADisplay display, VAImage *image, const char *label)
{
    unsigned char *mapped = NULL;
    if (vaMapBuffer(display, image->buf, (void **)&mapped) != VA_STATUS_SUCCESS)
        return;
    printf("%s samples Y:", label);
    for (unsigned i = 0; i < 8 && i < image->width; ++i)
        printf(" %u", mapped[i]);
    printf(" UV:");
    for (unsigned i = 0; i < 8 && i < image->width; ++i)
        printf(" %u", mapped[image->offsets[1] + i]);
    printf("\n");
    (void)vaUnmapBuffer(display, image->buf);
}

int main(void)
{
    const unsigned src_width = 640;
    const unsigned src_height = 360;
    const unsigned dst_width = 160;
    const unsigned dst_height = 90;
    const unsigned pad_width = 160;
    const unsigned pad_height = 96;
    const unsigned crop_x = 320;
    const unsigned crop_y = 180;
    int rc = 1;
    int drm_fd = -1;
    int initialized = 0;
    VADisplay display = NULL;
    VAConfigID decode_config = VA_INVALID_ID;
    VAConfigID vpp_config = VA_INVALID_ID;
    VAContextID decode_context = VA_INVALID_ID;
    VAContextID vpp_context = VA_INVALID_ID;
    VABufferID pipeline = VA_INVALID_ID;
    VABufferID padded_pipeline = VA_INVALID_ID;
    VABufferID offset_pipeline = VA_INVALID_ID;
    VABufferID rejected_pipeline = VA_INVALID_ID;
    VASurfaceID src_surface = VA_INVALID_SURFACE;
    VASurfaceID dst_surface = VA_INVALID_SURFACE;
    VASurfaceID pad_surface = VA_INVALID_SURFACE;
    VAImage src_image;
    VAImage dst_image;
    VAImage pad_image;

    memset(&src_image, 0, sizeof(src_image));
    memset(&dst_image, 0, sizeof(dst_image));
    memset(&pad_image, 0, sizeof(pad_image));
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

    CHECK_VA(vaCreateConfig(display, VAProfileH264High, VAEntrypointVLD,
                            NULL, 0, &decode_config),
             "vaCreateConfig decode");
    CHECK_VA(vaCreateContext(display, decode_config, src_width, src_height,
                             VA_PROGRESSIVE, NULL, 0, &decode_context),
             "vaCreateContext decode");
    VAConfigAttrib rt = {
        .type = VAConfigAttribRTFormat,
        .value = VA_RT_FORMAT_YUV420,
    };
    CHECK_VA(vaCreateConfig(display, VAProfileNone, VAEntrypointVideoProc,
                            &rt, 1, &vpp_config),
             "vaCreateConfig VPP");
    CHECK_VA(vaCreateContext(display, vpp_config, 0, 0, 0, NULL, 0,
                             &vpp_context),
             "vaCreateContext VPP");

    VAProcPipelineCaps caps;
    memset(&caps, 0, sizeof(caps));
    CHECK_VA(vaQueryVideoProcPipelineCaps(display, vpp_context, NULL, 0, &caps),
             "vaQueryVideoProcPipelineCaps");
    if ((caps.filter_flags &
         (VA_FILTER_SCALING_FAST | VA_FILTER_INTERPOLATION_BILINEAR)) !=
        (VA_FILTER_SCALING_FAST | VA_FILTER_INTERPOLATION_BILINEAR)) {
        fprintf(stderr, "G2D scaling is not advertised\n");
        goto cleanup;
    }

    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, src_width,
                              src_height, &src_surface, 1, NULL, 0),
             "vaCreateSurfaces source");
    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, dst_width,
                              dst_height, &dst_surface, 1, NULL, 0),
             "vaCreateSurfaces target");

    VAImageFormat format;
    memset(&format, 0, sizeof(format));
    format.fourcc = VA_FOURCC_NV12;
    format.byte_order = VA_LSB_FIRST;
    format.bits_per_pixel = 12;
    CHECK_VA(vaCreateImage(display, &format, src_width, src_height, &src_image),
             "vaCreateImage source");
    CHECK_VA(vaCreateImage(display, &format, dst_width, dst_height, &dst_image),
             "vaCreateImage target");
    if (fill_image(display, &src_image) != 0 || clear_image(display, &dst_image))
        goto cleanup;
    CHECK_VA(vaPutImage(display, src_surface, src_image.image_id, 0, 0,
                        src_width, src_height, 0, 0, src_width, src_height),
             "vaPutImage source");
    CHECK_VA(vaPutImage(display, dst_surface, dst_image.image_id, 0, 0,
                        dst_width, dst_height, 0, 0, dst_width, dst_height),
             "vaPutImage target");
    CHECK_VA(vaGetImage(display, src_surface, 0, 0, src_width, src_height,
                        src_image.image_id),
             "vaGetImage source check");
    if (verify_source_image(display, &src_image) != 0)
        goto cleanup;
    sample_image(display, &src_image, "source");

    VARectangle src_rect = {
        .x = 0,
        .y = 0,
        .width = src_width / 2,
        .height = src_height,
    };
    VARectangle dst_rect = {
        .x = 0,
        .y = 0,
        .width = dst_width,
        .height = dst_height,
    };
    VAProcPipelineParameterBuffer param;
    memset(&param, 0, sizeof(param));
    param.surface = src_surface;
    param.surface_region = &src_rect;
    param.surface_color_standard = VAProcColorStandardNone;
    param.output_region = &dst_rect;
    param.output_color_standard = VAProcColorStandardNone;
    param.filter_flags =
        VA_FILTER_SCALING_FAST | VA_FILTER_INTERPOLATION_BILINEAR;
    CHECK_VA(vaCreateBuffer(display, vpp_context,
                            VAProcPipelineParameterBufferType,
                            sizeof(param), 1, &param, &pipeline),
             "vaCreateBuffer VPP");
    CHECK_VA(vaBeginPicture(display, vpp_context, dst_surface),
             "vaBeginPicture");
    CHECK_VA(vaRenderPicture(display, vpp_context, &pipeline, 1),
             "vaRenderPicture");
    CHECK_VA(vaEndPicture(display, vpp_context), "vaEndPicture");
    CHECK_VA(vaGetImage(display, dst_surface, 0, 0, dst_width, dst_height,
                        dst_image.image_id),
             "vaGetImage scaled");
    sample_image(display, &dst_image, "target");
    if (verify_scaled_region(display, &dst_image, dst_width, dst_height, 0) !=
        0)
        goto cleanup;

    CHECK_VA(vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, pad_width,
                              pad_height, &pad_surface, 1, NULL, 0),
             "vaCreateSurfaces padded target");
    CHECK_VA(vaCreateImage(display, &format, pad_width, pad_height, &pad_image),
             "vaCreateImage padded target");
    if (clear_image(display, &pad_image) != 0)
        goto cleanup;
    CHECK_VA(vaPutImage(display, pad_surface, pad_image.image_id, 0, 0,
                        pad_width, pad_height, 0, 0, pad_width, pad_height),
             "vaPutImage padded target");

    VARectangle padded_output_rect = {
        .x = 0,
        .y = 0,
        .width = dst_width,
        .height = dst_height,
    };
    VAProcPipelineParameterBuffer padded = param;
    padded.output_region = &padded_output_rect;
    CHECK_VA(vaCreateBuffer(display, vpp_context,
                            VAProcPipelineParameterBufferType,
                            sizeof(padded), 1, &padded, &padded_pipeline),
             "vaCreateBuffer padded VPP");
    CHECK_VA(vaBeginPicture(display, vpp_context, pad_surface),
             "vaBeginPicture padded VPP");
    CHECK_VA(vaRenderPicture(display, vpp_context, &padded_pipeline, 1),
             "vaRenderPicture padded VPP");
    CHECK_VA(vaEndPicture(display, vpp_context), "vaEndPicture padded VPP");
    CHECK_VA(vaGetImage(display, pad_surface, 0, 0, pad_width, pad_height,
                        pad_image.image_id),
             "vaGetImage padded target");
    sample_image(display, &pad_image, "padded target");
    if (verify_scaled_region(display, &pad_image, dst_width, dst_height, 1) !=
        0)
        goto cleanup;

    if (fill_quadrant_image(display, &src_image) != 0 ||
        clear_image(display, &dst_image) != 0)
        goto cleanup;
    CHECK_VA(vaPutImage(display, src_surface, src_image.image_id, 0, 0,
                        src_width, src_height, 0, 0, src_width, src_height),
             "vaPutImage quadrant source");
    CHECK_VA(vaPutImage(display, dst_surface, dst_image.image_id, 0, 0,
                        dst_width, dst_height, 0, 0, dst_width, dst_height),
             "vaPutImage quadrant target");
    VARectangle offset_src_rect = {
        .x = crop_x,
        .y = crop_y,
        .width = src_width / 2,
        .height = src_height / 2,
    };
    VAProcPipelineParameterBuffer offset = param;
    offset.surface_region = &offset_src_rect;
    CHECK_VA(vaCreateBuffer(display, vpp_context,
                            VAProcPipelineParameterBufferType,
                            sizeof(offset), 1, &offset, &offset_pipeline),
             "vaCreateBuffer offset VPP");
    CHECK_VA(vaBeginPicture(display, vpp_context, dst_surface),
             "vaBeginPicture offset VPP");
    CHECK_VA(vaRenderPicture(display, vpp_context, &offset_pipeline, 1),
             "vaRenderPicture offset VPP");
    CHECK_VA(vaEndPicture(display, vpp_context), "vaEndPicture offset VPP");
    CHECK_VA(vaGetImage(display, dst_surface, 0, 0, dst_width, dst_height,
                        dst_image.image_id),
             "vaGetImage offset target");
    if (verify_scaled_region(display, &dst_image, dst_width, dst_height, 0) !=
        0)
        goto cleanup;

    VAProcPipelineParameterBuffer rejected = param;
    rejected.rotation_state = 4;
    CHECK_VA(vaCreateBuffer(display, vpp_context,
                            VAProcPipelineParameterBufferType,
                            sizeof(rejected), 1, &rejected,
                            &rejected_pipeline),
             "vaCreateBuffer rejected VPP");
    CHECK_VA(vaBeginPicture(display, vpp_context, dst_surface),
             "vaBeginPicture rejected VPP");
    VAStatus rejected_status =
        vaRenderPicture(display, vpp_context, &rejected_pipeline, 1);
    if (rejected_status != VA_STATUS_ERROR_INVALID_PARAMETER) {
        fprintf(stderr, "invalid rotation rejection returned %d (%s)\n",
                rejected_status, vaErrorStr(rejected_status));
        goto cleanup;
    }
    rejected_status = vaEndPicture(display, vpp_context);
    if (rejected_status != VA_STATUS_ERROR_INVALID_PARAMETER) {
        fprintf(stderr, "rejected VPP end returned %d (%s)\n",
                rejected_status, vaErrorStr(rejected_status));
        goto cleanup;
    }

    printf("G2D NV12 crop+scale %ux%u -> %ux%u: PASS\n", src_width,
           src_height, dst_width, dst_height);
    printf("G2D %ux%u output in %ux%u target with clean padding: PASS\n",
           dst_width, dst_height, pad_width, pad_height);
    printf("G2D nonzero crop origin %u,%u with 2D source: PASS\n", crop_x,
           crop_y);
    printf("VideoProc rejection diagnostic: PASS\n");
    rc = 0;

cleanup:
    if (rejected_pipeline != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, rejected_pipeline);
    if (padded_pipeline != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, padded_pipeline);
    if (offset_pipeline != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, offset_pipeline);
    if (pipeline != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, pipeline);
    if (vpp_context != VA_INVALID_ID)
        (void)vaDestroyContext(display, vpp_context);
    if (decode_context != VA_INVALID_ID)
        (void)vaDestroyContext(display, decode_context);
    VASurfaceID surfaces[3] = {src_surface, dst_surface, pad_surface};
    for (unsigned i = 0; i < 3; ++i) {
        if (surfaces[i] != VA_INVALID_SURFACE)
            (void)vaDestroySurfaces(display, &surfaces[i], 1);
    }
    if (src_image.image_id != 0)
        (void)vaDestroyImage(display, src_image.image_id);
    if (dst_image.image_id != 0)
        (void)vaDestroyImage(display, dst_image.image_id);
    if (pad_image.image_id != 0)
        (void)vaDestroyImage(display, pad_image.image_id);
    if (vpp_config != VA_INVALID_ID)
        (void)vaDestroyConfig(display, vpp_config);
    if (decode_config != VA_INVALID_ID)
        (void)vaDestroyConfig(display, decode_config);
    if (initialized)
        (void)vaTerminate(display);
    if (drm_fd >= 0)
        (void)close(drm_fd);
    return rc;
}
