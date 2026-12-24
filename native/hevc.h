#ifndef CEDARC_HEVC_H
#define CEDARC_HEVC_H

#include <stddef.h>
#include <stdint.h>
#include <va/va.h>

struct cc_hevc_slice {
    VASliceParameterBufferHEVC param;
    /* Borrowed, complete original EBSP NAL (two-byte NAL header included).
     * The caller has already applied slice_data_offset/size; no start code. */
    const uint8_t *data;
    size_t size;
};

/* Package base-profile long-format VA data as one Annex B access unit.
 * Supported subset: single-layer, one temporal layer, 4:2:0 Main/Main10,
 * IDR and forward-decoded I/P TRAIL pictures, explicit non-predicted slice RPS
 * with only negative POC deltas, independent slices, optional WPP.
 * The original slices are copied unmodified. VPS/SPS/PPS do not retain crop,
 * VUI or timing (not supplied by VA). Caller must establish coded picture and
 * output layout, submit in decode order, and handle stream resets/discontinuity.
 *
 * `iq` supplies the effective raster-order matrices when scaling lists are
 * enabled; otherwise it is optional and not used.
 * Returns 0 and sets a malloc-owned *out on success. Otherwise clears both
 * outputs and returns a negative errno: -ENOTSUP for unsupported syntax,
 * -EINVAL for inconsistent or invalid input, or -ENOMEM/-E2BIG. No output
 * may be sent to the decoder after failure.
 */
int cc_hevc_au(VAProfile profile, const VAPictureParameterBufferHEVC *pic,
               const VAIQMatrixBufferHEVC *iq,
               const struct cc_hevc_slice *slices, size_t nslices,
               uint8_t **out, size_t *out_size);

/* Private UHD Main10 I/P only: the same EBSP NALs with be32 lengths. */
int cc_hevc_au_length4(VAProfile profile, const VAPictureParameterBufferHEVC *pic,
                       const VAIQMatrixBufferHEVC *iq, const struct cc_hevc_slice *slices,
                       size_t nslices, uint8_t **out, size_t *out_size);

/* Validate a complete UHD Main8 or Main10 P AU with a single last slice and
 * publish only [framed headers][be32 slice size]. The caller must synchronously
 * submit the malloc-owned prefix followed by the original borrowed slice span. */
int cc_hevc_au_length4_p_prefix(VAProfile profile, const VAPictureParameterBufferHEVC *pic,
                                const VAIQMatrixBufferHEVC *iq, const struct cc_hevc_slice *slice,
                                uint8_t **out, size_t *out_size);

/* Same contract, for progressive Main (8-bit) with exactly one slice per
 * picture. Also accepts unweighted B TRAIL slices and positive deltas in
 * explicit non-predicted slice RPS. Use this entry point for every picture
 * in the stream from IDR onward, including I/P. Reconstructed VPS/SPS use
 * the VA DPB bound for output reordering (may add output latency).
 * This validates each AU, not stream history or actual surface contents. */
int cc_hevc_au_reordered(VAProfile profile, const VAPictureParameterBufferHEVC *pic,
                         const VAIQMatrixBufferHEVC *iq,
                         const struct cc_hevc_slice *slices, size_t nslices,
                         uint8_t **out, size_t *out_size);

#endif
