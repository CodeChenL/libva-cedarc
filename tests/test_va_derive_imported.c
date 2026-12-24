#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

#include <drm/drm_fourcc.h>
#include <linux/dma-buf.h>
#include <linux/dma-heap.h>
#include <va/va.h>
#include <va/va_drm.h>
#include <va/va_drmcommon.h>

VAStatus vaLockSurface(VADisplay display, VASurfaceID surface,
                       uint32_t *fourcc,
                       uint32_t *luma_stride,
                       uint32_t *chroma_u_stride,
                       uint32_t *chroma_v_stride,
                       uint32_t *luma_offset,
                       uint32_t *chroma_u_offset,
                       uint32_t *chroma_v_offset,
                       uint32_t *buffer_name,
                       void **buffer);
VAStatus vaUnlockSurface(VADisplay display, VASurfaceID surface);

#define WIDTH 64u
#define HEIGHT 32u
#define PITCH 128u
#define UV_OFFSET (PITCH * HEIGHT)

#define CHECK_VA(call, what)                                                   \
    do {                                                                       \
        VAStatus status_ = (call);                                             \
        if (status_ != VA_STATUS_SUCCESS) {                                    \
            fprintf(stderr, "%s failed: %d (%s)\n", (what), status_,           \
                    vaErrorStr(status_));                                      \
            goto cleanup;                                                      \
        }                                                                      \
    } while (0)

struct buffer {
    int fd;
    uint8_t *mapped;
    uint8_t *expected;
    size_t size;
};

static int alloc_buffer(struct buffer *buffer)
{
    const size_t bytes = UV_OFFSET + UV_OFFSET / 2;
    const size_t page = (size_t)sysconf(_SC_PAGESIZE);
    const size_t size = (bytes + page - 1) / page * page;
    int heap = open("/dev/dma_heap/system", O_RDWR | O_CLOEXEC);
    if (heap < 0)
        heap = open("/dev/dma_heap/linux,cma", O_RDWR | O_CLOEXEC);
    if (heap < 0)
        return -1;

    struct dma_heap_allocation_data request = {
        .len = size,
        .fd_flags = O_RDWR | O_CLOEXEC,
        .heap_flags = 0,
    };
    if (ioctl(heap, DMA_HEAP_IOCTL_ALLOC, &request) != 0) {
        close(heap);
        return -1;
    }
    close(heap);

    uint8_t *mapped =
        mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_SHARED, request.fd, 0);
    if (mapped == MAP_FAILED) {
        close(request.fd);
        return -1;
    }
    uint8_t *expected = malloc(size);
    if (expected == NULL) {
        munmap(mapped, size);
        close(request.fd);
        return -1;
    }

    memset(mapped, 0xa5, size);
    for (unsigned row = 0; row < HEIGHT; ++row) {
        for (unsigned column = 0; column < WIDTH; ++column) {
            mapped[row * PITCH + column] =
                (uint8_t)(row * 3 + column * 5 + 11);
        }
    }
    for (unsigned row = 0; row < HEIGHT / 2; ++row) {
        for (unsigned column = 0; column < WIDTH; ++column) {
            mapped[UV_OFFSET + row * PITCH + column] =
                (uint8_t)(row * 7 + column * 3 + 17);
        }
    }
    memcpy(expected, mapped, size);
    buffer->fd = request.fd;
    buffer->mapped = mapped;
    buffer->expected = expected;
    buffer->size = size;
    return 0;
}

static int sync_buffer(const struct buffer *buffer, uint64_t flags)
{
    struct dma_buf_sync sync = {
        .flags = flags,
    };
    return ioctl(buffer->fd, DMA_BUF_IOCTL_SYNC, &sync);
}

