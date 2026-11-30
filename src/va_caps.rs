//! VA capability policy. The frontend performs backend probes at initialization
//! and supplies a snapshot; all numbers that cross this ABI are checked in
//! va_caps.h. No VA unions or enum-typed arrays cross the boundary.

use crate::mpeg4_geometry::{HD as MPEG4_HD, HD_POOL as MPEG4_HD_POOL, QCIF as MPEG4_QCIF};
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

const PROFILES: [i32; 13] = [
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

fn encode_entry(flags: u32, profile: i32) -> Option<i32> {
    match profile {
        JPEG_BASELINE if flags & ENC_JPEG != 0 => Some(ENC_PICTURE),
        H264_HIGH if flags & ENC_H264 != 0 => Some(ENC_SLICE),
        HEVC_MAIN if flags & ENC_HEVC != 0 => Some(ENC_SLICE),
        _ => None,
    }
}

/// `out` is null (count only) or has room for thirteen i32 elements.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_caps_profiles(flags: u32, out: *mut i32) -> u32 {
    let mut count = 0;
    for profile in PROFILES {
        if supports_decode(flags, profile) || encode_entry(flags, profile).is_some() {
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
    if let Some(entry) = encode_entry(flags, profile) {
        out.add(count).write(entry);
        count += 1;
    }
    count as u32
}

const DEFAULT_MAX: (u32, u32) = (1920, 1088);
const ENCODE_UHD: (u32, u32) = (3840, 2160);
pub(crate) const HEVC_MAX: (u32, u32) = (3840, 2160);
pub(crate) const HEVC_POOL_MAX: (u32, u32) = (3840, 2176);
const VE0_ALIGN: u32 = 32;
const MPEG2_MAX: (u32, u32) = (704, 576);
const JPEG_1080P: (u32, u32) = (1920, 1080);
const JPEG_1080P_POOL: (u32, u32) = (1920, 1088);
const VP9_P2_SIZE: (u32, u32) = (3840, 2160);
const VP9_P2_POOL: (u32, u32) = (3840, 2176);

fn vp9_p2_pool(width: u32, height: u32) -> bool {
    (width, height) == VP9_P2_SIZE || (width, height) == VP9_P2_POOL
}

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
    matches!((width, height), MPEG4_QCIF | MPEG4_HD)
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
        MPEG4_HD => matches!(target, MPEG4_HD | MPEG4_HD_POOL),
        _ => false,
    }
}

