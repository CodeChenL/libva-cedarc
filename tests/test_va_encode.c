#include "va_encode.h"
#include "encode_packet.h"

#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <va/va_dec_jpeg.h>
#include <va/va_enc_h264.h>
#include <va/va_enc_hevc.h>
#include <va/va_enc_jpeg.h>

#define OK(call) assert((call) == VA_STATUS_SUCCESS)
#define UNSUPPORTED VA_STATUS_ERROR_ATTR_NOT_SUPPORTED
#define ADD(enc, type, data) cc_va_enc_add(enc, type, sizeof(data), 1, &(data))

/* Minimal Annex-B syntax fixtures. VCL data is synthetic: these do not
 * pretend to decode a frame or exercise the independent verification hook. */
static const uint8_t h264_sps_high[] = {0,0,1,0x67,100,0,40,0xac,0x2b,0x40,0x28,0x02,0xdc,0x80};
static const uint8_t h264_sps_baseline[] = {0,0,1,0x67,66,0x80,40,0x95,0xa0,0x14,0x01,0x6e,0x40};
static const uint8_t h264_pps_high[] = {0,0,1,0x68,0xee,0x38,0xb0};
static const uint8_t h264_pps_baseline[] = {0,0,1,0x68,0xce,0x38,0x80};
static const uint8_t h264_idr[] = {0,0,1,0x65,0xb9,0x0c};
static const uint8_t hevc_vps[] = {0,0,1,0x40,1,0x0c,1,0xff,0xff,1,0x40,0,0,3,0,
                                   0x90,0,0,3,0,0,3,0,0x78,0x2c,9};
/* 1280x720 Main SPS for the subset this encoder emits: amp 0, SAO 1,
 * transform hierarchy depth 1/1, temporal MVP 1, strong intra smoothing 1. */
static const uint8_t hevc_sps[] = {0x00, 0x00, 0x01, 0x42, 0x01, 0x01, 0x01, 0x60, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x78, 0xa0, 0x02, 0x80, 0x80, 0x2d, 0x16, 0x5a, 0xee, 0x44, 0x8a, 0xc8};
/* PPS with cu_qp_delta_enabled_flag 1 and diff_cu_qp_delta_depth 1. */
static const uint8_t hevc_pps[] = {0x00, 0x00, 0x01, 0x44, 0x01, 0xc0, 0x72, 0xb0, 0x22, 0x40};
/* Same PPS syntax with init_qp_minus26 = 4 (pic_init_qp 30). */
static const uint8_t hevc_pps_qp30[] = {0x00, 0x00, 0x01, 0x44, 0x01, 0xc0, 0x62, 0x0a, 0xc0, 0x89, 0x00};
static const uint8_t hevc_idr[] = {0,0,1,0x26,1,0xac,0x86};
static const uint8_t hevc_p[] = {0,0,1,0x02,1,0xd0,0x86};

static void append_nal(struct cc_encode_packet *p, const uint8_t *nal, size_t size)
{
    memcpy(p->data + p->size, nal, size);
    p->size += size;
}

#define APPEND(packet, nal) append_nal(&(packet), nal, sizeof(nal))

/* Fields populated by FFmpeg 8d24a28d06's vaapi_encode{,_h264}.c for
 * High, 1280x720p30, 1 Mb/s CBR, 1 Mbit VBV, GOP 30, no B, one slice,
 * -level:v 4, with packed headers not negotiated. IDs are stand-ins. */
static VAEncSequenceParameterBufferH264 h264_seq = {
    .level_idc = 40, .intra_period = 30, .intra_idr_period = 30, .ip_period = 1,
    .bits_per_second = 1000000, .max_num_ref_frames = 1,
    .picture_width_in_mbs = 80, .picture_height_in_mbs = 45,
    .seq_fields.bits = {
        .chroma_format_idc = 1, .frame_mbs_only_flag = 1, .direct_8x8_inference_flag = 1,
        .log2_max_frame_num_minus4 = 4, .pic_order_cnt_type = 2,
    },
    .vui_parameters_present_flag = 1,
    .vui_fields.bits = {.timing_info_present_flag = 1, .bitstream_restriction_flag = 1,
                        .log2_max_mv_length_horizontal = 15, .log2_max_mv_length_vertical = 15},
    .num_units_in_tick = 1, .time_scale = 60,
};

enum h264_change {
    H264_UNCHANGED, H264_SLICE_ADDRESS, H264_BAD_B, H264_PPS_MISMATCH,
    H264_NONZERO_SPS, H264_BAD_GOP, H264_BAD_GEOMETRY, H264_BAD_TIMING,
    H264_CROP, H264_L1, H264_REF_POC, H264_BAD_CODED, H264_BAD_RECON, H264_BAD_QP,
    H264_MBRC_ENABLE, H264_MBRC_RESERVED, H264_MBRC_DISABLE_WITH_RESET,
};

