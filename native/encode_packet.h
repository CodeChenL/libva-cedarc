#ifndef CEDARC_ENCODE_PACKET_H
#define CEDARC_ENCODE_PACKET_H

#include "cedar_encode.h"

/* An IDR needs its linked parameter sets; a P picture must use the accepted
 * PPS from the previous valid AU. Only success writes pps_id. Returns zero
 * or negative errno. This is a syntax gate, not an entropy decoder. */
int cc_encode_validate_video_packet(const struct cc_encode_config *cfg,
                                    const struct cc_encode_packet *packet,
                                    bool expected_key, bool have_pps,
                                    uint32_t previous_pps_id, uint32_t *pps_id);

/* Validate the native Annex-B parameter-set header returned at open, without
 * needing a slice. Backends should not patch profile or entropy bits. */
int cc_encode_validate_video_headers(const struct cc_encode_config *cfg,
                                     const uint8_t *data, size_t size,
                                     uint32_t *pps_id);

#endif
