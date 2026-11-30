/* Pure software contract test: use SDK declarations with local fake symbols.
 * Run via make rust-check-encode CEDAR_INCLUDE_DIR=/path/to/a733/usr/include.
 */
#define _GNU_SOURCE
#define _FILE_OFFSET_BITS 64

#include "cedar_encode.h"
#include <memoryAdapter.h>
#include <vencoder.h>

#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/vfs.h>
#include <unistd.h>

static VideoEncoder handle;
static VENC_CODEC_TYPE codec;
static VencInputBuffer queued;
static int held_fd = -1;
static uint32_t address = 0x10000;
static enum { NONE, CREATED, INITIALIZED, MAPPED, QUEUED, ENCODED, USED,
              STOPPED, UNMAPPED, BORROWED } phase;
static bool no_device, non_cma, no_ack, bad_packet, non_key;
static bool ve2_access = true, heap_access;
static unsigned force_count;
static enum cc_encode_profile h264_profile = CC_ENCODE_H264_HIGH;
static uint8_t *mock_headers, *mock_frame;
static size_t mock_headers_size, mock_frame_size;
static uint8_t header[] = {0, 0, 0, 1, 0x67, 0x64};
static uint8_t head[] = {0, 0};
static uint8_t tail[] = {1, 0x65};
static uint8_t last[] = {0x88};
static uint8_t jpeg[] = {0xff, 0xd8, 0xff, 0xd9};

int __wrap_stat64(const char *path, struct stat *st)
{
    bool exists;
    if (strcmp(path, "/dev/cedar_dev_ve2") == 0) {
        exists = !no_device;
    } else {
        assert(strncmp(path, "/dev/dma_heap/", 14) == 0);
        exists = strcmp(path, "/dev/dma_heap/reserved") == 0;
    }
    if (!exists) {
        errno = ENOENT;
        return -1;
    }
    st->st_mode = S_IFCHR;
    return 0;
}

int __wrap_faccessat(int dirfd, const char *path, int mode, int flags)
{
    assert(dirfd == AT_FDCWD && mode == (R_OK | W_OK) && flags == AT_EACCESS);
    bool permitted;
    if (strcmp(path, "/dev/cedar_dev_ve2") == 0) {
        permitted = ve2_access;
    } else {
        assert(strcmp(path, "/dev/dma_heap/reserved") == 0);
        permitted = heap_access;
    }
    if (permitted)
        return 0;
    errno = EACCES;
    return -1;
}

int __wrap_fstatfs64(int fd, struct statfs *fs)
{
    assert(fcntl(fd, F_GETFD) & FD_CLOEXEC);
    fs->f_type = 0x444d4142;
    return 0;
}

FILE *__wrap_fopen64(const char *path, const char *mode)
{
    static char cma[] = "pos:\t0\nexp_name:\treserved\n";
    static char system[] = "pos:\t0\nexp_name:\tsystem\n";
    assert(strncmp(path, "/proc/self/fdinfo/", 18) == 0);
    assert(strcmp(mode, "re") == 0);
    return non_cma ? fmemopen(system, sizeof(system) - 1, "r")
                   : fmemopen(cma, sizeof(cma) - 1, "r");
}

static unsigned get_offset(void)
{
    return 0;
}

struct ScMemOpsS *MemAdapterGetOpsS(void)
{
    static struct ScMemOpsS ops = { .get_ve_addr_offset = get_offset };
    return &ops;
}

VideoEncoder *VideoEncCreate(VENC_CODEC_TYPE type)
{
    assert(phase == NONE);
    phase = CREATED;
    codec = type;
    return &handle;
}