static VAStatus put_h264_case(struct cc_va_enc *enc, bool idr, VASurfaceID ref,
                              unsigned n, unsigned frame, bool packed, bool cabac,
                              bool transform8, enum h264_change change)
{
    VAEncSequenceParameterBufferH264 seq = h264_seq;
    VAEncPictureParameterBufferH264 pic = {
        .CurrPic = {.picture_id = 20 + frame, .frame_idx = frame,
                    .TopFieldOrderCnt = 2 * frame, .BottomFieldOrderCnt = 2 * frame},
        .coded_buf = 50 + frame, .frame_num = frame, .pic_init_qp = 26,
        .pic_fields.bits = {.idr_pic_flag = idr, .reference_pic_flag = 1,
                            .entropy_coding_mode_flag = cabac, .transform_8x8_mode_flag = transform8},
    };
    VAEncSliceParameterBufferH264 slice = {
        .num_macroblocks = 80 * 45, .macroblock_info = VA_INVALID_ID,
        .slice_type = idr ? 2 : 0, .pic_order_cnt_lsb = 2 * frame,
        .direct_spatial_mv_pred_flag = 1,
    };
    VAPictureH264 unused = {.picture_id = VA_INVALID_ID, .flags = VA_PICTURE_H264_INVALID};
    for (size_t i = 0; i < sizeof(pic.ReferenceFrames) / sizeof(*pic.ReferenceFrames); i++)
        pic.ReferenceFrames[i] = unused;
    for (size_t i = 0; i < sizeof(slice.RefPicList0) / sizeof(*slice.RefPicList0); i++)
        slice.RefPicList0[i] = slice.RefPicList1[i] = unused;
    if (!idr)
        pic.ReferenceFrames[0] = slice.RefPicList0[0] =
            (VAPictureH264){.picture_id = ref, .flags = VA_PICTURE_H264_SHORT_TERM_REFERENCE};
    switch (change) {
    case H264_UNCHANGED: break;
    case H264_SLICE_ADDRESS: slice.macroblock_address = 1; break;
    case H264_BAD_B: slice.slice_type = 1; break;
    case H264_PPS_MISMATCH: slice.pic_parameter_set_id = 1; break;
    case H264_NONZERO_SPS: seq.seq_parameter_set_id = pic.seq_parameter_set_id = 1; break;
    case H264_BAD_GOP: seq.intra_idr_period++; break;
    case H264_BAD_GEOMETRY: seq.picture_width_in_mbs++; break;
    case H264_BAD_TIMING: seq.time_scale++; break;
    case H264_CROP: seq.frame_cropping_flag = 1; seq.frame_crop_bottom_offset = 2; break;
    case H264_L1: slice.RefPicList1[31].flags = 0; break;
    case H264_REF_POC: slice.RefPicList0[0].BottomFieldOrderCnt = -1; break;
    case H264_BAD_CODED: pic.coded_buf = VA_INVALID_ID; break;
    case H264_BAD_QP: pic.pic_init_qp = 27; break;
    case H264_BAD_RECON: pic.CurrPic.picture_id = 10 + frame; break;
    case H264_MBRC_ENABLE:
    case H264_MBRC_RESERVED:
    case H264_MBRC_DISABLE_WITH_RESET:
        break; /* Applied to rate control below. */
    }

    OK(cc_va_enc_begin(enc, 10 + frame));
    if (idr) {
        struct {
            VAEncMiscParameterType type;
            VAEncMiscParameterRateControl rc;
        } rc = {VAEncMiscParameterTypeRateControl,
                {.bits_per_second = 1000000, .target_percentage = 100,
                 .window_size = 1000, .ICQ_quality_factor = 1}};
        /* libva trace of FFmpeg 7.1.5 CBR: mb_rate_control=2 despite the
         * absence of VA_RC_MB. Explicit enable/reserved/reset stay rejected. */
        rc.rc.rc_flags.bits.mb_rate_control =
            change == H264_MBRC_ENABLE ? 1 : change == H264_MBRC_RESERVED ? 3 : 2;
        rc.rc.rc_flags.bits.reset = change == H264_MBRC_DISABLE_WITH_RESET;
        struct {
            VAEncMiscParameterType type;
            VAEncMiscParameterFrameRate fps;
        } fr = {VAEncMiscParameterTypeFrameRate, {.framerate = 1u << 16 | 30u}};
        struct {
            VAEncMiscParameterType type;
            VAEncMiscParameterHRD hrd;
        } hrd = {VAEncMiscParameterTypeHRD,
                 {.initial_buffer_fullness = 750000, .buffer_size = 1000000}};
        OK(ADD(enc, VAEncSequenceParameterBufferType, seq));
        OK(ADD(enc, VAEncMiscParameterBufferType, rc));
        OK(ADD(enc, VAEncMiscParameterBufferType, fr));
        OK(ADD(enc, VAEncMiscParameterBufferType, hrd));
    }
    OK(ADD(enc, VAEncPictureParameterBufferType, pic));
    if (packed) {
        VAEncPackedHeaderParameterBuffer hdr = {.type = VAEncPackedHeaderSlice, .bit_length = 32};
        return ADD(enc, VAEncPackedHeaderParameterBufferType, hdr);
    }
    return cc_va_enc_add(enc, VAEncSliceParameterBufferType, sizeof(slice), n, &slice);
}

static VAStatus put_h264(struct cc_va_enc *enc, bool idr, VASurfaceID ref,
                         unsigned n, unsigned frame, bool packed, bool cabac, bool transform8)
{
    return put_h264_case(enc, idr, ref, n, frame, packed, cabac, transform8, H264_UNCHANGED);
}

