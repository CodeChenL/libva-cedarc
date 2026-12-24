/* Run via make rust-check-hevc (links the Rust packer through its C ABI).
 *
 * These NALs cover header packaging only; 0x95 is a dummy payload, not
 * decodable CABAC. For B-picture pixel equivalence run test_hevc_reorder.sh. */
#include "hevc.h"

#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const uint8_t idr[] = {40, 1, 0xaf, 0x95};
static const uint8_t direct[] = {2, 1, 0xd0, 0x8b, 0xb8, 0x95};
static const uint8_t sps_selected[] = {2, 1, 0xd0, 0xcb, 0xb8, 0x95};
static const uint8_t sps_predicted[] = {2, 1, 0xd0, 0xab, 0xb8, 0x95};
static const uint8_t retention[] = {2, 1, 0xd1, 0x0f, 0xce, 0x95};
/* B at POC 7, used deltas -2 and +1, retained +4 (coded relative to +1).
 * Both lists modified; collocated_ref_idx=2 uses L1 (L0 only has two entries). */
static const uint8_t b_modified[] = {0, 1, 0xee, 0x26, 0xbb, 0x69, 0xed, 0xcd, 0x60, 0x95};

static void expect_mode(VAProfile profile, VAPictureParameterBufferHEVC *p,
                        struct cc_hevc_slice *s, size_t nslices, int status, int reorder)
{
    uint8_t dummy, *out = &dummy;
    size_t size = 69;
    int ret = reorder ? cc_hevc_au_reordered(profile, p, NULL, s, nslices, &out, &size)
                      : cc_hevc_au(profile, p, NULL, s, nslices, &out, &size);
    assert(ret == status);
    if (status) {
        assert(!out && !size);
        return;
    }
    static const uint8_t prefix[] = {0, 0, 0, 1};
    assert(size > 4 + s->size && !memcmp(out, prefix, sizeof(prefix)));
    assert(out[4] == 64 && out[5] == 1);
    assert(!memcmp(out + size - s->size - 4, prefix, sizeof(prefix)));
    assert(!memcmp(out + size - s->size, s->data, s->size));
    free(out);
}

static void expect(VAProfile profile, VAPictureParameterBufferHEVC *p,
                   struct cc_hevc_slice *s, int status)
{
    expect_mode(profile, p, s, 1, status, 0);
}

/* Independently parse the length stream and match every complete EBSP NAL
 * against the Annex B output. No AUD in B and no trailing bytes allowed. */
static int same_nals(const uint8_t *a, const uint8_t *b, size_t size)
{
    static const uint8_t types[] = {32, 33, 34};
    static const uint8_t start[] = {0, 0, 0, 1};
    size_t count = 0;
    while (size) {
        if (size < 6 || memcmp(a, start, sizeof(start)))
            return 0;
        size_t len = (uint32_t)b[0] << 24 | (uint32_t)b[1] << 16 |
                     (uint32_t)b[2] << 8 | b[3];
        if (len < 2 || len > size - 4 || memcmp(a + 4, b + 4, len))
            return 0;
        unsigned type = (b[4] >> 1) & 63;
        if (count < sizeof(types) ? type != types[count] : type > 31)
            return 0;
        ++count;
        a += len + 4;
        b += len + 4;
        size -= len + 4;
    }
    return count == 4;
}