int VideoEncSetParameter(VideoEncoder *enc, VENC_INDEXTYPE index, void *data)
{
    assert(enc == &handle);
    switch (index) {
    case VENC_IndexParamJpegEncMode:
        assert(codec == VENC_CODEC_JPEG && phase == CREATED && *(int *)data == 0);
        break;
    case VENC_IndexParamJpegQuality:
        assert(codec == VENC_CODEC_JPEG && phase == CREATED && *(int *)data == 75);
        break;
    case VENC_IndexParamH264Param: {
        const VencH264Param *p = data;
        bool baseline = h264_profile == CC_ENCODE_H264_BASELINE ||
                        h264_profile == CC_ENCODE_H264_CONSTRAINED_BASELINE;
        assert(codec == VENC_CODEC_H264 && phase == CREATED &&
               p->sProfileLevel.nProfile == (baseline ? VENC_H264ProfileBaseline :
                   h264_profile == CC_ENCODE_H264_MAIN ? VENC_H264ProfileMain :
                   VENC_H264ProfileHigh) &&
               p->bEntropyCodingCABAC == !baseline &&
               p->sProfileLevel.nLevel == VENC_H264Level31 && p->nFramerate == 30 &&
               p->nBitrate == 1000000 && p->nMaxKeyInterval == 30 &&
               p->sQPRange.nMinqp == 18 && p->sQPRange.nMaxPqp == 40 &&
               p->sQPRange.nQpInit == 26 && p->sGopParam.eGopMode == AW_NORMALP &&
               p->sRcParam.eRcMode == AW_CBR);
        break;
    }
    case VENC_IndexParamH264ConstraintFlag: {
        const VencH264ConstraintFlag *p = data;
        assert(codec == VENC_CODEC_H264 && phase == CREATED &&
               h264_profile != CC_ENCODE_H264_HIGH &&
               p->constraint_0 == (h264_profile != CC_ENCODE_H264_MAIN) &&
               p->constraint_1 == (h264_profile != CC_ENCODE_H264_BASELINE) &&
               !p->constraint_2 && !p->constraint_3 && !p->constraint_4 &&
               !p->constraint_5 && !p->reserve_zero);
        break;
    }
    case VENC_IndexParamH265Param: {
        const VencH265Param *p = data;
        assert(codec == VENC_CODEC_H265 && phase == CREATED &&
               p->sProfileLevel.nProfile == VENC_H265ProfileMain &&
               p->sProfileLevel.nLevel == VENC_H265Level4 && p->nGopSize == 1 &&
               p->idr_period == 30 && p->nIntraPeriod == 30);
        break;
    }
    case VENC_IndexParamForceKeyFrame:
        assert(codec != VENC_CODEC_JPEG && phase == MAPPED && *(int *)data == 1);
        force_count++;
        break;
    default:
        assert(0);
    }
    return 0;
}

int VideoEncInit(VideoEncoder *enc, VencBaseConfig *base)
{
    assert(enc == &handle && phase == CREATED && base->memops == MemAdapterGetOpsS());
    assert(base->nInputWidth == 96 && base->nInputHeight == 48 &&
           base->nDstWidth == 96 && base->nDstHeight == 48 && base->nStride == 128 &&
           base->eInputFormat == VENC_PIXEL_YUV420SP);
    phase = INITIALIZED;
    return 0;
}

int VideoEncGetParameter(VideoEncoder *enc, VENC_INDEXTYPE index, void *data)
{
    assert(enc == &handle && phase == INITIALIZED);
    assert((codec == VENC_CODEC_H264 && index == VENC_IndexParamH264SPSPPS) ||
           (codec == VENC_CODEC_H265 && index == VENC_IndexParamH265Header));
    *(VencHeaderData *)data = mock_headers ?
        (VencHeaderData){ mock_headers, mock_headers_size } :
        (VencHeaderData){ header, sizeof(header) };
    return 0;
}

void VideoEncoderGetVeIommuAddr(VideoEncoder *enc, struct user_iommu_param *map)
{
    assert(enc == &handle && phase == INITIALIZED && map->iommu_addr == 0 &&
           fcntl(map->fd, F_GETFD) >= 0);
    held_fd = map->fd;
    map->iommu_addr = address;
    phase = MAPPED;
}

int AddOneInputBuffer(VideoEncoder *enc, VencInputBuffer *in)
{
    assert(enc == &handle && phase == MAPPED && fcntl(held_fd, F_GETFD) >= 0);
    assert(in->nShareBufFd == -1 && !in->pAddrVirY && !in->pAddrVirC &&
           !in->bAllocMemSelf && (uintptr_t)in->pAddrPhyY == address + 64 &&
           (uintptr_t)in->pAddrPhyC == address + 8256);
    queued = *in;
    phase = QUEUED;
    return 0;
}

int VideoEncodeOneFrame(VideoEncoder *enc)
{
    assert(enc == &handle && phase == QUEUED && fcntl(held_fd, F_GETFD) >= 0);
    phase = ENCODED;
    return 0;
}

