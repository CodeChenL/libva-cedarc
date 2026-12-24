//! VA capability policy. The frontend performs backend probes at initialization
//! and supplies a snapshot; all numbers that cross this ABI are checked in
//! va_caps.h. No VA unions or enum-typed arrays cross the boundary.

use crate::mpeg4_geometry::{
    HD as MPEG4_HD, HD_POOL as MPEG4_HD_POOL, QCIF as MPEG4_QCIF, SD as MPEG4_SD,
};
use std::ptr;

const STREAM: u32 = 1 << 0;
// Private ABI name retained; the bit records a loaded H.264 stream anchor.
const H264_MAIN_BUILD: u32 = 1 << 1;
const HEVC_MAIN8: u32 = 1 << 2;
const JPEG: u32 = 1 << 3;
const MPEG2: u32 = 1 << 4;
const MPEG4: u32 = 1 << 5;
const VP8: u32 = 1 << 6;
const VP9: u32 = 1 << 7;
const ENC_JPEG: u32 = 1 << 8;
const ENC_H264: u32 = 1 << 9;
const ENC_HEVC: u32 = 1 << 10;
const VP9_P2: u32 = 1 << 11;
const HEVC10: u32 = 1 << 12;
const MPEG4_ASP: u32 = 1 << 13;
const ENCODE: u32 = ENC_JPEG | ENC_H264 | ENC_HEVC;

const MPEG2_SIMPLE: i32 = 0;
const MPEG4_SIMPLE: i32 = 2;
const MPEG4_ADVANCED_SIMPLE: i32 = 3;
const H264_BASELINE: i32 = 5;
const H264_MAIN: i32 = 6;
const H264_HIGH: i32 = 7;
const JPEG_BASELINE: i32 = 12;
const H264_CB: i32 = 13;
const VP8_0_3: i32 = 14;
const HEVC_MAIN: i32 = 17;
const VP9_0: i32 = 19;
const VP9_2: i32 = 21;
const HEVC_MAIN10: i32 = 18;
const VLD: i32 = 1;
const ENC_SLICE: i32 = 6;
const ENC_PICTURE: i32 = 7;
const VIDEO_PROC: i32 = 10;
const NONE: i32 = -1;

const PROFILES: [i32; 14] = [
    NONE,
    H264_CB,
    H264_BASELINE,
    H264_HIGH,
    H264_MAIN,
    HEVC_MAIN,
    HEVC_MAIN10,
    JPEG_BASELINE,
    MPEG2_SIMPLE,
    MPEG4_SIMPLE,
    MPEG4_ADVANCED_SIMPLE,
    VP8_0_3,
    VP9_0,
    VP9_2,
];

fn supports_decode(flags: u32, profile: i32) -> bool {
    let require = match profile {
        H264_CB if flags & STREAM == 0 => return true,
        H264_CB | H264_BASELINE | H264_HIGH | H264_MAIN => STREAM | H264_MAIN_BUILD,
        HEVC_MAIN => STREAM | HEVC_MAIN8,
        HEVC_MAIN10 => STREAM | HEVC10,
        JPEG_BASELINE => STREAM | JPEG,
        MPEG2_SIMPLE => STREAM | MPEG2,
        MPEG4_SIMPLE => STREAM | MPEG4,
        MPEG4_ADVANCED_SIMPLE => STREAM | MPEG4_ASP,
        VP8_0_3 => STREAM | VP8,
        VP9_0 => STREAM | VP9,
        VP9_2 => STREAM | VP9_P2,
        _ => return false,
    };
    flags & require == require
}

fn supports_vpp(profile: i32) -> bool {
    profile == NONE
}

fn encode_entry(flags: u32, profile: i32) -> Option<i32> {
    match profile {
        JPEG_BASELINE if flags & ENC_JPEG != 0 => Some(ENC_PICTURE),
        H264_BASELINE | H264_CB | H264_HIGH | H264_MAIN if flags & ENC_H264 != 0 => {
            Some(ENC_SLICE)
        }
        HEVC_MAIN if flags & ENC_HEVC != 0 => Some(ENC_SLICE),
        _ => None,
    }
}

/// `out` is null (count only) or has room for fourteen i32 elements.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_caps_profiles(flags: u32, out: *mut i32) -> u32 {
    let mut count = 0;
    for profile in PROFILES {
        if supports_decode(flags, profile)
            || encode_entry(flags, profile).is_some()
            || supports_vpp(profile)
        {
            if !out.is_null() {
                out.add(count).write(profile);
            }
            count += 1;
        }
    }
    count as u32
}

/// `out` has room for two i32 elements.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_caps_entrypoints(flags: u32, profile: i32, out: *mut i32) -> u32 {
    let mut count = 0;
    if supports_decode(flags, profile) {
        out.write(VLD);
        count += 1;
    }
    if supports_vpp(profile) {
        out.add(count).write(VIDEO_PROC);
        count += 1;
    }
    if let Some(entry) = encode_entry(flags, profile) {
        out.add(count).write(entry);
        count += 1;
    }
    count as u32
}