static void compare_length4(VAProfile profile, VAPictureParameterBufferHEVC p, struct cc_hevc_slice s)
{
    uint8_t *a = NULL, *b = NULL;
    size_t na = 0, nb = 0;
    p.bit_depth_luma_minus8 = p.bit_depth_chroma_minus8 = profile == VAProfileHEVCMain10 ? 2 : 0;
    assert(cc_hevc_au_length4(profile, &p, NULL, &s, 1, &b, &nb) == -ENOTSUP);
    assert(!b && !nb);
    assert(cc_hevc_au_length4_p_prefix(profile, &p, NULL, &s, &b, &nb) == -ENOTSUP);
    assert(!b && !nb);
    p.pic_width_in_luma_samples = 3840;
    p.pic_height_in_luma_samples = 2160;
    if (profile == VAProfileHEVCMain) {
        struct cc_hevc_slice multi[] = {s, s};
        assert(cc_hevc_au_length4(profile, &p, NULL, multi, 2, &b, &nb) == -ENOTSUP);
    } else {
        assert(cc_hevc_au_length4(VAProfileHEVCMain, &p, NULL, &s, 1, &b, &nb) == -ENOTSUP);
    }
    assert(!b && !nb);
    assert(cc_hevc_au(profile, &p, NULL, &s, 1, &a, &na) == 0);
    assert(cc_hevc_au_length4(profile, &p, NULL, &s, 1, &b, &nb) == 0);
    assert(na == nb && same_nals(a, b, nb) && !same_nals(a, b, nb - 1));
    assert(!memcmp(b + nb - s.size, s.data, s.size));
    uint8_t *prefix = NULL;
    size_t np = 0;
    if (s.param.LongSliceFlags.fields.slice_type == 1) {
        assert(cc_hevc_au_length4_p_prefix(profile, &p, NULL, &s, &prefix, &np) == 0);
        assert(np + s.size == nb && !memcmp(b, prefix, np));
        free(prefix);
        s.param.LongSliceFlags.fields.LastSliceOfPic = 0;
        assert(cc_hevc_au_length4_p_prefix(profile, &p, NULL, &s, &prefix, &np) == -EINVAL);
        assert(!prefix && !np);
        s.param.LongSliceFlags.fields.LastSliceOfPic = 1;
    } else {
        assert(cc_hevc_au_length4_p_prefix(profile, &p, NULL, &s, &prefix, &np) == -ENOTSUP);
        assert(!prefix && !np);
    }
    uint8_t saved[4];
    memcpy(saved, b, sizeof(saved));
    memset(b, 0, 4);
    assert(!same_nals(a, b, nb)); /* Zero length. */
    memset(b, 0xff, 4);
    assert(!same_nals(a, b, nb)); /* Out-of-span be32 length. */
    memcpy(b, saved, sizeof(saved));
    free(b);
    free(a);
    s.size = 3;
    assert(cc_hevc_au_length4(profile, &p, NULL, &s, 1, &b, &nb) == -EINVAL);
    assert(!b && !nb);
}

static void check_modified_b(VAPictureParameterBufferHEVC p)
{
    p.CurrPic.pic_order_cnt = 7;
    p.st_rps_bits = 17;
    p.slice_parsing_fields.bits.sps_temporal_mvp_enabled_flag = 1;
    p.slice_parsing_fields.bits.lists_modification_present_flag = 1;
    p.slice_parsing_fields.bits.cabac_init_present_flag = 1;
    /* VA slot order is deliberately different from the unmodified lists. */
    p.ReferenceFrames[9] = (VAPictureHEVC){.picture_id = 2, .pic_order_cnt = 5,
                                       .flags = VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE};
    p.ReferenceFrames[4] = (VAPictureHEVC){.picture_id = 3, .pic_order_cnt = 8,
                                       .flags = VA_PICTURE_HEVC_RPS_ST_CURR_AFTER};
    p.ReferenceFrames[1] = (VAPictureHEVC){.picture_id = 4, .pic_order_cnt = 11};
    struct cc_hevc_slice s = {
        .data = b_modified, .size = sizeof(b_modified),
        .param = {
            .slice_data_size = sizeof(b_modified), .slice_data_byte_offset = 9,
            .LongSliceFlags.fields = {.LastSliceOfPic = 1, .slice_temporal_mvp_enabled_flag = 1,
                                      .mvd_l1_zero_flag = 1, .cabac_init_flag = 1},
            .RefPicList = {{4, 9}, {9, 4, 9}},
            .num_ref_idx_l0_active_minus1 = 1, .num_ref_idx_l1_active_minus1 = 2,
            .collocated_ref_idx = 2, .five_minus_max_num_merge_cand = 1,
        },
    };
    expect_mode(VAProfileHEVCMain, &p, &s, 1, 0, 1);
    expect(VAProfileHEVCMain, &p, &s, -ENOTSUP);
    expect_mode(VAProfileHEVCMain10, &p, &s, 1, -ENOTSUP, 1);
    struct cc_hevc_slice multi[] = {s, s};
    expect_mode(VAProfileHEVCMain, &p, multi, 2, -ENOTSUP, 1);
    p.pic_fields.bits.weighted_bipred_flag = 1;
    expect_mode(VAProfileHEVCMain, &p, &s, 1, -ENOTSUP, 1);
    p.pic_fields.bits.weighted_bipred_flag = 0;
    p.ReferenceFrames[1].flags = VA_PICTURE_HEVC_RPS_ST_CURR_AFTER;
    expect_mode(VAProfileHEVCMain, &p, &s, 1, -EINVAL, 1);
    p.ReferenceFrames[1].flags = 0;
    s.param.collocated_ref_idx = 1;
    expect_mode(VAProfileHEVCMain, &p, &s, 1, -EINVAL, 1);
    s.param.collocated_ref_idx = 2;
    s.param.LongSliceFlags.fields.mvd_l1_zero_flag = 0;
    expect_mode(VAProfileHEVCMain, &p, &s, 1, -EINVAL, 1);
    s.param.LongSliceFlags.fields.mvd_l1_zero_flag = 1;
    s.param.RefPicList[1][1] = 1; /* A retained (unused) picture cannot enter L1. */
    expect_mode(VAProfileHEVCMain, &p, &s, 1, -EINVAL, 1);
}

