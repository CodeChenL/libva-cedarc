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

#define G2D_CMD_BITBLT_H 0x55
#define G2D_FORMAT_ARGB8888 0x00
#define G2D_FORMAT_NV12 0x28
#define G2D_BT601 0
#define G2D_BT709 1
#define G2D_BT2020 2
#define G2D_RANGE_FULL 0
#define G2D_RANGE_LIMITED 1

#define WIDTH 64
#define HEIGHT 64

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

_Static_assert(sizeof(G2DImage) == 116, "G2D image ABI mismatch");
_Static_assert(sizeof(G2DBitblt) == 236, "G2D blit ABI mismatch");

struct buffer {
    int fd;
    void *mapped;
    size_t size;
    uint32_t pitch;
    uint32_t uv_offset;
    uint32_t width;
    uint32_t height;
};

static int sync_buffer(const struct buffer *buffer, uint64_t flags)
{
    struct dma_buf_sync sync = {.flags = flags};
    return ioctl(buffer->fd, DMA_BUF_IOCTL_SYNC, &sync);
}

static int write_sync(const struct buffer *buffer)
{
    return sync_buffer(buffer, DMA_BUF_SYNC_START | DMA_BUF_SYNC_WRITE) != 0 ||
           sync_buffer(buffer, DMA_BUF_SYNC_END | DMA_BUF_SYNC_WRITE) != 0;
}

static int read_sync(const struct buffer *buffer)
{
    return sync_buffer(buffer, DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ);
}