static void test_h264(void)
{
    struct cc_va_enc *enc;
    struct cc_va_enc_request r;
    uint8_t bytes[64];
    struct cc_encode_packet idr = {.data = bytes, .key_frame = true};
    APPEND(idr, h264_sps_high);
    APPEND(idr, h264_pps_high);
    APPEND(idr, h264_idr);
    assert(cc_va_enc_create(&enc, VAProfileH264High10, VAEntrypointEncSlice,
                            VA_RC_CBR, 0, 1280, 720) == VA_STATUS_ERROR_UNSUPPORTED_PROFILE);
    assert(cc_va_enc_create(&enc, VAProfileH264High, VAEntrypointEncSlice,
                            VA_RC_CQP, 0, 1280, 720) == UNSUPPORTED);
    assert(cc_va_enc_create(&enc, VAProfileH264High, VAEntrypointEncSlice,
                            VA_RC_CBR, VA_ENC_PACKED_HEADER_SEQUENCE, 1280, 720) == UNSUPPORTED);
    OK(cc_va_enc_create(&enc, VAProfileH264High, VAEntrypointEncSlice, VA_RC_CBR, 0, 1280, 720));
    const struct { enum h264_change change; VAStatus status; } cases[] = {
        {H264_SLICE_ADDRESS, VA_STATUS_ERROR_INVALID_PARAMETER},
        {H264_BAD_B, UNSUPPORTED},
        {H264_PPS_MISMATCH, VA_STATUS_ERROR_INVALID_PARAMETER},
        {H264_NONZERO_SPS, UNSUPPORTED},
        {H264_BAD_GOP, UNSUPPORTED},
        {H264_BAD_GEOMETRY, VA_STATUS_ERROR_INVALID_PARAMETER},
        {H264_BAD_TIMING, UNSUPPORTED},
        {H264_L1, UNSUPPORTED},
        {H264_BAD_CODED, VA_STATUS_ERROR_INVALID_BUFFER},
        {H264_BAD_RECON, VA_STATUS_ERROR_INVALID_SURFACE},
        {H264_BAD_QP, UNSUPPORTED},
        {H264_MBRC_ENABLE, UNSUPPORTED},
        {H264_MBRC_RESERVED, UNSUPPORTED},
        {H264_MBRC_DISABLE_WITH_RESET, UNSUPPORTED},
    };
    for (size_t i = 0; i < sizeof(cases) / sizeof(*cases); i++) {
        OK(put_h264_case(enc, true, VA_INVALID_SURFACE, 1, 0, false, true, true, cases[i].change));
        assert(cc_va_enc_finish(enc, 1280, &r) == cases[i].status);
    }
    OK(put_h264_case(enc, true, VA_INVALID_SURFACE, 1, 0, false, true, true, H264_CROP));
    OK(cc_va_enc_finish(enc, 1280, &r));
    assert(r.config.height == 716 && r.input.height == 716 && r.config.level == 40);
    cc_va_enc_commit(enc, false);
    assert(put_h264(enc, true, VA_INVALID_SURFACE, 1, 0, true, true, true) ==
           VA_STATUS_ERROR_UNSUPPORTED_BUFFERTYPE);
    assert(cc_va_enc_finish(enc, 1280, &r) == VA_STATUS_ERROR_UNSUPPORTED_BUFFERTYPE);
    assert(put_h264(enc, true, VA_INVALID_SURFACE, 2, 0, false, true, true) == UNSUPPORTED);
    assert(cc_va_enc_finish(enc, 1280, &r) == UNSUPPORTED);
    OK(put_h264(enc, true, VA_INVALID_SURFACE, 1, 0, false, true, true));
    OK(cc_va_enc_finish(enc, 1280, &r));
    assert(r.config.profile == CC_ENCODE_H264_HIGH && r.config.gop == 30 &&
           r.config.bitrate == 1000000 && r.config.fps == 30 && r.config.level == 40);
    assert(r.input_surface == 10 && r.reconstructed_surface == 20 &&
           r.reference_surface == VA_INVALID_SURFACE && r.coded_buf == 50 && r.input.force_key);
    OK(cc_va_enc_validate_packet(enc, &idr));
    cc_va_enc_commit(enc, true);
    OK(put_h264_case(enc, false, 20, 1, 1, false, true, true, H264_REF_POC));
    assert(cc_va_enc_finish(enc, 1280, &r) == UNSUPPORTED);
    OK(put_h264(enc, false, 93, 1, 1, false, true, true));
    assert(cc_va_enc_finish(enc, 1280, &r) == VA_STATUS_ERROR_INVALID_SURFACE);
    OK(put_h264(enc, false, 20, 1, 1, false, true, true));
    OK(cc_va_enc_finish(enc, 1280, &r));
    assert(r.reference_surface == 20 && r.reconstructed_surface == 21 && !r.input.force_key);
    cc_va_enc_commit(enc, false);
    OK(put_h264(enc, false, 20, 1, 1, false, true, true));
    assert(cc_va_enc_finish(enc, 1280, &r) == VA_STATUS_ERROR_INVALID_SURFACE);
    OK(put_h264(enc, true, VA_INVALID_SURFACE, 1, 0, false, true, true));
    OK(cc_va_enc_finish(enc, 1280, &r)); /* repeated VA sequence and RC on IDR */
    OK(cc_va_enc_validate_packet(enc, &idr));
    cc_va_enc_commit(enc, true);
    cc_va_enc_forget_surface(enc, 20);
    OK(put_h264(enc, false, 20, 1, 1, false, true, true));
    assert(cc_va_enc_finish(enc, 1280, &r) == VA_STATUS_ERROR_INVALID_SURFACE);
    cc_va_enc_destroy(enc);
}

static int strict_verifier_stub(void *opaque, const uint8_t *data, size_t size, bool key)
{
    (void)opaque;
    (void)data;
    (void)size;
    (void)key;
    return -ENOTSUP; /* presence/transfer test only; never bless synthetic data */
}

