#ifndef CEDARC_MPEG_DECODE_H
#define CEDARC_MPEG_DECODE_H

#include <stddef.h>
#include <stdint.h>
#include <va/va.h>

struct cc_mpeg2_slice {
    VASliceParameterBufferMPEG2 param;
    /* Complete original slice including 00 00 01 xx and original slice
     * header. The caller already applied VA slice_data_offset/size.
     * On the last span only, a terminal sequence_end_code and optional
     * trailing zero bytes are accepted and omitted from the output AU. */
    const uint8_t *data;
    size_t size;
};

/* Reconstruct one progressive 4:2:0 MPEG-2 Simple/Main I or P picture.
 * Each I starts a new sequence header/closed GOP with temporal_reference=0.
 * For following P frames, temporal_reference is the consecutive frame
 * number 1..1023 in that GOP. The caller must maintain the sequence across
 * AUs in decode order, validate constant geometry/profile within the GOP,
 * and ensure each P refers to the previous output reference surface.
 * The caller also guarantees MPEG-2 (not MPEG-1) and 4:2:0 from VA config.
 *
 * Pass effective matrices (all four loads set); 4:2:0 chroma matrices
 * must equal the corresponding luma matrices. Fields, B/repeat pictures,
 * and partial slices are unsupported. AU timing, aspect, VBV and GOP
 * metadata are synthetic, not for preserving original stream metadata.
 *
 * Success: malloc-owned *out. Failure: negative errno and cleared outputs.
 * -ENOTSUP denotes unsupported syntax, -EINVAL invalid input. No software
 * decoding, and no input or output state is retained.
 */
int cc_mpeg2_au(VAProfile profile, unsigned temporal_reference,
                 const VAPictureParameterBufferMPEG2 *pic,
                 const VAIQMatrixBufferMPEG2 *iq,
                 const struct cc_mpeg2_slice *slices, size_t nslices,
                 uint8_t **out, size_t *out_size);

/* One MPEG-2 Main stream. Initialize to {0}; fields are private to the
 * packer. The IDs are compared but not retained as VA surface references. */
struct cc_mpeg2_gop {
    unsigned width, height;
    VASurfaceID past, future;
    unsigned future_display, next_display;
};

/* Main 4:2:0 progressive I/P/B; same slice, IQ and allocation contract as
 * cc_mpeg2_au. Submit in decode order, with the current VA target surface.
 * The caller supplies a reliable zero-based, contiguous *display* position
 * in a closed GOP (e.g. from presentation metadata or the source header).
 * This is used as temporal_reference; it is not present in VA buffers.
 *
 * I starts the GOP at 0. P advances the future anchor and references the
 * previous anchor. Any gap between the anchors is filled, in order, by B
 * pictures referencing both via their VA surface IDs. No unresolved gap
 * may cross another anchor or GOP boundary. No fields, repeats, B pictures
 * with external/missing references, or wrap within a GOP.
 *
 * Only successful packaging updates the state. After failed downstream
 * submission, discard/reset the GOP and resume at a new independent I.
 * Caller manages actual decoder references and display scheduling.
 */
int cc_mpeg2_gop_au(struct cc_mpeg2_gop *gop, VASurfaceID target,
                    unsigned display_index,
                    const VAPictureParameterBufferMPEG2 *pic,
                    const VAIQMatrixBufferMPEG2 *iq,
                    const struct cc_mpeg2_slice *slices, size_t nslices,
                    uint8_t **out, size_t *out_size);

/* At end of stream, verify that no B positions are still outstanding.
 * Returns 0 for an empty or complete GOP, otherwise -EINVAL. */
int cc_mpeg2_gop_finish(const struct cc_mpeg2_gop *gop);

#endif
