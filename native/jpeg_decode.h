#ifndef CEDARC_JPEG_DECODE_H
#define CEDARC_JPEG_DECODE_H

#include <stddef.h>
#include <stdint.h>
#include <va/va_dec_jpeg.h>

struct cc_jpeg_slice {
    VASliceParameterBufferJPEGBaseline param;
    /* Complete, byte-stuffed entropy-coded scan, after applying VA
     * slice_data_offset/size. RST markers included, no SOS header.
     * The final scan may include the original EOI and zero packet padding. */
    const uint8_t *data;
    size_t size;
};

/* Reconstruct one standalone SOF0 image (8-bit grayscale or YCbCr).
 * Each component appears in exactly one complete scan, starting at (0, 0).
 * Pass the effective tables for all scans; table redefinitions between scans
 * are outside this interface. Callers handling incremental VA table loads
 * must accumulate effective tables and reject conflicting definitions.
 * The image has no APP/COM metadata; crop, rotation and RGB are unsupported.
 *
 * Success: malloc-owned *out. Failure: negative errno and cleared outputs.
 * -ENOTSUP denotes unsupported syntax, -EINVAL invalid input. No software
 * decoding, and no input or output state is retained.
 */
int cc_jpeg_au(const VAPictureParameterBufferJPEGBaseline *pic,
               const VAIQMatrixBufferJPEGBaseline *iq,
               const VAHuffmanTableBufferJPEGBaseline *huff,
               const struct cc_jpeg_slice *slices, size_t nslices,
               uint8_t **out, size_t *out_size);

#endif