const DEFAULT_MAX: (u32, u32) = (1920, 1088);
const ENCODE_UHD: (u32, u32) = (3840, 2160);
const H264_UHD: (u32, u32) = (3840, 2160);
const H264_MAX: (u32, u32) = (4096, 2304);
#[cfg(test)]
const H264_UHD_POOL: (u32, u32) = (3840, 2176);
pub(crate) const VPP_MAX: (u32, u32) = (4096, 3840);
pub(crate) const HEVC_MAX: (u32, u32) = (3840, 2160);
pub(crate) const HEVC_POOL_MAX: (u32, u32) = (3840, 2176);
const VE0_ALIGN: u32 = 32;
const MPEG2_MAX: (u32, u32) = (704, 576);
const JPEG_1080P: (u32, u32) = (1920, 1080);
const JPEG_1080P_POOL: (u32, u32) = (1920, 1088);
const VP9_P2_SIZE: (u32, u32) = (3840, 2160);
const VP9_P2_POOL: (u32, u32) = (3840, 2176);
const VP9_P0_SIZE: (u32, u32) = (3840, 2160);

pub(crate) fn encode_profile_supports_uhd(profile: i32) -> bool {
    matches!(profile, H264_HIGH | JPEG_BASELINE)
}

// Surface creation and image derivation have no encode config.
pub(crate) fn encode_upload_supports_uhd(flags: u32) -> bool {
    flags & (ENC_H264 | ENC_JPEG) != 0
}

struct Dimensions {
    min: (u32, u32),
    max: (u32, u32),
    alignment: u32,
}

impl Dimensions {
    fn accepts(&self, width: u32, height: u32) -> bool {
        width >= self.min.0
            && width <= self.max.0
            && height >= self.min.1
            && height <= self.max.1
            && (width | height) & (self.alignment - 1) == 0
    }
}

const DEFAULT_ENCODE_DIMENSIONS: Dimensions = Dimensions {
    min: (32, 32),
    max: DEFAULT_MAX,
    alignment: 2,
};

const JPEG_SMALL: Dimensions = Dimensions {
    min: (32, 32),
    max: (704, 576),
    alignment: 32,
};

#[no_mangle]
pub extern "C" fn cc_rs_jpeg_decode_size(width: u32, height: u32) -> bool {
    // The VA maxima are bounds, not a rectangular range of accepted sizes.
    JPEG_SMALL.accepts(width, height) || (width, height) == JPEG_1080P
}

#[no_mangle]
pub extern "C" fn cc_rs_mpeg4_decode_size(width: u32, height: u32) -> bool {
    matches!((width, height), MPEG4_QCIF | MPEG4_SD | MPEG4_HD)
}

#[no_mangle]
pub extern "C" fn cc_rs_mpeg4_target_size(
    width: u32,
    height: u32,
    surface_width: u32,
    surface_height: u32,
) -> bool {
    let target = (surface_width, surface_height);
    match (width, height) {
        MPEG4_QCIF => target == MPEG4_QCIF,
        MPEG4_SD => target == MPEG4_SD,
        MPEG4_HD => matches!(target, MPEG4_HD | MPEG4_HD_POOL),
        _ => false,
    }
}

fn dimensions(profile: i32, encode: bool, pool: bool) -> Dimensions {
    if encode {
        return DEFAULT_ENCODE_DIMENSIONS;
    }
    let (min, max, alignment) = match profile {
        NONE => ((16, 16), VPP_MAX, 2),
        HEVC_MAIN | HEVC_MAIN10 => (HEVC_MAX, if pool { HEVC_POOL_MAX } else { HEVC_MAX }, 2),
        MPEG4_SIMPLE => (MPEG4_QCIF, if pool { MPEG4_HD_POOL } else { MPEG4_HD }, 2),
        MPEG4_ADVANCED_SIMPLE => (MPEG4_HD, if pool { MPEG4_HD_POOL } else { MPEG4_HD }, 2),
        VP9_2 => (VP9_P2_SIZE, if pool { VP9_P2_POOL } else { VP9_P2_SIZE }, 2),
        JPEG_BASELINE => (
            JPEG_SMALL.min,
            if pool { JPEG_1080P_POOL } else { JPEG_1080P },
            JPEG_SMALL.alignment,
        ),
        MPEG2_SIMPLE => ((VE0_ALIGN, VE0_ALIGN), MPEG2_MAX, VE0_ALIGN),
        _ => ((16, 16), DEFAULT_MAX, 2),
    };
    Dimensions {
        min,
        max,
        alignment,
    }
}

fn vp9_p0_decode_size(width: u32, height: u32) -> bool {
    (width, height) == VP9_P0_SIZE || dimensions(VP9_0, false, false).accepts(width, height)
}

pub(crate) fn encode_upload_size(width: u32, height: u32, uhd: bool) -> bool {
    (uhd && (width, height) == ENCODE_UHD) || DEFAULT_ENCODE_DIMENSIONS.accepts(width, height)
}

