//! CedarC SBM writes and NV12 geometry, with SDK objects owned by C.

use core::ffi::{c_int, c_void};
use core::ptr;

#[repr(C)]
pub struct SbmSpan {
    pub(crate) data: *mut u8,
    pub(crate) size: c_int,
}

type Request = unsafe extern "C" fn(*mut c_void, c_int, *mut SbmSpan, *mut SbmSpan) -> c_int;
type Submit = unsafe extern "C" fn(*mut c_void, *mut u8, c_int, i64) -> c_int;

/// Split the AU at the destination ring boundary without building a temporary
/// concatenation allocation. Both SBM capacities are checked before writing.
///
/// # Safety
/// Inputs are readable for their lengths, or null only when their length is
/// zero. A successful request supplies writable, disjoint destination spans
/// that are live through submit and disjoint from the inputs.
#[no_mangle]
pub unsafe extern "C" fn cc_rust_queue_au(
    opaque: *mut c_void,
    prefix: *const u8,
    prefix_len: usize,
    data: *const u8,
    len: usize,
    suffix: *const u8,
    suffix_len: usize,
    token: i64,
    request: Request,
    submit: Submit,
) -> c_int {
    let Some(size) = prefix_len.checked_add(len).and_then(|n| n.checked_add(suffix_len)) else {
        return -1;
    };
    if len == 0
        || data.is_null()
        || (prefix_len != 0 && prefix.is_null())
        || (suffix_len != 0 && suffix.is_null())
        || size > c_int::MAX as usize
        || token < 0
    {
        return -1;
    }
    let empty = || SbmSpan {
        data: ptr::null_mut(),
        size: 0,
    };
    let (mut head, mut ring) = (empty(), empty());
    if unsafe { request(opaque, size as c_int, &mut head, &mut ring) } != 0
        || head.data.is_null()
        || head.size <= 0
        || ring.size < 0
    {
        return -1;
    }
    let first = size.min(head.size as usize);
    let second = size - first;
    if second != 0 && (ring.data.is_null() || (ring.size as usize) < second) {
        return -1;
    }

    let mut offset = 0;
    unsafe {
        for (src, len) in [(prefix, prefix_len), (data, len), (suffix, suffix_len)] {
            let n = len.min(first.saturating_sub(offset));
            if n != 0 {
                ptr::copy_nonoverlapping(src, head.data.add(offset), n);
            }
            if len > n {
                ptr::copy_nonoverlapping(src.add(n), ring.data.add(offset + n - first), len - n);
            }
            offset += len;
        }
        submit(opaque, head.data, size as c_int, token)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Backing {
    pub(crate) fd: c_int,
    pub(crate) size: u32,
    pub(crate) pitch: u32,
    pub(crate) uv_offset: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

fn nv12_plane_end(width: u32, height: u32) -> Option<(u32, u32, u32)> {
    if width == 0 || height == 0 || (width | height) & 1 != 0 {
        return None;
    }
    let pitch = width.checked_add(31)? & !31;
    let rows = height.checked_add(31)? & !31;
    let uv = pitch.checked_mul(rows)?;
    Some((pitch, uv, uv.checked_add(uv / 2)?))
}

/// # Safety
/// `backing` is a valid readable C backing and `plane_end` is writable.
#[no_mangle]
pub unsafe extern "C" fn cc_rust_stream_backing(
    backing: *const Backing,
    width: u32,
    height: u32,
    plane_end: *mut u32,
) -> c_int {
    let Some((pitch, uv, end)) = nv12_plane_end(width, height) else {
        return -1;
    };
    let b = unsafe { &*backing };
    if b.fd < 0
        || b.width != width
        || b.height != height
        || b.pitch != pitch
        || b.uv_offset != uv
        || b.size < end
    {
        return -1;
    }
    unsafe { plane_end.write(end) };
    0
}

/// JPEG's visible/SOF dimensions do not include padded FBM rows. A surface
/// declared with either visible or padded extent must have the same layout.
///
/// # Safety
/// `backing` is readable and `plane_end` is writable.
#[no_mangle]
pub unsafe extern "C" fn cc_rust_jpeg_stream_backing(
    backing: *const Backing,
    width: u32,
    height: u32,
    plane_end: *mut u32,
) -> c_int {
    let b = unsafe { &*backing };
    let rows = if (width, height) == (1920, 1080) && b.height == 1088 {
        1088
    } else {
        height
    };
    unsafe { cc_rust_stream_backing(backing, width, rows, plane_end) }
}

#[repr(C)]
pub struct PictureCrop {
    pub(crate) left: c_int,
    pub(crate) top: c_int,
    pub(crate) right: c_int,
    pub(crate) bottom: c_int,
    pub(crate) progressive: c_int,
    pub(crate) frame_error: c_int,
}

#[repr(C)]
pub struct PicturePlanes {
    pub(crate) y: usize,
    pub(crate) uv: usize,
    pub(crate) pitch: c_int,
    pub(crate) rows: c_int,
    pub(crate) linear_nv12: c_int,
    pub(crate) progressive: c_int,
}

#[repr(C)]
pub struct PictureExtent {
    pub(crate) last_byte: usize,
    pub(crate) uv_offset: u32,
    pub(crate) plane_end: u32,
}

fn picture_complete(crop: &PictureCrop, width: u32, height: u32) -> bool {
    crop.progressive != 0
        && crop.frame_error == 0
        && crop.left == 0
        && crop.top == 0
        && i64::from(crop.right) == i64::from(width)
        && i64::from(crop.bottom) == i64::from(height)
}

/// # Safety
/// `crop` points to the completed picture's initialized metadata.
#[no_mangle]
pub unsafe extern "C" fn cc_rust_picture_complete(
    crop: *const PictureCrop,
    width: u32,
    height: u32,
) -> c_int {
    c_int::from(picture_complete(unsafe { &*crop }, width, height))
}

impl PicturePlanes {
    fn uv_offset(&self) -> Option<u32> {
        if self.linear_nv12 == 0 || self.y == 0 || self.uv <= self.y {
            return None;
        }
        let offset = u32::try_from(self.uv - self.y).ok()?;
        let y_size = u32::try_from(self.pitch)
            .ok()?
            .checked_mul(u32::try_from(self.rows).ok()?)?;
        (y_size == offset).then_some(offset)
    }
}

fn legacy_extent(
    crop: &PictureCrop,
    planes: &PicturePlanes,
    width: u32,
    height: u32,
    padded_width: c_int,
    declared_size: c_int,
) -> Option<PictureExtent> {
    // Legacy permits padding chosen by FBM, rather than requiring the
    // permanent backing's 32x32 geometry.
    if !picture_complete(crop, width, height)
        || padded_width < crop.right
        || planes.rows < crop.bottom
        || planes.pitch < padded_width
        || (planes.pitch | planes.rows) & 1 != 0
        || declared_size < 0
    {
        return None;
    }
    let uv_offset = planes.uv_offset()?;
    let plane_end = uv_offset.checked_add(uv_offset / 2)?;
    if declared_size != 0 && plane_end > declared_size as u32 {
        return None;
    }
    let last_byte = planes.y.checked_add((plane_end - 1) as usize)?;
    Some(PictureExtent {
        last_byte,
        uv_offset,
        plane_end,
    })
}

/// # Safety
/// Inputs point to initialized metadata and `extent` is writable.
#[no_mangle]
pub unsafe extern "C" fn cc_rust_legacy_picture(
    crop: *const PictureCrop,
    planes: *const PicturePlanes,
    width: u32,
    height: u32,
    padded_width: c_int,
    declared_size: c_int,
    extent: *mut PictureExtent,
) -> c_int {
    let Some(validated) = legacy_extent(
        unsafe { &*crop },
        unsafe { &*planes },
        width,
        height,
        padded_width,
        declared_size,
    ) else {
        return -1;
    };
    unsafe { extent.write(validated) };
    0
}

#[no_mangle]
pub extern "C" fn cc_rust_legacy_fd_size(
    fd_size: i64,
    plane_end: u32,
    declared_size: c_int,
) -> c_int {
    c_int::from(
        fd_size > 0
            && fd_size <= i64::from(u32::MAX)
            && fd_size >= i64::from(plane_end)
            && fd_size >= i64::from(declared_size),
    )
}

/// # Safety
/// Both pointers refer to initialized metadata. Neither the virtual nor
/// physical address in `planes`/`phy_*` is dereferenced.
#[no_mangle]
pub unsafe extern "C" fn cc_rust_bind_picture(
    planes: *const PicturePlanes,
    backing: *const Backing,
    phy_y: u64,
    phy_uv: u64,
) -> c_int {
    let (planes, backing) = unsafe { (&*planes, &*backing) };
    // Binding is before decode completes: ignore output crop, frame errors
    // and nBufSize, and compare to the externally owned target layout.
    c_int::from(
        planes.progressive != 0
            && planes.pitch == backing.pitch as c_int
            && planes.rows > 0
            && planes.uv_offset() == Some(backing.uv_offset)
            && phy_y != 0
            && phy_uv > phy_y
            && phy_uv - phy_y == u64::from(backing.uv_offset),
    )
}

#[no_mangle]
pub extern "C" fn cc_rust_iova_span(iommu: u32, phys_offset: u32, plane_end: u32) -> c_int {
    c_int::from(iommu > phys_offset && (iommu - phys_offset).checked_add(plane_end).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hevc_aud_at_sbm_wrap() {
        struct Ring {
            bytes: [u8; 32],
            split: usize,
            submitted: usize,
        }
        unsafe extern "C" fn request(
            state: *mut c_void,
            size: c_int,
            head: *mut SbmSpan,
            ring: *mut SbmSpan,
        ) -> c_int {
            let r = unsafe { &mut *state.cast::<Ring>() };
            unsafe {
                head.write(SbmSpan { data: r.bytes.as_mut_ptr(), size: r.split as c_int });
                ring.write(SbmSpan {
                    data: r.bytes.as_mut_ptr().add(r.split),
                    size: size - r.split as c_int,
                });
            }
            0
        }
        unsafe extern "C" fn submit(state: *mut c_void, _: *mut u8, size: c_int, _: i64) -> c_int {
            unsafe { (*state.cast::<Ring>()).submitted = size as usize };
            0
        }
        let au = [0, 0, 0, 1, 0x26, 1, 0x80];
        let length4 = [0, 0, 0, 3, 0x26, 1, 0x80];
        let aud = [0, 0, 0, 1, 0x46, 1, 0x50];
        for split in 1..=au.len() + aud.len() {
            let mut state = Ring { bytes: [0xff; 32], split, submitted: 0 };
            let result = unsafe {
                cc_rust_queue_au(
                    (&mut state as *mut Ring).cast(), ptr::null(), 0, au.as_ptr(), au.len(),
                    aud.as_ptr(), aud.len(), 1, request, submit,
                )
            };
            assert_eq!(result, 0);
            assert_eq!(state.submitted, au.len() + aud.len());
            assert_eq!(&state.bytes[..au.len()], &au);
            assert_eq!(&state.bytes[au.len()..state.submitted], &aud);
        }
        for split in 1..=length4.len() {
            let mut state = Ring { bytes: [0xff; 32], split, submitted: 0 };
            assert_eq!(unsafe {
                cc_rust_queue_au(
                    (&mut state as *mut Ring).cast(), ptr::null(), 0, length4.as_ptr(), length4.len(),
                    ptr::null(), 0, 1, request, submit,
                )
            }, 0);
            assert_eq!(state.submitted, length4.len());
            assert_eq!(&state.bytes[..state.submitted], &length4);
            assert_eq!(state.bytes[state.submitted], 0xff); // No appended AUD.
        }
        // Prefix + original borrowed VCL, including every destination split.
        let (prefix, vcl) = length4.split_at(4);
        for split in 1..=length4.len() {
            let mut state = Ring { bytes: [0xff; 32], split, submitted: 0 };
            assert_eq!(unsafe {
                cc_rust_queue_au(
                    (&mut state as *mut Ring).cast(), prefix.as_ptr(), prefix.len(),
                    vcl.as_ptr(), vcl.len(), ptr::null(), 0, 1, request, submit,
                )
            }, 0);
            assert_eq!(state.submitted, length4.len());
            assert_eq!(&state.bytes[..state.submitted], &length4);
            assert_eq!(state.bytes[state.submitted], 0xff);
        }
    }

    #[test]
    fn backing_layout() {
        assert_eq!(nv12_plane_end(1920, 1088), Some((1920, 2088960, 3133440)));
        assert_eq!(nv12_plane_end(176, 144), Some((192, 30720, 46080)));
        assert_eq!(nv12_plane_end(16, 15), None);
        assert_eq!(nv12_plane_end(u32::MAX - 1, 32), None);
        assert_eq!(nv12_plane_end(65536, 65536), None);
        assert_eq!(nv12_plane_end(65536, 60000), None);
        let mut b = Backing {
            fd: 0,
            size: 32768,
            pitch: 160,
            uv_offset: 20480,
            width: 160,
            height: 120,
        };
        let mut end = 0;
        assert_eq!(unsafe { cc_rust_stream_backing(&b, 160, 120, &mut end) }, 0);
        assert_eq!(end, 30720);
        b.size = end - 1;
        assert_eq!(
            unsafe { cc_rust_stream_backing(&b, 160, 120, &mut end) },
            -1
        );
        assert_eq!(end, 30720);
    }

    #[test]
    fn mpeg4_hd_backing_rows_are_not_visible_crop() {
        // stream_submit passes a by-value view with the coded dimensions;
        // backing pitch, UV offset and the VA-exported declaration stay intact.
        let mut b = Backing {
            fd: 0,
            width: 1920,
            height: 1080,
            pitch: 1920,
            uv_offset: 2_088_960,
            size: 3_133_440,
        };
        let mut end = 0;
        assert_eq!(unsafe { cc_rust_stream_backing(&b, 1920, 1080, &mut end) }, 0);
        assert_eq!(end, b.size);
        b.height = 1088;
        assert_eq!(unsafe { cc_rust_stream_backing(&b, 1920, 1080, &mut end) }, -1);
        b.height = 1080;

        let mut planes = PicturePlanes {
            y: 0x1000,
            uv: 0x1000 + b.uv_offset as usize,
            pitch: 1920,
            rows: 1088,
            linear_nv12: 1,
            progressive: 1,
        };
        let bind = |p, uv_offset: u64| unsafe {
            cc_rust_bind_picture(p, &b, 0x2000, 0x2000 + uv_offset)
        };
        assert_eq!(bind(&planes, b.uv_offset.into()), 1);
        assert_eq!(bind(&planes, 1920 * 1080), 0);
        planes.rows = 1080;
        assert_eq!(bind(&planes, b.uv_offset.into()), 0);
        planes.rows = 1088;
        planes.pitch = 1952;
        assert_eq!(bind(&planes, b.uv_offset.into()), 0);

        let mut crop = PictureCrop {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
            progressive: 1,
            frame_error: 0,
        };
        assert!(picture_complete(&crop, 1920, 1080));
        crop.bottom = 1088;
        assert!(!picture_complete(&crop, 1920, 1080));
    }

    #[test]
    fn jpeg_1080p_fbm_matches_visible_and_pool_backings() {
        let (pitch, uv_offset, size) = (1920, 2_088_960, 3_133_440);
        for height in [1080, 1088] {
            let b = Backing {
                fd: 0,
                size,
                pitch,
                uv_offset,
                width: 1920,
                height,
            };
            let mut end = 0;
            assert_eq!(
                unsafe { cc_rust_jpeg_stream_backing(&b, 1920, 1080, &mut end) },
                0
            );
            assert_eq!(end, size);

            let planes = PicturePlanes {
                y: 0x1000,
                uv: 0x1000 + uv_offset as usize,
                pitch: 1920,
                rows: 1088,
                linear_nv12: 1,
                progressive: 1,
            };
            assert_eq!(
                unsafe { cc_rust_bind_picture(&planes, &b, 0x2000, 0x2000 + u64::from(uv_offset)) },
                1
            );
        }
        let crop = PictureCrop {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
            progressive: 1,
            frame_error: 0,
        };
        assert!(picture_complete(&crop, 1920, 1080));
    }

    #[test]
    fn jpeg_1080p_rejects_invalid_layout() {
        let mut b = Backing {
            fd: 0,
            size: 3_133_440,
            pitch: 1920,
            uv_offset: 2_088_960,
            width: 1920,
            height: 1080,
        };
        let mut end = 0;
        b.uv_offset = 1920 * 1080; // Chroma cannot start at the last visible row.
        assert_eq!(
            unsafe { cc_rust_jpeg_stream_backing(&b, 1920, 1080, &mut end) },
            -1
        );
        b.uv_offset = 2_088_960;
        b.pitch = 1952;
        assert_eq!(
            unsafe { cc_rust_jpeg_stream_backing(&b, 1920, 1080, &mut end) },
            -1
        );
        b.pitch = 1920;
        b.size -= 1;
        assert_eq!(
            unsafe { cc_rust_jpeg_stream_backing(&b, 1920, 1080, &mut end) },
            -1
        );
        b.size += 1;
        b.height = 1084;
        assert_eq!(
            unsafe { cc_rust_jpeg_stream_backing(&b, 1920, 1080, &mut end) },
            -1
        );
        assert_eq!(end, 0);

        let mut planes = PicturePlanes {
            y: 0x1000,
            uv: 0x1000 + b.uv_offset as usize,
            pitch: 1920,
            rows: 1080,
            linear_nv12: 1,
            progressive: 1,
        };
        let phy_uv = 0x2000 + u64::from(b.uv_offset);
        assert_eq!(
            unsafe { cc_rust_bind_picture(&planes, &b, 0x2000, phy_uv) },
            0
        );
        planes.rows = 1088;
        assert_eq!(
            unsafe { cc_rust_bind_picture(&planes, &b, 0x2000, phy_uv - 1) },
            0
        );
        let crop = PictureCrop {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1088,
            progressive: 1,
            frame_error: 0,
        };
        assert!(!picture_complete(&crop, 1920, 1080));
    }
}