int AlreadyUsedInputBuffer(VideoEncoder *enc, VencInputBuffer *in)
{
    assert(enc == &handle && phase == ENCODED && fcntl(held_fd, F_GETFD) >= 0);
    assert(in->nShareBufFd == -1);
    if (no_ack)
        return -1;
    *in = queued;
    phase = USED;
    return 0;
}

int VideoEncUnInit(VideoEncoder *enc)
{
    assert(enc == &handle && phase == ENCODED && no_ack &&
           fcntl(held_fd, F_GETFD) >= 0);
    phase = STOPPED;
    return 0;
}

void VideoEncoderFreeVeIommuAddr(VideoEncoder *enc, struct user_iommu_param *map)
{
    assert(enc == &handle && (phase == USED || phase == MAPPED || phase == STOPPED));
    assert(map->fd == held_fd && map->iommu_addr == address &&
           fcntl(held_fd, F_GETFD) >= 0);
    phase = phase == MAPPED ? INITIALIZED : UNMAPPED;
}

int ValidBitstreamFrameNum(VideoEncoder *enc)
{
    assert(enc == &handle && phase == UNMAPPED && fcntl(held_fd, F_GETFD) < 0);
    return 1;
}

int GetOneBitstreamFrame(VideoEncoder *enc, VencOutputBuffer *out)
{
    assert(enc == &handle && phase == UNMAPPED);
    phase = BORROWED;
    out->nPts = queued.nPts;
    out->nFlag = non_key ? 0 : VENC_BUFFERFLAG_KEYFRAME;
    if (mock_frame) {
        out->pData0 = mock_frame;
        out->nSize0 = mock_frame_size;
    } else if (codec == VENC_CODEC_JPEG) {
        out->pData0 = jpeg;
        out->nSize0 = sizeof(jpeg);
    } else {
        out->pData0 = head;
        out->nSize0 = sizeof(head);
        out->pData1 = bad_packet ? NULL : tail;
        out->nSize1 = sizeof(tail);
        out->pData2 = last;
        out->nSize2 = sizeof(last);
    }
    return 0;
}

int FreeOneBitStreamFrame(VideoEncoder *enc, VencOutputBuffer *out)
{
    assert(enc == &handle && phase == BORROWED && out->nSize0);
    phase = INITIALIZED;
    return 0;
}

void VideoEncDestroy(VideoEncoder *enc)
{
    assert(enc == &handle && (phase == INITIALIZED || (phase == UNMAPPED && no_ack)));
    phase = NONE;
}

/* Real x264 SPS/PPS + I/P from 96x48 synthetic gray at level 3.1,
 * ref=1, bframes=0, weightp=0, psy=0, chroma-qp-offset=0.
 * Baseline tests clear only set1 in the test SPS; the encoder never edits it. */
static uint8_t cb_headers[] = {
    0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0xda, 0x19, 0xec, 0x04, 0x40,
    0, 0, 3, 0, 0x40, 0, 0, 0x0f, 0x03, 0xc6, 0x0c, 0xa8,
    0, 0, 0, 1, 0x68, 0xce, 0x0f, 0xc8,
};
static uint8_t main_headers[] = {
    0, 0, 0, 1, 0x67, 0x4d, 0x40, 0x1f, 0xda, 0x19, 0xec, 0x04, 0x40,
    0, 0, 3, 0, 0x40, 0, 0, 0x0f, 0x03, 0xc6, 0x0c, 0xa8,
    0, 0, 0, 1, 0x68, 0xee, 0x0f, 0xc8,
};
static uint8_t cb_idr[] = {
    0, 0, 1, 0x65, 0x88, 0x84, 0x0a, 0xf2, 0x62, 0x80, 0x01, 0x79, 0x39,
    0x39, 0x39, 0x39, 0x3a, 0xeb, 0xae, 0xba, 0xeb, 0xae, 0xba, 0xeb, 0xae, 0xbc,
};
static uint8_t main_idr[] = {
    0, 0, 1, 0x65, 0x88, 0x84, 0x0a, 0xff, 0xfe, 0xf6, 0x73, 0x7c, 0x25,
    0x72, 0x58, 0xe3, 0x79, 0x92, 0xf7, 0x2c, 0xbe, 0xc3, 0x17, 0xfe, 0x6c,
    0xd4, 0x80, 0x2d, 0x3c, 0x44, 0xb8, 0x8b, 0x41,
};
static uint8_t cb_p[] = {0, 0, 0, 1, 0x41, 0x9a, 0x20, 0x27, 0xc2, 0x70};
static uint8_t main_p[] = {0, 0, 0, 1, 0x41, 0x9a, 0x22, 0x13, 0xff, 0xfd, 0xf1, 0x51, 0xc0};

