#ifndef CEDARC_H263_DECODE_H
#define CEDARC_H263_DECODE_H

#include <stddef.h>
#include <stdint.h>
#include <va/va.h>

struct cc_h263_slice {
    VASliceParameterBufferMPEG4 param;
    const uint8_t *data; /* The caller already applied VA byte offset/size. */
    size_t size;
};

/* Pack standard short-header I/P (QCIF/CIF, 8-bit 4:2:0), not MPEG-4 VOP.
 * Require the actual first seven bytes from the source PSC as side data:
 * VA alone cannot establish that UMV and other optional tools were off.
 * The prefix and the span must be from the same single valid source picture.
 * One complete FFmpeg-style span starts at byte six (MB bit offset two) and
 * includes everything through the end of this picture, including any GOBs.
 * PLUSPTYPE, optional coding annexes, CPM and PEI are not supported.
 *
 * The caller supplies TR in 30000/1001 Hz ticks modulo 256; keep the source TR
 * to retain its cadence. The packer does not validate stream timing or level.
 * For P, previous_reference must be the previous decoded output surface of
 * this stream and match the VA forward reference. Caller maintains geometry,
 * decoder/reference state and I/P continuity across submissions.
 *
 * Success returns malloc-owned *out. Failure clears outputs and returns a
 * negative errno. No decoding or hardware state is performed here.
 */
int cc_h263_au(uint8_t temporal_reference, VASurfaceID previous_reference,
               const uint8_t *source_header, size_t source_header_size,
               const VAPictureParameterBufferMPEG4 *pic,
               const struct cc_h263_slice *slices, size_t nslices,
               uint8_t **out, size_t *out_size);

#endif