fn h264_decode_size(width: u32, height: u32) -> bool {
    matches!((width, height), H264_UHD | H264_MAX)
        || dimensions(H264_CB, false, false).accepts(width, height)
}

fn reported_max(profile: i32, encode: bool, base: (u32, u32)) -> (u32, u32) {
    // The advertised bounds include exact UHD and hardware-maximum configurations.
    if encode && encode_profile_supports_uhd(profile) {
        ENCODE_UHD
    } else if !encode && matches!(profile, H264_BASELINE | H264_CB | H264_HIGH | H264_MAIN) {
        H264_MAX
    } else if !encode && profile == VP9_0 {
        VP9_P0_SIZE
    } else {
        base
    }
}

#[no_mangle]
pub extern "C" fn cc_rs_caps_context_size(
    profile: i32,
    encode: bool,
    width: u32,
    height: u32,
) -> bool {
    match (profile, encode) {
        // The config has already passed its profile and entrypoint checks.
        (_, true) => encode_upload_size(width, height, encode_profile_supports_uhd(profile)),
        // VideoProc can defer geometry to the submitted source and target.
        (NONE, false) if (width, height) == (0, 0) => true,
        (H264_BASELINE | H264_CB | H264_HIGH | H264_MAIN, false) => {
            h264_decode_size(width, height)
        }
        (VP9_0, false) => vp9_p0_decode_size(width, height),
        (JPEG_BASELINE, false) => cc_rs_jpeg_decode_size(width, height),
        (MPEG4_SIMPLE, false) => cc_rs_mpeg4_decode_size(width, height),
        _ => dimensions(profile, encode, false).accepts(width, height),
    }
}

const YUV420: u32 = 1;
const NV12: u32 = u32::from_le_bytes(*b"NV12");
const MEM_VA: u32 = 1;
const MEM_PRIME: u32 = 0x20000000;
const MEM_PRIME2: u32 = 0x40000000;
const USAGE_DEC: u32 = 0x31;
const USAGE_ENC: u32 = 2;
const USAGE_VPP: u32 = 4 | 8;

#[repr(C)]
pub struct SurfaceCreation {
    fourcc: u32,
    memory_types: u32,
    usage: u32,
    max_attrs: u32,
}

/// `out` points to a C-owned result, written on success only.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_caps_surface_creation(
    flags: u32,
    format: u32,
    width: u32,
    height: u32,
    out: *mut SurfaceCreation,
) -> i32 {
    if format != YUV420 {
        return 14; // VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT
    }
    // No config at this stage: only global allocation/pool bounds apply.
    if !dimensions(NONE, false, true).accepts(width, height) {
        return 19; // VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED
    }
    // UHD PRIME/PRIME2 is required for exact imported encoder input while
    // H.264/HEVC decode targets remain VA-owned. Decode contexts reject these
    // imported UHD surfaces before binding them.
    let import_prime = (width, height) == ENCODE_UHD && encode_upload_supports_uhd(flags);
    let import_prime2 = import_prime
        || (flags & (STREAM | ENCODE) != 0 && width <= DEFAULT_MAX.0 && height <= DEFAULT_MAX.1);
    out.write(SurfaceCreation {
        fourcc: NV12,
        memory_types: MEM_VA
            | if import_prime { MEM_PRIME } else { 0 }
            | if import_prime2 { MEM_PRIME2 } else { 0 },
        usage: USAGE_DEC | USAGE_VPP | if flags & ENCODE != 0 { USAGE_ENC } else { 0 },
        max_attrs: 7 + u32::from(import_prime2),
    });
    0
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfigAttr {
    kind: u32,
    value: u32,
}

const RT_FORMAT: u32 = 0;
const RATE_CONTROL: u32 = 5;
const SLICE_MODE: u32 = 6;
const DEC_JPEG: u32 = 7;
const PACKED_HEADERS: u32 = 10;
const MAX_REFS: u32 = 13;
const MAX_SLICES: u32 = 14;
const MAX_WIDTH: u32 = 18;
const MAX_HEIGHT: u32 = 19;
const CONFIG_ENC_JPEG: u32 = 20;
const ENC_HEVC_FEATURES: u32 = 50;
const ENC_HEVC_BLOCK_SIZES: u32 = 51;
const RC_NONE: u32 = 1;
const RC_CBR: u32 = 2;
const RC_CQP: u32 = 16;
const NORMAL_SLICE: u32 = 1;
const NO_ROTATION: u32 = 1;
const NO_PACKED_HEADERS: u32 = 0;
// Baseline 4:2:0, one scan, two Huffman and two quantisation tables.
const JPEG_ENCODE_CAPS: u32 = (3 << 4) | (1 << 7) | (2 << 11) | (2 << 14);

const FEATURE_NOT_SUPPORTED: u32 = 0;
const FEATURE_REQUIRED: u32 = 2;

fn hevc_features() -> u32 {
    let feature = |index: u32, value: u32| value << (2 * index);
    feature(3, FEATURE_REQUIRED) // SAO
        | feature(5, FEATURE_REQUIRED) // temporal MVP
        | feature(6, FEATURE_REQUIRED) // strong intra smoothing
        | feature(11, FEATURE_REQUIRED) // CU QP delta
        | feature(2, FEATURE_NOT_SUPPORTED) // AMP
}

fn hevc_block_sizes() -> u32 {
    let field = |index: u32, value: u32| value << (2 * index);
    // 32x32 CTU, 8x8 minimum CB, 4..32 transform range, depth 1/1.
    field(0, 2)
        | field(1, 0)
        | field(2, 0)
        | field(3, 3)
        | field(4, 0)
        | field(5, 1)
        | field(6, 1)
        | field(7, 1)
        | field(8, 1)
}

/// `out` has room for nine attributes. C projects these into VAConfigAttrib.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_caps_config_attrs(
    profile: i32,
    encode: bool,
    out: *mut ConfigAttr,
) -> u32 {
    // The frontend checks the entrypoint/capability before querying config attributes.
    if supports_vpp(profile) {
        out.write(ConfigAttr {
            kind: RT_FORMAT,
            value: YUV420,
        });
        out.add(1).write(ConfigAttr {
            kind: MAX_WIDTH,
            value: VPP_MAX.0,
        });
        out.add(2).write(ConfigAttr {
            kind: MAX_HEIGHT,
            value: VPP_MAX.1,
        });
        return 3;
    }
    let max = reported_max(profile, encode, dimensions(profile, encode, false).max);
    let mut n = 0;
    let mut add = |kind, value| {
        out.add(n).write(ConfigAttr { kind, value });
        n += 1;
    };
    add(RT_FORMAT, YUV420);
    if encode {
        add(
            RATE_CONTROL,
            if profile == JPEG_BASELINE {
                RC_NONE | RC_CQP
            } else {
                RC_CBR
            },
        );
        add(PACKED_HEADERS, NO_PACKED_HEADERS);
    } else {
        add(SLICE_MODE, NORMAL_SLICE);
    }
    add(MAX_WIDTH, max.0);
    add(MAX_HEIGHT, max.1);
    match (encode, profile) {
        (false, JPEG_BASELINE) => add(DEC_JPEG, NO_ROTATION),
        (true, JPEG_BASELINE) => add(CONFIG_ENC_JPEG, JPEG_ENCODE_CAPS),
        (true, HEVC_MAIN) => {
            add(MAX_REFS, 1);
            add(MAX_SLICES, 1);
            add(ENC_HEVC_FEATURES, hevc_features());
            add(ENC_HEVC_BLOCK_SIZES, hevc_block_sizes());
        }
        (true, _) => {
            // One previous L0 reference, no L1 or B frames, one full slice.
            add(MAX_REFS, 1);
            add(MAX_SLICES, 1);
        }
        _ => (),
    }
    n as u32
}