int main(void)
{
    VAPictureParameterBufferHEVC p = {
        .CurrPic.picture_id = 1,
        .pic_width_in_luma_samples = 32, .pic_height_in_luma_samples = 32,
        .log2_diff_max_min_luma_coding_block_size = 2,
        .log2_diff_max_min_transform_block_size = 3,
        .sps_max_dec_pic_buffering_minus1 = 4, .num_short_term_ref_pic_sets = 1,
        .pic_fields.bits.chroma_format_idc = 1,
        .slice_parsing_fields.bits = {.RapPicFlag = 1, .IdrPicFlag = 1, .IntraPicFlag = 1},
    };
    for (unsigned i = 0; i < 15; i++)
        p.ReferenceFrames[i].flags = VA_PICTURE_HEVC_INVALID;
    struct cc_hevc_slice s = {
        .data = idr, .size = sizeof(idr),
        .param = {
            .slice_data_size = sizeof(idr), .slice_data_byte_offset = 3,
            .LongSliceFlags.fields = {.LastSliceOfPic = 1, .slice_type = 2},
        },
    };
    expect(VAProfileHEVCMain, &p, &s, 0);
    compare_length4(VAProfileHEVCMain, p, s);
    compare_length4(VAProfileHEVCMain10, p, s);
    p.bit_depth_luma_minus8 = p.bit_depth_chroma_minus8 = 2;
    expect(VAProfileHEVCMain10, &p, &s, 0);
    expect(VAProfileHEVCMain, &p, &s, -ENOTSUP);
    p.bit_depth_luma_minus8 = p.bit_depth_chroma_minus8 = 0;
    p.slice_parsing_fields.value = 0;
    check_modified_b(p);
    p.CurrPic.pic_order_cnt = 1;
    p.ReferenceFrames[0] = (VAPictureHEVC){
        .picture_id = 2, .flags = VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE
    };
    p.st_rps_bits = 7;
    s.data = direct;
    s.size = s.param.slice_data_size = sizeof(direct);
    s.param.slice_data_byte_offset = 5;
    s.param.LongSliceFlags.fields.slice_type = 1;
    expect(VAProfileHEVCMain, &p, &s, 0);
    compare_length4(VAProfileHEVCMain, p, s);
    compare_length4(VAProfileHEVCMain10, p, s);
    puts("HEVC UHD Main8/Main10 I/P: Annex B and length4 NAL bytes/order match");
    puts("HEVC length4 prefix: Main8/Main10 single last P matches full AU; IDR and non-UHD rejected");
    s.param.slice_data_byte_offset--;
    expect(VAProfileHEVCMain, &p, &s, -EINVAL);
    s.param.slice_data_byte_offset++;
    s.param.RefPicList[0][0] = 1;
    expect(VAProfileHEVCMain, &p, &s, -EINVAL);
    s.param.RefPicList[0][0] = 0;
    s.data = sps_selected;
    p.st_rps_bits = 0;
    expect(VAProfileHEVCMain, &p, &s, -ENOTSUP);
    expect_mode(VAProfileHEVCMain, &p, &s, 1, -ENOTSUP, 1);
    s.data = sps_predicted;
    p.st_rps_bits = 7;
    expect(VAProfileHEVCMain, &p, &s, -ENOTSUP);
    expect_mode(VAProfileHEVCMain, &p, &s, 1, -ENOTSUP, 1);
    s.data = retention;
    p.st_rps_bits = 9;
    p.CurrPic.pic_order_cnt = 2;
    p.ReferenceFrames[0].pic_order_cnt = 1;
    p.ReferenceFrames[1] = (VAPictureHEVC){.picture_id = 3, .pic_order_cnt = 0};
    expect(VAProfileHEVCMain, &p, &s, 0);
    p.ReferenceFrames[1].flags = VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE;
    expect(VAProfileHEVCMain, &p, &s, -EINVAL);
}
