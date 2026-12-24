#define _GNU_SOURCE
#include <dlfcn.h>
#include <inttypes.h>
#include <link.h>
#include <memoryAdapter.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <vdecoder.h>

enum { WIDTH = 1920, HEIGHT = 1080, DECODE_LIMIT = 16 };
static const char plugin_path[] = "/usr/lib/aarch64-linux-gnu/libawmpeg2.so";

_Static_assert(VIDEO_CODEC_FORMAT_MPEG2 == 259 && PIXEL_FORMAT_YV12 == 4, "SDK enums");
_Static_assert(sizeof(VideoStreamDataInfo) == 0x40 && offsetof(VideoStreamDataInfo, nPts) == 16 &&
               offsetof(VideoStreamDataInfo, bIsFirstPart) == 32, "stream descriptor ABI");
_Static_assert(sizeof(VConfig) == 224 && offsetof(VConfig, eOutputPixelFormat) == 48 &&
               offsetof(VConfig, bGpuBufValid) == 84, "output config ABI");
_Static_assert(sizeof(VideoPicture) == 0x140 && offsetof(VideoPicture, nPts) == 64,
               "picture ABI");

struct au {
    int number, size, source_pts;
    int64_t sdk_pts_us;
    char *bytes;
};

struct replay {
    VideoDecoder *decoder;
    unsigned step, submitted, keyframes, frames, pictures, returned;
    unsigned first_keyframe_after_aus, first_picture_after_aus;
    int total_buffers;
};

static int read_au(struct au *au, const char *path)
{
    FILE *file = fopen(path, "rb");
    if (!file) {
        perror(path);
        return -1;
    }
    au->bytes = malloc((size_t)au->size);
    int ok = au->bytes && fread(au->bytes, 1, (size_t)au->size, file) == (size_t)au->size &&
             fgetc(file) == EOF && feof(file) && !ferror(file);
    if (fclose(file))
        ok = 0;
    if (!ok)
        fprintf(stderr, "AU%d: expected exactly %d bytes in %s\n", au->number, au->size, path);
    return ok ? 0 : -1;
}

static int report_sdk_object(struct dl_phdr_info *object, size_t size, void *unused)
{
    (void)size;
    (void)unused;
    if (object->dlpi_name[0])
        fprintf(stderr, "loaded %s\n", object->dlpi_name);
    return 0;
}

static int submit(struct replay *replay, const struct au *au)
{
    char *head = NULL, *ring = NULL;
    int head_size = 0, ring_size = 0;
    int rc = RequestVideoStreamBuffer(replay->decoder, au->size, &head, &head_size,
                                      &ring, &ring_size, 0);
    printf("{\"event\":\"stream_buffer\",\"au\":%d,\"rc\":%d,\"head_capacity\":%d,"
           "\"ring_capacity\":%d}\n", au->number, rc, head_size, ring_size);
    if (rc || !head || head_size <= 0 || ring_size < 0)
        return -1;

    int head_bytes = head_size < au->size ? head_size : au->size;
    int ring_bytes = au->size - head_bytes;
    if (ring_bytes && (!ring || ring_bytes > ring_size))
        return -1;
    memcpy(head, au->bytes, (size_t)head_bytes);
    if (ring_bytes)
        memcpy(ring, au->bytes + head_bytes, (size_t)ring_bytes);
    int head_equal = memcmp(head, au->bytes, (size_t)head_bytes) == 0;
    int ring_equal = !ring_bytes || memcmp(ring, au->bytes + head_bytes, (size_t)ring_bytes) == 0;
    printf("{\"event\":\"stream_write\",\"au\":%d,\"head_bytes\":%d,\"ring_bytes\":%d,"
           "\"head_equal\":%d,\"ring_equal\":%d}\n",
           au->number, head_bytes, ring_bytes, head_equal, ring_equal);
    if (!head_equal || !ring_equal)
        return -1;

    VideoStreamDataInfo stream = {
        .pData = head, .nLength = au->size, .nPts = au->sdk_pts_us, .nPcr = -1,
        .bIsFirstPart = 1, .bIsLastPart = 1, .bValid = 1,
    };
    rc = SubmitVideoStreamData(replay->decoder, &stream, 0);
    printf("{\"event\":\"submit\",\"au\":%d,\"rc\":%d,\"bytes\":%d,"
           "\"source_pts\":%d,\"source_tb_num\":1,\"source_tb_den\":15360,"
           "\"sdk_pts_us\":%" PRId64 ",\"first\":1,\"last\":1,\"valid\":1}\n",
           au->number, rc, au->size, au->source_pts, au->sdk_pts_us);
    if (rc == 0)
        ++replay->submitted;
    return rc;
}

