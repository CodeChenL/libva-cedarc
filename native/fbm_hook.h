#ifndef CEDARC_FBM_HOOK_H
#define CEDARC_FBM_HOOK_H

#include <stddef.h>

/* The supported A733 Debian decoder/FBM DSOs use the non-Tina decoding
 * ABI. This is independent of the encoder and other SDK consumers. */
#pragma push_macro("TINA_LINUX_SUPPORT")
#undef TINA_LINUX_SUPPORT
#define TINA_LINUX_SUPPORT 0
#include <vdecoder.h>
#pragma pop_macro("TINA_LINUX_SUPPORT")

_Static_assert(!VE_SUPPORT_DECODER_LBC_MODE && sizeof(VideoPicture) == 0x140 &&
               offsetof(VideoPicture, pData0) == 0x50 &&
               offsetof(VideoPicture, nBufFd) == 0xa8 &&
               offsetof(VideoPicture, nCurFrameInfo) == 0xf8 &&
               sizeof(VConfig) == 0xe0 && offsetof(VConfig, sVcuConfig) == 0xd0 &&
               offsetof(VConfig, pVeOpsSelf) == 0xa0,
               "expected A733 Debian CedarC decoder ABI");

/* Private shim ABI. The caller sets this up only across synchronous codec
 * entry points. SBM worker threads never allocate an output picture. */
struct cc_fbm_scope {
    void *opaque;
    int (*request)(void *, void *, VideoPicture *);
    void (*returned)(void *, void *, VideoPicture *);
    void (*destroy)(void *, void *);
    void (*vp8_result)(void *, int);
};
struct cc_fbm_original {
    VideoPicture *(*request)(void *);
    void (*returned)(void *, VideoPicture *, int);
    void (*destroy)(void *);
};

void cc_fbm_bind(const struct cc_fbm_original *fbm);
void cc_fbm_scope(const struct cc_fbm_scope *scope);

/* VP8-only anchor ABI; never present on other codec anchors. */
typedef int (*cc_vp8_isr_fn)(void *);
void cc_fbm_bind_vp8_v1(cc_vp8_isr_fn isr);

#endif
