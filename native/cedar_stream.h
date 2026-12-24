#ifndef CEDARC_STREAM_H
#define CEDARC_STREAM_H

#include <stddef.h>
#include <stdint.h>

struct cc_decoder;
/* QCIF-only fallback outside the Rust capability build. */
enum { CC_MPEG4_WIDTH = 176, CC_MPEG4_HEIGHT = 144 };
#ifdef CC_RUST_CAPS
_Bool cc_rs_mpeg4_decode_size(uint32_t width, uint32_t height);
_Bool cc_rs_mpeg4_target_size(uint32_t width, uint32_t height,
                             uint32_t surface_width, uint32_t surface_height);
#endif
enum { CC_VP9_P2_WIDTH = 3840, CC_VP9_P2_HEIGHT = 2160, CC_VP9_P2_ROWS = 2176 };
enum {
    CC_VP9_P2_UV = CC_VP9_P2_WIDTH * CC_VP9_P2_ROWS,
    CC_VP9_P2_LOWER_OFFSET = CC_VP9_P2_UV * 3 / 2,
    CC_VP9_P2_LOWER_STRIDE = CC_VP9_P2_WIDTH / 4,
    CC_VP9_P2_LOWER_SIZE = CC_VP9_P2_LOWER_STRIDE * CC_VP9_P2_HEIGHT * 3 / 2,
    CC_VP9_P2_SPLIT_END = CC_VP9_P2_LOWER_OFFSET + CC_VP9_P2_LOWER_SIZE,
    /* Also reserve the lower-plane pitch through the aligned storage rows. */
    CC_VP9_P2_RESERVE = CC_VP9_P2_LOWER_OFFSET + CC_VP9_P2_LOWER_STRIDE * CC_VP9_P2_ROWS * 3 / 2,
};

struct cc_backing {
    int fd;
    uint32_t size, pitch, uv_offset, width, height;
};

/* Legacy H.264 stream entry. HEVC uses the profile-specific entries below. */
int cc_stream_open(struct cc_decoder **out, unsigned w, unsigned h, int hevc);
int cc_stream_open_vp9_p2(struct cc_decoder **out, unsigned w, unsigned h);
/* Verified 3840x2160 Main 8-bit I/P subset, using the isolated HEVC runtime. */
int cc_stream_open_hevc_main8(struct cc_decoder **out, unsigned w, unsigned h);
int cc_stream_can_open_hevc_main8(void);
int cc_stream_open_hevc_main10(struct cc_decoder **out, unsigned w, unsigned h);
int cc_stream_can_open_hevc_main10(void);
/* Main10 I/P framing is selected once at stream open. */
int cc_stream_hevc_length4(const struct cc_decoder *d);

/* Submit one complete, progressive 8-bit 4:2:0 picture in decode order:
 * H.264 Annex B AU, baseline JPEG interchange image, MPEG-2 Simple I
 * picture with sequence header, single-packet MPEG-4 Simple I/P (no resync,
 * packaged by cc_mpeg4_au), one validated raw VP9 Profile 0 frame, or one
 * validated UHD Main8 Annex B AU (the backend appends the SBM tail AUD).
 * 0 means the given NV12 object was decoded to. HEVC additionally requires
 * a unique display return of that same completed picture. The caller retains
 * ownership of fd; the decoder keeps its own reference while using it in the
 * DPB. Calls must be serialized. */
int cc_stream_submit(struct cc_decoder *d, const uint8_t *au, size_t len,
                     int64_t token, struct cc_backing *target);
/* The I/P packer has validated an independent Main10 IDR_N_LP with no VA refs. */
int cc_stream_submit_hevc_idr(struct cc_decoder *d, const uint8_t *au, size_t len,
                              int64_t token, struct cc_backing *target);
/* The caller already validated a complete UHD length4 Main8 or Main10 P AU
 * with a single last slice. Both spans are borrowed through this call. */
int cc_stream_submit_hevc_length4_p(struct cc_decoder *d, const uint8_t *prefix, size_t prefix_len,
                                   const uint8_t *data, size_t len, int64_t token,
                                   struct cc_backing *target);
/* Borrow prefix and data until return. A nonempty prefix is a synthesized
 * VP8 frame tag (3 or 10 bytes); zero prefix is the contiguous path. Both
 * are written directly to the SBM, with one logical submit even at wrap. */
int cc_stream_submit_spans(struct cc_decoder *d, const uint8_t *prefix, size_t prefix_len,
                           const uint8_t *data, size_t len, int64_t token,
                           struct cc_backing *target);
void cc_stream_close(struct cc_decoder *d);
/* Drop only unbound cached P2 mappings on a failed VA submission. */
void cc_stream_discard_vp9_idle(struct cc_decoder *d);
/* Private I/P A/B: failed VA submissions evict only detached mappings. */
void cc_stream_discard_hevc_ip_idle(struct cc_decoder *d);

#endif
