/* Input to bindgen, not a C translation unit. */
#include <va/va.h>
#include <va/va_dec_jpeg.h>
#include <va/va_enc_h264.h>
#include <va/va_enc_hevc.h>
#include <va/va_enc_jpeg.h>
#include "../va_encode.h"
#include <va/va_backend.h>
#include <va/va_backend_vpp.h>
#include <va/va_vpp.h>
#include "../h264_ext.h"
#include "../hevc.h"
#include "../jpeg_decode.h"
#include "../mpeg_decode.h"
#include "../mpeg4_decode.h"
#include "../surface_store.h"
#include "../vpx_decode.h"
#include "va_submit.h"

/* va_caps.h checks the constants formerly supplied by driver.c. */
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
enum { H264_BASELINE_PROFILE = VAProfileH264Baseline };
#pragma clang diagnostic pop
#define USAGE_HINTS (VA_SURFACE_ATTRIB_USAGE_HINT_DECODER | \
                     VA_SURFACE_ATTRIB_USAGE_HINT_DISPLAY | \
                     VA_SURFACE_ATTRIB_USAGE_HINT_EXPORT)
#include "va_caps.h"
#undef USAGE_HINTS

#if VA_MAJOR_VERSION != 1 || VA_MINOR_VERSION != 22
#error "libva 2.22 headers are required for the supported driver ABI"
#endif