struct verification_mock {
    unsigned calls;
    int verdict;
};

static int verify_picture(void *opaque, const uint8_t *data, size_t size, bool key)
{
    struct verification_mock *mock = opaque;
    size_t prefix = key ? mock_headers_size : 0;
    assert(size == prefix + mock_frame_size);
    assert(memcmp(data, mock_headers, prefix) == 0 &&
           memcmp(data + prefix, mock_frame, mock_frame_size) == 0);
    mock->calls++;
    return mock->verdict;
}

static void experimental_profiles(struct cc_encode_config cfg, const struct cc_encode_input *in)
{
    const enum cc_encode_profile profiles[] = {
        CC_ENCODE_H264_BASELINE, CC_ENCODE_H264_CONSTRAINED_BASELINE, CC_ENCODE_H264_MAIN,
    };
    struct verification_mock verified = {0};
    struct cc_encode_packet packet = {0};
    struct cc_encoder *enc = NULL;

    for (size_t i = 0; i < sizeof(profiles) / sizeof(profiles[0]); i++) {
        bool main = profiles[i] == CC_ENCODE_H264_MAIN;
        cfg.profile = h264_profile = profiles[i];
        assert(cc_encode_validate_config(&cfg) == 0);
        assert(cc_encode_available(cfg.profile) == 0);
        cfg.verify_experimental_h264 = NULL;
        cfg.verify_opaque = NULL;
        assert(cc_encode_open(&enc, &cfg) == -ENOTSUP && !enc && phase == NONE);
        cfg.verify_experimental_h264 = verify_picture;
        cfg.verify_opaque = &verified;
        mock_headers = main ? main_headers : cb_headers;
        mock_headers_size = main ? sizeof(main_headers) : sizeof(cb_headers);
        mock_frame = main ? main_idr : cb_idr;
        mock_frame_size = main ? sizeof(main_idr) : sizeof(cb_idr);
        cb_headers[6] = h264_profile == CC_ENCODE_H264_BASELINE ? 0x80 : 0xc0;
        unsigned calls = verified.calls;
        /* Reject profile/constraint/level or PPS entropy mismatches at open. */
        const size_t offsets[] = { 5, 6, 7, 30 };
        const uint8_t changes[] = { 0x20, 0x40, 0x01, 0x20 };
        for (size_t j = 0; j < sizeof(offsets) / sizeof(offsets[0]); j++) {
            mock_headers[offsets[j]] ^= changes[j];
            assert(cc_encode_open(&enc, &cfg) == -EPROTO && !enc && phase == NONE);
            mock_headers[offsets[j]] ^= changes[j];
        }
        if (main) {
            /* Add a PPS extension with transform_8x8_mode_flag == 1. */
            main_headers[32] = 0xcb;
            assert(cc_encode_open(&enc, &cfg) == -EPROTO && !enc && phase == NONE);
            main_headers[32] = 0xc8;
        }
        assert(cc_encode_open(&enc, &cfg) == 0);
        assert(cc_encode_submit(enc, in, &packet) == 0 && packet.key_frame);
        assert(verified.calls == calls + 1);
        cc_encode_packet_free(&packet);
        mock_frame = main ? main_p : cb_p;
        mock_frame_size = main ? sizeof(main_p) : sizeof(cb_p);
        struct cc_encode_input p = *in;
        p.force_key = false;
        p.pts++;
        non_key = true;
        assert(cc_encode_submit(enc, &p, &packet) == 0 && !packet.key_frame);
        cc_encode_packet_free(&packet);
        /* Headers are valid but the verifier rejects a bad entropy payload. */
        verified.verdict = -EBADMSG;
        assert(cc_encode_submit(enc, &p, &packet) == -EBADMSG && !packet.data);
        assert(phase == NONE && verified.calls == calls + 3);
        cc_encode_close(enc);
        verified.verdict = 0;
        non_key = false;
        /* An in-band High SPS is rejected before the verifier sees it. */
        assert(cc_encode_open(&enc, &cfg) == 0);
        mock_frame = mock_headers;
        mock_frame_size = mock_headers_size;
        mock_headers[5] = 100;
        assert(cc_encode_submit(enc, in, &packet) == -EPROTO && !packet.data);
        assert(phase == NONE && verified.calls == calls + 3);
        mock_headers[5] = main ? 77 : 66;
        cc_encode_close(enc);
    }
    mock_headers = mock_frame = NULL;
    h264_profile = CC_ENCODE_H264_HIGH;
}

