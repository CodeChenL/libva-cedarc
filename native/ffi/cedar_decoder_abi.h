#ifndef CC_CEDAR_DECODER_ABI_H
#define CC_CEDAR_DECODER_ABI_H
#define _GNU_SOURCE

/* fbm_hook.h, through stream_codec.h, pins the decoder to TINA=0.
 * Never include vdecoder.h through an encoder header first. */
#include "../stream_codec.h"
#include "../cedar_stream.h"
#include "../sbm_wakeup.h"
#include <memoryAdapter.h>
#include <dirent.h>
#include <dlfcn.h>
#include <elf.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/futex.h>
#include <link.h>
#include <limits.h>
#include <pthread.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

_Static_assert(sizeof(VideoStreamInfo) == 0x48 &&
               offsetof(VConfig, bConvertVp910bitTo8bit) == 0xa8 &&
               offsetof(VideoPicture, phyYBufAddr) == 0x90 &&
               offsetof(VideoPicture, phyCBufAddr) == 0x98 &&
               offsetof(VideoPicture, nLower2BitBufSize) == 0xd8 &&
               offsetof(VideoPicture, nLower2BitBufOffset) == 0xdc &&
               offsetof(VideoPicture, nLower2BitBufStride) == 0xe0 &&
               offsetof(VideoPicture, b10BitPicFlag) == 0xe4 &&
               offsetof(VideoPicture, bEnableAfbcFlag) == 0xe8 &&
               offsetof(VideoPicture, nBufSize) == 0xec &&
               offsetof(VideoPicture, nAfbcSize) == 0xf0,
               "unexpected split10 VP9 P2 ABI");

typedef __typeof__(&cc_fbm_bind) cc_fbm_bind_fn;
typedef __typeof__(&cc_fbm_bind_vp8_v1) cc_fbm_bind_vp8_fn;
typedef __typeof__(&cc_sbm_wakeup_bind) cc_sbm_wakeup_bind_fn;
#endif
