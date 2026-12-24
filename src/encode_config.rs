//! Pure encoder policy. The private scalar views are defined in
//! `ffi/encode_config_hooks.h`. Cedar/VA objects, file descriptors, and
//! function pointers stay in C.

use std::ffi::c_int;

const EINVAL: c_int = -22;
const ENOTSUP: c_int = -95;
const ALIGNMENT: u32 = 32;

pub(crate) const ENC_UHD: (u32, u32) = (3840, 2160);
pub(crate) const ENC_UHD_PITCH: u32 = 3840;
pub(crate) const ENC_UHD_UV_OFFSET: u32 = ENC_UHD_PITCH * 2176;
pub(crate) const ENC_UHD_SIZE: u32 = ENC_UHD_UV_OFFSET + ENC_UHD_UV_OFFSET / 2;

const H264_BASELINE: u32 = 0;
const H264_MAIN: u32 = 1;
const H264_HIGH: u32 = 2;
const HEVC_MAIN: u32 = 3;
const JPEG_BASELINE: u32 = 4;
const H264_CONSTRAINED_BASELINE: u32 = 5;

#[repr(C)]
struct ConfigView {
    profile: u32,
    width: u32,
    height: u32,
    pitch: u32,
    fps: u32,
    fps_den: u32,
    gop: u32,
    bitrate: u32,
    level: u32,
    qp_min: u32,
    qp_max: u32,
    qp_init: u32,
    hevc_loop_filter_across_slices: u32,
    jpeg_quality: u32,
    has_verifier_state: u32,
}

#[repr(C)]
struct LayoutView {
    width: u32,
    height: u32,
    pitch: u32,
    input_width: u32,
    input_height: u32,
    input_pitch: u32,
    size: u32,
    y_offset: u32,
    uv_offset: u32,
}

const _: [(); 60] = [(); std::mem::size_of::<ConfigView>()];
const _: [(); 36] = [(); std::mem::size_of::<LayoutView>()];

struct Level {
    idc: u32,
    picture: u64,
    samples_per_second: u64,
    bitrate: u32,
}

impl Level {
    const fn new(idc: u32, picture: u64, samples_per_second: u64, bitrate: u32) -> Self {
        Self {
            idc,
            picture,
            samples_per_second,
            bitrate,
        }
    }
}

// AVC High units are macroblocks; HEVC Main-tier units are luma samples.
const H264_LEVELS: &[Level] = &[
    Level::new(30, 1620, 40_500, 12_500_000),
    Level::new(31, 3600, 108_000, 17_500_000),
    Level::new(32, 5120, 216_000, 25_000_000),
    Level::new(40, 8192, 245_760, 25_000_000),
    Level::new(41, 8192, 245_760, 62_500_000),
    Level::new(42, 8704, 522_240, 62_500_000),
];
const HEVC_LEVELS: &[Level] = &[
    Level::new(90, 552_960, 16_588_800, 6_000_000),
    Level::new(93, 983_040, 33_177_600, 10_000_000),
    Level::new(120, 2_228_224, 66_846_720, 12_000_000),
    Level::new(123, 2_228_224, 133_693_440, 20_000_000),
];

fn experimental_h264(profile: u32) -> bool {
    matches!(
        profile,
        H264_BASELINE | H264_MAIN | H264_CONSTRAINED_BASELINE
    )
}

fn level_fits(cfg: &ConfigView, fps: u32, experimental: bool) -> bool {
    let width = u64::from(cfg.width);
    let height = u64::from(cfg.height);
    let (levels, default_level, w, h) = if cfg.profile == HEVC_MAIN {
        (HEVC_LEVELS, 120, width, height)
    } else {
        (H264_LEVELS, 40, (width + 15) / 16, (height + 15) / 16)
    };
    let idc = if cfg.level == 0 {
        default_level
    } else {
        cfg.level
    };
    let Some(level) = levels.iter().find(|level| level.idc == idc) else {
        return false;
    };
    let bitrate = if experimental {
        level.bitrate * 4 / 5 // High has a 1.25x MaxBR factor.
    } else {
        level.bitrate
    };
    w * h <= level.picture
        && w * w <= 8 * level.picture
        && h * h <= 8 * level.picture
        && w * h * u64::from(fps) <= level.samples_per_second
        && cfg.bitrate <= bitrate
}