static void test_h264_standard_profiles(void)
{
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wdeprecated-declarations"
    static const struct {
        VAProfile profile;
        enum cc_encode_profile cedar;
        uint8_t profile_idc, constraints;
        bool cabac;
    } modes[] = {
        {VAProfileH264Baseline, CC_ENCODE_H264_BASELINE, 66, 0x80, false},
        {VAProfileH264ConstrainedBaseline, CC_ENCODE_H264_CONSTRAINED_BASELINE, 66, 0xc0, false},
        {VAProfileH264Main, CC_ENCODE_H264_MAIN, 77, 0x40, true},
    };
#pragma GCC diagnostic pop
    for (unsigned i = 0; i < sizeof(modes) / sizeof(*modes); i++) {
        struct cc_va_enc *enc;
        struct cc_va_enc_request r;
        const bool cabac = modes[i].cabac;
        /* Standard clients use the structural packet checks without a hook. */
        OK(cc_va_enc_create(&enc, modes[i].profile, VAEntrypointEncSlice, VA_RC_CBR, 0, 1280, 720));
        OK(put_h264(enc, true, VA_INVALID_ID, 1, 0, false, cabac, false));
        OK(cc_va_enc_finish(enc, 1280, &r));
        assert(r.config.profile == modes[i].cedar &&
               r.config.verify_experimental_h264 == NULL && r.config.verify_opaque == NULL);
        cc_va_enc_destroy(enc);

        /* Internal diagnostics may still attach an independent verifier. */
        OK(cc_va_enc_create(&enc, modes[i].profile, VAEntrypointEncSlice, VA_RC_CBR, 0, 1280, 720));
        OK(cc_va_enc_set_h264_verifier(enc, strict_verifier_stub, enc));
        OK(put_h264(enc, true, VA_INVALID_ID, 1, 0, false, !cabac, false));
        assert(cc_va_enc_finish(enc, 1280, &r) == UNSUPPORTED);
        OK(put_h264(enc, true, VA_INVALID_ID, 1, 0, false, cabac, true));
        assert(cc_va_enc_finish(enc, 1280, &r) == UNSUPPORTED);
        OK(put_h264(enc, true, VA_INVALID_ID, 1, 0, false, cabac, false));
        OK(cc_va_enc_finish(enc, 1280, &r));
        assert(r.config.profile == modes[i].cedar &&
               r.config.verify_experimental_h264 == strict_verifier_stub && r.config.verify_opaque == enc);
        uint8_t data[64];
        struct cc_encode_packet p = {.data = data, .key_frame = true};
        APPEND(p, h264_sps_baseline);
        data[4] = modes[i].profile_idc;
        data[5] = modes[i].constraints;
        unsigned pps = p.size;
        APPEND(p, h264_pps_baseline);
        data[pps + 4] |= cabac ? 0x20 : 0;
        unsigned header_size = p.size;
        uint32_t pps_id = 45;
        assert(!cc_encode_validate_video_headers(&r.config, data, header_size, &pps_id) && !pps_id);
        APPEND(p, h264_idr);
        OK(cc_va_enc_validate_packet(enc, &p));
        data[5] ^= 0x40;
        assert(cc_va_enc_validate_packet(enc, &p) == VA_STATUS_ERROR_ENCODING_ERROR);
        data[5] ^= 0x40;
        data[pps + 4] ^= 0x20;
        assert(cc_va_enc_validate_packet(enc, &p) == VA_STATUS_ERROR_ENCODING_ERROR);
        data[pps + 4] ^= 0x20;
        data[pps + 6] = 0xb0; /* PPS extension signals transform_8x8 */
        assert(cc_va_enc_validate_packet(enc, &p) == VA_STATUS_ERROR_ENCODING_ERROR);
        data[pps + 6] = 0x80;
        OK(cc_va_enc_validate_packet(enc, &p));
        cc_va_enc_commit(enc, true);

        OK(put_h264(enc, false, 20, 1, 1, false, cabac, false));
        OK(cc_va_enc_finish(enc, 1280, &r));
        uint8_t nonidr[] = {0,0,1,0x41,0xa9,0x0c}; /* B slice with P NAL type */
        struct cc_encode_packet inter = {.data = nonidr, .size = sizeof(nonidr)};
        assert(cc_va_enc_validate_packet(enc, &inter) == VA_STATUS_ERROR_ENCODING_ERROR);
        nonidr[4] = 0xe4;
        nonidr[5] = 0x30;
        OK(cc_va_enc_validate_packet(enc, &inter));
        cc_va_enc_commit(enc, true);
        cc_va_enc_destroy(enc);
    }
}

/* FFmpeg vaapi_encode_h265.c default geometry (no capability extension,
 * Main, -g 30 -bf 0, FW-owned headers). Driver still must gate advertisement. */