#[no_mangle]
pub extern "C" fn cc_rs_caps_config_request_limit(profile: i32, encode: bool) -> u32 {
    if supports_vpp(profile) {
        1
    } else {
        2 + u32::from(encode || profile == JPEG_BASELINE)
    }
}

/// The C caller has checked the request count against config_request_limit.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_caps_config_rate_control(
    profile: i32,
    encode: bool,
    attrs: *const ConfigAttr,
    count: u32,
    result: *mut u32,
) -> i32 {
    let jpeg = profile == JPEG_BASELINE;
    let mut rc = if jpeg { RC_NONE } else { RC_CBR };
    for i in 0..count as usize {
        let attr = &*attrs.add(i);
        match attr.kind {
            RT_FORMAT => {
                if attr.value != YUV420 {
                    return 14; // VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT
                }
            }
            SLICE_MODE if !encode && attr.value == NORMAL_SLICE => (),
            DEC_JPEG if !encode && jpeg && attr.value == NO_ROTATION => (),
            PACKED_HEADERS if encode && attr.value == NO_PACKED_HEADERS => (),
            RATE_CONTROL if encode && (attr.value == rc || (jpeg && attr.value == RC_CQP)) => {
                rc = attr.value;
            }
            _ => return 10, // VA_STATUS_ERROR_ATTR_NOT_SUPPORTED
        }
    }
    result.write(rc);
    0
}

#[repr(C)]
pub struct SurfaceAttr {
    kind: u32,
    flags: u32,
    value: u32,
}

const GET: u32 = 1;
const SET: u32 = 2;
const PIXEL_FORMAT: u32 = 1;
const SURFACE_MIN_WIDTH: u32 = 2;
const SURFACE_MAX_WIDTH: u32 = 3;
const SURFACE_MIN_HEIGHT: u32 = 4;
const SURFACE_MAX_HEIGHT: u32 = 5;
const MEMORY_TYPE: u32 = 6;
const EXTERNAL_DESC: u32 = 7;
const USAGE_HINT: u32 = 8;

