#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>

#include <linux/dma-buf.h>
#include <linux/dma-heap.h>

typedef struct {
    int32_t x;
    int32_t y;
    uint32_t width;
    uint32_t height;
} G2DRect;

typedef struct {
    uint32_t width;
    uint32_t height;
} G2DSize;

typedef struct {
    uint32_t x;
    uint32_t y;
} G2DCoordinate;

typedef struct {
    int32_t buffered;
    uint32_t color;
    uint32_t format;
    uint32_t low_addr[3];
    uint32_t high_addr[3];
    uint32_t width;
    uint32_t height;
    uint32_t align[3];
    G2DRect clip;
    G2DSize resize;
    G2DCoordinate coordinate;
    uint32_t gamut;
    int32_t premultiplied;
    uint8_t alpha;
    uint32_t mode;
    int32_t fd;
    uint32_t use_physical_address;
    uint32_t color_range;
} G2DImage;

typedef struct {
    uint32_t flag;
    G2DImage src;
    G2DImage dst;
} G2DBitblt;

struct buffer {
    int fd;
    void *mapped;
    size_t size;
    uint32_t pitch;
    uint32_t uv_offset;
};

static int sync_buffer(struct buffer *buffer, uint64_t flags)
{
    struct dma_buf_sync sync = {.flags = flags};
    return ioctl(buffer->fd, DMA_BUF_IOCTL_SYNC, &sync);
}

static int alloc_buffer(struct buffer *buffer, uint32_t width, uint32_t height)
{
    const uint32_t pitch = (width + 31) & ~31u;
    const uint32_t rows = (height + 31) & ~31u;
    const uint32_t uv_offset = pitch * rows;
    const uint32_t bytes = uv_offset + uv_offset / 2;
    const uint32_t page = (uint32_t)sysconf(_SC_PAGESIZE);
    const uint32_t size = (bytes + page - 1) / page * page;
    int heap = open("/dev/dma_heap/linux,cma", O_RDWR | O_CLOEXEC);
    if (heap < 0)
        heap = open("/dev/dma_heap/reserved", O_RDWR | O_CLOEXEC);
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
    void *mapped =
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

static void release_buffer(struct buffer *buffer)
{
    if (buffer->mapped != MAP_FAILED)
        munmap(buffer->mapped, buffer->size);
    if (buffer->fd >= 0)
        close(buffer->fd);
    memset(buffer, 0, sizeof(*buffer));
    buffer->fd = -1;
    buffer->mapped = MAP_FAILED;
}

static G2DImage image(const struct buffer *buffer, uint32_t format,
                      uint32_t mode, uint32_t range)
{
    G2DImage image;
    memset(&image, 0, sizeof(image));
    image.buffered = 1;
    image.format = format;
    image.width = buffer->pitch;
    image.height = buffer->uv_offset / buffer->pitch;
    image.clip.width = 64;
    image.clip.height = 64;
    image.gamut = 1;
    image.alpha = 0xff;
    image.mode = mode;
    image.fd = buffer->fd;
    image.color_range = range;
    return image;
}

static int run_case(int g2d, struct buffer *src, struct buffer *dst,
                    uint32_t format, uint32_t flag, uint32_t mode,
                    uint32_t range)
{
    memset(dst->mapped, 0, dst->size);
    if (sync_buffer(dst, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(dst, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0)
        return -1;
    G2DBitblt blit;
    memset(&blit, 0, sizeof(blit));
    blit.flag = flag;
    blit.src = image(src, format, mode, range);
    blit.dst = image(dst, format, mode, range);
    int rc = ioctl(g2d, 0x55, &blit);
    if (rc < 0) {
        printf("fmt=%02x flag=%x mode=%u range=%u ioctl=%d errno=%d\n", format,
               flag, mode, range, rc, errno);
        return -1;
    }
    if (sync_buffer(dst, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ) != 0)
        return -1;
    const uint8_t *bytes = dst->mapped;
    uint32_t min = 255;
    uint32_t max = 0;
    uint64_t sum = 0;
    for (uint32_t y = 0; y < 64; ++y) {
        for (uint32_t x = 0; x < 64; ++x) {
            uint32_t value = bytes[y * dst->pitch + x];
            min = value < min ? value : min;
            max = value > max ? value : max;
            sum += value;
        }
    }
    (void)sync_buffer(dst, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
    printf("fmt=%02x flag=%x mode=%u range=%u rc=%d Y=%u..%u mean=%.2f sample=%u "
           "UV=%u\n",
           format, flag, mode, range, rc, min, max, (double)sum / 4096.0,
           bytes[0], bytes[dst->uv_offset]);
    return (min == 64 && max == 64) ? 0 : 1;
}

int main(void)
{
    struct buffer src = {.fd = -1, .mapped = MAP_FAILED};
    struct buffer dst = {.fd = -1, .mapped = MAP_FAILED};
    if (alloc_buffer(&src, 64, 64) != 0 || alloc_buffer(&dst, 64, 64) != 0) {
        fprintf(stderr, "DMA-BUF allocation failed: %s\n", strerror(errno));
        return 2;
    }
    memset(src.mapped, 128, src.size);
    for (uint32_t y = 0; y < 64; ++y)
        memset((uint8_t *)src.mapped + y * src.pitch, 64, 64);
    if (sync_buffer(&src, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
        sync_buffer(&src, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0)
        return 2;
    const int g2d = open("/dev/g2d", O_RDWR | O_CLOEXEC);
    if (g2d < 0) {
        fprintf(stderr, "open /dev/g2d failed: %s\n", strerror(errno));
        return 2;
    }

    int failures = 0;
    int successes = 0;
    for (uint32_t format = 0x28; format <= 0x29; ++format) {
        for (uint32_t flag = 0; flag <= 0xff; flag += 0xff) {
            for (uint32_t mode = 0; mode <= 2; ++mode) {
                for (uint32_t range = 0; range <= 1; ++range) {
                    int rc = run_case(g2d, &src, &dst, format, flag, mode, range);
                    if (rc == 0)
                        ++successes;
                    else if (rc < 0)
                        ++failures;
                }
            }
        }
    }
    printf("summary successes=%d ioctl_failures=%d\n", successes, failures);
    close(g2d);
    release_buffer(&src);
    release_buffer(&dst);
    return successes == 0 ? 1 : 0;
}