static void test_hevc(void)
{
    struct cc_va_enc *enc;
    struct cc_va_enc_request r;
    OK(cc_va_enc_create(&enc, VAProfileHEVCMain, VAEntrypointEncSlice, VA_RC_CBR, 0, 1280, 720));
    VAEncSequenceParameterBufferHEVC seq = {
        .general_profile_idc = 1, .general_level_idc = 120, .intra_period = 30,
        .intra_idr_period = 30, .ip_period = 1, .bits_per_second = 1000000,
        .pic_width_in_luma_samples = 1280, .pic_height_in_luma_samples = 720,
        .seq_fields.bits = {.chroma_format_idc = 1, .sample_adaptive_offset_enabled_flag = 1,
                            .strong_intra_smoothing_enabled_flag = 1,
                            .sps_temporal_mvp_enabled_flag = 1},
        .log2_diff_max_min_luma_coding_block_size = 2,
        .log2_diff_max_min_transform_block_size = 3,
        .max_transform_hierarchy_depth_inter = 1, .max_transform_hierarchy_depth_intra = 1,
    };
    VAEncPictureParameterBufferHEVC pic = {
        .decoded_curr_pic.picture_id = 20, .coded_buf = 50,
        .collocated_ref_pic_index = 0xff, .pic_init_qp = 26, .nal_unit_type = 19,
        .diff_cu_qp_delta_depth = 1,
        .pic_fields.bits = {.idr_pic_flag = 1, .coding_type = 1, .reference_pic_flag = 1,
                            .cu_qp_delta_enabled_flag = 1, .pps_loop_filter_across_slices_enabled_flag = 1},
    };
    VAEncSliceParameterBufferHEVC slice = {
        .num_ctu_in_slice = 40 * 23, .slice_type = 2, .max_num_merge_cand = 5,
        .slice_fields.bits.last_slice_of_pic_flag = 1,
        .slice_fields.bits.slice_sao_luma_flag = 1, .slice_fields.bits.slice_sao_chroma_flag = 1,
    };
    struct {
        VAEncMiscParameterType type;
        VAEncMiscParameterFrameRate fps;
    } fr = {VAEncMiscParameterTypeFrameRate, {.framerate = 1u << 16 | 30u}};
    VAPictureHEVC unused = {.picture_id = VA_INVALID_ID, .flags = VA_PICTURE_HEVC_INVALID};
    for (size_t i = 0; i < 15; i++)
        pic.reference_frames[i] = slice.ref_pic_list0[i] = slice.ref_pic_list1[i] = unused;
    const VAStatus hevc_status[] = {
        VA_STATUS_SUCCESS, UNSUPPORTED, VA_STATUS_ERROR_INVALID_PARAMETER,
        VA_STATUS_ERROR_INVALID_PARAMETER, UNSUPPORTED, UNSUPPORTED, UNSUPPORTED,
    };
    for (size_t i = 0; i < sizeof(hevc_status) / sizeof(*hevc_status); i++) {
        pic.pic_fields.bits.tiles_enabled_flag = i == 1;
        seq.log2_diff_max_min_luma_coding_block_size = i == 2 ? 0 : 2;
        slice.slice_pic_parameter_set_id = i == 3;
        seq.seq_fields.bits.bit_depth_luma_minus8 = i == 4 ? 2 : 0;
        seq.ip_period = i == 5 ? 2 : 1;
        slice.ref_pic_list1[14].picture_id = i == 6 ? 7 : VA_INVALID_SURFACE;
        OK(cc_va_enc_begin(enc, 10));
        OK(ADD(enc, VAEncMiscParameterBufferType, fr));
        OK(ADD(enc, VAEncSequenceParameterBufferType, seq));
        OK(ADD(enc, VAEncPictureParameterBufferType, pic));
        OK(ADD(enc, VAEncSliceParameterBufferType, slice));
        assert(cc_va_enc_finish(enc, 1280, &r) == hevc_status[i]);
        if (!i) {
            assert(r.config.profile == CC_ENCODE_HEVC_MAIN && r.config.level == 120);
            assert(r.config.hevc_loop_filter_across_slices == 1);
            uint8_t data[96];
            struct cc_encode_packet p = {.data = data, .key_frame = true};
            APPEND(p, hevc_vps);
            unsigned sps = p.size;
            APPEND(p, hevc_sps);
            APPEND(p, hevc_pps);
            unsigned slice_offset = p.size;
            APPEND(p, hevc_idr);
            OK(cc_va_enc_validate_packet(enc, &p));
            data[sps + 6] = 2; /* Main10 SPS cannot be accepted as Main */
            assert(cc_va_enc_validate_packet(enc, &p) == VA_STATUS_ERROR_ENCODING_ERROR);
            data[sps + 6] = 1;
            data[slice_offset + 4] = 2; /* temporal sublayer */
            assert(cc_va_enc_validate_packet(enc, &p) == VA_STATUS_ERROR_ENCODING_ERROR);
            data[slice_offset + 4] = 1;
            p.size = 0;
            APPEND(p, hevc_idr);
            assert(cc_va_enc_validate_packet(enc, &p) == VA_STATUS_ERROR_ENCODING_ERROR);
            p.size = 0;
            APPEND(p, hevc_vps);
            APPEND(p, hevc_sps);
            APPEND(p, hevc_pps);
            APPEND(p, hevc_idr);
            OK(cc_va_enc_validate_packet(enc, &p));
            cc_va_enc_commit(enc, true);
        }
    }
    pic.pic_fields.bits.tiles_enabled_flag = 0;
    pic.pic_init_qp = 26;
    slice.ref_pic_list1[14] = unused;
    pic.pic_fields.bits.idr_pic_flag = 0;
    pic.pic_fields.bits.coding_type = 2;
    pic.decoded_curr_pic.picture_id = 21;
    pic.nal_unit_type = 1;
    slice.slice_type = 1;
    pic.reference_frames[0] = slice.ref_pic_list0[0] =
        (VAPictureHEVC){.picture_id = 20, .flags = VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE};
    slice.ref_pic_list0[0].pic_order_cnt++;
    OK(cc_va_enc_begin(enc, 10));
    OK(ADD(enc, VAEncPictureParameterBufferType, pic));
    OK(ADD(enc, VAEncSliceParameterBufferType, slice));
    assert(cc_va_enc_finish(enc, 1280, &r) == UNSUPPORTED);
    slice.ref_pic_list0[0] = pic.reference_frames[0];
    OK(cc_va_enc_begin(enc, 10));
    OK(ADD(enc, VAEncPictureParameterBufferType, pic));
    OK(ADD(enc, VAEncSliceParameterBufferType, slice));
    OK(cc_va_enc_finish(enc, 1280, &r));
    uint8_t bytes[2 * sizeof(hevc_p)];
    struct cc_encode_packet p = {.data = bytes};
    APPEND(p, hevc_p);
    OK(cc_va_enc_validate_packet(enc, &p));
    APPEND(p, hevc_p);
    assert(cc_va_enc_validate_packet(enc, &p) == VA_STATUS_ERROR_ENCODING_ERROR);
    cc_va_enc_commit(enc, false);
    cc_va_enc_destroy(enc);
}

/* FFmpeg 7.1.x requests strong-intra 0, CU-QP depth 2 and picture QP 30.
 * The playable compatibility path accepts those requests while packet
 * validation requires the SDK's actual strong-intra 1, CU depth 1, QP 26
 * and loop-filter 1 values. */
