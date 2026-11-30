#include "h263_decode.h"

#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv)
{
    assert(argc == 8);
    unsigned width = atoi(argv[1]), height = atoi(argv[2]), type = atoi(argv[3]);
    unsigned quant = atoi(argv[4]), tr = atoi(argv[5]);
    size_t original_size = atoi(argv[6]);
    unsigned reject = atoi(argv[7]);
    assert(original_size >= 7);
    uint8_t *source = malloc(original_size);
    assert(source && fread(source, 1, original_size, stdin) == original_size);

    VASurfaceID previous = type == 1 ? 42 : VA_INVALID_ID;
    VAPictureParameterBufferMPEG4 pic = {
        .vop_width = width, .vop_height = height,
        .forward_reference_picture = previous, .backward_reference_picture = VA_INVALID_ID,
        .vol_fields.bits = { .short_video_header = 1, .chroma_format = 1,
                            .obmc_disable = 1, .resync_marker_disable = 1 },
        .vop_fields.bits = { .vop_coding_type = type, .intra_dc_vlc_thr = 7 },
        .num_gobs_in_vop = height / 16, .num_macroblocks_in_gob = width / 16,
    };
    struct cc_h263_slice s = {
        .param = { .slice_data_size = original_size - 6, .macroblock_offset = 2,
                   .quant_scale = quant },
        .data = source + 6, .size = original_size - 6,
    };
    const uint8_t *header = source;
    uint8_t bad_byte;
    switch (reject) {
    case 2: header = NULL; break;
    case 3: s.param.macroblock_offset = 3; break;
    case 4: previous = VA_INVALID_ID; break;
    case 5: pic.vol_fields.bits.interlaced = 1; break;
    case 6: s.param.slice_data_flag = VA_SLICE_DATA_FLAG_BEGIN; break;
    case 7: bad_byte = s.data[0] ^ 1; s.data = &bad_byte; break;
    default: break;
    }
    uint8_t *au = source;
    size_t size = 1;
    int rc = cc_h263_au(tr, previous, header, 7, &pic, &s, 1, &au, &size);
    if (reject) {
        assert(rc < 0 && !au && !size);
    } else {
        assert(rc == 0 && size == original_size);
        assert(fwrite(au, 1, size, stdout) == size);
        free(au);
    }
    free(source);
    return 0;
}