/// `out` is null or has room for eight attributes. C builds the VA union.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_caps_surface_attrs(
    flags: u32,
    profile: i32,
    encode: bool,
    out: *mut SurfaceAttr,
) -> u32 {
    // Memory types are config-wide; surface creation applies the per-size policy.
    let import =
        (flags & STREAM != 0 && !matches!(profile, VP9_2 | HEVC_MAIN | HEVC_MAIN10)) || encode;
    let import_prime = encode && encode_profile_supports_uhd(profile) && encode_upload_supports_uhd(flags);
    let count = 7 + u32::from(import);
    if !out.is_null() {
        let dims = dimensions(profile, encode, true);
        let max = reported_max(profile, encode, dims.max);
        let mut n = 0;
        let mut add = |kind, flags, value| {
            out.add(n).write(SurfaceAttr { kind, flags, value });
            n += 1;
        };
        add(PIXEL_FORMAT, GET | SET, NV12);
        add(
            MEMORY_TYPE,
            GET | SET,
            MEM_VA
                | if import_prime { MEM_PRIME } else { 0 }
                | if import { MEM_PRIME2 } else { 0 },
        );
        add(
            USAGE_HINT,
            GET | SET,
            if supports_vpp(profile) {
                USAGE_VPP
            } else if encode {
                USAGE_ENC
            } else {
                USAGE_DEC
            },
        );
        add(SURFACE_MIN_WIDTH, GET, dims.min.0);
        add(SURFACE_MIN_HEIGHT, GET, dims.min.1);
        add(SURFACE_MAX_WIDTH, GET, max.0);
        add(SURFACE_MAX_HEIGHT, GET, max.1);
        if import {
            add(EXTERNAL_DESC, SET, 0);
        }
    }
    count
}

#[repr(C)]
pub struct MaxCounts {
    profiles: u32,
    entrypoints: u32,
    attributes: u32,
}

