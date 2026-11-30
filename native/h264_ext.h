#ifndef CEDARC_H264_EXT_H
#define CEDARC_H264_EXT_H

#include "bridge.h"

#define CC_H264_HAVE_MAIN 1

/* Progressive 8-bit 4:2:0, POC 0/2. Baseline and Constrained Baseline are
 * restricted to CAVLC I/P without FMO, ASO, redundant slices, data
 * partitioning, weighted prediction or scaling extensions. Main/High
 * support I/P/B; High requires VA IQ. No field pictures or MBAFF.
 *
 * This streaming entry point needs persistent decoder reference state for
 * non-IDR pictures; cc_h264_au() remains Constrained Baseline IDR-only.
 * Slice spans already reflect VA offsets. On success *out is malloc-owned. */
int cc_h264_au_profile(VAProfile profile, const VAPictureParameterBufferH264 *pic,
                       const VAIQMatrixBufferH264 *iq,
                       const struct cc_slice *slices, size_t nslices,
                       uint8_t **out, size_t *out_size);

#endif