static void test_hevc_qp(void)
{
    struct cc_va_enc *enc;
    struct cc_va_enc_request r;
    OK(cc_va_enc_create(&enc, VAProfileHEVCMain, VAEntrypointEncSlice, VA_RC_CBR, 0, 1280, 720));
    VAEncSequenceParameterBufferHEVC seq = {
        .general_profile_idc = 1, .general_level_idc = 120, .intra_period = 30,
        .intra_idr_period = 30, .ip_period = 1, .bits_per_second = 1000000,
        .pic_width_in_luma_samples = 1280, .pic_height_in_luma_samples = 720,
        .seq_fields.bits = {.chroma_format_idc = 1, .sample_adaptive_offset_enabled_flag = 1,
                            .strong_intra_smoothing_enabled_flag = 0,
                            .sps_temporal_mvp_enabled_flag = 1},
        .log2_diff_max_min_luma_coding_block_size = 2,
        .log2_diff_max_min_transform_block_size = 3,
        .max_transform_hierarchy_depth_inter = 1, .max_transform_hierarchy_depth_intra = 1,
    };
    VAEncPictureParameterBufferHEVC pic = {
        .decoded_curr_pic.picture_id = 20, .coded_buf = 50,
        .collocated_ref_pic_index = 0, .pic_init_qp = 30, .nal_unit_type = 19,
        .diff_cu_qp_delta_depth = 2,
        .pic_fields.bits = {.idr_pic_flag = 1, .coding_type = 1, .reference_pic_flag = 1,
                            .cu_qp_delta_enabled_flag = 1,
                            .pps_loop_filter_across_slices_enabled_flag = 1},
    };
    VAEncSliceParameterBufferHEVC slice = {
        .num_ctu_in_slice = 40 * 23, .slice_type = 2, .max_num_merge_cand = 5,
        .slice_fields.bits.last_slice_of_pic_flag = 1,
        .slice_fields.bits.slice_temporal_mvp_enabled_flag = 1,
        .slice_fields.bits.slice_sao_luma_flag = 1,
        .slice_fields.bits.slice_sao_chroma_flag = 1,
    };
    struct {
        VAEncMiscParameterType type;
        VAEncMiscParameterFrameRate fps;
    } fr = {VAEncMiscParameterTypeFrameRate, {.framerate = 1u << 16 | 30u}};
    VAPictureHEVC unused = {.picture_id = VA_INVALID_ID, .flags = VA_PICTURE_HEVC_INVALID};
    for (size_t i = 0; i < 15; i++)
        pic.reference_frames[i] = slice.ref_pic_list0[i] = slice.ref_pic_list1[i] = unused;

    OK(cc_va_enc_begin(enc, 10));
    OK(ADD(enc, VAEncMiscParameterBufferType, fr));
    OK(ADD(enc, VAEncSequenceParameterBufferType, seq));
    OK(ADD(enc, VAEncPictureParameterBufferType, pic));
    OK(ADD(enc, VAEncSliceParameterBufferType, slice));
    OK(cc_va_enc_finish(enc, 1280, &r));
    assert(r.config.qp_init == 30);
    assert(r.config.hevc_loop_filter_across_slices == 1);

    uint8_t data[96];
    struct cc_encode_packet packet = {.data = data, .key_frame = true};
    APPEND(packet, hevc_vps);
    APPEND(packet, hevc_sps);
    unsigned pps_offset = packet.size;
    APPEND(packet, hevc_pps); /* init_qp_minus26 = 0 */
    APPEND(packet, hevc_idr);
    OK(cc_va_enc_validate_packet(enc, &packet));
    packet.size = 0;
    APPEND(packet, hevc_vps);
    APPEND(packet, hevc_sps);
    APPEND(packet, hevc_pps_qp30);
    APPEND(packet, hevc_idr);
    assert(cc_va_enc_validate_packet(enc, &packet) == VA_STATUS_ERROR_ENCODING_ERROR);
    packet.size = 0;
    APPEND(packet, hevc_vps);
    APPEND(packet, hevc_sps);
    APPEND(packet, hevc_pps);
    APPEND(packet, hevc_idr);
    data[pps_offset + 5 + 3] ^= 0x20;
    assert(cc_va_enc_validate_packet(enc, &packet) == VA_STATUS_ERROR_ENCODING_ERROR);
    cc_va_enc_commit(enc, false);
    pic.pic_init_qp = 31;
    OK(cc_va_enc_begin(enc, 10));
    OK(ADD(enc, VAEncMiscParameterBufferType, fr));
    OK(ADD(enc, VAEncSequenceParameterBufferType, seq));
    OK(ADD(enc, VAEncPictureParameterBufferType, pic));
    OK(ADD(enc, VAEncSliceParameterBufferType, slice));
    assert(cc_va_enc_finish(enc, 1280, &r) == UNSUPPORTED);
    cc_va_enc_destroy(enc);
}

/* Stock FFmpeg uses a 1088-line HEVC context and a 1080-line hwupload
 * surface. The internal geometry entry must project only the completed input
 * to the visible size; the SPS/crop packet gate remains authoritative. */
static void test_hevc_finish_geometry(void)
{
    struct cc_va_enc *enc;
    struct cc_va_enc_request r;
    OK(cc_va_enc_create(&enc, VAProfileHEVCMain, VAEntrypointEncSlice,
                        VA_RC_CBR, 0, 1920, 1088));
    VAEncSequenceParameterBufferHEVC seq = {
        .general_profile_idc = 1, .general_level_idc = 120, .intra_period = 30,
        .intra_idr_period = 30, .ip_period = 1, .bits_per_second = 1000000,
        .pic_width_in_luma_samples = 1920, .pic_height_in_luma_samples = 1088,
        .seq_fields.bits = {.chroma_format_idc = 1, .sample_adaptive_offset_enabled_flag = 1,
                            .strong_intra_smoothing_enabled_flag = 1,
                            .sps_temporal_mvp_enabled_flag = 1},
        .log2_diff_max_min_luma_coding_block_size = 2,
        .log2_diff_max_min_transform_block_size = 3,
        .max_transform_hierarchy_depth_inter = 1, .max_transform_hierarchy_depth_intra = 1,
    };
    VAEncPictureParameterBufferHEVC pic = {
        .decoded_curr_pic.picture_id = 20, .coded_buf = 50,
        .collocated_ref_pic_index = 0xff, .pic_init_qp = 30, .nal_unit_type = 19,
        .diff_cu_qp_delta_depth = 1,
        .pic_fields.bits = {.idr_pic_flag = 1, .coding_type = 1, .reference_pic_flag = 1,
                            .cu_qp_delta_enabled_flag = 1,
                            .pps_loop_filter_across_slices_enabled_flag = 1},
    };
    VAEncSliceParameterBufferHEVC slice = {
        .num_ctu_in_slice = 60 * 34, .slice_type = 2, .max_num_merge_cand = 5,
        .slice_fields.bits.last_slice_of_pic_flag = 1,
        .slice_fields.bits.slice_sao_luma_flag = 1,
        .slice_fields.bits.slice_sao_chroma_flag = 1,
    };
    struct {
        VAEncMiscParameterType type;
        VAEncMiscParameterFrameRate fps;
    } fr = {VAEncMiscParameterTypeFrameRate, {.framerate = 1u << 16 | 30u}};
    VAPictureHEVC unused = {.picture_id = VA_INVALID_ID, .flags = VA_PICTURE_HEVC_INVALID};
    for (size_t i = 0; i < 15; i++)
        pic.reference_frames[i] = slice.ref_pic_list0[i] = slice.ref_pic_list1[i] = unused;

    OK(cc_va_enc_begin(enc, 10));
    OK(ADD(enc, VAEncMiscParameterBufferType, fr));
    OK(ADD(enc, VAEncSequenceParameterBufferType, seq));
    OK(ADD(enc, VAEncPictureParameterBufferType, pic));
    OK(ADD(enc, VAEncSliceParameterBufferType, slice));
    OK(cc_va_enc_finish_geometry(enc, 1920, 1920, 1080, &r));
    assert(r.config.width == 1920 && r.config.height == 1080);
    assert(r.input.width == 1920 && r.input.height == 1080);
    assert(r.config.hevc_loop_filter_across_slices == 1);
    cc_va_enc_commit(enc, false);
    cc_va_enc_destroy(enc);
}

