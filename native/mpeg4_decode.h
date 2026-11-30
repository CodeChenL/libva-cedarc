#ifndef CEDARC_MPEG4_DECODE_H
#define CEDARC_MPEG4_DECODE_H

#include <stddef.h>
#include <stdint.h>
#include <va/va.h>

struct cc_mpeg4_slice {
    VASliceParameterBufferMPEG4 param;
    /* After applying VA offset/size: starts at the byte containing the first
     * macroblock bit; macroblock_offset is 0..7 within that byte. Ends at the
     * VOP's byte alignment stuffing. No following start codes or padding. */
    const uint8_t *data;
    size_t size;
};

/* Zero-initialize one per stream. Fields are private to the packer; only
 * successful packing updates the state. No VA reference ownership is taken. */
struct cc_mpeg4_stream {
    unsigned width, height, tick;
    VASurfaceID reference;
};

/* Package one coded MPEG-4 Part 2 VOP (not H.263). Requires the same limited
 * version-1 VOL syntax for both profiles: rectangular progressive 8-bit
 * 4:2:0, I/P in decode order, one complete packet, no resync/partition,
 * H.263-style quantization.
 * Macroblock syntax, including INTER4V, is unchanged. Simple accepts sizes
 * up to 352x288 plus exactly 1920x1080; Advanced Simple accepts only 1920x1080.
 * This does not imply level conformance.
 * The target is the current VA render surface; each P must name the previous
 * I/P as forward reference. Dimensions are fixed until reset. The caller
 * keeps actual references alive and resets after failed decoder submission.
 *
 * The first I carries VOS/VO/VOL. Timing and aspect are synthetic; the
 * original VOP clock isn't required for single-reference I/P reconstruction.
 * No software decoding or input span retention. No profile advertisement is
 * implied. Success returns malloc-owned *out; failure clears both outputs
 * and returns negative errno (-ENOTSUP for unsupported syntax).
 */
int cc_mpeg4_au(struct cc_mpeg4_stream *stream, VAProfile profile,
                VASurfaceID target, const VAPictureParameterBufferMPEG4 *pic,
                const struct cc_mpeg4_slice *slice, uint8_t **out,
                size_t *out_size);

#endif