static void uhd_config_and_layout(void)
{
    const unsigned uv_offset = 3840 * 2176;
    const unsigned size = uv_offset + uv_offset / 2;
    const struct cc_encode_config avc = {
        .profile = CC_ENCODE_H264_HIGH, .width = 3840, .height = 2160, .pitch = 3840,
        .fps = 30, .gop = 30, .bitrate = 8000000, .level = 51,
    };
    const struct cc_encode_config jpeg_uhd = {
        .profile = CC_ENCODE_JPEG_BASELINE, .width = 3840, .height = 2160,
        .pitch = 3840, .jpeg_quality = 50,
    };
    int fd = memfd_create("uhd-layout-mock", MFD_CLOEXEC);
    assert(fd >= 0 && ftruncate(fd, size) == 0);
    struct cc_encode_input in = {
        .fd = fd, .size = size, .pitch = 3840, .uv_offset = uv_offset,
        .width = 3840, .height = 2160,
    };
    assert(cc_encode_validate_input(&avc, &in) == 0);
    assert(cc_encode_validate_input(&jpeg_uhd, &in) == 0);
    in.uv_offset = 3840 * 2160;
    assert(cc_encode_validate_input(&avc, &in) == -ENOTSUP);
    in.uv_offset = uv_offset;
    in.size--;
    assert(cc_encode_validate_input(&jpeg_uhd, &in) == -ENOTSUP);
    in.size = size;
    in.height = 2176;
    assert(cc_encode_validate_input(&avc, &in) == -EINVAL);
    close(fd);

    struct cc_encode_config bad = avc;
    bad.level = 42;
    assert(cc_encode_validate_config(&bad) == -EINVAL);
    bad = avc;
    bad.gop = 29;
    assert(cc_encode_validate_config(&bad) == -EINVAL);
    bad = avc;
    bad.bitrate = 7999999;
    assert(cc_encode_validate_config(&bad) == -EINVAL);
    bad = avc;
    bad.fps = 30000;
    bad.fps_den = 1001;
    assert(cc_encode_validate_config(&bad) == -EINVAL);
    bad = avc;
    bad.profile = CC_ENCODE_HEVC_MAIN;
    assert(cc_encode_validate_config(&bad) == -EINVAL);
    bad = jpeg_uhd;
    bad.jpeg_quality = 51;
    assert(cc_encode_validate_config(&bad) == -EINVAL);
    bad = jpeg_uhd;
    bad.pitch = 3872;
    assert(cc_encode_validate_config(&bad) == -EINVAL);
}

