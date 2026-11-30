/* Compare decoder behavior at every coded packet, not by display PTS:
 * hidden VP8 alt-ref packets can share PTS with visible packets. */
#include <vpx/vp8dx.h>
#include <vpx/vpx_decoder.h>

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static unsigned le16(const uint8_t *p) { return p[0] | p[1] << 8; }

static unsigned read_packet(FILE *f, uint8_t **data, uint8_t hdr[12])
{
    size_t n = fread(hdr, 1, 12, f);
    *data = NULL;
    if (!n) {
        assert(feof(f));
        return 0;
    }
    assert(n == 12);
    unsigned size = le16(hdr) | (uint32_t)le16(hdr + 2) << 16;
    assert(size > 10 && size < 0x1000000);
    *data = malloc(size);
    assert(*data && fread(*data, 1, size, f) == size);
    return size;
}

static int same_pixels(const vpx_image_t *a, const vpx_image_t *b)
{
    assert(a->fmt == VPX_IMG_FMT_I420 && b->fmt == VPX_IMG_FMT_I420 &&
           a->d_w == b->d_w && a->d_h == b->d_h);
    for (unsigned p = 0; p < 3; p++) {
        unsigned w = (a->d_w + (p != 0)) >> (p != 0);
        unsigned h = (a->d_h + (p != 0)) >> (p != 0);
        for (unsigned y = 0; y < h; y++)
            if (memcmp(a->planes[p] + y * a->stride[p],
                       b->planes[p] + y * b->stride[p], w))
                return 0;
    }
    return 1;
}

static void init_ref(vpx_ref_frame_t *ref, unsigned w, unsigned h)
{
    /* VP8_COPY_REFERENCE also writes reference borders. Use a viewport
     * inside an allocation with space for libvpx's 32-pixel borders. */
    assert(!(w % 16) && !(h % 16));
    assert(vpx_img_alloc(&ref->img, VPX_IMG_FMT_I420, w + 64, h + 64, 1));
    assert(vpx_img_set_rect(&ref->img, 32, 32, w, h) == 0);
}

