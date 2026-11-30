#ifndef CEDARC_STREAM_CODEC_H
#define CEDARC_STREAM_CODEC_H

#include "fbm_hook.h"

/* Bridge-local IDs: not VAProfile values or Cedar SDK codec numbers. */
enum cc_codec_id {
    CC_CODEC_H264, CC_CODEC_H265, CC_CODEC_MPEG2, CC_CODEC_JPEG,
    CC_CODEC_VP8, CC_CODEC_VP9, CC_CODEC_MPEG4, CC_CODEC_H263,
    CC_CODEC_COUNT
};

enum cc_stream_codec_status {
    CC_STREAM_CODEC_H264_ANCHOR, /* existing H264 private anchor contract */
    CC_STREAM_CODEC_CANDIDATE,  /* loadable for QA; not a VA capability claim */
    CC_STREAM_CODEC_ID_ONLY,    /* registration ID observed; do not load */
};

enum cc_stream_fbm_output {
    CC_STREAM_FBM_SINGLE_PATH,      /* existing single-surface H264 configuration */
    CC_STREAM_FBM_SECONDARY_EXISTS, /* secondary branch known in this SDK */
    CC_STREAM_FBM_OUTPUT_UNKNOWN,
};

struct cc_stream_codec_caps {
    const char *name;             /* anchor filename suffix */
    const char *plugin;           /* exact vendor SONAME */
    enum EVIDEOCODECFORMAT cedar_format;
    enum cc_stream_codec_status status;
    enum cc_stream_fbm_output fbm_output;
    /* The SDK plugin imports FBM Request/Return and VE. This does not establish
     * that a given stream uses those calls, or which device backs VE. */
    const char *device_note;
};

struct cc_stream_codec_api {
    const struct cc_stream_codec_caps *caps;
    __typeof__(&CreateVideoDecoder) create;
    __typeof__(&InitializeVideoDecoder) init;
    __typeof__(&DestroyVideoDecoder) destroy;
    __typeof__(&ResetVideoDecoder) reset;
    __typeof__(&RequestVideoStreamBuffer) request;
    __typeof__(&SubmitVideoStreamData) submit;
    __typeof__(&DecodeVideoStream) decode;
    __typeof__(&RequestPicture) get_picture;
    __typeof__(&ReturnPicture) put_picture;
    __typeof__(&cc_fbm_scope) scope;
};

const struct cc_stream_codec_caps *cc_stream_codec_caps(enum cc_codec_id codec);

/* Resolve the single-codec libcedarc_va_fbm-<name>.so next to the driver,
 * or from the explicit absolute CC_CEDAR_STREAM_LIBDIR. H264 can use the original
 * unsuffixed anchor when the suffixed file is absent. API lives for the
 * process lifetime. 0 on success; negative errno and NULL *out on failure.
 * HEVC has no system fallback; see hevc_matched_runtime_ready().
 * MPEG4 is a Simple I/P candidate; the shared plugin also registers other
 * SDK IDs, but CC_CODEC_H263 deliberately has no loader lane.
 * Library binding is not evidence that a frame was decoded into a surface. */
int cc_stream_codec_load(enum cc_codec_id codec, const struct cc_stream_codec_api **out);
/* Verify the base namespace before the legacy path opens a decoder. */
int cc_legacy_decode_abi_ready(void);

/* 1 only when the explicitly selected HEVC SDK closure and private anchor pass
 * verification and registration; 0 otherwise. Does not open the VE or
 * indicate decode capability. Build the `libcedarc_va_fbm-h265-matched.so` Make target
 * and set CC_CEDAR_HEVC_RUNTIME_DIR to the same trusted, unchanged, flat SDK
 * lib directory (regular files only; no libc/loader overrides), or use the
 * packaged link directory. Never change these directories with consumers running.
 * Rollback: stop consumers, unset CC_CEDAR_HEVC_RUNTIME_DIR, start again. */
int hevc_matched_runtime_ready(void);
int cc_stream_vp9_p2_runtime_ready(void);

struct cc_decoder;
/* Implemented by the Cedar stream owner, not the loader. */
int cc_stream_open_codec(struct cc_decoder **out, unsigned w, unsigned h, enum cc_codec_id codec);

/* In one serialized AU window:
 *   cc_stream_fbm_probe_init(&probe, &callbacks);
 *   api->scope(&probe.scope);
 *   ... submit and DecodeVideoStream ...
 *   cc_stream_fbm_probe_complete(&probe, result, expected);
 *   ... existing drain / return bookkeeping ...
 *   api->scope(NULL);
 * The callbacks must validate the layout and bind the supplied unique
 * target. The probe tracks that binding until completion; it neither checks
 * pixels nor changes the existing FBM/DPB lifetime management. */
struct cc_stream_fbm_probe {
    struct cc_fbm_scope scope, callbacks;
    void *fbm;
    VideoPicture *picture;
    int requested, ambiguous, released;
};

void cc_stream_fbm_probe_init(struct cc_stream_fbm_probe *probe,
                              const struct cc_fbm_scope *callbacks);
int cc_stream_fbm_probe_complete(const struct cc_stream_fbm_probe *probe,
                                 int decode_result, const VideoPicture *expected);

#endif
