#ifndef CEDARC_VA_CAPS_H
#define CEDARC_VA_CAPS_H

/* Private bridge: the VA frontend supplies post-probe gates and converts from these
 * scalar records into the actual libva types. Do not cast VA arrays to these.
 */
enum {
    CC_CAP_STREAM = 1u << 0,
    CC_CAP_H264_MAIN_BUILD = 1u << 1, /* Loaded H.264 stream anchor. */
    CC_CAP_HEVC = 1u << 2,            /* HEVC Main8 I/P, isolated stream backend. */
    CC_CAP_JPEG = 1u << 3,
    CC_CAP_MPEG2 = 1u << 4,
    CC_CAP_MPEG4 = 1u << 5,
    CC_CAP_VP8 = 1u << 6,
    CC_CAP_VP9 = 1u << 7,
    CC_CAP_ENC_JPEG = 1u << 8,
    CC_CAP_ENC_H264 = 1u << 9,
    CC_CAP_ENC_HEVC = 1u << 10,
    CC_CAP_VP9_P2 = 1u << 11,
    CC_CAP_HEVC_MAIN10 = 1u << 12,
    CC_CAP_MPEG4_ASP = 1u << 13,
    CC_CAP_MAX_PROFILES = 14,
    CC_CAP_MAX_ENTRIES = 2,
    CC_CAP_MAX_CONFIG_ATTRS = 9,
    CC_CAP_MAX_CONFIG_REQUEST = 3,
    CC_CAP_MAX_SURFACE_ATTRS = 8,
};

struct cc_rs_caps_config_attr { uint32_t kind, value; };
struct cc_rs_caps_surface_attr { uint32_t kind, flags, value; };
struct cc_rs_caps_surface_policy { uint32_t fourcc, memory_types, usage, max_attrs; };
struct cc_rs_caps_counts { uint32_t profiles, entrypoints, attributes; };

uint32_t cc_rs_caps_profiles(uint32_t flags, int32_t *out);
uint32_t cc_rs_caps_entrypoints(uint32_t flags, int32_t profile, int32_t *out);
bool cc_rs_caps_context_size(int32_t profile, bool encode, uint32_t width, uint32_t height);
int32_t cc_rs_caps_surface_creation(uint32_t flags, uint32_t format, uint32_t width,
                                     uint32_t height, struct cc_rs_caps_surface_policy *out);
uint32_t cc_rs_caps_config_attrs(int32_t profile, bool encode, struct cc_rs_caps_config_attr *out);
uint32_t cc_rs_caps_config_request_limit(int32_t profile, bool encode);
int32_t cc_rs_caps_config_rate_control(int32_t profile, bool encode,
                                       const struct cc_rs_caps_config_attr *attrs, uint32_t count,
                                       uint32_t *result);
uint32_t cc_rs_caps_surface_attrs(uint32_t flags, int32_t profile, bool encode,
                                 struct cc_rs_caps_surface_attr *out);
struct cc_rs_caps_counts cc_rs_caps_max_counts(uint32_t flags);

#define CC_CAP_ABI(name, number) _Static_assert((uint32_t)(name) == (number), #name " ABI")
CC_CAP_ABI(VAProfileMPEG2Simple, 0);
CC_CAP_ABI(VAProfileNone, -1);
CC_CAP_ABI(VAProfileMPEG4Simple, 2);
CC_CAP_ABI(VAProfileMPEG4AdvancedSimple, 3);
CC_CAP_ABI(H264_BASELINE_PROFILE, 5);
CC_CAP_ABI(VAProfileH264Main, 6);
CC_CAP_ABI(VAProfileH264High, 7);
CC_CAP_ABI(VAProfileJPEGBaseline, 12);
CC_CAP_ABI(VAProfileH264ConstrainedBaseline, 13);
CC_CAP_ABI(VAProfileVP8Version0_3, 14);
CC_CAP_ABI(VAProfileHEVCMain, 17);
CC_CAP_ABI(VAProfileHEVCMain10, 18);
CC_CAP_ABI(VAProfileVP9Profile0, 19);
CC_CAP_ABI(VAProfileVP9Profile2, 21);
CC_CAP_ABI(VAEntrypointVLD, 1);
CC_CAP_ABI(VAEntrypointEncSlice, 6);
CC_CAP_ABI(VAEntrypointEncPicture, 7);
CC_CAP_ABI(VAEntrypointVideoProc, 10);
CC_CAP_ABI(VAConfigAttribRTFormat, 0);
CC_CAP_ABI(VAConfigAttribRateControl, 5);
CC_CAP_ABI(VAConfigAttribDecSliceMode, 6);
CC_CAP_ABI(VAConfigAttribDecJPEG, 7);
CC_CAP_ABI(VAConfigAttribEncPackedHeaders, 10);
CC_CAP_ABI(VAConfigAttribEncMaxRefFrames, 13);
CC_CAP_ABI(VAConfigAttribEncMaxSlices, 14);
CC_CAP_ABI(VAConfigAttribMaxPictureWidth, 18);
CC_CAP_ABI(VAConfigAttribMaxPictureHeight, 19);
CC_CAP_ABI(VASurfaceAttribPixelFormat, 1);
CC_CAP_ABI(VASurfaceAttribMinWidth, 2);
CC_CAP_ABI(VASurfaceAttribMaxWidth, 3);
CC_CAP_ABI(VASurfaceAttribMinHeight, 4);
CC_CAP_ABI(VASurfaceAttribMaxHeight, 5);
CC_CAP_ABI(VASurfaceAttribMemoryType, 6);
CC_CAP_ABI(VASurfaceAttribExternalBufferDescriptor, 7);
CC_CAP_ABI(VASurfaceAttribUsageHint, 8);
CC_CAP_ABI(VA_RT_FORMAT_YUV420, 1);
CC_CAP_ABI(VA_FOURCC_NV12, 0x3231564e);
CC_CAP_ABI(VA_RC_NONE, 1);
CC_CAP_ABI(VA_RC_CQP, 16);
CC_CAP_ABI(VA_RC_CBR, 2);
CC_CAP_ABI(VA_DEC_SLICE_MODE_NORMAL, 1);
CC_CAP_ABI(VA_ENC_PACKED_HEADER_NONE, 0);
CC_CAP_ABI(1u << VA_ROTATION_NONE, 1);
CC_CAP_ABI(VA_SURFACE_ATTRIB_GETTABLE, 1);
CC_CAP_ABI(VA_SURFACE_ATTRIB_SETTABLE, 2);
CC_CAP_ABI(VA_SURFACE_ATTRIB_MEM_TYPE_VA, 1);
CC_CAP_ABI(VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2, 0x40000000);
CC_CAP_ABI(USAGE_HINTS, 0x31);
CC_CAP_ABI(VA_SURFACE_ATTRIB_USAGE_HINT_ENCODER, 2);
CC_CAP_ABI(VA_STATUS_SUCCESS, 0);
CC_CAP_ABI(VA_STATUS_ERROR_ATTR_NOT_SUPPORTED, 10);
CC_CAP_ABI(VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT, 14);
CC_CAP_ABI(VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED, 19);
CC_CAP_ABI(CC_MPEG4_WIDTH, 176);
CC_CAP_ABI(CC_MPEG4_HEIGHT, 144);
CC_CAP_ABI(CC_VP9_P2_WIDTH, 3840);
CC_CAP_ABI(CC_VP9_P2_HEIGHT, 2160);
CC_CAP_ABI(CC_VP9_P2_ROWS, 2176);
#undef CC_CAP_ABI

#endif