static int end_read_sync(const struct buffer *buffer)
{
    return sync_buffer(buffer, DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
}

static int alloc_dma_buf(struct buffer *buffer, size_t size)
{
    int heap = open("/dev/dma_heap/system", O_RDWR | O_CLOEXEC);
    if (heap < 0)
        heap = open("/dev/dma_heap/linux,cma", O_RDWR | O_CLOEXEC);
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
    memset(buffer, 0, sizeof(*buffer));
    buffer->fd = request.fd;
    buffer->mapped = mapped;
    buffer->size = size;
    return 0;
}

static int alloc_nv12(struct buffer *buffer)
{
    const uint32_t pitch = (WIDTH + 63) & ~63u;
    const uint32_t rows = (HEIGHT + 31) & ~31u;
    const uint32_t uv_offset = pitch * rows;
    const uint32_t payload = uv_offset + uv_offset / 2;
    const uint32_t page = (uint32_t)sysconf(_SC_PAGESIZE);
    if (alloc_dma_buf(buffer, (payload + page - 1) / page * page) != 0)
        return -1;
    buffer->pitch = pitch;
    buffer->uv_offset = uv_offset;
    buffer->width = WIDTH;
    buffer->height = HEIGHT;
    return 0;
}

static int alloc_rgb(struct buffer *buffer)
{
    const uint32_t pitch = (WIDTH * 4 + 63) & ~63u;
    const uint32_t bytes = pitch * HEIGHT;
    const uint32_t page = (uint32_t)sysconf(_SC_PAGESIZE);
    if (alloc_dma_buf(buffer, (bytes + page - 1) / page * page) != 0)
        return -1;
    buffer->pitch = pitch;
    buffer->width = WIDTH;
    buffer->height = HEIGHT;
    return 0;
}

static void release_buffer(struct buffer *buffer)
{
    if (buffer->mapped != MAP_FAILED && buffer->size != 0)
        munmap(buffer->mapped, buffer->size);
    if (buffer->fd >= 0)
        close(buffer->fd);
    memset(buffer, 0, sizeof(*buffer));
    buffer->fd = -1;
    buffer->mapped = MAP_FAILED;
}

static G2DImage image(const struct buffer *buffer, uint32_t format,
                      uint32_t gamut, uint32_t range)
{
    G2DImage image;
    memset(&image, 0, sizeof(image));
    image.buffered = 1;
    image.format = format;
    if (format == G2D_FORMAT_ARGB8888) {
        image.width = buffer->pitch / 4;
        image.height = buffer->height;
    } else {
        image.width = buffer->pitch;
        image.height = buffer->uv_offset / buffer->pitch;
    }
    image.clip.width = WIDTH;
    image.clip.height = HEIGHT;
    image.gamut = gamut;
    image.alpha = 0xff;
    image.fd = buffer->fd;
    image.color_range = range;
    return image;
}

static int blit(int g2d, const struct buffer *src, uint32_t src_format,
                uint32_t src_gamut, uint32_t src_range,
                const struct buffer *dst, uint32_t dst_format,
                uint32_t dst_gamut, uint32_t dst_range)
{
    G2DBitblt request;
    memset(&request, 0, sizeof(request));
    request.src = image(src, src_format, src_gamut, src_range);
    request.dst = image(dst, dst_format, dst_gamut, dst_range);
    if (ioctl(g2d, G2D_CMD_BITBLT_H, &request) != 0) {
        fprintf(stderr,
                "G2D CSC blit failed: src=%02x/%u/%u dst=%02x/%u/%u errno=%d\n",
                src_format, src_gamut, src_range, dst_format, dst_gamut,
                dst_range, errno);
        return -1;
    }
    return 0;
}

static void fill_quadrant(struct buffer *buffer, unsigned quadrant, uint8_t y,
                          uint8_t u, uint8_t v)
{
    const unsigned x0 = (quadrant & 1) * WIDTH / 2;
    const unsigned y0 = (quadrant >> 1) * HEIGHT / 2;
    uint8_t *bytes = buffer->mapped;
    for (unsigned row = 0; row < HEIGHT / 2; ++row) {
        memset(bytes + (y0 + row) * buffer->pitch + x0, y, WIDTH / 2);
        uint8_t *uv =
            bytes + buffer->uv_offset + (y0 / 2 + row / 2) * buffer->pitch +
            x0;
        for (unsigned column = 0; column < WIDTH / 4; ++column) {
            uv[column * 2] = u;
            uv[column * 2 + 1] = v;
        }
    }
}

static void fill_pattern(struct buffer *buffer)
{
    memset(buffer->mapped, 128, buffer->size);
    fill_quadrant(buffer, 0, 16, 128, 128);
    fill_quadrant(buffer, 1, 235, 128, 128);
    fill_quadrant(buffer, 2, 81, 90, 240);
    fill_quadrant(buffer, 3, 41, 240, 110);
}

static uint8_t luma_at(const struct buffer *buffer, unsigned quadrant)
{
    const unsigned x = (quadrant & 1) * WIDTH / 2 + WIDTH / 4;
    const unsigned y = (quadrant >> 1) * HEIGHT / 2 + HEIGHT / 4;
    return ((const uint8_t *)buffer->mapped)[y * buffer->pitch + x];
}

static void uv_at(const struct buffer *buffer, unsigned quadrant,
                  uint8_t *u, uint8_t *v)
{
    const unsigned x = (quadrant & 1) * WIDTH / 2 + WIDTH / 4;
    const unsigned y = (quadrant >> 1) * HEIGHT / 2 + HEIGHT / 4;
    const uint8_t *uv =
        (const uint8_t *)buffer->mapped + buffer->uv_offset +
        (y / 2) * buffer->pitch + (x / 2) * 2;
    *u = uv[0];
    *v = uv[1];
}

static int in_range(uint8_t value, unsigned low, unsigned high)
{
    return value >= low && value <= high;
}

static int run_case(int g2d, const struct buffer *src, struct buffer *rgb,
                    struct buffer *dst, uint32_t input_gamut,
                    uint32_t input_range, uint32_t rgb_range,
                    uint32_t output_gamut, uint32_t output_range, const char *label,
                    int verify_levels)
{
    memset(rgb->mapped, 0, rgb->size);
    memset(dst->mapped, 0, dst->size);
    if (write_sync(rgb) || write_sync(dst) || read_sync(src))
        return -1;
    uint32_t driver_input_range = input_range;
    uint32_t driver_rgb_range = rgb_range;
    /* This KMD swaps the two crossing YUV2RGB coefficient tables. */
    if (input_range == G2D_RANGE_LIMITED && rgb_range == G2D_RANGE_FULL) {
        driver_input_range = G2D_RANGE_FULL;
        driver_rgb_range = G2D_RANGE_LIMITED;
    }
    if (blit(g2d, src, G2D_FORMAT_NV12, input_gamut, driver_input_range, rgb,
             G2D_FORMAT_ARGB8888, input_gamut, driver_rgb_range) != 0 ||
        blit(g2d, rgb, G2D_FORMAT_ARGB8888, output_gamut, rgb_range, dst,
             G2D_FORMAT_NV12, output_gamut, output_range) != 0) {
        (void)end_read_sync(src);
        return -1;
    }
    (void)end_read_sync(src);
    if (read_sync(rgb) || read_sync(dst))
        return -1;

    uint8_t y[4];
    uint8_t u[4];
    uint8_t v[4];
    for (unsigned quadrant = 0; quadrant < 4; ++quadrant) {
        y[quadrant] = luma_at(dst, quadrant);
        uv_at(dst, quadrant, &u[quadrant], &v[quadrant]);
    }
    const uint32_t *argb = rgb->mapped;
    printf("%s: ARGB=%08x,%08x,%08x,%08x Y=%u,%u,%u,%u "
           "UV=(%u,%u),(%u,%u),(%u,%u),(%u,%u)\n",
           label, argb[(HEIGHT / 4) * (rgb->pitch / 4) + WIDTH / 4],
           argb[(HEIGHT / 4) * (rgb->pitch / 4) + WIDTH * 3 / 4],
           argb[(HEIGHT * 3 / 4) * (rgb->pitch / 4) + WIDTH / 4],
           argb[(HEIGHT * 3 / 4) * (rgb->pitch / 4) + WIDTH * 3 / 4], y[0],
           y[1], y[2], y[3], u[0], v[0], u[1], v[1], u[2], v[2], u[3], v[3]);
    (void)end_read_sync(rgb);
    (void)end_read_sync(dst);

    if (!verify_levels)
        return 0;
    if (output_gamut == G2D_BT709 && output_range == G2D_RANGE_LIMITED) {
        if (!in_range(y[0], 14, 18) || !in_range(y[1], 233, 237) ||
            !in_range(y[2], 55, 75) || !in_range(y[3], 20, 45))
            return 1;
        if (!(v[2] > 200 && u[2] < 130 && u[3] > 200 && v[3] < 150))
            return 1;
    } else if (output_range == G2D_RANGE_FULL) {
        if (!in_range(y[0], 0, 4) || !in_range(y[1], 251, 255))
            return 1;
    }
    return 0;
}

static void fill_rgb_pattern(struct buffer *buffer)
{
    uint32_t *pixels = buffer->mapped;
    const uint32_t colors[4] = {
        0xff000000,
        0xffffffff,
        0xffff0000,
        0xff0000ff,
    };
    for (unsigned quadrant = 0; quadrant < 4; ++quadrant) {
        const unsigned x0 = (quadrant & 1) * WIDTH / 2;
        const unsigned y0 = (quadrant >> 1) * HEIGHT / 2;
        for (unsigned row = 0; row < HEIGHT / 2; ++row) {
            for (unsigned column = 0; column < WIDTH / 2; ++column) {
                pixels[(y0 + row) * (buffer->pitch / 4) + x0 + column] =
                    colors[quadrant];
            }
        }
    }
}

static int run_rgb_to_yuv_case(int g2d, struct buffer *rgb,
                               struct buffer *dst, uint32_t gamut,
                               uint32_t range, const char *label,
                               int verify_levels)
{
    fill_rgb_pattern(rgb);
    memset(dst->mapped, 0, dst->size);
    if (write_sync(rgb) || write_sync(dst))
        return -1;
    if (blit(g2d, rgb, G2D_FORMAT_ARGB8888, gamut, G2D_RANGE_FULL, dst,
             G2D_FORMAT_NV12, gamut, range) != 0)
        return -1;
    if (read_sync(dst))
        return -1;
    uint8_t y[4];
    uint8_t u[4];
    uint8_t v[4];
    for (unsigned quadrant = 0; quadrant < 4; ++quadrant) {
        y[quadrant] = luma_at(dst, quadrant);
        uv_at(dst, quadrant, &u[quadrant], &v[quadrant]);
    }
    printf("%s: Y=%u,%u,%u,%u UV=(%u,%u),(%u,%u),(%u,%u),(%u,%u)\n",
           label, y[0], y[1], y[2], y[3], u[0], v[0], u[1], v[1], u[2],
           v[2], u[3], v[3]);
    (void)end_read_sync(dst);
    if (!verify_levels)
        return 0;
    if (range == G2D_RANGE_LIMITED) {
        return !(in_range(y[0], 14, 18) && in_range(y[1], 233, 237) &&
                 in_range(y[2], 79, 83) && in_range(y[3], 39, 43));
    }
    return !(in_range(y[0], 0, 4) && in_range(y[1], 251, 255) &&
             in_range(y[2], 74, 78) && in_range(y[3], 27, 31));
}

int main(void)
{
    struct buffer src = {.fd = -1, .mapped = MAP_FAILED};
    struct buffer rgb = {.fd = -1, .mapped = MAP_FAILED};
    struct buffer dst = {.fd = -1, .mapped = MAP_FAILED};
    if (alloc_nv12(&src) != 0 || alloc_rgb(&rgb) != 0 ||
        alloc_nv12(&dst) != 0) {
        fprintf(stderr, "DMA-BUF allocation failed: %s\n", strerror(errno));
        return 2;
    }
    fill_pattern(&src);
    if (write_sync(&src))
        return 2;

    const int g2d = open("/dev/g2d", O_RDWR | O_CLOEXEC);
    if (g2d < 0) {
        fprintf(stderr, "open /dev/g2d failed: %s\n", strerror(errno));
        return 2;
    }

    int failures = 0;
    int matrix_rc =
        run_case(g2d, &src, &rgb, &dst, G2D_BT601, G2D_RANGE_LIMITED,
                 G2D_RANGE_FULL, G2D_BT709, G2D_RANGE_LIMITED,
                 "bt601-limited-to-bt709-limited", 1);
    printf("bt601-limited-to-bt709-limited rc=%d\n", matrix_rc);
    failures += matrix_rc != 0;
    int range_rc =
        run_case(g2d, &src, &rgb, &dst, G2D_BT601, G2D_RANGE_LIMITED,
                 G2D_RANGE_FULL, G2D_BT601, G2D_RANGE_FULL,
                 "bt601-limited-to-bt601-full", 1);
    printf("bt601-limited-to-bt601-full rc=%d\n", range_rc);
    failures += range_rc != 0;
    (void)run_case(g2d, &src, &rgb, &dst, G2D_BT601, G2D_RANGE_LIMITED,
                   G2D_RANGE_LIMITED, G2D_BT601, G2D_RANGE_LIMITED,
                   "limited-rgb-limited-diagnostic", 0);
    (void)run_case(g2d, &src, &rgb, &dst, G2D_BT601, G2D_RANGE_LIMITED,
                   G2D_RANGE_LIMITED, G2D_BT601, G2D_RANGE_FULL,
                   "limited-rgb-full-diagnostic", 0);
    failures += run_case(g2d, &src, &rgb, &dst, G2D_BT709, G2D_RANGE_LIMITED,
                         G2D_RANGE_FULL, G2D_BT601, G2D_RANGE_LIMITED,
                         "bt709-limited-input-diagnostic", 0) != 0;
    failures += run_case(g2d, &src, &rgb, &dst, G2D_BT2020, G2D_RANGE_LIMITED,
                         G2D_RANGE_FULL, G2D_BT2020, G2D_RANGE_LIMITED,
                         "bt2020-kmd-diagnostic", 0) != 0;
    (void)run_rgb_to_yuv_case(g2d, &rgb, &dst, G2D_BT601,
                              G2D_RANGE_LIMITED,
                              "rgb-full-to-bt601-limited-diagnostic", 0);
    (void)run_rgb_to_yuv_case(g2d, &rgb, &dst, G2D_BT601, G2D_RANGE_FULL,
                              "rgb-full-to-bt601-full-diagnostic", 0);
    printf("summary failures=%d\n", failures);

    close(g2d);
    release_buffer(&src);
    release_buffer(&rgb);
    release_buffer(&dst);
    return failures == 0 ? 0 : 1;
}