static int imported_surface(VADisplay display, const struct buffer *buffer,
                            VASurfaceID *surface)
{
    VADRMPRIMESurfaceDescriptor descriptor;
    memset(&descriptor, 0, sizeof(descriptor));
    descriptor.fourcc = VA_FOURCC_NV12;
    descriptor.width = WIDTH;
    descriptor.height = HEIGHT;
    descriptor.num_objects = 1;
    descriptor.objects[0].fd = buffer->fd;
    descriptor.objects[0].size = (uint32_t)buffer->size;
    descriptor.objects[0].drm_format_modifier = DRM_FORMAT_MOD_LINEAR;
    descriptor.num_layers = 1;
    descriptor.layers[0].drm_format = DRM_FORMAT_NV12;
    descriptor.layers[0].num_planes = 2;
    descriptor.layers[0].object_index[0] = 0;
    descriptor.layers[0].object_index[1] = 0;
    descriptor.layers[0].offset[1] = UV_OFFSET;
    descriptor.layers[0].pitch[0] = PITCH;
    descriptor.layers[0].pitch[1] = PITCH;

    VASurfaceAttrib attrs[2];
    memset(attrs, 0, sizeof(attrs));
    attrs[0].type = VASurfaceAttribMemoryType;
    attrs[0].flags = VA_SURFACE_ATTRIB_SETTABLE;
    attrs[0].value.type = VAGenericValueTypeInteger;
    attrs[0].value.value.i = VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2;
    attrs[1].type =
        (VASurfaceAttribType)VASurfaceAttribExternalBufferDescriptor;
    attrs[1].flags = VA_SURFACE_ATTRIB_SETTABLE;
    attrs[1].value.type = VAGenericValueTypePointer;
    attrs[1].value.value.p = &descriptor;
    return vaCreateSurfaces(display, VA_RT_FORMAT_YUV420, WIDTH, HEIGHT,
                            surface, 1, attrs, 2);
}

static int same_identity(int left, int right)
{
    struct stat left_stat;
    struct stat right_stat;
    return fstat(left, &left_stat) == 0 && fstat(right, &right_stat) == 0 &&
           left_stat.st_dev == right_stat.st_dev &&
           left_stat.st_ino == right_stat.st_ino;
}

