/* Redirect only the existing capture's Main GOP test to the private packer
 * that accepts open GOPs. The capture still supplies the unmodified VA buffers
 * and runs its negative tests for forward/backward display gaps and f_code. */
#include "mpeg_decode.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int cc_mpeg2_main_stream_au(struct cc_mpeg2_gop *, VASurfaceID, unsigned,
                           const VAPictureParameterBufferMPEG2 *, const VAIQMatrixBufferMPEG2 *,
                           const struct cc_mpeg2_slice *, size_t, uint8_t **, size_t *);

int cc_mpeg2_gop_au(struct cc_mpeg2_gop *gop, VASurfaceID target, unsigned tr,
                    const VAPictureParameterBufferMPEG2 *pic, const VAIQMatrixBufferMPEG2 *iq,
                    const struct cc_mpeg2_slice *slices, size_t count, uint8_t **out, size_t *len)
{
    if (pic->picture_coding_type == 1 && tr != 0) {
        struct cc_mpeg2_gop empty = {0}, saved = *gop;
        int rc = cc_mpeg2_main_stream_au(&empty, target, tr, pic, iq, slices, count, out, len);
        if (rc != -EINVAL || *out || *len) {
            fputs("Open GOP without preceding anchor was not rejected\n", stderr);
            exit(1);
        }
        rc = cc_mpeg2_main_stream_au(gop, gop->future, tr, pic, iq, slices, count, out, len);
        if (rc != -EINVAL || *out || *len || memcmp(gop, &saved, sizeof(saved))) {
            fputs("Open GOP overwriting its preceding anchor was not rejected\n", stderr);
            exit(1);
        }
    }
    return cc_mpeg2_main_stream_au(gop, target, tr, pic, iq, slices, count, out, len);
}
