/* Local bindgen input for the Debian synchronous encoder API. */
#define _GNU_SOURCE
#define _FILE_OFFSET_BITS 64
#include "../cedar_encode.h"
#include "../encode_packet.h"
#include "encode_config_hooks.h"

#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <sys/vfs.h>
#include <unistd.h>

#include <memoryAdapter.h>
#include <vencoder.h>

_Static_assert(sizeof(VencBaseConfig) == 80, "A733 encoder config ABI");
_Static_assert(offsetof(VencInputBuffer, pAddrPhyY) == 24 &&
               offsetof(VencInputBuffer, nShareBufFd) == 360,
               "A733 encoder input ABI");
_Static_assert(sizeof(struct user_iommu_param) == 8, "A733 encoder IOVA ABI");