int main(void)
{
    uhd_config_and_layout();
    struct cc_encode_config cfg = {
        .profile = CC_ENCODE_H264_HIGH, .width = 96, .height = 48, .pitch = 128,
        .fps = 30000, .fps_den = 1001, .gop = 30, .bitrate = 1000000,
        .level = 31, .qp_min = 18, .qp_max = 40, .qp_init = 26,
    };
    assert(cc_encode_validate_config(&cfg) == -ENOTSUP);
    cfg.fps_den = 1000;
    assert(cc_encode_validate_config(&cfg) == 0);

    struct cc_encoder *enc = NULL;
    no_device = true;
    assert(cc_encode_available(CC_ENCODE_H264_HIGH) == 0);
    assert(cc_encode_open(&enc, &cfg) == -ENODEV && !enc && phase == NONE);
    no_device = false;
    assert(cc_encode_available(CC_ENCODE_H264_HIGH) == 0); /* reserved 0600 */
    heap_access = true;
    ve2_access = false;
    assert(cc_encode_available(CC_ENCODE_HEVC_MAIN) == 0);
    ve2_access = true;
    assert(cc_encode_available(CC_ENCODE_H264_HIGH) == 1);
    assert(cc_encode_available(CC_ENCODE_HEVC_MAIN) == 1);
    assert(cc_encode_available(CC_ENCODE_JPEG_BASELINE) == 1);
    assert(cc_encode_available(CC_ENCODE_H264_MAIN) == 0);
    assert(phase == NONE);
    heap_access = false;

    int input_fd = memfd_create("fake-dmabuf", MFD_CLOEXEC);
    assert(input_fd >= 0 && ftruncate(input_fd, 16384) == 0);
    struct cc_encode_input in = {
        .fd = input_fd, .size = 16384, .pitch = 128, .y_offset = 64, .uv_offset = 8256,
        .width = 96, .height = 48, .pts = 12345, .force_key = true,
    };
    struct cc_encode_packet packet = {0};
    /* A trusted external heap fd needs no permission to allocate new ones. */
    assert(cc_encode_validate_input(&cfg, &in) == 0 && phase == NONE);
    assert(fcntl(input_fd, F_GETFD) >= 0);
    in.size++;
    assert(cc_encode_validate_input(&cfg, &in) == -ENOTSUP && phase == NONE);
    in.size--;
    assert(cc_encode_open(&enc, &cfg) == 0);
    in.uv_offset -= 32;
    assert(cc_encode_validate_input(&cfg, &in) == -ENOTSUP && phase == INITIALIZED);
    assert(cc_encode_submit(enc, &in, &packet) == -ENOTSUP && phase == INITIALIZED);
    in.uv_offset += 32;
    non_cma = true;
    assert(cc_encode_validate_input(&cfg, &in) == -ENOTSUP && phase == INITIALIZED);
    assert(cc_encode_submit(enc, &in, &packet) == -ENOTSUP && phase == INITIALIZED);
    non_cma = false;
    address = 0;
    assert(cc_encode_submit(enc, &in, &packet) == -ENOTSUP && phase == INITIALIZED);
    assert(fcntl(held_fd, F_GETFD) < 0);
    address = 0xfffff000;
    assert(cc_encode_submit(enc, &in, &packet) == -ENOTSUP && phase == INITIALIZED);
    address = 0x10000;
    assert(cc_encode_submit(enc, &in, &packet) == 0 && fcntl(input_fd, F_GETFD) >= 0);
    assert(force_count == 1 && packet.key_frame && packet.pts == in.pts &&
           packet.size == sizeof(header) + sizeof(head) + sizeof(tail) + sizeof(last));
    assert(memcmp(packet.data, header, sizeof(header)) == 0 &&
           memcmp(packet.data + sizeof(header), "\0\0\1\x65\x88", 5) == 0);
    cc_encode_packet_free(&packet);
    assert(!packet.data);
    non_key = true;
    in.force_key = false;
    ++in.pts;
    assert(cc_encode_submit(enc, &in, &packet) == 0 && !packet.key_frame);
    assert(packet.pts == in.pts && packet.size == 5);
    cc_encode_packet_free(&packet);
    non_key = false;
    no_ack = true;
    assert(cc_encode_submit(enc, &in, &packet) == -EIO && !packet.data);
    assert(phase == NONE && fcntl(held_fd, F_GETFD) < 0);
    assert(cc_encode_submit(enc, &in, &packet) == -EIO);
    cc_encode_close(enc);
    no_ack = false;
    in.force_key = true;
    experimental_profiles(cfg, &in);

    cfg.profile = CC_ENCODE_HEVC_MAIN;
    cfg.level = 0;
    assert(cc_encode_open(&enc, &cfg) == 0);
    bad_packet = true;
    assert(cc_encode_submit(enc, &in, &packet) == -EPROTO && !packet.data);
    assert(phase == NONE && fcntl(held_fd, F_GETFD) < 0);
    cc_encode_close(enc);
    bad_packet = false;

    cfg = (struct cc_encode_config){
        .profile = CC_ENCODE_JPEG_BASELINE, .width = 96, .height = 48, .pitch = 128,
        .jpeg_quality = 75,
    };
    assert(cc_encode_open(&enc, &cfg) == 0);
    assert(cc_encode_submit(enc, &in, &packet) == 0 && packet.key_frame);
    assert(packet.pts == in.pts && packet.size == sizeof(jpeg) &&
           memcmp(packet.data, jpeg, sizeof(jpeg)) == 0);
    cc_encode_packet_free(&packet);
    cc_encode_close(enc);
    assert(phase == NONE);
    close(input_fd);
    puts("cedar encoder software contract: PASS");
    return 0;
}