/* FFmpeg vaapi_encode_mjpeg.c: pre-scaled quality=100 tables (all ones),
 * VA .quality=50, 4:2:0 single scan, no packed headers. Synthetic JPEG
 * marker fixture tests byte-exact table handoff, not entropy coding. */
static void test_jpeg(void)
{
    struct cc_va_enc *enc;
    struct cc_va_enc_request r;
    OK(cc_va_enc_create(&enc, VAProfileJPEGBaseline, VAEntrypointEncPicture, VA_RC_CQP, 0, 640, 480));
    VAEncPictureParameterBufferJPEG pic = {
        .reconstructed_picture = 20, .coded_buf = 50, .picture_width = 640, .picture_height = 480,
        .pic_flags.bits.huffman = 1, .sample_bit_depth = 8, .num_scan = 1,
        .num_components = 3, .component_id = {1, 2, 3}, .quantiser_table_selector = {0, 1, 1},
        .quality = 50,
    };
    VAEncSliceParameterBufferJPEG slice = {.num_components = 3, .components = {{1,0,0},{2,1,1},{3,1,1}}};
    VAQMatrixBufferJPEG quant = {.load_lum_quantiser_matrix = 1, .load_chroma_quantiser_matrix = 1};
    VAHuffmanTableBufferJPEGBaseline huff = {.load_huffman_table = {1, 1}};
    memset(quant.lum_quantiser_matrix, 1, 64);
    memset(quant.chroma_quantiser_matrix, 1, 64);
    for (unsigned t = 0; t < 2; t++) {
        huff.huffman_table[t].num_dc_codes[0] = 1;
        huff.huffman_table[t].num_ac_codes[0] = 1;
    }

    for (unsigned custom = 0; custom < 2; custom++) {
        quant.lum_quantiser_matrix[0] = custom ? 222 : 1;
        OK(cc_va_enc_begin(enc, 10));
        OK(ADD(enc, VAEncPictureParameterBufferType, pic));
        OK(ADD(enc, VAQMatrixBufferType, quant));
        OK(ADD(enc, VAHuffmanTableBufferType, huff));
        OK(ADD(enc, VAEncSliceParameterBufferType, slice));
        assert(cc_va_enc_finish(enc, 640, &r) == (custom ? UNSUPPORTED : VA_STATUS_SUCCESS));
        if (custom)
            break;
        assert(r.config.jpeg_quality == 100 && r.reconstructed_surface == 20);
        uint8_t bytes[] = {
            0xff,0xd8, 0xff,0xdb,0,132, 0,[7 ... 70] = 1, 1,[72 ... 135] = 1,
            0xff,0xc4,0,74, 0,1,[142 ... 157] = 0, 0x10,1,[160 ... 175] = 0,
            1,1,[178 ... 193] = 0, 0x11,1,[196 ... 211] = 0,
            0xff,0xc0,0,17,8,1,224,2,128,3,1,0x22,0,2,0x11,1,3,0x11,1,
            0xff,0xda,0,12,3,1,0,2,0x11,3,0x11,0,63,0, 0x33,0xff,0xd9,
        };
        struct cc_encode_packet packet = {.data = bytes, .size = sizeof(bytes), .key_frame = true};
        OK(cc_va_enc_validate_packet(enc, &packet));
        bytes[7] = 2;
        assert(cc_va_enc_validate_packet(enc, &packet) == UNSUPPORTED);
        bytes[7] = 1;
        bytes[157] = 1;
        assert(cc_va_enc_validate_packet(enc, &packet) == UNSUPPORTED);
        cc_va_enc_commit(enc, false);
    }
    cc_va_enc_destroy(enc);
}

/* Entropy-data stuffing contract: every 0xff must be followed by 0x00 and the
 * stuffed byte is consumed. Covers word-boundary positions so a word-at-a-time
 * scan cannot drift from the byte-wise rule. */
