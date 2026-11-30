#ifndef CEDARC_BRIDGE_H
#define CEDARC_BRIDGE_H

#include <stddef.h>
#include <stdint.h>
#include <va/va.h>

/* data/size is the validated NAL span AFTER applying the VA byte offset/size;
 * cc_h264_au must not apply slice_data_offset again. Borrowed until return. */
struct cc_slice {
    VASliceParameterBufferH264 param;
    const uint8_t *data;
    size_t size;
};
/* On success *out is malloc-owned, a complete Annex B access unit with headers. */
int cc_h264_au(const VAPictureParameterBufferH264 *pic,
               const VAIQMatrixBufferH264 *iq,
               const struct cc_slice *slices, size_t nslices,
               uint8_t **out, size_t *out_size);

struct cc_decoder;
struct cc_frame {
    void *picture;                 /* Cedar-owned; drop before closing decoder */
    int fd;                        /* borrowed, dup for export */
    uint32_t size, pitch, uv_offset;
    uint32_t width, height;        /* VA surface size, excluding allocator padding */
};
int cc_open(struct cc_decoder **out, unsigned width, unsigned height);
int cc_decode(struct cc_decoder *d, const uint8_t *au, size_t size,
              int64_t token, struct cc_frame *out);
void cc_release(struct cc_decoder *d, struct cc_frame *frame);
void cc_close(struct cc_decoder *d);

#endif
