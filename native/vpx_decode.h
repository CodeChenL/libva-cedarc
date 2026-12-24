#ifndef CEDARC_VPX_DECODE_H
#define CEDARC_VPX_DECODE_H

#include <stddef.h>
#include <stdint.h>
#include <va/va.h>
#include <va/va_dec_vp8.h>
#include <va/va_dec_vp9.h>

struct cc_vp8_ref_update {
    uint8_t refresh_last, refresh_golden, refresh_alt;
    /* 0: retain, 1: copy LAST, 2: copy the other GOLDEN/ALT slot. */
    uint8_t copy_to_golden, copy_to_alt;
};

struct cc_vpx_frame {
    const uint8_t *data; /* borrowed; valid only while the VA payload is live */
    size_t size;        /* bytes at data, excluding prefix */
    uint8_t prefix[10]; /* only present for stripped VP8 */
    uint8_t prefix_size;
    uint8_t key_frame, show_frame;
    struct cc_vp8_ref_update vp8_refs; /* keyframes refresh all three slots */
};

/* Information absent from VA's stripped VP8 payload and picture parameters.
 * Obtain it from the original packet or an equivalent caller guarantee. */
struct cc_vp8_tag {
    uint8_t show_frame;
    uint8_t horizontal_scale, vertical_scale; /* 0..3, key frames only */
};

/* Translate a single VA_SLICE_DATA_FLAG_ALL slice. Payload is the entire
 * VASliceDataBuffer; the slice's offset/size select its span. For VP8, pass
 * stripped_tag for the FFmpeg/VA layout (span starts at the control partition).
 * Otherwise the selected span must start at the original VP8 frame tag.
 * In both layouts macroblock_offset is relative to the control partition.
 *
 * The coded frame is prefix[0..prefix_size) followed by data[0..size).
 * No allocations or payload copies; a caller needing a contiguous frame
 * writes those spans directly into its final destination.
 *
 * VP9 accepts only a complete individual frame, Profile 0 (8-bit) or
 * Profile 2 (10-bit), both 4:2:0. Split superframes before calling. Show-
 * existing-frame is a display operation, not a coded frame. Inherited
 * dimensions/format and reference-surface ownership must be checked by
 * the caller against its DPB; VA provides only the current picture size
 * and reference IDs. This checks framing, header fields, and reference
 * selectors, not the validity of the entropy-coded data. Stateful
 * probabilities and quantization are left to the decoder.
 *
 * Returns 0, -EINVAL for inconsistent/malformed input, or -ENOTSUP for
 * unsupported input. Out is cleared on failure. This is a bitstream
 * adapter only; success doesn't imply any output format or device support.
 */
int cc_vp8_frame(const VAPictureParameterBufferVP8 *pic,
                 const VASliceParameterBufferVP8 *slice,
                 const uint8_t *payload, size_t payload_size,
                 const struct cc_vp8_tag *stripped_tag, struct cc_vpx_frame *out);

/* VA VLD decode-surface input. When the buffer contains the entire AU,
 * slice_data_size counts that AU and slice_data_offset locates the control
 * partition. The original tag and visibility are preserved.
 *
 * When the selected span starts at the control partition (FFmpeg VA
 * SliceData), reconstruct the tag with show_frame=1 and no scaling.
 *
 * Submit every coded frame, including hidden references, in decode order.
 * Call only if the VA client explicitly selects the reconstruction surface,
 * and the backend can identify completion on that surface independently of
 * its output queue. Recycle queued pictures, including newly queued hidden
 * pictures, without presenting, scaling, or releasing active references.
 * For stripped input, out->show_frame describes the synthetic tag.
 */
int cc_vp8_frame_normalize(const VAPictureParameterBufferVP8 *pic,
                           const VASliceParameterBufferVP8 *slice,
                           const uint8_t *payload, size_t payload_size,
                           struct cc_vpx_frame *out);

int cc_vp9_frame(VAProfile profile, const VADecPictureParameterBufferVP9 *pic,
                 const VASliceParameterBufferVP9 *slice,
                 const uint8_t *payload, size_t payload_size,
                 struct cc_vpx_frame *out);

#endif
