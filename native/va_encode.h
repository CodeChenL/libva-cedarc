#ifndef CEDARC_VA_ENCODE_H
#define CEDARC_VA_ENCODE_H

#include <va/va.h>

#include "cedar_encode.h"

struct cc_va_enc;

struct cc_va_enc_request {
    struct cc_encode_config config;
    struct cc_encode_input input; /* caller supplies fd, size and plane offsets */
    VASurfaceID input_surface, reconstructed_surface, reference_surface;
    VABufferID coded_buf;
};

/* All functions are context-local and serialized by the caller. */
VAStatus cc_va_enc_create(struct cc_va_enc **out, VAProfile profile,
                          VAEntrypoint entrypoint, unsigned rc_mode,
                          unsigned packed_headers, unsigned width, unsigned height);
void cc_va_enc_destroy(struct cc_va_enc *enc);
/* Optional Baseline/CB/Main diagnostic. The caller owns the strict decoder
 * and resets its state before each cc_encode_open.
 * Cedar calls it for every AU, before the VA syntax check and publication. */
VAStatus cc_va_enc_set_h264_verifier(struct cc_va_enc *enc,
                                     cc_encode_h264_verify_fn verify, void *opaque);
VAStatus cc_va_enc_begin(struct cc_va_enc *enc, VASurfaceID input);
VAStatus cc_va_enc_buffer_layout(VAProfile profile, VABufferType type,
                                 unsigned size, unsigned count);
VAStatus cc_va_enc_add(struct cc_va_enc *enc, VABufferType type,
                       unsigned size, unsigned count, const void *data);
/* A successful finish produces borrowed VA IDs, not a reference on any object.
 * Before submitting, check ownership, NV12 geometry and availability of input,
 * reconstruction, reference and coded buffer. Reconstruction/reference ID
 * names Cedar's private reconstruction; it does not contain reconstructed pixels.
 * Follow finish with validate_packet and commit; only commit true for a
 * validated AU. Commit without successful validation discards reference state.
 * On backend submit failure close/reset backend; no P may follow without an IDR.
 * A rejected finish consumes the submission without touching previous state.
 */
VAStatus cc_va_enc_finish(struct cc_va_enc *enc, unsigned pitch,
                          struct cc_va_enc_request *request);
/* Internal frontend entry used after BeginPicture binds a visible input.
 * This lets a 1920x1088 HEVC context encode a 1920x1080 completed upload. */
VAStatus cc_va_enc_finish_geometry(struct cc_va_enc *enc, unsigned pitch,
                                   unsigned input_width, unsigned input_height,
                                   struct cc_va_enc_request *request);
/* Mandatory after Cedar submit and before coded_publish / commit(true).
 * Verifies native Annex-B profile, parameter sets and I/P picture type, or
 * JPEG tables and component layout. Nothing is rewritten. On failure discard
 * the packet, close the encoder, and commit(false) to require a fresh IDR.
 * The syntax check is NOT an independent entropy decoder. */
VAStatus cc_va_enc_validate_packet(struct cc_va_enc *enc,
                                   const struct cc_encode_packet *packet);
void cc_va_enc_commit(struct cc_va_enc *enc, bool success);
void cc_va_enc_forget_surface(struct cc_va_enc *enc, VASurfaceID surface);
void cc_va_enc_abort(struct cc_va_enc *enc);

/* Buffer storage (data and capacity) is caller-owned and must outlive mapping. */
struct cc_va_enc_coded {
    VACodedBufferSegment segment;
    bool ready, mapped;
};

VAStatus cc_va_enc_coded_reset(struct cc_va_enc_coded *coded);
VAStatus cc_va_enc_coded_publish(struct cc_va_enc_coded *coded,
                                 void *data, size_t capacity,
                                 const struct cc_encode_packet *packet);
VAStatus cc_va_enc_coded_map(struct cc_va_enc_coded *coded, void **ptr);
VAStatus cc_va_enc_coded_unmap(struct cc_va_enc_coded *coded);

#endif