static int64_t now_ns(void)
{
    struct timespec time;
    if (clock_gettime(CLOCK_MONOTONIC, &time) != 0) {
        perror("clock_gettime");
        exit(2);
    }
    return (int64_t)time.tv_sec * INT64_C(1000000000) + time.tv_nsec;
}

static int decode(struct replay *replay, int no_input_retry)
{
    int64_t begin = now_ns();
    int rc = DecodeVideoStream(replay->decoder, 0, 0, 0, 0);
    int64_t end = now_ns();
    int valid = ValidPictureNum(replay->decoder, 0);
    replay->total_buffers = TotalPictureBufferNum(replay->decoder, 0);
    int empty = EmptyPictureBufferNum(replay->decoder, 0);
    if (rc == VDECODE_RESULT_KEYFRAME_DECODED) {
        if (replay->keyframes++ == 0)
            replay->first_keyframe_after_aus = replay->submitted;
        ++replay->frames;
    } else if (rc == VDECODE_RESULT_FRAME_DECODED) {
        ++replay->frames;
    }
    printf("{\"event\":\"decode\",\"step\":%u,\"submitted_aus\":%u,\"retry_without_input\":%d,"
           "\"eos\":0,\"rc\":%d,\"begin_ns\":%" PRId64 ",\"end_ns\":%" PRId64 ","
           "\"elapsed_ns\":%" PRId64 ",\"valid_pictures\":%d,\"fbm_total\":%d,\"fbm_empty\":%d}\n",
           ++replay->step, replay->submitted, no_input_retry, rc, begin, end, end - begin,
           valid, replay->total_buffers, empty);
    return rc;
}

static const char *decode_phase(struct replay *replay, int *last_rc)
{
    for (unsigned i = 0; i < DECODE_LIMIT; ++i) {
        *last_rc = decode(replay, 0);
        switch (*last_rc) {
        case VDECODE_RESULT_KEYFRAME_DECODED:
            return "keyframe";
        case VDECODE_RESULT_NO_BITSTREAM:
            return "no_bitstream";
        case VDECODE_RESULT_OK:
        case VDECODE_RESULT_CONTINUE:
        case VDECODE_RESULT_FRAME_DECODED:
            break;
        case VDECODE_RESULT_NO_FRAME_BUFFER:
            return "no_frame_buffer";
        default:
            return "decode_error";
        }
    }
    return "decode_limit";
}

static int return_available_pictures(struct replay *replay, int64_t first_pts_us)
{
    for (int i = 0; i <= replay->total_buffers; ++i) {
        VideoPicture *pic = RequestPicture(replay->decoder, 0);
        if (!pic) {
            printf("{\"event\":\"picture_request\",\"available\":0}\n");
            return ValidPictureNum(replay->decoder, 0) > 0 ? -1 : 0;
        }
        int64_t pts = pic->nPts;
        printf("{\"event\":\"picture_request\",\"available\":1,\"pts_us\":%" PRId64 ","
               "\"pixel_format\":%d,\"id\":%d,\"buffer_id\":%d,\"fd\":%d,\"error\":%d,"
               "\"width\":%d,\"height\":%d,\"stride\":%d,\"crop\":[%d,%d,%d,%d]}\n",
               pts, pic->ePixelFormat, pic->nID, pic->nBufId, pic->nBufFd, pic->bFrameErrorFlag,
               pic->nWidth, pic->nHeight, pic->nLineStride,
               pic->nLeftOffset, pic->nTopOffset, pic->nRightOffset, pic->nBottomOffset);
        ++replay->pictures;
        if (pts == first_pts_us)
            replay->first_picture_after_aus = replay->submitted;
        int rc = ReturnPicture(replay->decoder, pic);
        printf("{\"event\":\"picture_return\",\"pts_us\":%" PRId64 ",\"rc\":%d,"
               "\"valid_pictures\":%d,\"fbm_empty\":%d}\n", pts, rc,
               ValidPictureNum(replay->decoder, 0), EmptyPictureBufferNum(replay->decoder, 0));
        if (rc)
            return -1;
        ++replay->returned;
    }
    return -1;
}