fn validate_config(cfg: &ConfigView) -> c_int {
    let experimental = experimental_h264(cfg.profile);
    if !experimental && !matches!(cfg.profile, H264_HIGH | HEVC_MAIN | JPEG_BASELINE) {
        return ENOTSUP;
    }
    if cfg.hevc_loop_filter_across_slices > 1
        || (cfg.profile != HEVC_MAIN && cfg.hevc_loop_filter_across_slices != 0)
    {
        return EINVAL;
    }
    let den = cfg.fps_den.max(1);
    let fps = cfg.fps / den;
    // 32,400 macroblocks per picture and 972,000 per second fit High L5.1.
    let avc_uhd = cfg.profile == H264_HIGH
        && (cfg.width, cfg.height) == ENC_UHD
        && cfg.pitch == ENC_UHD_PITCH
        && cfg.level == 51
        && fps == 30
        && cfg.fps % den == 0
        && cfg.gop == 30
        && cfg.bitrate == 8_000_000;
    let jpeg_uhd = cfg.profile == JPEG_BASELINE
        && (cfg.width, cfg.height) == ENC_UHD
        && cfg.pitch == ENC_UHD_PITCH
        && cfg.jpeg_quality == 50;
    if (cfg.has_verifier_state != 0 && !experimental)
        || (!(avc_uhd || jpeg_uhd)
            && (!(32..=1920).contains(&cfg.width) || !(32..=1088).contains(&cfg.height)))
        || (cfg.width | cfg.height) & 1 != 0
    {
        return EINVAL;
    }
    if cfg.pitch < cfg.width || cfg.pitch > 4096 || cfg.pitch % ALIGNMENT != 0 {
        return ENOTSUP;
    }

    let qp_specified = (cfg.qp_min | cfg.qp_max | cfg.qp_init) != 0;
    if cfg.profile == JPEG_BASELINE {
        return if (1..=100).contains(&cfg.jpeg_quality)
            && (cfg.fps | cfg.fps_den | cfg.gop | cfg.bitrate | cfg.level) == 0
            && !qp_specified
        {
            0
        } else {
            EINVAL
        };
    }
    if cfg.jpeg_quality != 0
        || cfg.fps == 0
        || !(1..=60).contains(&cfg.gop)
        || !(16_000..=20_000_000).contains(&cfg.bitrate)
    {
        return EINVAL;
    }
    if cfg.fps % den != 0 || fps > 30 || (!avc_uhd && !level_fits(cfg, fps, experimental)) {
        return ENOTSUP;
    }
    if qp_specified
        && (cfg.qp_max > 51
            || cfg.qp_min >= cfg.qp_max
            || !(cfg.qp_min..=cfg.qp_max).contains(&cfg.qp_init))
    {
        return EINVAL;
    }
    0
}

fn input_layout(view: &LayoutView) -> Result<u64, c_int> {
    if view.input_width != view.width || view.input_height != view.height {
        return Err(EINVAL);
    }
    if view.width > 1920 || view.height > 1088 {
        // validate_config checks the exact UHD profile and encoder settings.
        return if (view.width, view.height) == ENC_UHD
            && view.pitch == ENC_UHD_PITCH
            && view.input_pitch == ENC_UHD_PITCH
            && view.y_offset == 0
            && view.uv_offset == ENC_UHD_UV_OFFSET
            && view.size == ENC_UHD_SIZE
        {
            Ok(u64::from(ENC_UHD_SIZE))
        } else {
            Err(ENOTSUP)
        };
    }
    if view.input_pitch != view.pitch
        || view.y_offset % ALIGNMENT != 0
        || view.uv_offset % ALIGNMENT != 0
    {
        return Err(ENOTSUP);
    }
    let alignment = u64::from(ALIGNMENT);
    let rows = (u64::from(view.input_height) + alignment - 1) & !(alignment - 1);
    // A caller that bypasses config validation cannot overflow the arithmetic.
    let y_bytes = u64::from(view.input_pitch)
        .checked_mul(rows)
        .ok_or(ENOTSUP)?;
    let uv_offset = u64::from(view.uv_offset);
    let size = u64::from(view.size);
    let y_offset = u64::from(view.y_offset);
    if y_offset > uv_offset
        || y_bytes > uv_offset - y_offset
        || uv_offset > size
        || y_bytes / 2 > size - uv_offset
    {
        return Err(ENOTSUP);
    }
    Ok(uv_offset + y_bytes / 2)
}

/// `view` must point to a properly aligned, initialized C snapshot or be null.
#[no_mangle]
unsafe extern "C" fn cc_rs_encode_validate_config(view: *const ConfigView) -> c_int {
    unsafe { view.as_ref() }.map_or(EINVAL, validate_config)
}

/// `view` must be readable and `end` must be writable, each with its declared
/// alignment. Null pointers are rejected; `end` is written only on success.
#[no_mangle]
unsafe extern "C" fn cc_rs_encode_input_layout(view: *const LayoutView, end: *mut u64) -> c_int {
    let Some(view) = (unsafe { view.as_ref() }) else {
        return EINVAL;
    };
    if end.is_null() {
        return EINVAL;
    }
    match input_layout(view) {
        Ok(value) => {
            unsafe { end.write(value) };
            0
        }
        Err(code) => code,
    }
}

#[no_mangle]
extern "C" fn cc_rs_encode_input_size(actual: i64, declared: u32) -> c_int {
    if actual > 0 && actual == i64::from(declared) {
        0
    } else {
        ENOTSUP
    }
}
