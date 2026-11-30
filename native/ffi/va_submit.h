#ifndef CEDARC_VA_SUBMIT_H
#define CEDARC_VA_SUBMIT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Private driver projections, never aliases for a VA struct. Callbacks only
 * borrow objects during a call and run under the same driver lock as C. */
struct cc_rs_submit_group {
    size_t first, count;
    const uint8_t *data;
    size_t bytes;
};

struct cc_rs_submit_slice {
    size_t offset, bytes;
    bool complete;
    const uint8_t **data_out;
    size_t *size_out;
};

typedef void (*cc_rs_submit_group_at)(void *, size_t, struct cc_rs_submit_group *);
typedef bool (*cc_rs_submit_slice_at)(void *, size_t, struct cc_rs_submit_slice *);

bool cc_rs_submit_slices(void *ctx, size_t nslices, size_t ngroups,
                          cc_rs_submit_group_at group_at, cc_rs_submit_slice_at slice_at);

struct cc_rs_submit_vpx_layout {
    size_t nslices, nparams, ndata;
    uint32_t width, height, expected_width, expected_height;
    bool picture, iq, probability, no_out_of_loop;
};

bool cc_rs_submit_vpx_layout(const struct cc_rs_submit_vpx_layout *layout, bool vp8);

struct cc_rs_submit_ref {
    int64_t generation;
    bool is_target, bound, decoded, has_backing;
};
typedef bool (*cc_rs_submit_lookup)(const void *, uint32_t, struct cc_rs_submit_ref *);

struct cc_rs_submit_vp8_slots {
    int64_t generation;
    uint32_t last, golden, alt;
};

struct cc_rs_submit_vp8_update {
    uint8_t refresh_last, refresh_golden, refresh_alt, copy_to_golden, copy_to_alt;
};

bool cc_rs_submit_vp8_refs(const void *ctx, bool key, const struct cc_rs_submit_vp8_slots *slots,
                            uint32_t last, uint32_t golden, uint32_t alt, cc_rs_submit_lookup lookup);
void cc_rs_submit_vp8_commit(struct cc_rs_submit_vp8_slots *slots,
                             const struct cc_rs_submit_vp8_update *update, bool key,
                             uint32_t target, int64_t token);
bool cc_rs_submit_vp9_refs(const void *ctx, bool key, uint8_t prefix_size, int64_t generation,
                            const uint32_t *ids, size_t count, uint32_t invalid,
                            cc_rs_submit_lookup lookup);

#endif