static int run(struct ScMemOpsS *mem, const struct au aus[2])
{
    struct replay replay = {0};
    const char *stop = "create_failed";
    int status = 1, last_rc = -99;
    replay.decoder = CreateVideoDecoder();
    if (!replay.decoder)
        goto done;

    VideoStreamInfo stream = {
        .eCodecFormat = VIDEO_CODEC_FORMAT_MPEG2, .nWidth = WIDTH, .nHeight = HEIGHT,
        .bIsFramePackage = 1,
    };
    VConfig config = {
        .eOutputPixelFormat = PIXEL_FORMAT_YV12, .bCalledByOmxFlag = 0, .bGpuBufValid = 0,
        .nAlignStride = 32, .memops = mem, .eCtlAfbcMode = DISABLE_AFBC_ALL_SIZE,
    };
    int rc = InitializeVideoDecoder(replay.decoder, &stream, &config);
    printf("{\"event\":\"init\",\"rc\":%d,\"codec\":%d,\"width\":%d,\"height\":%d,"
           "\"frame_package\":%d,\"output_format\":%d,\"called_by_omx\":%d,\"vbv\":%d,"
           "\"external_fbm\":%d,\"scale_down\":%d,\"secondary_output\":%d}\n",
           rc, stream.eCodecFormat, stream.nWidth, stream.nHeight, stream.bIsFramePackage,
           config.eOutputPixelFormat, config.bCalledByOmxFlag, config.nVbvBufferSize,
           config.bGpuBufValid, config.bScaleDownEn, config.bSecOutputEn);
    stop = "init_failed";
    if (rc || config.eOutputPixelFormat != PIXEL_FORMAT_YV12 || config.bGpuBufValid ||
        config.bScaleDownEn || config.bSecOutputEn || config.bIsSoftDecoderFlag)
        goto done;

    stop = "au1_submit_failed";
    if (submit(&replay, &aus[0]))
        goto done;
    stop = decode_phase(&replay, &last_rc);
    if (last_rc == VDECODE_RESULT_NO_BITSTREAM && replay.total_buffers > 0)
        last_rc = decode(&replay, 1);

    if (last_rc != VDECODE_RESULT_NO_BITSTREAM && last_rc != VDECODE_RESULT_KEYFRAME_DECODED)
        goto pictures;
    if (replay.total_buffers <= 0) {
        stop = "fbm_unavailable";
        goto pictures;
    }

    /* Keep the SDK's FBM untouched between phases, including the display queue. */
    stop = "au2_submit_failed";
    if (submit(&replay, &aus[1]))
        goto pictures;
    stop = decode_phase(&replay, &last_rc);
    if (last_rc == VDECODE_RESULT_KEYFRAME_DECODED || last_rc == VDECODE_RESULT_NO_BITSTREAM)
        status = 0;

pictures:
    if (replay.total_buffers > 0 && return_available_pictures(&replay, aus[0].sdk_pts_us)) {
        stop = "picture_request_or_return_failed";
        status = 1;
    }
done:
    if (replay.decoder)
        DestroyVideoDecoder(replay.decoder);
    printf("{\"event\":\"result\",\"status\":%d,\"stop\":\"%s\",\"last_decode_rc\":%d,"
           "\"submitted_aus\":%u,\"sdk_frame_completions\":%u,\"sdk_keyframe_completions\":%u,"
           "\"first_keyframe_after_aus\":%u,\"first_pts_visible_after_aus\":%u,"
           "\"pictures_requested\":%u,\"pictures_returned\":%u}\n",
           status, stop, last_rc, replay.submitted, replay.frames, replay.keyframes,
           replay.first_keyframe_after_aus, replay.first_picture_after_aus,
           replay.pictures, replay.returned);
    return status;
}

int main(int argc, char **argv)
{
    if (argc != 3) {
        fprintf(stderr, "usage: %s au1.bin au2.bin\n", argv[0]);
        return 2;
    }
    setvbuf(stdout, NULL, _IOLBF, 0);
    struct au aus[] = {
        {.number = 1, .size = 228735, .source_pts = 0, .sdk_pts_us = 33333},
        {.number = 2, .size = 606529, .source_pts = 1536, .sdk_pts_us = 133333},
    };
    int status = 2;
    if (read_au(&aus[0], argv[1]) || read_au(&aus[1], argv[2]))
        goto done;

    void *plugin = dlopen(plugin_path, RTLD_NOW | RTLD_LOCAL);
    if (!plugin) {
        fprintf(stderr, "%s\n", dlerror());
        goto done;
    }
    void (*register_mpeg2)(void) = (void (*)(void))dlsym(plugin, "CedarPluginVDInit");
    if (!register_mpeg2) {
        fprintf(stderr, "%s\n", dlerror());
        goto done;
    }
    register_mpeg2();
    dl_iterate_phdr(report_sdk_object, NULL);

    struct ScMemOpsS *mem = MemAdapterGetOpsS();
    if (!mem || !mem->open || !mem->close) {
        fputs("SDK memory adapter unavailable\n", stderr);
        goto done;
    }
    int rc = CdcMemOpen(mem);
    printf("{\"event\":\"mem_open\",\"rc\":%d}\n", rc);
    if (rc)
        goto done;
    status = run(mem, aus);
    CdcMemClose(mem);
    puts("{\"event\":\"mem_close\"}");
    /* The CedarC registry retains the plugin until process exit. */
done:
    free(aus[0].bytes);
    free(aus[1].bytes);
    return status;
}