static void test_jpeg_entropy(void)
{
    struct cc_va_enc *enc;
    struct cc_va_enc_request r;
    OK(cc_va_enc_create(&enc, VAProfileJPEGBaseline, VAEntrypointEncPicture, VA_RC_CQP, 0, 640, 480));
    VAEncPictureParameterBufferJPEG pic = {
        .reconstructed_picture = 20, .coded_buf = 50, .picture_width = 640, .picture_height = 480,
        .pic_flags.bits.huffman = 1, .sample_bit_depth = 8, .num_scan = 1,
        .num_components = 3, .component_id = {1, 2, 3}, .quantiser_table_selector = {0, 1, 1},
        .quality = 50,
    };
    VAEncSliceParameterBufferJPEG slice = {.num_components = 3, .components = {{1,0,0},{2,1,1},{3,1,1}}};
    VAQMatrixBufferJPEG quant = {.load_lum_quantiser_matrix = 1, .load_chroma_quantiser_matrix = 1};
    VAHuffmanTableBufferJPEGBaseline huff = {.load_huffman_table = {1, 1}};
    memset(quant.lum_quantiser_matrix, 1, 64);
    memset(quant.chroma_quantiser_matrix, 1, 64);
    for (unsigned t = 0; t < 2; t++) {
        huff.huffman_table[t].num_dc_codes[0] = 1;
        huff.huffman_table[t].num_ac_codes[0] = 1;
    }
    static const uint8_t header[] = {
        0xff,0xd8, 0xff,0xdb,0,132, 0,[7 ... 70] = 1, 1,[72 ... 135] = 1,
        0xff,0xc4,0,74, 0,1,[142 ... 157] = 0, 0x10,1,[160 ... 175] = 0,
        1,1,[178 ... 193] = 0, 0x11,1,[196 ... 211] = 0,
        0xff,0xc0,0,17,8,1,224,2,128,3,1,0x22,0,2,0x11,1,3,0x11,1,
        0xff,0xda,0,12,3,1,0,2,0x11,3,0x11,0,63,0,
    };
    const struct { const uint8_t *bytes; size_t len; VAStatus expect; } cases[] = {
        { (const uint8_t[]){0x33}, 1, VA_STATUS_SUCCESS },
        { (const uint8_t[]){0xff,0x00}, 2, VA_STATUS_SUCCESS },
        { (const uint8_t[]){0x00,0xff,0x00}, 3, VA_STATUS_SUCCESS },
        { (const uint8_t[]){1,2,3,4,5,6,7,0xff,0x00}, 9, VA_STATUS_SUCCESS },
        { (const uint8_t[]){1,2,3,4,5,6,7,8,0xff,0x00}, 10, VA_STATUS_SUCCESS },
        { (const uint8_t[]){1,2,3,4,5,6,7,0xff,0x00,0xff,0x00}, 11, VA_STATUS_SUCCESS },
        { (const uint8_t[]){1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,0xff,0x00}, 17, VA_STATUS_SUCCESS },
        { (const uint8_t[]){0xff,0x00,0xff,0x00,0xff,0x00,0xff,0x00,0xff,0x00}, 10, VA_STATUS_SUCCESS },
        { (const uint8_t[]){0xff}, 1, VA_STATUS_ERROR_ENCODING_ERROR },
        { (const uint8_t[]){0x33,0xff}, 2, VA_STATUS_ERROR_ENCODING_ERROR },
        { (const uint8_t[]){0xff,0x01}, 2, VA_STATUS_ERROR_ENCODING_ERROR },
        { (const uint8_t[]){0xff,0xff}, 2, VA_STATUS_ERROR_ENCODING_ERROR },
        { (const uint8_t[]){1,2,3,4,5,6,7,8,0xff}, 9, VA_STATUS_ERROR_ENCODING_ERROR },
        { (const uint8_t[]){1,2,3,4,5,6,7,0xff,0x00,0xff}, 10, VA_STATUS_ERROR_ENCODING_ERROR },
    };
    for (unsigned c = 0; c < sizeof(cases) / sizeof(cases[0]); c++) {
        uint8_t bytes[sizeof(header) + 32];
        size_t size = sizeof(header) + cases[c].len + 2;
        assert(size <= sizeof(bytes));
        memcpy(bytes, header, sizeof(header));
        memcpy(bytes + sizeof(header), cases[c].bytes, cases[c].len);
        bytes[sizeof(header) + cases[c].len] = 0xff;
        bytes[sizeof(header) + cases[c].len + 1] = 0xd9;
        OK(cc_va_enc_begin(enc, 10));
        OK(ADD(enc, VAEncPictureParameterBufferType, pic));
        OK(ADD(enc, VAQMatrixBufferType, quant));
        OK(ADD(enc, VAHuffmanTableBufferType, huff));
        OK(ADD(enc, VAEncSliceParameterBufferType, slice));
        OK(cc_va_enc_finish(enc, 640, &r));
        struct cc_encode_packet packet = {.data = bytes, .size = size, .key_frame = true};
        assert(cc_va_enc_validate_packet(enc, &packet) == cases[c].expect);
        cc_va_enc_commit(enc, false);
    }
    cc_va_enc_destroy(enc);
}

static void test_coded(void)
{
    struct cc_va_enc_coded coded = {0};
    uint8_t data[5] = {0,0,0,0,0xa5}, payload[] = {1,2,3,4};
    struct cc_encode_packet packet = {.data = payload, .size = sizeof(payload), .key_frame = true};
    void *ptr;
    assert(cc_va_enc_coded_map(&coded, &ptr) == VA_STATUS_ERROR_INVALID_BUFFER);
    OK(cc_va_enc_coded_publish(&coded, data, 4, &packet));
    OK(cc_va_enc_coded_map(&coded, &ptr));
    VACodedBufferSegment *seg = ptr;
    assert(seg->size == 4 && !seg->bit_offset && !seg->status && !seg->next &&
           !memcmp(seg->buf, payload, 4) && data[4] == 0xa5);
    assert(cc_va_enc_coded_reset(&coded) == VA_STATUS_ERROR_SURFACE_BUSY);
    assert(cc_va_enc_coded_publish(&coded, data, 4, &packet) == VA_STATUS_ERROR_SURFACE_BUSY);
    void *again = ptr;
    assert(cc_va_enc_coded_map(&coded, &again) == VA_STATUS_ERROR_SURFACE_BUSY);
    assert(!again && seg->size == 4 && seg->buf == data && !memcmp(seg->buf, payload, 4));
    OK(cc_va_enc_coded_unmap(&coded));
    assert(cc_va_enc_coded_publish(&coded, data, 3, &packet) == VA_STATUS_ERROR_NOT_ENOUGH_BUFFER);
    OK(cc_va_enc_coded_map(&coded, &ptr));
    seg = ptr;
    assert(!seg->size && seg->status == VA_CODED_BUF_STATUS_SLICE_OVERFLOW_MASK &&
           !seg->next && data[4] == 0xa5);
    OK(cc_va_enc_coded_unmap(&coded));
    OK(cc_va_enc_coded_reset(&coded));
    assert(cc_va_enc_coded_map(&coded, &ptr) == VA_STATUS_ERROR_INVALID_BUFFER);
}

int main(void)
{
    test_h264();
    test_h264_standard_profiles();
    test_hevc();
    test_hevc_qp();
    test_hevc_finish_geometry();
    test_jpeg();
    test_jpeg_entropy();
    test_coded();
    puts("VA encode parameter/packet tests passed");
}
