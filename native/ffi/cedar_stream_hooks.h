#ifndef CEDARC_RUST_STREAM_HOOKS_H
#define CEDARC_RUST_STREAM_HOOKS_H

#include <stddef.h>
#include <stdint.h>

struct cc_backing;

struct cc_sbm_span {
    uint8_t *data;
    int size;
};

/* The SDK objects stay in the C adapter. Request returns two borrowed,
 * nonoverlapping writable spans, valid until the single synchronous submit.
 * The source prefix/payload/suffix do not alias either destination span. */
typedef int (*cc_sbm_request)(void *, int, struct cc_sbm_span *, struct cc_sbm_span *);
typedef int (*cc_sbm_submit)(void *, uint8_t *, int, int64_t);

int cc_rust_queue_au(void *opaque, const uint8_t *prefix, size_t prefix_len,
                     const uint8_t *data, size_t len,
                     const uint8_t *suffix, size_t suffix_len, int64_t token,
                     cc_sbm_request request, cc_sbm_submit submit);

/* Compute the checked NV12 plane end. The caller still checks the DMA-BUF
 * identity and actual allocation length, and owns all device mappings. */
int cc_rust_stream_backing(const struct cc_backing *backing, uint32_t width,
                           uint32_t height, uint32_t *plane_end);

/* Projections made by C at the appropriate SDK lifecycle stage, not copies
 * of VideoPicture. The addresses are used for arithmetic only. */
struct cc_picture_crop {
    int left, top, right, bottom;
    int progressive, frame_error;
};

struct cc_picture_planes {
    uintptr_t y, uv;
    int pitch, rows;
    int linear_nv12, progressive;
};

struct cc_picture_extent {
    uintptr_t last_byte;
    uint32_t uv_offset, plane_end;
};

int cc_rust_picture_complete(const struct cc_picture_crop *crop,
                              uint32_t width, uint32_t height);
int cc_rust_legacy_picture(const struct cc_picture_crop *crop,
                            const struct cc_picture_planes *planes,
                            uint32_t width, uint32_t height, int padded_width,
                            int declared_size, struct cc_picture_extent *extent);
int cc_rust_legacy_fd_size(int64_t fd_size, uint32_t plane_end, int declared_size);
int cc_rust_bind_picture(const struct cc_picture_planes *planes,
                          const struct cc_backing *backing, uint64_t phy_y, uint64_t phy_uv);
int cc_rust_iova_span(uint32_t iommu, uint32_t phys_offset, uint32_t plane_end);

#endif
