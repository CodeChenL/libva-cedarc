#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>

#include <drm_fourcc.h>
#include <linux/dma-buf.h>
#include <linux/dma-heap.h>
#include <va/va.h>
#include <va/va_drm.h>
#include <va/va_drmcommon.h>

#define WIDTH 64
#define HEIGHT 32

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

struct buffer {
    int fd;
    uint8_t *mapped;
    size_t size;
    uint32_t pitch;
    uint32_t uv_offset;
};

static int alloc_buffer(struct buffer *buffer, uint32_t pitch, uint32_t height)
{
    const uint32_t uv_offset = pitch * height;
    const uint32_t bytes = uv_offset + uv_offset / 2;
    const uint32_t page = (uint32_t)sysconf(_SC_PAGESIZE);
    const uint32_t size = (bytes + page - 1) / page * page;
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
    buffer->fd = request.fd;
    buffer->mapped = mapped;
    buffer->size = size;
    buffer->pitch = pitch;
    buffer->uv_offset = uv_offset;
    return 0;
}

static int sync_buffer(const struct buffer *buffer, uint64_t flags)
{
    struct dma_buf_sync sync = {.flags = flags};
    return ioctl(buffer->fd, DMA_BUF_IOCTL_SYNC, &sync);
}

static void fill_source(struct buffer *buffer)
{
    memset(buffer->mapped, 0xee, buffer->size);
    for (unsigned row = 0; row < HEIGHT; ++row) {
        for (unsigned column = 0; column < WIDTH; ++column)
            buffer->mapped[row * buffer->pitch + column] =
                (uint8_t)(row * 3 + column * 5 + 11);
    }
    for (unsigned row = 0; row < HEIGHT / 2; ++row) {
        for (unsigned column = 0; column < WIDTH; ++column)
            buffer->mapped[buffer->uv_offset + row * buffer->pitch + column] =
                (uint8_t)(row * 7 + column * 3 + 17);
    }
}

static VAStatus import_surface(
    VADisplay display,
    struct buffer *buffer,
    VASurfaceID *surface
) {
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
    descriptor.layers[0].offset[1] = buffer->uv_offset;
    descriptor.layers[0].pitch[0] = buffer->pitch;
    descriptor.layers[0].pitch[1] = buffer->pitch;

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

int main(void)
{
    int rc = 1;
    int drm_fd = -1;
    int initialized = 0;
    VADisplay display = NULL;
    struct buffer src = {.fd = -1};
    struct buffer dst = {.fd = -1};
    VASurfaceID surfaces[2] = {VA_INVALID_SURFACE, VA_INVALID_SURFACE};

    if (alloc_buffer(&src, 64, HEIGHT) != 0 ||
        alloc_buffer(&dst, 128, HEIGHT) != 0) {
        fprintf(stderr, "DMA-BUF allocation failed: %s\n", strerror(errno));
        goto cleanup;
    }
    fill_source(&src);
    memset(dst.mapped, 0xa5, dst.size);
    if (sync_buffer(&src, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&src, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&dst, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&dst, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0)
        goto cleanup;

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
    CHECK_VA(import_surface(display, &src, &surfaces[0]),
             "import source surface");
    CHECK_VA(import_surface(display, &dst, &surfaces[1]),
             "import destination surface");

    VACopyObject destination;
    VACopyObject source;
    VACopyOption option;
    memset(&destination, 0, sizeof(destination));
    memset(&source, 0, sizeof(source));
    memset(&option, 0, sizeof(option));
    destination.obj_type = VACopyObjectSurface;
    source.obj_type = VACopyObjectSurface;
    destination.object.surface_id = surfaces[1];
    source.object.surface_id = surfaces[0];
    CHECK_VA(vaCopy(display, &destination, &source, option), "vaCopy");

    if (sync_buffer(&dst, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ) != 0)
        goto cleanup;
    for (unsigned row = 0; row < HEIGHT; ++row) {
        for (unsigned column = 0; column < WIDTH; ++column) {
            uint8_t expected = src.mapped[row * src.pitch + column];
            uint8_t actual = dst.mapped[row * dst.pitch + column];
            if (actual != expected) {
                fprintf(stderr, "Y mismatch at %u,%u: %u != %u\n",
                        column, row, actual, expected);
                goto cleanup;
            }
        }
        for (unsigned column = WIDTH; column < dst.pitch; ++column) {
            if (dst.mapped[row * dst.pitch + column] != 0xa5) {
                fprintf(stderr, "Y padding changed at %u,%u\n",
                        column, row);
                goto cleanup;
            }
        }
    }
    for (unsigned row = 0; row < HEIGHT / 2; ++row) {
        for (unsigned column = 0; column < WIDTH; ++column) {
            uint8_t expected =
                src.mapped[src.uv_offset + row * src.pitch + column];
            uint8_t actual =
                dst.mapped[dst.uv_offset + row * dst.pitch + column];
            if (actual != expected) {
                fprintf(stderr, "UV mismatch at %u,%u: %u != %u\n",
                        column, row, actual, expected);
                goto cleanup;
            }
        }
        for (unsigned column = WIDTH; column < dst.pitch; ++column) {
            if (dst.mapped[dst.uv_offset + row * dst.pitch + column] != 0xa5) {
                fprintf(stderr, "UV padding changed at %u,%u\n",
                        column, row);
                goto cleanup;
            }
        }
    }
    (void)sync_buffer(&dst, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
    printf("vaCopy NV12 differing pitch %u->%u: PASS\n",
           src.pitch, dst.pitch);
    rc = 0;

cleanup:
    if (display != NULL &&
        surfaces[0] != VA_INVALID_SURFACE)
        (void)vaDestroySurfaces(display, surfaces, 2);
    if (initialized)
        (void)vaTerminate(display);
    if (drm_fd >= 0)
        close(drm_fd);
    if (src.mapped != NULL)
        munmap(src.mapped, src.size);
    if (dst.mapped != NULL)
        munmap(dst.mapped, dst.size);
    if (src.fd >= 0)
        close(src.fd);
    if (dst.fd >= 0)
        close(dst.fd);
    return rc;
}
