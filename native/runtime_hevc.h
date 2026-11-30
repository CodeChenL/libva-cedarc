#ifndef CEDARC_RUNTIME_HEVC_H
#define CEDARC_RUNTIME_HEVC_H

/* Debian installation path. The package owns links here, not vendor binaries. */
#define CC_HEVC_PACKAGED_RUNTIME_DIR "/usr/lib/aarch64-linux-gnu/libva-cedarc/hevc-matched"

/* Vendor DT_NEEDED closure required by the HEVC anchor. */
#define CC_HEVC_RUNTIME_LIBS(X) \
    X("libawh265.so") \
    X("libfbm.so") \
    X("libvdecoder.so") \
    X("libvideoengine.so") \
    X("libMemAdapter.so") \
    X("libVE.so") \
    X("libsbm.so") \
    X("libcdc_base.so") \
    X("libvdecVcs.so")

#endif