#[no_mangle]
pub extern "C" fn cc_rs_caps_max_counts(flags: u32) -> MaxCounts {
    let encode = flags & ENCODE != 0;
    MaxCounts {
        profiles: unsafe { cc_rs_caps_profiles(flags, ptr::null_mut()) },
        entrypoints: if encode { 2 } else { 1 },
        attributes: if encode {
            9
        } else {
            4 + u32::from(supports_decode(flags, JPEG_BASELINE))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::va_abi::{
        CC_CAP_MAX_CONFIG_ATTRS, CC_CAP_MAX_ENTRIES, CC_CAP_MAX_PROFILES,
        CC_CAP_MAX_SURFACE_ATTRS,
    };

    #[test]
    fn stream_profiles_require_their_own_runtime() {
        for profile in [H264_CB, H264_BASELINE, H264_HIGH, H264_MAIN] {
            assert_eq!(supports_decode(0, profile), profile == H264_CB);
            assert!(!supports_decode(STREAM | HEVC10, profile));
            assert!(supports_decode(STREAM | H264_MAIN_BUILD, profile));
        }
        assert!(supports_decode(STREAM | HEVC10, HEVC_MAIN10));
        assert!(!supports_decode(STREAM | HEVC10 | ENC_HEVC, HEVC_MAIN));
        for profile in [H264_BASELINE, H264_CB, H264_MAIN] {
            assert_eq!(encode_entry(ENC_H264, profile), Some(ENC_SLICE));
        }
        assert_eq!(encode_entry(ENC_H264, H264_HIGH), Some(ENC_SLICE));
        assert_eq!(encode_entry(ENC_HEVC, HEVC_MAIN), Some(ENC_SLICE));
    }

    #[test]
    fn video_proc_is_the_identity_profile_entrypoint() {
        let mut profiles = [0; CC_CAP_MAX_PROFILES as usize];
        let n = unsafe { cc_rs_caps_profiles(0, profiles.as_mut_ptr()) } as usize;
        assert!(profiles[..n].contains(&NONE));

        let mut entries = [0; CC_CAP_MAX_ENTRIES as usize];
        let n = unsafe { cc_rs_caps_entrypoints(0, NONE, entries.as_mut_ptr()) } as usize;
        assert_eq!(&entries[..n], &[VIDEO_PROC]);
        assert!(cc_rs_caps_context_size(NONE, false, 0, 0));
        assert!(!cc_rs_caps_context_size(NONE, false, 0, 64));
        assert!(cc_rs_caps_context_size(NONE, false, 2160, 3840));
        assert!(!cc_rs_caps_context_size(NONE, false, 4096, 3842));

        let mut attrs = [ConfigAttr { kind: 0, value: 0 }; CC_CAP_MAX_CONFIG_ATTRS as usize];
        let n = unsafe { cc_rs_caps_config_attrs(NONE, false, attrs.as_mut_ptr()) };
        assert_eq!(n, 3);
        assert_eq!(
            &attrs[..n as usize],
            &[
                ConfigAttr {
                    kind: RT_FORMAT,
                    value: YUV420,
                },
                ConfigAttr {
                    kind: MAX_WIDTH,
                    value: VPP_MAX.0,
                },
                ConfigAttr {
                    kind: MAX_HEIGHT,
                    value: VPP_MAX.1,
                },
            ]
        );
        assert_eq!(cc_rs_caps_config_request_limit(NONE, false), 1);

        let mut surface_attrs: [SurfaceAttr; CC_CAP_MAX_SURFACE_ATTRS as usize] =
            unsafe { std::mem::zeroed() };
        let n =
            unsafe { cc_rs_caps_surface_attrs(0, NONE, false, surface_attrs.as_mut_ptr()) };
        let attrs = &surface_attrs[..n as usize];
        assert_eq!(
            attrs
                .iter()
                .find(|attr| attr.kind == SURFACE_MAX_WIDTH)
                .unwrap()
                .value,
            VPP_MAX.0
        );
        assert_eq!(
            attrs
                .iter()
                .find(|attr| attr.kind == SURFACE_MAX_HEIGHT)
                .unwrap()
                .value,
            VPP_MAX.1
        );
        assert_eq!(
            attrs
                .iter()
                .find(|attr| attr.kind == USAGE_HINT)
                .unwrap()
                .value,
            USAGE_VPP
        );

        let mut creation = std::mem::MaybeUninit::<SurfaceCreation>::uninit();
        assert_eq!(
            unsafe { cc_rs_caps_surface_creation(0, YUV420, 128, 96, creation.as_mut_ptr()) },
            0
        );
        assert_eq!(
            unsafe { creation.assume_init_read() }.usage & USAGE_VPP,
            USAGE_VPP
        );
        for (width, height) in [
            (1080, 1920),
            (2160, 3840),
            (1920, 1080),
            (4096, 3840),
        ] {
            assert_eq!(
                unsafe {
                    cc_rs_caps_surface_creation(
                        0,
                        YUV420,
                        width,
                        height,
                        creation.as_mut_ptr(),
                    )
                },
                0
            );
        }
        for (width, height) in [(15, 1080), (1081, 1920), (4096, 3842)] {
            assert_eq!(
                unsafe {
                    cc_rs_caps_surface_creation(
                        0,
                        YUV420,
                        width,
                        height,
                        creation.as_mut_ptr(),
                    )
                },
                19
            );
        }
    }

    #[test]
    fn h264_uhd_decode_is_exact_and_va_owned() {
        let flags = STREAM | H264_MAIN_BUILD;
        for profile in [H264_BASELINE, H264_CB, H264_HIGH, H264_MAIN] {
            assert!(cc_rs_caps_context_size(profile, false, 3840, 2160));
            assert!(cc_rs_caps_context_size(profile, false, 4096, 2304));
            assert!(!cc_rs_caps_context_size(profile, false, 3840, 2162));
            assert!(!cc_rs_caps_context_size(profile, false, 4094, 2304));
            assert!(!cc_rs_caps_context_size(profile, false, 4096, 2306));
            assert!(!cc_rs_caps_context_size(profile, false, 2560, 1440));
        }
        let mut out = std::mem::MaybeUninit::<SurfaceCreation>::uninit();
        for (w, h) in [H264_UHD, H264_MAX, H264_UHD_POOL] {
            assert_eq!(
                unsafe { cc_rs_caps_surface_creation(flags, YUV420, w, h, out.as_mut_ptr()) },
                0
            );
            assert_eq!(unsafe { out.assume_init_read() }.memory_types, MEM_VA);
        }
        // Surface allocation is generic. A 1440p allocator remains valid for
        // VideoProc even though no H.264 decode context at these flags can
        // bind it.
        assert_eq!(
            unsafe { cc_rs_caps_surface_creation(flags, YUV420, 2560, 1440, out.as_mut_ptr()) },
            0
        );
        let policy = unsafe { out.assume_init_read() };
        assert_eq!(policy.memory_types, MEM_VA);
        assert_eq!(policy.usage & USAGE_VPP, USAGE_VPP);
    }

    #[test]
    fn main8_vld_is_uhd_native_only_and_separate_from_encode() {
        let flags = STREAM | HEVC_MAIN8;
        assert!(!supports_decode(HEVC_MAIN8, HEVC_MAIN));
        assert!(!supports_decode(STREAM | ENC_HEVC, HEVC_MAIN));
        assert!(supports_decode(flags, HEVC_MAIN));
        assert!(!supports_decode(flags, HEVC_MAIN10));
        assert_eq!(encode_entry(flags, HEVC_MAIN), None);
        assert_eq!(encode_entry(flags | ENC_HEVC, HEVC_MAIN), Some(ENC_SLICE));
        assert!(cc_rs_caps_context_size(HEVC_MAIN, false, 3840, 2160));
        assert!(!cc_rs_caps_context_size(HEVC_MAIN, false, 3840, 2176));
        assert!(!cc_rs_caps_context_size(HEVC_MAIN, false, 1920, 1080));
        assert!(cc_rs_caps_context_size(HEVC_MAIN, true, 1920, 1080));

        let mut out = std::mem::MaybeUninit::<SurfaceCreation>::uninit();
        for (w, h) in [HEVC_MAX, HEVC_POOL_MAX] {
            assert_eq!(
                unsafe { cc_rs_caps_surface_creation(flags, YUV420, w, h, out.as_mut_ptr()) },
                0
            );
            assert_eq!(unsafe { out.assume_init_read() }.memory_types, MEM_VA);
        }
        // A generic VPP surface may have a size that VLD cannot bind.
        assert!(!cc_rs_caps_context_size(HEVC_MAIN, false, 3840, 2162));
        assert_eq!(
            unsafe { cc_rs_caps_surface_creation(flags, YUV420, 3840, 2162, out.as_mut_ptr()) },
            0
        );
        assert_eq!(unsafe { out.assume_init_read() }.memory_types, MEM_VA);
        assert_eq!(
            unsafe { cc_rs_caps_surface_attrs(flags, HEVC_MAIN, false, ptr::null_mut()) },
            7
        );
        assert_eq!(
            unsafe { cc_rs_caps_surface_attrs(flags | ENC_HEVC, HEVC_MAIN, true, ptr::null_mut()) },
            8
        );
    }

    #[test]
    fn uhd_encode_is_exact_and_importable() {
        let (w, h) = ENCODE_UHD;
        let mut out = std::mem::MaybeUninit::<SurfaceCreation>::uninit();
        for (profile, flag) in [(H264_HIGH, ENC_H264), (JPEG_BASELINE, ENC_JPEG)] {
            assert!(cc_rs_caps_context_size(profile, true, w, h));
            assert!(!cc_rs_caps_context_size(profile, true, w, h + 16));
            assert!(!cc_rs_caps_context_size(profile, true, w - 2, h));
            assert_eq!(reported_max(profile, true, DEFAULT_MAX), ENCODE_UHD);
            assert_eq!(
                unsafe { cc_rs_caps_surface_creation(flag, YUV420, w, h, out.as_mut_ptr()) },
                0
            );
            assert_eq!(
                unsafe { out.assume_init_read() }.memory_types,
                MEM_VA | MEM_PRIME | MEM_PRIME2
            );
        }
        assert!(!cc_rs_caps_context_size(HEVC_MAIN, true, w, h));
        for flags in [0, ENC_HEVC] {
            assert_eq!(
                unsafe { cc_rs_caps_surface_creation(flags, YUV420, w, h, out.as_mut_ptr()) },
                0
            );
            assert_eq!(unsafe { out.assume_init_read() }.memory_types, MEM_VA);
        }
        for profile in [HEVC_MAIN, H264_MAIN, H264_HIGH, JPEG_BASELINE] {
            let mut attrs: [SurfaceAttr; CC_CAP_MAX_SURFACE_ATTRS as usize] =
                unsafe { std::mem::zeroed() };
            let n = unsafe { cc_rs_caps_surface_attrs(ENCODE, profile, true, attrs.as_mut_ptr()) };
            let memory = attrs[..n as usize].iter().find(|a| a.kind == MEMORY_TYPE).unwrap();
            assert_eq!(memory.value & MEM_PRIME != 0, matches!(profile, H264_HIGH | JPEG_BASELINE));
        }
    }

    #[test]
    fn jpeg_encode_advertises_its_baseline_capabilities() {
        let mut attrs = [ConfigAttr { kind: 0, value: 0 }; CC_CAP_MAX_CONFIG_ATTRS as usize];
        let n = unsafe { cc_rs_caps_config_attrs(JPEG_BASELINE, true, attrs.as_mut_ptr()) };
        assert!(n <= CC_CAP_MAX_CONFIG_ATTRS);
        let attrs = unsafe { std::slice::from_raw_parts(attrs.as_ptr(), n as usize) };
        let config = attrs
            .iter()
            .copied()
            .find(|attr| attr.kind == CONFIG_ENC_JPEG)
            .expect("JPEG encode capability");
        assert_eq!(config.value, JPEG_ENCODE_CAPS);
        assert_eq!(config.value >> 4 & 7, 3);
        assert_eq!(config.value >> 7 & 15, 1);
        assert_eq!(config.value >> 11 & 7, 2);
        assert_eq!(config.value >> 14 & 7, 2);
    }

    #[test]
    fn hevc_encode_caps_select_the_supported_request_subset() {
        let mut attrs = [ConfigAttr { kind: 0, value: 0 }; CC_CAP_MAX_CONFIG_ATTRS as usize];
        let n = unsafe { cc_rs_caps_config_attrs(HEVC_MAIN, true, attrs.as_mut_ptr()) };
        assert_eq!(n, CC_CAP_MAX_CONFIG_ATTRS);
        let attrs = unsafe { std::slice::from_raw_parts(attrs.as_ptr(), n as usize) };
        let features = attrs
            .iter()
            .find(|attr| attr.kind == ENC_HEVC_FEATURES)
            .expect("HEVC features")
            .value;
        for (index, value) in [(2, 0), (3, 2), (5, 2), (6, 2), (11, 2)] {
            assert_eq!(features >> (2 * index) & 3, value);
        }
        let blocks = attrs
            .iter()
            .find(|attr| attr.kind == ENC_HEVC_BLOCK_SIZES)
            .expect("HEVC block sizes")
            .value;
        for (index, value) in [
            (0, 2),
            (1, 0),
            (2, 0),
            (3, 3),
            (4, 0),
            (5, 1),
            (6, 1),
            (7, 1),
            (8, 1),
        ] {
            assert_eq!(blocks >> (2 * index) & 3, value);
        }
    }

    #[test]
    fn p2_decode_requires_the_runtime_and_va_owned_uhd_pool() {
        let flags = STREAM | VP9_P2;
        assert!(supports_decode(flags, VP9_2));
        assert!(!supports_decode(flags, VP9_0));
        assert!(!supports_decode(STREAM | VP9, VP9_2));
        assert!(cc_rs_caps_context_size(VP9_2, false, 3840, 2160));
        assert!(!cc_rs_caps_context_size(VP9_2, false, 3840, 2176));
        assert!(!cc_rs_caps_context_size(VP9_2, false, 1920, 1080));
        assert!(cc_rs_caps_context_size(VP9_0, false, 3840, 2160));
        assert!(!cc_rs_caps_context_size(VP9_0, false, 3838, 2160));
        assert!(!cc_rs_caps_context_size(VP9_0, false, 4096, 2304));
        assert_eq!(unsafe { cc_rs_caps_surface_attrs(flags, VP9_2, false, ptr::null_mut()) }, 7);
        for (w, h) in [VP9_P2_SIZE, VP9_P2_POOL] {
            let mut out = std::mem::MaybeUninit::<SurfaceCreation>::uninit();
            assert_eq!(
                unsafe { cc_rs_caps_surface_creation(flags, YUV420, w, h, out.as_mut_ptr()) },
                0
            );
            assert_eq!(unsafe { out.assume_init_read() }.memory_types, MEM_VA);
        }
        assert!(!cc_rs_caps_context_size(VP9_2, false, 3840, 2162));
        assert!(!cc_rs_caps_context_size(VP9_2, false, 3838, 2160));
    }

    #[test]
    fn mpeg4_visible_and_target_sizes_are_sparse() {
        assert!(!supports_decode(0, MPEG4_SIMPLE));
        assert!(!supports_decode(STREAM, MPEG4_SIMPLE));
        assert!(!supports_decode(MPEG4, MPEG4_SIMPLE));
        assert!(supports_decode(STREAM | MPEG4, MPEG4_SIMPLE));
        assert!(!supports_decode(STREAM | MPEG4, MPEG4_ADVANCED_SIMPLE));
        for ((w, h), accepted) in [
            (MPEG4_QCIF, true),
            (MPEG4_SD, true),
            (MPEG4_HD, true),
            ((192, 160), false),
            ((352, 288), false),
            ((1280, 720), false),
            ((1918, 1080), false),
            ((1920, 1078), false),
            (MPEG4_HD_POOL, false),
        ] {
            assert_eq!(cc_rs_caps_context_size(MPEG4_SIMPLE, false, w, h), accepted);
            assert_eq!(cc_rs_mpeg4_decode_size(w, h), accepted);
            assert_eq!(cc_rs_mpeg4_target_size(w, h, w, h), accepted);
        }
        assert!(cc_rs_mpeg4_target_size(1920, 1080, 1920, 1088));
        for (w, h, sw, sh) in [
            (176, 144, 192, 144),
            (176, 144, 176, 160),
            (176, 144, 1920, 1088),
            (720, 576, 736, 576),
            (1920, 1080, 176, 144),
            (1920, 1080, 1920, 1082),
        ] {
            assert!(!cc_rs_mpeg4_target_size(w, h, sw, sh));
        }
        assert_eq!(dimensions(MPEG4_SIMPLE, false, false).max, MPEG4_HD);
        assert_eq!(dimensions(MPEG4_SIMPLE, false, true).max, MPEG4_HD_POOL);
    }

    #[test]
    fn mpeg4_asp_vld_is_independent_and_1080p_only() {
        let flags = STREAM | MPEG4_ASP;
        for no_asp in [0, STREAM, MPEG4_ASP, STREAM | MPEG4] {
            assert!(!supports_decode(no_asp, MPEG4_ADVANCED_SIMPLE));
        }
        assert!(!supports_decode(flags, MPEG4_SIMPLE));
        let mut entries = [0; 2];
        assert_eq!(
            unsafe { cc_rs_caps_entrypoints(flags, MPEG4_ADVANCED_SIMPLE, entries.as_mut_ptr()) },
            1
        );
        assert_eq!(entries[0], VLD);
        for (w, h) in [MPEG4_QCIF, MPEG4_SD, (1280, 720), MPEG4_HD_POOL] {
            assert!(!cc_rs_caps_context_size(MPEG4_ADVANCED_SIMPLE, false, w, h));
        }
        assert!(cc_rs_caps_context_size(
            MPEG4_ADVANCED_SIMPLE,
            false,
            MPEG4_HD.0,
            MPEG4_HD.1
        ));
        let pool = dimensions(MPEG4_ADVANCED_SIMPLE, false, true);
        assert_eq!((pool.min, pool.max), (MPEG4_HD, MPEG4_HD_POOL));
    }
}