fn dimensions(profile: i32, encode: bool, pool: bool) -> Dimensions {
    if encode {
        return DEFAULT_ENCODE_DIMENSIONS;
    }
    let (min, max, alignment) = match profile {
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

pub(crate) fn encode_upload_size(width: u32, height: u32, uhd: bool) -> bool {
    (uhd && (width, height) == ENCODE_UHD) || DEFAULT_ENCODE_DIMENSIONS.accepts(width, height)
}

fn reported_max(profile: i32, encode: bool, base: (u32, u32)) -> (u32, u32) {
    // The advertised bounds include an exact UHD configuration.
    if encode && encode_profile_supports_uhd(profile) {
        ENCODE_UHD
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
        (JPEG_BASELINE, false) => cc_rs_jpeg_decode_size(width, height),
        (MPEG4_SIMPLE, false) => cc_rs_mpeg4_decode_size(width, height),
        _ => dimensions(profile, encode, false).accepts(width, height),
    }
}

const YUV420: u32 = 1;
const NV12: u32 = u32::from_le_bytes(*b"NV12");
const MEM_VA: u32 = 1;
const MEM_PRIME2: u32 = 0x40000000;
const USAGE_DEC: u32 = 0x31;
const USAGE_ENC: u32 = 2;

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
    let standard_pool = dimensions(H264_CB, false, true).accepts(width, height);
    let main8_pool =
        supports_decode(flags, HEVC_MAIN) && matches!((width, height), HEVC_MAX | HEVC_POOL_MAX);
    let split10_pool = (supports_decode(flags, VP9_2) || supports_decode(flags, HEVC_MAIN10))
        && vp9_p2_pool(width, height);
    let encode_uhd = (width, height) == ENCODE_UHD && encode_upload_supports_uhd(flags);
    if !(standard_pool || main8_pool || split10_pool || encode_uhd) {
        return 19; // VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED
    }
    // UHD added for encode upload is VA-owned only. Retain existing pool policy.
    let import = !main8_pool && (standard_pool || split10_pool) && flags & (STREAM | ENCODE) != 0;
    out.write(SurfaceCreation {
        fourcc: NV12,
        memory_types: MEM_VA | if import { MEM_PRIME2 } else { 0 },
        usage: USAGE_DEC | if flags & ENCODE != 0 { USAGE_ENC } else { 0 },
        max_attrs: 7 + u32::from(import),
    });
    0
}

#[repr(C)]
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
const RC_NONE: u32 = 1;
const RC_CBR: u32 = 2;
const RC_CQP: u32 = 16;
const NORMAL_SLICE: u32 = 1;
const NO_ROTATION: u32 = 1;
const NO_PACKED_HEADERS: u32 = 0;

/// `out` has room for seven attributes. C projects these into VAConfigAttrib.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_caps_config_attrs(
    profile: i32,
    encode: bool,
    out: *mut ConfigAttr,
) -> u32 {
    // The frontend checks the entrypoint/capability before querying config attributes.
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
        (true, JPEG_BASELINE) => (),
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
    2 + u32::from(encode || profile == JPEG_BASELINE)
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
    let count = 7 + u32::from(import);
    if !out.is_null() {
        let dims = dimensions(profile, encode, true);
        let max = reported_max(
            profile,
            encode && encode_entry(flags, profile).is_some(),
            dims.max,
        );
        let mut n = 0;
        let mut add = |kind, flags, value| {
            out.add(n).write(SurfaceAttr { kind, flags, value });
            n += 1;
        };
        add(PIXEL_FORMAT, GET | SET, NV12);
        add(
            MEMORY_TYPE,
            GET | SET,
            MEM_VA | if import { MEM_PRIME2 } else { 0 },
        );
        add(
            USAGE_HINT,
            GET | SET,
            if encode { USAGE_ENC } else { USAGE_DEC },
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
            7
        } else {
            4 + u32::from(supports_decode(flags, JPEG_BASELINE))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_profiles_require_their_own_runtime() {
        for profile in [H264_CB, H264_BASELINE, H264_HIGH, H264_MAIN] {
            assert_eq!(supports_decode(0, profile), profile == H264_CB);
            assert!(!supports_decode(STREAM | HEVC10, profile));
            assert!(supports_decode(STREAM | H264_MAIN_BUILD, profile));
        }
        assert!(supports_decode(STREAM | HEVC10, HEVC_MAIN10));
        assert!(!supports_decode(STREAM | HEVC10 | ENC_HEVC, HEVC_MAIN));
        assert_eq!(encode_entry(ENC_HEVC, HEVC_MAIN), Some(ENC_SLICE));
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
        assert_ne!(
            unsafe { cc_rs_caps_surface_creation(flags, YUV420, 3840, 2162, out.as_mut_ptr()) },
            0
        );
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
    fn uhd_encode_is_exact_and_va_owned() {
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
            assert_eq!(unsafe { out.assume_init_read() }.memory_types, MEM_VA);
        }
        assert!(!cc_rs_caps_context_size(HEVC_MAIN, true, w, h));
        for flags in [0, ENC_HEVC] {
            assert_eq!(
                unsafe { cc_rs_caps_surface_creation(flags, YUV420, w, h, out.as_mut_ptr()) },
                19
            );
        }
    }

    #[test]
    fn p2_single_surface_is_opt_in_and_exact() {
        let flags = STREAM | VP9_P2;
        assert!(supports_decode(flags, VP9_2));
        assert!(!supports_decode(flags, VP9_0));
        assert!(!supports_decode(STREAM | VP9, VP9_2));
        assert!(cc_rs_caps_context_size(VP9_2, false, 3840, 2160));
        assert!(!cc_rs_caps_context_size(VP9_2, false, 3840, 2176));
        assert!(!cc_rs_caps_context_size(VP9_2, false, 1920, 1080));
        assert_eq!(unsafe { cc_rs_caps_surface_attrs(flags, VP9_2, false, ptr::null_mut()) }, 7);
        assert!(vp9_p2_pool(3840, 2160) && vp9_p2_pool(3840, 2176));
        assert!(!vp9_p2_pool(3840, 2162) && !vp9_p2_pool(3838, 2160));
    }

    #[test]
    fn jpeg_sizes_preserve_stream_opt_in_and_sparse_dimensions() {
        let jpeg = |w, h| cc_rs_caps_context_size(JPEG_BASELINE, false, w, h);
        assert!(jpeg(320, 256) && jpeg(704, 576));
        assert!(jpeg(1920, 1080));
        for (w, h) in [
            (720, 576),
            (320, 240),
            (1280, 720),
            (1920, 576),
            (704, 1080),
            (1920, 1088),
            (1918, 1080),
        ] {
            assert!(!jpeg(w, h));
        }
        assert!(!supports_decode(STREAM, JPEG_BASELINE));
        assert!(!supports_decode(JPEG, JPEG_BASELINE));
        assert!(supports_decode(STREAM | JPEG, JPEG_BASELINE));
        assert!(cc_rs_caps_context_size(MPEG2_SIMPLE, false, 704, 576));
        assert!(!cc_rs_caps_context_size(MPEG2_SIMPLE, false, 1920, 1080));
        assert_eq!(dimensions(JPEG_BASELINE, true, false).max, DEFAULT_MAX);
        assert_eq!(dimensions(JPEG_BASELINE, false, false).max, JPEG_1080P);
        assert_eq!(dimensions(JPEG_BASELINE, false, true).max, JPEG_1080P_POOL);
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
            (MPEG4_HD, true),
            ((192, 160), false),
            ((352, 288), false),
            ((720, 576), false),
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
        for (w, h) in [MPEG4_QCIF, (1280, 720), MPEG4_HD_POOL] {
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
