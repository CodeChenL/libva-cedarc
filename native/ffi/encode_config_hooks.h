#ifndef CC_RUST_ENCODE_CONFIG_HOOKS_H
#define CC_RUST_ENCODE_CONFIG_HOOKS_H

#include <errno.h>
#include <stdint.h>

/* Private C/Rust ABI (encode_config.rs): scalar snapshots, not copies of the
 * public cc_encode_config/cc_encode_input ABI. No pointers, bool or C enums
 * inside these structs. The config's profile uses the verified C enum values. */
struct cc_rs_encode_config_view {
    uint32_t profile, width, height, pitch, fps, fps_den, gop, bitrate;
    uint32_t level, qp_min, qp_max, qp_init;
    uint32_t hevc_loop_filter_across_slices, jpeg_quality;
    uint32_t has_verifier_state;
};

struct cc_rs_encode_layout_view {
    uint32_t width, height, pitch;
    uint32_t input_width, input_height, input_pitch, size, y_offset, uv_offset;
};

_Static_assert(sizeof(struct cc_rs_encode_config_view) == 60, "encode config view ABI");
_Static_assert(sizeof(struct cc_rs_encode_layout_view) == 36, "encode layout view ABI");
_Static_assert(EINVAL == 22 && ENOTSUP == 95, "Linux errno ABI");

int cc_rs_encode_validate_config(const struct cc_rs_encode_config_view *view);
int cc_rs_encode_input_layout(const struct cc_rs_encode_layout_view *view, uint64_t *end);
int cc_rs_encode_input_size(int64_t actual, uint32_t declared);

#endif