int main(int argc, char **argv)
{
    assert(argc == 3);
    FILE *a = fopen(argv[1], "rb"), *b = fopen(argv[2], "rb");
    uint8_t ha[32], hb[32];
    assert(a && b && fread(ha, 1, 32, a) == 32 && fread(hb, 1, 32, b) == 32);
    assert(!memcmp(ha, hb, 32) && !memcmp(ha + 8, "VP80", 4));
    unsigned w = le16(ha + 12), h = le16(ha + 14);

    vpx_codec_ctx_t da, db;
    vpx_codec_dec_cfg_t cfg = { .threads = 1 };
    assert(vpx_codec_dec_init(&da, vpx_codec_vp8_dx(), &cfg, 0) == VPX_CODEC_OK);
    assert(vpx_codec_dec_init(&db, vpx_codec_vp8_dx(), &cfg, 0) == VPX_CODEC_OK);
    vpx_ref_frame_t ra, rb, last_hidden;
    init_ref(&ra, w, h);
    init_ref(&rb, w, h);
    init_ref(&last_hidden, w, h);
    last_hidden.frame_type = VP8_ALTR_FRAME;

    unsigned frames = 0, common = 0, hidden = 0, scaled = 0, hidden_uses = 0;
    int alt_is_hidden = 0, hidden_was_used = 0;
    for (;;) {
        uint8_t *pa, *pb;
        unsigned size = read_packet(a, &pa, ha);
        assert(read_packet(b, &pb, hb) == size);
        if (!size)
            break;
        assert(!memcmp(ha, hb, 12));
        int show = !!(pa[0] & 16), inter = pa[0] & 1;
        assert(pb[0] == (pa[0] | 16));
        if (!inter) {
            assert(!memcmp(pa + 1, pb + 1, 6) && pa[8] == pb[8]);
            assert(pb[7] == (pa[7] & 63) && pb[9] == (pa[9] & 63));
            scaled += !!((pa[7] | pa[9]) & 192);
        }
        unsigned tag = inter ? 3 : 10;
        assert(!memcmp(pa + tag, pb + tag, size - tag));

        assert(vpx_codec_decode(&da, pa, size, NULL, 0) == VPX_CODEC_OK);
        assert(vpx_codec_decode(&db, pb, size, NULL, 0) == VPX_CODEC_OK);
        free(pa);
        free(pb);
        int used_a, used_b, update_a, update_b, corrupt_a, corrupt_b;
        assert(vpx_codec_control(&da, VP8D_GET_LAST_REF_USED, &used_a) == VPX_CODEC_OK);
        assert(vpx_codec_control(&db, VP8D_GET_LAST_REF_USED, &used_b) == VPX_CODEC_OK);
        assert(vpx_codec_control(&da, VP8D_GET_LAST_REF_UPDATES, &update_a) == VPX_CODEC_OK);
        assert(vpx_codec_control(&db, VP8D_GET_LAST_REF_UPDATES, &update_b) == VPX_CODEC_OK);
        assert(vpx_codec_control(&da, VP8D_GET_FRAME_CORRUPTED, &corrupt_a) == VPX_CODEC_OK);
        assert(vpx_codec_control(&db, VP8D_GET_FRAME_CORRUPTED, &corrupt_b) == VPX_CODEC_OK);
        assert(used_a == used_b && update_a == update_b && !corrupt_a && !corrupt_b);
        if (inter && show && alt_is_hidden && (used_a & VP8_ALTR_FRAME)) {
            hidden_uses++;
            hidden_was_used = 1;
        }
        vpx_codec_iter_t ia = NULL, ib = NULL;
        const vpx_image_t *fa = vpx_codec_get_frame(&da, &ia);
        const vpx_image_t *fb = vpx_codec_get_frame(&db, &ib);
        assert(fb && (!!fa == show));
        if (show) {
            assert(same_pixels(fa, fb));
            common++;
        } else {
            /* The sample must have true encoded alt-ref refreshes, not
             * visible frames with only their show bits toggled. */
            assert(inter && (update_a & VP8_ALTR_FRAME));
            assert(!hidden || hidden_was_used);
            hidden_was_used = 0;
            assert(vpx_codec_control(&da, VP8_COPY_REFERENCE, &last_hidden) == VPX_CODEC_OK);
            assert(same_pixels(&last_hidden.img, fb));
            hidden++;
        }
        assert(!vpx_codec_get_frame(&da, &ia) && !vpx_codec_get_frame(&db, &ib));

        /* Refresh controls report refresh flags, not slot-to-slot copies.
         * Compare all three reconstructed slots after every packet, so
         * copied and retained references are covered as well. */
        for (unsigned slot = VP8_LAST_FRAME; slot <= VP8_ALTR_FRAME; slot <<= 1) {
            ra.frame_type = rb.frame_type = slot;
            assert(vpx_codec_control(&da, VP8_COPY_REFERENCE, &ra) == VPX_CODEC_OK);
            assert(vpx_codec_control(&db, VP8_COPY_REFERENCE, &rb) == VPX_CODEC_OK);
            assert(same_pixels(&ra.img, &rb.img));
            if (slot == VP8_ALTR_FRAME)
                alt_is_hidden = hidden && same_pixels(&ra.img, &last_hidden.img);
        }
        frames++;
    }
    assert(common == 72 && hidden && scaled && hidden_was_used);
    assert(frames == common + hidden);
    printf("VP8: %u coded frames; %u common frames, %u hidden alt-ref frames, "
           "%u later visible alt-ref uses, %u scaled keyframe(s); "
           "ref masks and all three slots match\n",
           frames, common, hidden, hidden_uses, scaled);
    vpx_img_free(&ra.img);
    vpx_img_free(&rb.img);
    vpx_img_free(&last_hidden.img);
    assert(vpx_codec_destroy(&da) == VPX_CODEC_OK && vpx_codec_destroy(&db) == VPX_CODEC_OK);
    assert(!fclose(a) && !fclose(b));
    return 0;
}
