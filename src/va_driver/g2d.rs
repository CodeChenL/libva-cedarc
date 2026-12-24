use super::*;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::sync::OnceLock;
use std::time::Instant;

const G2D_DEVICE: &str = "/dev/g2d";
const G2D_CMD_BITBLT_H: core::ffi::c_ulong = 0x55;
const G2D_CMD_QUERY_VERSION: core::ffi::c_ulong = 0x8008_479f;
const G2D_FORMAT_ARGB8888: u32 = 0;
const G2D_FORMAT_NV12: u32 = 0x28;
const G2D_BT601: u32 = 0;
const G2D_BT709: u32 = 1;
const G2D_BT2020: u32 = 2;
const G2D_COLOR_RANGE_0_255: u32 = 0;
const G2D_COLOR_RANGE_16_235: u32 = 1;
const G2D_ROT_90: u32 = 0x100;
const G2D_ROT_180: u32 = 0x200;
const G2D_ROT_270: u32 = 0x300;
const G2D_ROT_0: u32 = 0x400;
const G2D_ROT_H: u32 = 0x1000;
const G2D_ROT_V: u32 = 0x2000;

static DEVICE: Mutex<Option<File>> = Mutex::new(None);
static TRACE: OnceLock<bool> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ColorConversion {
    pub input_gamut: u32,
    pub input_range: u32,
    pub output_gamut: u32,
    pub output_range: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Size {
    width: u32,
    height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Coordinate {
    x: u32,
    y: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Image {
    buffered: i32,
    color: u32,
    format: u32,
    low_addr: [u32; 3],
    high_addr: [u32; 3],
    width: u32,
    height: u32,
    align: [u32; 3],
    clip: Rect,
    resize: Size,
    coordinate: Coordinate,
    gamut: u32,
    premultiplied: i32,
    alpha: u8,
    mode: u32,
    fd: i32,
    use_physical_address: u32,
    color_range: u32,
}

impl Default for Image {
    fn default() -> Self {
        Self {
            buffered: 1,
            color: 0,
            format: G2D_FORMAT_NV12,
            low_addr: [0; 3],
            high_addr: [0; 3],
            width: 0,
            height: 0,
            align: [0; 3],
            clip: Rect::default(),
            resize: Size::default(),
            coordinate: Coordinate::default(),
            gamut: G2D_BT709,
            premultiplied: 0,
            alpha: 0xff,
            mode: 0,
            fd: -1,
            use_physical_address: 0,
            color_range: G2D_COLOR_RANGE_0_255,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Blit {
    flag: u32,
    src: Image,
    dst: Image,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HardwareVersion {
    g2d: u32,
    chip: u32,
}

unsafe extern "C" {
    fn ioctl(fd: RawFd, request: core::ffi::c_ulong, ...) -> i32;
}

fn with_device<T>(run: impl FnOnce(RawFd) -> io::Result<T>) -> io::Result<T> {
    let mut slot = DEVICE.lock().unwrap_or_else(|error| error.into_inner());
    if slot.is_none() {
        let file = OpenOptions::new().read(true).write(true).open(G2D_DEVICE)?;
        let mut version = HardwareVersion::default();
        // SAFETY: `file` is a live G2D descriptor and `version` is the exact
        // UAPI output record for G2D_CMD_QUERY_VERSION.
        let status = unsafe { ioctl(file.as_raw_fd(), G2D_CMD_QUERY_VERSION, &mut version) };
        if status < 0 {
            return Err(io::Error::last_os_error());
        }
        *slot = Some(file);
    }
    run(
        slot.as_ref()
            .expect("G2D device initialized")
            .as_raw_fd(),
    )
}

fn trace_enabled() -> bool {
    *TRACE.get_or_init(|| std::env::var_os("LIBVA_CEDARC_G2D_TRACE").is_some())
}

pub(super) fn available() -> bool {
    with_device(|_| Ok(())).is_ok()
}

pub(super) fn release_device() {
    // A later query or operation on another display can reopen the device.
    DEVICE.lock().unwrap_or_else(|error| error.into_inner()).take();
}

pub(super) fn transform_flags(rotation: u32, mirror: u32) -> Option<u32> {
    let rotation = match rotation {
        VPP_ROTATION_NONE if mirror == VPP_MIRROR_NONE => 0,
        VPP_ROTATION_NONE => G2D_ROT_0,
        VPP_ROTATION_90 => G2D_ROT_90,
        VPP_ROTATION_180 => G2D_ROT_180,
        VPP_ROTATION_270 => G2D_ROT_270,
        _ => return None,
    };
    let mirror = match mirror {
        VPP_MIRROR_NONE => 0,
        VPP_MIRROR_HORIZONTAL => G2D_ROT_H,
        VPP_MIRROR_VERTICAL => G2D_ROT_V,
        _ => return None,
    };
    Some(rotation | mirror)
}

pub(super) fn rotates_axes(transform_flags: u32) -> bool {
    matches!(transform_flags & 0xf00, G2D_ROT_90 | G2D_ROT_270)
}

fn matrix_gamut(matrix: u8) -> Option<u32> {
    match matrix {
        1 => Some(G2D_BT709),
        5 | 6 => Some(G2D_BT601),
        9 => Some(G2D_BT2020),
        _ => None,
    }
}

fn color_range(range: u8) -> Option<u32> {
    match range {
        1 => Some(G2D_COLOR_RANGE_16_235),
        2 => Some(G2D_COLOR_RANGE_0_255),
        _ => None,
    }
}

fn yuv_to_rgb_ranges(input_range: u32) -> (u32, u32) {
    // The G2D KMD stores the limited-to-full YUV2RGB coefficients where its
    // selector expects full-to-limited, and vice versa. The RGB2YUV tables
    // use the selector's documented order. Swap only the crossing range in
    // the first pass so the hardware receives the intended coefficients.
    if input_range == G2D_COLOR_RANGE_16_235 {
        (G2D_COLOR_RANGE_0_255, G2D_COLOR_RANGE_16_235)
    } else {
        (input_range, G2D_COLOR_RANGE_0_255)
    }
}

pub(super) fn color_conversion(
    input_standard: VAProcColorStandardType,
    output_standard: VAProcColorStandardType,
    input: &VAProcColorProperties,
    output: &VAProcColorProperties,
) -> Option<Option<ColorConversion>> {
    if !VPP_COLOR_STANDARDS.contains(&input_standard)
        || !VPP_COLOR_STANDARDS.contains(&output_standard)
        || input.reserved.iter().any(|&value| value != 0)
        || output.reserved.iter().any(|&value| value != 0)
    {
        return None;
    }
    let properties_equal = input.chroma_sample_location == output.chroma_sample_location
        && (input.colour_primaries, input.transfer_characteristics)
            == (output.colour_primaries, output.transfer_characteristics)
        && (input.matrix_coefficients, input.color_range)
            == (output.matrix_coefficients, output.color_range);
    if input_standard != VAProcColorStandardExplicit
        || output_standard != VAProcColorStandardExplicit
    {
        return (input_standard == output_standard && properties_equal).then_some(None);
    }
    if input.chroma_sample_location != output.chroma_sample_location
        || input.colour_primaries != output.colour_primaries
        || input.transfer_characteristics != output.transfer_characteristics
    {
        return None;
    }
    if (input.matrix_coefficients, input.color_range)
        == (output.matrix_coefficients, output.color_range)
    {
        return Some(None);
    }
    Some(Some(ColorConversion {
        input_gamut: matrix_gamut(input.matrix_coefficients)?,
        input_range: color_range(input.color_range)?,
        output_gamut: matrix_gamut(output.matrix_coefficients)?,
        output_range: color_range(output.color_range)?,
    }))
}

pub(super) fn valid_nv12_backing(backing: &cc_backing) -> bool {
    if backing.fd < 0
        || backing.width == 0
        || backing.height == 0
        || (backing.width | backing.height) & 1 != 0
        || backing.pitch < backing.width
        || backing.pitch & 1 != 0
        || backing.uv_offset == 0
        || backing.uv_offset % backing.pitch != 0
    {
        return false;
    }
    let storage_height = backing.uv_offset / backing.pitch;
    if storage_height < backing.height || storage_height & 1 != 0 {
        return false;
    }
    u64::from(backing.uv_offset) + u64::from(backing.pitch) * u64::from(backing.height / 2)
        <= u64::from(backing.size)
}

fn valid_rgb_backing(backing: &cc_backing) -> bool {
    let Some(required_width) = backing.width.checked_mul(4) else {
        return false;
    };
    let Some(required_size) = backing.pitch.checked_mul(backing.height) else {
        return false;
    };
    backing.fd >= 0
        && backing.width != 0
        && backing.height != 0
        && backing.pitch >= required_width
        && backing.pitch & 3 == 0
        && required_size <= backing.size
}

fn image(
    backing: &cc_backing,
    region: Rect,
    format: u32,
    gamut: u32,
    color_range: u32,
) -> io::Result<Image> {
    let (image_width, image_height) = match format {
        // The G2D descriptor encodes the padded Y height. Hardware needs the
        // corresponding padded UV rows, even for a shorter visible rectangle.
        G2D_FORMAT_NV12 if valid_nv12_backing(backing)
            && u64::from(backing.uv_offset) * 3 / 2 <= u64::from(backing.size) =>
        {
            (backing.pitch, backing.uv_offset / backing.pitch)
        }
        G2D_FORMAT_ARGB8888 if valid_rgb_backing(backing) => {
            (backing.pitch / 4, backing.height)
        }
        _ => return Err(io::Error::from_raw_os_error(22)),
    };
    let visible_width = i64::from(region.x) + i64::from(region.width);
    let visible_height = i64::from(region.y) + i64::from(region.height);
    if region.x < 0
        || region.y < 0
        || region.width == 0
        || region.height == 0
        || region.x & 1 != 0
        || region.y & 1 != 0
        || region.width & 1 != 0
        || region.height & 1 != 0
        || visible_width > i64::from(backing.width)
        || visible_height > i64::from(backing.height)
    {
        return Err(io::Error::from_raw_os_error(22));
    }
    Ok(Image {
        format,
        width: image_width,
        height: image_height,
        clip: region,
        gamut,
        color_range,
        fd: backing.fd,
        ..Image::default()
    })
}

fn blit(
    src: &cc_backing,
    src_region: Rect,
    src_format: u32,
    src_gamut: u32,
    src_range: u32,
    dst: &cc_backing,
    dst_region: Rect,
    dst_format: u32,
    dst_gamut: u32,
    dst_range: u32,
    transform_flags: u32,
) -> VAStatus {
    let started = trace_enabled().then(Instant::now);
    let src_image = match image(src, src_region, src_format, src_gamut, src_range) {
        Ok(image) => image,
        Err(_) => return PARAM,
    };
    let dst_image = match image(dst, dst_region, dst_format, dst_gamut, dst_range) {
        Ok(image) => image,
        Err(_) => return PARAM,
    };
    let blit = Blit {
        flag: transform_flags,
        src: src_image,
        dst: dst_image,
        ..Blit::default()
    };
    let status = match with_device(|fd| {
        // SAFETY: `blit` is the exact G2D BITBLT_H input record and remains
        // live through this synchronous ioctl.
        let status = unsafe { ioctl(fd, G2D_CMD_BITBLT_H, &blit) };
        if status < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }) {
        Ok(()) => 0,
        Err(error) if error.kind() == io::ErrorKind::NotFound => UNIMPLEMENTED,
        Err(_) => OPERATION,
    };
    if let Some(started) = started {
        log!(
            "cedarc: G2D BITBLT_H {:?} flags={:#x} \
             src={}x{}+{},{} gamut={} range={} -> \
             dst={}x{}+{},{} gamut={} range={} status={}",
            started.elapsed(),
            transform_flags,
            src_image.clip.width,
            src_image.clip.height,
            src_image.clip.x,
            src_image.clip.y,
            src_image.gamut,
            src_image.color_range,
            dst_image.clip.width,
            dst_image.clip.height,
            dst_image.clip.x,
            dst_image.clip.y,
            dst_image.gamut,
            dst_image.color_range,
            status
        );
    }
    status
}

pub(super) fn blit_nv12(
    src: &cc_backing,
    src_region: Rect,
    dst: &cc_backing,
    dst_region: Rect,
    transform_flags: u32,
) -> VAStatus {
    blit(
        src,
        src_region,
        G2D_FORMAT_NV12,
        G2D_BT709,
        G2D_COLOR_RANGE_0_255,
        dst,
        dst_region,
        G2D_FORMAT_NV12,
        G2D_BT709,
        G2D_COLOR_RANGE_0_255,
        transform_flags,
    )
}

pub(super) fn blit_nv12_to_rgb(
    src: &cc_backing,
    src_region: Rect,
    dst: &cc_backing,
    dst_region: Rect,
    conversion: ColorConversion,
) -> VAStatus {
    let (driver_input_range, driver_output_range) =
        yuv_to_rgb_ranges(conversion.input_range);
    blit(
        src,
        src_region,
        G2D_FORMAT_NV12,
        conversion.input_gamut,
        driver_input_range,
        dst,
        dst_region,
        G2D_FORMAT_ARGB8888,
        conversion.input_gamut,
        driver_output_range,
        0,
    )
}

pub(super) fn blit_rgb_to_nv12(
    src: &cc_backing,
    src_region: Rect,
    dst: &cc_backing,
    dst_region: Rect,
    conversion: ColorConversion,
) -> VAStatus {
    blit(
        src,
        src_region,
        G2D_FORMAT_ARGB8888,
        conversion.output_gamut,
        G2D_COLOR_RANGE_0_255,
        dst,
        dst_region,
        G2D_FORMAT_NV12,
        conversion.output_gamut,
        conversion.output_range,
        0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uapi_layout_matches_aarch64_header() {
        assert_eq!(size_of::<Rect>(), 16);
        assert_eq!(size_of::<Image>(), 116);
        assert_eq!(size_of::<Blit>(), 236);
        assert_eq!(core::mem::offset_of!(Image, fd), 104);
        assert_eq!(core::mem::offset_of!(Image, use_physical_address), 108);
        assert_eq!(core::mem::offset_of!(Image, color_range), 112);
        assert_eq!(G2D_CMD_QUERY_VERSION, 0x8008_479f);
    }

    #[test]
    fn va_transforms_map_to_the_verified_rotate_flags() {
        for (rotation, mirror, expected) in [
            (VPP_ROTATION_NONE, VPP_MIRROR_NONE, 0),
            (VPP_ROTATION_90, VPP_MIRROR_NONE, 0x100),
            (VPP_ROTATION_180, VPP_MIRROR_NONE, 0x200),
            (VPP_ROTATION_270, VPP_MIRROR_NONE, 0x300),
            (VPP_ROTATION_NONE, VPP_MIRROR_HORIZONTAL, 0x1400),
            (VPP_ROTATION_NONE, VPP_MIRROR_VERTICAL, 0x2400),
            (VPP_ROTATION_90, VPP_MIRROR_HORIZONTAL, 0x1100),
            (VPP_ROTATION_90, VPP_MIRROR_VERTICAL, 0x2100),
            (VPP_ROTATION_180, VPP_MIRROR_HORIZONTAL, 0x1200),
            (VPP_ROTATION_270, VPP_MIRROR_VERTICAL, 0x2300),
        ] {
            assert_eq!(transform_flags(rotation, mirror), Some(expected));
        }
        assert_eq!(transform_flags(4, VPP_MIRROR_NONE), None);
        assert_eq!(transform_flags(VPP_ROTATION_NONE, 3), None);
    }

    #[test]
    fn only_quarter_turns_exchange_axes() {
        for (rotation, mirror, expected) in [
            (VPP_ROTATION_NONE, VPP_MIRROR_NONE, false),
            (VPP_ROTATION_NONE, VPP_MIRROR_HORIZONTAL, false),
            (VPP_ROTATION_90, VPP_MIRROR_NONE, true),
            (VPP_ROTATION_90, VPP_MIRROR_HORIZONTAL, true),
            (VPP_ROTATION_180, VPP_MIRROR_NONE, false),
            (VPP_ROTATION_270, VPP_MIRROR_VERTICAL, true),
        ] {
            assert_eq!(
                rotates_axes(transform_flags(rotation, mirror).unwrap()),
                expected
            );
        }
    }

    #[test]
    fn nv12_image_uses_storage_pitch_and_visible_clip() {
        let backing = cc_backing {
            fd: 3,
            size: 128 * 96 * 3 / 2,
            pitch: 128,
            uv_offset: 128 * 96,
            width: 128,
            height: 80,
        };
        let image = image(
            &backing,
            Rect {
                x: 0,
                y: 0,
                width: 96,
                height: 64,
            },
            G2D_FORMAT_NV12,
            G2D_BT709,
            G2D_COLOR_RANGE_0_255,
        )
        .unwrap();
        assert_eq!((image.width, image.height), (128, 96));
        assert_eq!(image.clip.width, 96);
        assert_eq!(image.clip.height, 64);
        assert_eq!(image.format, G2D_FORMAT_NV12);
        assert_eq!(image.fd, 3);
    }

    #[test]
    fn rgb_image_uses_pixel_width_and_logical_height() {
        let backing = cc_backing {
            fd: 4,
            size: 320 * 80 * 4,
            pitch: 320,
            uv_offset: 0,
            width: 80,
            height: 64,
        };
        let image = image(
            &backing,
            Rect {
                x: 0,
                y: 0,
                width: 80,
                height: 64,
            },
            G2D_FORMAT_ARGB8888,
            G2D_BT709,
            G2D_COLOR_RANGE_0_255,
        )
        .unwrap();
        assert_eq!((image.width, image.height), (80, 64));
        assert_eq!((image.clip.width, image.clip.height), (80, 64));
        assert_eq!(image.format, G2D_FORMAT_ARGB8888);
        assert_eq!(image.fd, 4);
    }

    #[test]
    fn explicit_matrix_and_range_changes_require_csc() {
        let input = VAProcColorProperties {
            chroma_sample_location: 0,
            color_range: 1,
            colour_primaries: 1,
            transfer_characteristics: 1,
            matrix_coefficients: 5,
            reserved: [0; 3],
        };
        let output = VAProcColorProperties {
            color_range: 2,
            matrix_coefficients: 1,
            ..input
        };
        assert_eq!(
            color_conversion(
                VAProcColorStandardExplicit,
                VAProcColorStandardExplicit,
                &input,
                &output,
            ),
            Some(Some(ColorConversion {
                input_gamut: G2D_BT601,
                input_range: G2D_COLOR_RANGE_16_235,
                output_gamut: G2D_BT709,
                output_range: G2D_COLOR_RANGE_0_255,
            }))
        );
        assert_eq!(
            color_conversion(
                VAProcColorStandardExplicit,
                VAProcColorStandardExplicit,
                &input,
                &input,
            ),
            Some(None)
        );
        assert_eq!(
            color_conversion(
                VAProcColorStandardExplicit,
                VAProcColorStandardExplicit,
                &input,
                &VAProcColorProperties {
                    colour_primaries: 9,
                    ..output
                },
            ),
            None
        );
        assert_eq!(
            color_conversion(
                VAProcColorStandardExplicit,
                VAProcColorStandardExplicit,
                &input,
                &VAProcColorProperties {
                    matrix_coefficients: 9,
                    ..output
                },
            ),
            Some(Some(ColorConversion {
                input_gamut: G2D_BT601,
                input_range: G2D_COLOR_RANGE_16_235,
                output_gamut: G2D_BT2020,
                output_range: G2D_COLOR_RANGE_0_255,
            }))
        );
        let mut bad_reserved = input;
        bad_reserved.reserved[0] = 1;
        assert_eq!(
            color_conversion(
                VAProcColorStandardExplicit,
                VAProcColorStandardExplicit,
                &bad_reserved,
                &input,
            ),
            None
        );
    }

    #[test]
    fn nv12_to_rgb_workaround_selects_the_correct_kmd_coefficients() {
        assert_eq!(
            yuv_to_rgb_ranges(G2D_COLOR_RANGE_16_235),
            (G2D_COLOR_RANGE_0_255, G2D_COLOR_RANGE_16_235)
        );
        assert_eq!(
            yuv_to_rgb_ranges(G2D_COLOR_RANGE_0_255),
            (G2D_COLOR_RANGE_0_255, G2D_COLOR_RANGE_0_255)
        );
    }

    #[test]
    fn nv12_backing_accepts_unpadded_uv_offsets_and_rejects_bad_ranges() {
        let backing = cc_backing {
            fd: 3,
            size: 1920 * 1080 * 3 / 2,
            pitch: 1920,
            uv_offset: 1920 * 1080,
            width: 1920,
            height: 1080,
        };
        assert!(valid_nv12_backing(&backing));
        let short_uv = cc_backing {
            uv_offset: 1920 * 1088,
            size: 1920 * (1088 + 540),
            ..backing
        };
        assert!(valid_nv12_backing(&short_uv));
        let visible = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        assert!(image(&short_uv, visible, G2D_FORMAT_NV12, 0, 0).is_err());
        assert!(!valid_nv12_backing(&cc_backing {
            uv_offset: 1920 * 1079,
            ..backing
        }));
        assert!(!valid_nv12_backing(&cc_backing {
            size: 1920 * 1080 * 3 / 2 - 1,
            ..backing
        }));
        assert!(!valid_nv12_backing(&cc_backing {
            pitch: 1919,
            ..backing
        }));
    }
}