int main(void)
{
    int rc = 1;
    int drm_fd = -1;
    int initialized = 0;
    VADisplay display = NULL;
    VASurfaceID surface = VA_INVALID_SURFACE;
    VASurfaceID destination_surface = VA_INVALID_SURFACE;
    VAConfigID vpp_config = VA_INVALID_ID;
    VAContextID vpp_context = VA_INVALID_ID;
    VABufferID vpp_pipeline = VA_INVALID_ID;
    VAImage image;
    VAImage readback_image;
    VADRMPRIMESurfaceDescriptor exported;
    struct buffer source = {
        .fd = -1,
    };
    struct buffer destination = {
        .fd = -1,
    };
    void *mapped = NULL;
    void *locked_mapped = NULL;
    void *readback_mapped = NULL;
    int image_created = 0;
    int readback_created = 0;
    int exported_created = 0;
    int surface_locked = 0;
    int vpp_context_created = 0;
    int vpp_config_created = 0;

    memset(&image, 0, sizeof(image));
    memset(&readback_image, 0, sizeof(readback_image));
    memset(&exported, 0, sizeof(exported));
    if (alloc_buffer(&source) != 0 || alloc_buffer(&destination) != 0) {
        fprintf(stderr, "DMA-BUF allocation failed: %s\n", strerror(errno));
        goto cleanup;
    }
    memset(destination.mapped, 0xee, destination.size);
    if (sync_buffer(&source, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&destination, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&destination, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0) {
        perror("DMA_BUF_IOCTL_SYNC write");
        goto cleanup;
    }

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

    int format_count = -1;
    CHECK_VA(vaQueryImageFormats(display, NULL, &format_count),
             "vaQueryImageFormats count");
    if (format_count != 1 || vaMaxNumImageFormats(display) != 1) {
        fprintf(stderr, "unexpected image format count: %d\n", format_count);
        goto cleanup;
    }
    VAImageFormat queried_format;
    memset(&queried_format, 0, sizeof(queried_format));
    format_count = 0;
    CHECK_VA(vaQueryImageFormats(display, &queried_format, &format_count),
             "vaQueryImageFormats output count");
    if (format_count != 1 || queried_format.fourcc != VA_FOURCC_NV12) {
        fprintf(stderr, "image format query did not return NV12\n");
        goto cleanup;
    }

    CHECK_VA(imported_surface(display, &source, &surface),
             "imported NV12 surface");
    CHECK_VA(imported_surface(display, &destination, &destination_surface),
             "imported NV12 destination");

    uint32_t locked_fourcc = 0;
    uint32_t locked_pitch = 0;
    uint32_t locked_uv_pitch = 0;
    uint32_t locked_v_pitch = 0;
    uint32_t locked_y_offset = 0;
    uint32_t locked_uv_offset = 0;
    uint32_t locked_v_offset = 0;
    uint32_t locked_buffer = 0;
    CHECK_VA(vaLockSurface(display, surface,
                           &locked_fourcc,
                           &locked_pitch,
                           &locked_uv_pitch,
                           &locked_v_pitch,
                           &locked_y_offset,
                           &locked_uv_offset,
                           &locked_v_offset,
                           &locked_buffer,
                           &locked_mapped),
             "vaLockSurface imported");
    surface_locked = 1;
    if (locked_mapped == NULL || locked_fourcc != VA_FOURCC_NV12 ||
        locked_pitch != PITCH || locked_uv_pitch != PITCH ||
        locked_y_offset != 0 || locked_uv_offset != UV_OFFSET ||
        memcmp(locked_mapped, source.expected, source.size) != 0) {
        fprintf(stderr, "imported vaLockSurface metadata or bytes mismatch\n");
        goto cleanup;
    }
    CHECK_VA(vaUnlockSurface(display, surface),
             "vaUnlockSurface imported");
    surface_locked = 0;
    locked_mapped = NULL;

    VAStatus status = vaDeriveImage(display, surface, &image);
    if (status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "vaDeriveImage imported NV12 failed: %d (%s)\n",
                status, vaErrorStr(status));
        goto cleanup;
    }
    image_created = 1;
    if (image.format.fourcc != VA_FOURCC_NV12 ||
        image.format.byte_order != VA_LSB_FIRST ||
        image.width != WIDTH || image.height != HEIGHT ||
        image.num_planes != 2 || image.data_size != source.size ||
        image.pitches[0] != PITCH || image.pitches[1] != PITCH ||
        image.offsets[1] != UV_OFFSET) {
        fprintf(stderr,
                "derived image metadata mismatch: fourcc=%08x order=%u "
                "size=%ux%u planes=%u data=%u pitch=%u/%u uv=%u\n",
                image.format.fourcc, image.format.byte_order, image.width,
                image.height, image.num_planes, image.data_size,
                image.pitches[0], image.pitches[1], image.offsets[1]);
        goto cleanup;
    }

    CHECK_VA(vaMapBuffer2(display, image.buf, &mapped, VA_MAPBUFFER_FLAG_READ),
             "vaMapBuffer2 READ imported image");
    if (memcmp(mapped, source.expected, source.size) != 0) {
        fprintf(stderr, "derived READ mapping differs from imported object\n");
        goto cleanup;
    }

    status = vaDestroyImage(display, image.image_id);
    if (status != VA_STATUS_ERROR_SURFACE_BUSY) {
        fprintf(stderr, "destroying a mapped image returned %d, expected BUSY\n",
                status);
        goto cleanup;
    }
    CHECK_VA(vaUnmapBuffer(display, image.buf), "vaUnmapBuffer imported image");
    mapped = NULL;

    void *write_mapped = NULL;
    CHECK_VA(vaMapBuffer(display, image.buf, &write_mapped),
             "vaMapBuffer imported image");
    if (write_mapped == NULL) {
        fprintf(stderr, "writable imported image mapped NULL\n");
        goto cleanup;
    }
    ((uint8_t *)write_mapped)[0] =
        (uint8_t)(source.expected[0] ^ 0xffu);
    ((uint8_t *)write_mapped)[source.size - 1] = 0x5a;
    CHECK_VA(vaUnmapBuffer(display, image.buf),
             "vaUnmapBuffer written imported image");
    write_mapped = NULL;
    if (sync_buffer(&source, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC start after write map");
        goto cleanup;
    }
    if (source.mapped[0] != (uint8_t)(source.expected[0] ^ 0xffu) ||
        source.mapped[source.size - 1] != 0x5a ||
        memcmp(source.mapped + 1, source.expected + 1,
               source.size - 2) != 0) {
        fprintf(stderr, "writable imported mapping did not reach backing\n");
        (void)sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
        goto cleanup;
    }
    if (sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC end after write map");
        goto cleanup;
    }
    source.mapped[0] = source.expected[0];
    source.mapped[source.size - 1] = 0xa5;
    if (sync_buffer(&source, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0) {
        perror("DMA_BUF_IOCTL_SYNC restore write mapping");
        goto cleanup;
    }
    CHECK_VA(vaDestroyImage(display, image.image_id),
             "vaDestroyImage imported image");
    image_created = 0;

    if (sync_buffer(&source, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC read");
        goto cleanup;
    }
    if (memcmp(source.mapped, source.expected, source.size) != 0) {
        fprintf(stderr, "imported object changed across derive lifecycle\n");
        (void)sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
        goto cleanup;
    }
    if (sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC end read");
        goto cleanup;
    }

    VAImageFormat format;
    memset(&format, 0, sizeof(format));
    format.fourcc = VA_FOURCC_NV12;
    format.byte_order = VA_LSB_FIRST;
    format.bits_per_pixel = 12;
    CHECK_VA(vaCreateImage(display, &format, WIDTH, HEIGHT,
                           &readback_image),
             "vaCreateImage imported readback");
    readback_created = 1;
    CHECK_VA(vaGetImage(display, surface, 0, 0, WIDTH, HEIGHT,
                        readback_image.image_id),
             "vaGetImage imported source");
    CHECK_VA(vaMapBuffer2(display, readback_image.buf, &readback_mapped,
                          VA_MAPBUFFER_FLAG_READ),
             "vaMapBuffer2 imported readback");
    for (unsigned row = 0; row < HEIGHT; ++row) {
        if (memcmp((uint8_t *)readback_mapped +
                       row * readback_image.pitches[0],
                   source.expected + row * PITCH, WIDTH) != 0) {
            fprintf(stderr, "imported vaGetImage Y mismatch row=%u\n", row);
            goto cleanup;
        }
    }
    for (unsigned row = 0; row < HEIGHT / 2; ++row) {
        if (memcmp((uint8_t *)readback_mapped +
                       readback_image.offsets[1] +
                       row * readback_image.pitches[1],
                   source.expected + UV_OFFSET + row * PITCH, WIDTH) != 0) {
            fprintf(stderr, "imported vaGetImage UV mismatch row=%u\n", row);
            goto cleanup;
        }
    }
    CHECK_VA(vaUnmapBuffer(display, readback_image.buf),
             "vaUnmapBuffer imported readback");
    readback_mapped = NULL;

    CHECK_VA(vaMapBuffer(display, readback_image.buf, &readback_mapped),
             "vaMapBuffer imported put source");
    for (unsigned row = 0; row < 2; ++row) {
        for (unsigned column = 0; column < 2; ++column) {
            ((uint8_t *)readback_mapped)[
                row * readback_image.pitches[0] + column] =
                (uint8_t)(0x30 + row * 0x10 + column);
        }
    }
    for (unsigned column = 0; column < 2; ++column) {
        ((uint8_t *)readback_mapped)[
            readback_image.offsets[1] + column] =
            (uint8_t)(0x70 + column);
    }
    CHECK_VA(vaUnmapBuffer(display, readback_image.buf),
             "vaUnmapBuffer imported put source");
    readback_mapped = NULL;
    CHECK_VA(vaPutImage(display, surface, readback_image.image_id,
                        0, 0, 2, 2, 0, 0, 2, 2),
             "vaPutImage imported destination");
    if (sync_buffer(&source, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC read imported put");
        goto cleanup;
    }
    for (unsigned row = 0; row < 2; ++row) {
        for (unsigned column = 0; column < 2; ++column) {
            uint8_t expected = (uint8_t)(0x30 + row * 0x10 + column);
            uint8_t actual =
                source.mapped[row * PITCH + column];
            if (actual != expected) {
                fprintf(stderr,
                        "imported vaPutImage Y mismatch at %u,%u\n",
                        column, row);
                (void)sync_buffer(&source,
                                  DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
                goto cleanup;
            }
        }
        if (memcmp(source.mapped + row * PITCH + 2,
                   source.expected + row * PITCH + 2, PITCH - 2) != 0) {
            fprintf(stderr, "imported vaPutImage changed Y outside request\n");
            (void)sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
            goto cleanup;
        }
    }
    for (unsigned column = 0; column < 2; ++column) {
        uint8_t expected = (uint8_t)(0x70 + column);
        uint8_t actual = source.mapped[UV_OFFSET + column];
        if (actual != expected) {
            fprintf(stderr,
                    "imported vaPutImage UV mismatch at %u,0\n", column);
            (void)sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
            goto cleanup;
        }
    }
    if (memcmp(source.mapped + UV_OFFSET + 2,
               source.expected + UV_OFFSET + 2, PITCH - 2) != 0) {
        fprintf(stderr, "imported vaPutImage changed UV outside request\n");
        (void)sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
        goto cleanup;
    }
    if (sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC end read imported put");
        goto cleanup;
    }
    for (unsigned row = 0; row < 2; ++row) {
        memcpy(source.mapped + row * PITCH,
               source.expected + row * PITCH, 2);
    }
    memcpy(source.mapped + UV_OFFSET,
           source.expected + UV_OFFSET, 2);
    if (sync_buffer(&source, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0) {
        perror("DMA_BUF_IOCTL_SYNC restore imported put");
        goto cleanup;
    }

    CHECK_VA(vaDestroyImage(display, readback_image.image_id),
             "vaDestroyImage imported readback");
    readback_created = 0;

    VAConfigAttrib vpp_attr = {
        .type = VAConfigAttribRTFormat,
        .value = VA_RT_FORMAT_YUV420,
    };
    CHECK_VA(vaCreateConfig(display, VAProfileNone,
                            VAEntrypointVideoProc,
                            &vpp_attr, 1, &vpp_config),
             "vaCreateConfig imported VideoProc");
    vpp_config_created = 1;
    CHECK_VA(vaCreateContext(display, vpp_config, 0, 0, 0,
                             NULL, 0, &vpp_context),
             "vaCreateContext imported VideoProc");
    vpp_context_created = 1;
    VARectangle source_rect = {
        .x = 0,
        .y = 0,
        .width = WIDTH,
        .height = HEIGHT,
    };
    VARectangle output_rect = source_rect;
    VAProcPipelineParameterBuffer pipeline_param;
    memset(&pipeline_param, 0, sizeof(pipeline_param));
    pipeline_param.surface = surface;
    pipeline_param.surface_region = &source_rect;
    pipeline_param.surface_color_standard = VAProcColorStandardNone;
    pipeline_param.output_region = &output_rect;
    pipeline_param.output_color_standard = VAProcColorStandardNone;
    CHECK_VA(vaCreateBuffer(display, vpp_context,
                            VAProcPipelineParameterBufferType,
                            sizeof(pipeline_param), 1, &pipeline_param,
                            &vpp_pipeline),
             "vaCreateBuffer imported VideoProc");
    CHECK_VA(vaBeginPicture(display, vpp_context, destination_surface),
             "vaBeginPicture imported VideoProc");
    CHECK_VA(vaRenderPicture(display, vpp_context, &vpp_pipeline, 1),
             "vaRenderPicture imported VideoProc");
    CHECK_VA(vaEndPicture(display, vpp_context),
             "vaEndPicture imported VideoProc");
    CHECK_VA(vaSyncSurface(display, destination_surface),
             "vaSyncSurface imported VideoProc");
    CHECK_VA(vaDestroyBuffer(display, vpp_pipeline),
             "vaDestroyBuffer imported VideoProc");
    vpp_pipeline = VA_INVALID_ID;

    if (sync_buffer(&destination, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC read imported VideoProc");
        goto cleanup;
    }
    for (unsigned row = 0; row < HEIGHT; ++row) {
        if (memcmp(destination.mapped + row * PITCH,
                   source.expected + row * PITCH, WIDTH) != 0) {
            fprintf(stderr, "imported VideoProc Y mismatch row=%u\n", row);
            (void)sync_buffer(&destination,
                              DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
            goto cleanup;
        }
        for (unsigned column = WIDTH; column < PITCH; ++column) {
            if (destination.mapped[row * PITCH + column] != 0xee) {
                fprintf(stderr,
                        "imported VideoProc Y padding changed at %u,%u\n",
                        column, row);
                (void)sync_buffer(&destination,
                                  DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
                goto cleanup;
            }
        }
    }
    for (unsigned row = 0; row < HEIGHT / 2; ++row) {
        if (memcmp(destination.mapped + UV_OFFSET + row * PITCH,
                   source.expected + UV_OFFSET + row * PITCH,
                   WIDTH) != 0) {
            fprintf(stderr, "imported VideoProc UV mismatch row=%u\n", row);
            (void)sync_buffer(&destination,
                              DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
            goto cleanup;
        }
        for (unsigned column = WIDTH; column < PITCH; ++column) {
            if (destination.mapped[UV_OFFSET + row * PITCH + column] != 0xee) {
                fprintf(stderr,
                        "imported VideoProc UV padding changed at %u,%u\n",
                        column, row);
                (void)sync_buffer(&destination,
                                  DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
                goto cleanup;
            }
        }
    }
    if (sync_buffer(&destination, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC end read imported VideoProc");
        goto cleanup;
    }

    pipeline_param.rotation_state = VA_ROTATION_180;
    CHECK_VA(vaCreateBuffer(display, vpp_context,
                            VAProcPipelineParameterBufferType,
                            sizeof(pipeline_param), 1, &pipeline_param,
                            &vpp_pipeline),
             "vaCreateBuffer imported VideoProc rotate180");
    CHECK_VA(vaBeginPicture(display, vpp_context, destination_surface),
             "vaBeginPicture imported VideoProc rotate180");
    CHECK_VA(vaRenderPicture(display, vpp_context, &vpp_pipeline, 1),
             "vaRenderPicture imported VideoProc rotate180");
    CHECK_VA(vaEndPicture(display, vpp_context),
             "vaEndPicture imported VideoProc rotate180");
    CHECK_VA(vaSyncSurface(display, destination_surface),
             "vaSyncSurface imported VideoProc rotate180");
    CHECK_VA(vaDestroyBuffer(display, vpp_pipeline),
             "vaDestroyBuffer imported VideoProc rotate180");
    vpp_pipeline = VA_INVALID_ID;
    if (sync_buffer(&destination, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC read imported VideoProc rotate180");
        goto cleanup;
    }
    for (unsigned row = 0; row < HEIGHT; ++row) {
        for (unsigned column = 0; column < WIDTH; ++column) {
            uint8_t expected =
                source.expected[(HEIGHT - 1 - row) * PITCH +
                                WIDTH - 1 - column];
            uint8_t actual = destination.mapped[row * PITCH + column];
            if (actual != expected) {
                fprintf(stderr,
                        "imported VideoProc rotate180 Y mismatch at %u,%u\n",
                        column, row);
                (void)sync_buffer(&destination,
                                  DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
                goto cleanup;
            }
        }
        for (unsigned column = WIDTH; column < PITCH; ++column) {
            if (destination.mapped[row * PITCH + column] != 0xee) {
                fprintf(stderr,
                        "imported rotate180 Y padding changed at %u,%u\n",
                        column, row);
                (void)sync_buffer(&destination,
                                  DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
                goto cleanup;
            }
        }
    }
    for (unsigned row = 0; row < HEIGHT / 2; ++row) {
        for (unsigned pair = 0; pair < WIDTH / 2; ++pair) {
            unsigned source_offset =
                UV_OFFSET + (HEIGHT / 2 - 1 - row) * PITCH +
                2 * (WIDTH / 2 - 1 - pair);
            uint8_t *actual =
                destination.mapped + UV_OFFSET + row * PITCH + 2 * pair;
            if (actual[0] != source.expected[source_offset] ||
                actual[1] != source.expected[source_offset + 1]) {
                fprintf(stderr,
                        "imported VideoProc rotate180 UV mismatch at %u,%u\n",
                        pair, row);
                (void)sync_buffer(&destination,
                                  DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
                goto cleanup;
            }
        }
        for (unsigned column = WIDTH; column < PITCH; ++column) {
            if (destination.mapped[UV_OFFSET + row * PITCH + column] != 0xee) {
                fprintf(stderr,
                        "imported rotate180 UV padding changed at %u,%u\n",
                        column, row);
                (void)sync_buffer(&destination,
                                  DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
                goto cleanup;
            }
        }
    }
    if (sync_buffer(&destination, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC end read imported rotate180");
        goto cleanup;
    }
    CHECK_VA(vaDestroyContext(display, vpp_context),
             "vaDestroyContext imported VideoProc");
    vpp_context_created = 0;
    CHECK_VA(vaDestroyConfig(display, vpp_config),
             "vaDestroyConfig imported VideoProc");
    vpp_config_created = 0;

    status = vaExportSurfaceHandle(
        display,
        surface,
        VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
        VA_EXPORT_SURFACE_WRITE_ONLY,
        &exported);
    if (status != VA_STATUS_SUCCESS) {
        fprintf(stderr, "writing imported NV12 export failed: %d (%s)\n",
                status, vaErrorStr(status));
        goto cleanup;
    }
    exported_created = 1;
    if (exported.objects[0].size != source.size ||
        !same_identity(source.fd, exported.objects[0].fd)) {
        fprintf(stderr, "write-only imported export changed the object\n");
        goto cleanup;
    }
    close(exported.objects[0].fd);
    memset(&exported, 0, sizeof(exported));
    exported_created = 0;

    CHECK_VA(vaExportSurfaceHandle(
                 display,
                 surface,
                 VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                 VA_EXPORT_SURFACE_READ_ONLY,
                 &exported),
             "vaExportSurfaceHandle imported NV12");
    exported_created = 1;
    if (exported.fourcc != VA_FOURCC_NV12 ||
        exported.width != WIDTH || exported.height != HEIGHT ||
        exported.num_objects != 1 || exported.num_layers != 1 ||
        exported.objects[0].size != source.size ||
        exported.objects[0].drm_format_modifier != DRM_FORMAT_MOD_LINEAR ||
        exported.layers[0].drm_format != DRM_FORMAT_NV12 ||
        exported.layers[0].num_planes != 2 ||
        exported.layers[0].pitch[0] != PITCH ||
        exported.layers[0].pitch[1] != PITCH ||
        exported.layers[0].offset[1] != UV_OFFSET ||
        !same_identity(source.fd, exported.objects[0].fd)) {
        fprintf(stderr, "exported imported object metadata or identity mismatch\n");
        goto cleanup;
    }

    CHECK_VA(vaDestroySurfaces(display, &surface, 1),
             "vaDestroySurfaces imported NV12");
    surface = VA_INVALID_SURFACE;
    if (sync_buffer(&source, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC final read");
        goto cleanup;
    }
    if (memcmp(source.mapped, source.expected, source.size) != 0) {
        fprintf(stderr, "imported object changed across surface destroy\n");
        (void)sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
        goto cleanup;
    }
    if (sync_buffer(&source, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ) != 0) {
        perror("DMA_BUF_IOCTL_SYNC final end read");
        goto cleanup;
    }

    printf("imported NV12 derive/read/write map/export/"
           "VideoProc identity+rotate180: PASS "
           "pitch=%u uv=%u size=%zu\n",
           PITCH, UV_OFFSET, source.size);
    rc = 0;

cleanup:
    if (surface_locked && initialized)
        (void)vaUnlockSurface(display, surface);
    if (mapped != NULL && image_created)
        (void)vaUnmapBuffer(display, image.buf);
    if (readback_mapped != NULL && readback_created)
        (void)vaUnmapBuffer(display, readback_image.buf);
    if (image_created)
        (void)vaDestroyImage(display, image.image_id);
    if (readback_created)
        (void)vaDestroyImage(display, readback_image.image_id);
    if (exported_created) {
        for (unsigned i = 0; i < exported.num_objects; ++i) {
            if (exported.objects[i].fd >= 0)
                close(exported.objects[i].fd);
        }
    }
    if (initialized && vpp_pipeline != VA_INVALID_ID)
        (void)vaDestroyBuffer(display, vpp_pipeline);
    if (initialized && vpp_context_created)
        (void)vaDestroyContext(display, vpp_context);
    if (initialized && vpp_config_created)
        (void)vaDestroyConfig(display, vpp_config);
    if (initialized && destination_surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &destination_surface, 1);
    if (initialized && surface != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, &surface, 1);
    if (initialized)
        (void)vaTerminate(display);
    if (drm_fd >= 0)
        close(drm_fd);
    if (source.mapped != NULL)
        munmap(source.mapped, source.size);
    free(source.expected);
    if (source.fd >= 0)
        close(source.fd);
    if (destination.mapped != NULL)
        munmap(destination.mapped, destination.size);
    free(destination.expected);
    if (destination.fd >= 0)
        close(destination.fd);
    return rc;
}
