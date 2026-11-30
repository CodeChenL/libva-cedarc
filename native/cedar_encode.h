#ifndef CEDARC_ENCODE_H
#define CEDARC_ENCODE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

struct cc_encoder;

enum cc_encode_profile {
    CC_ENCODE_H264_BASELINE,
    CC_ENCODE_H264_MAIN,
    CC_ENCODE_H264_HIGH,
    CC_ENCODE_HEVC_MAIN,
    CC_ENCODE_JPEG_BASELINE,
    CC_ENCODE_H264_CONSTRAINED_BASELINE,
};

/* Experimental Baseline/CB/Main gate. The caller must supply an independent
 * strict H.264 verifier, using fresh decode state at open (then persistent
 * state across P frames). Return 0 only for one cleanly decoded picture of
 * the configured size; no concealment, delayed output, or profile rewrite.
 * Data is borrowed for this call; return negative errno on failure. */
typedef int (*cc_encode_h264_verify_fn)(void *opaque, const uint8_t *annex_b,
                                        size_t size, bool key_frame);

struct cc_encode_config {
    enum cc_encode_profile profile;
    uint32_t width, height, pitch;
    /* Video: CBR, progressive, GOP = 1 (I) or >1 (I/P), no B pictures.
     * fps is the numerator; fps_den = 0 means 1. Exact integer FPS only.
     * JPEG: video-only fields must be zero. */
    uint32_t fps, gop, bitrate;
    uint32_t fps_den;
    /* H.264 level_idc / HEVC general_level_idc; 0 selects level 4. */
    uint32_t level;
    /* CBR QP bounds (I and P) and initial QP; all zero selects defaults.
     * No fixed-QP, external CPB/HRD, or per-picture QP contract. */
    uint32_t qp_min, qp_max, qp_init;
    /* JPEG quality [1, 100]; zero for video. No external JPEG tables. */
    uint32_t jpeg_quality;
    cc_encode_h264_verify_fn verify_experimental_h264;
    void *verify_opaque;
};

struct cc_encode_input {
    /* One linear, uncompressed 8-bit NV12 DMA-BUF from the Linux default
     * CMA heap. Equal 32-byte-aligned pitch, 32-byte-aligned offsets, and
     * 32-row-aligned allocation height (may pad the coded height).
     * CMA-only is this adapter's conservative limit, not a VE limit:
     * the vendor mapping ABI does not expose the first DMA segment length.
     * The caller supplies an already accessible fd; there is no allocation,
     * permission change, or fallback to the system heap.
     * The buffer remains the caller's; no raw pixel mapping or copying. */
    int fd;
    uint32_t size, pitch, y_offset, uv_offset, width, height;
    int64_t pts;
    bool force_key;
};

struct cc_encode_packet {
    uint8_t *data;
    size_t size;
    int64_t pts;
    bool key_frame;
};

/* Conservative discovery gate: 1 for an implemented profile with apparent
 * effective read/write permissions on vendor VE2 and a supported CMA heap.
 * Does not open either device, test hardware, or discover external FDs.
 * A producer-supplied CMA fd can still pass validation without heap access.
 * Experimental H.264 Baseline/CB/Main are not discoverable via this API. */
int cc_encode_available(enum cc_encode_profile profile);

/* This validates the conservative software envelope, not board capabilities.
 * Experimental H.264 profiles additionally need a strict verifier at open.
 * Reference reconstruction stays inside CedarC and is not exportable. */
int cc_encode_validate_config(const struct cc_encode_config *config);
/* Validate config, input layout, exporter and actual DMA-BUF size only.
 * Returns 0 or negative errno. Does not wait on fences or map the input. */
int cc_encode_validate_input(const struct cc_encode_config *config,
                             const struct cc_encode_input *input);
int cc_encode_open(struct cc_encoder **out, const struct cc_encode_config *config);

/* Calls on one encoder must be serialized. The caller must make prior writes
 * visible to the device (including ending any DMA-BUF CPU write access), and
 * must not modify the input during this call. No reservation fence is added.
 * On success packet owns an Annex-B AU (SPS/PPS or VPS/SPS/PPS on key frames)
 * or a complete baseline JPEG. Pass an empty packet; release it with
 * cc_encode_packet_free(). Returns negative errno. ENOTSUP means the layout
 * or DMA path cannot be used; no copying fallback is attempted. EAGAIN means
 * a producer fence has not signalled. After a queued-frame error, close and
 * reopen the encoder before encoding further frames. */
int cc_encode_submit(struct cc_encoder *enc, const struct cc_encode_input *input,
                     struct cc_encode_packet *packet);
void cc_encode_close(struct cc_encoder *enc);
void cc_encode_packet_free(struct cc_encode_packet *packet);

#endif
