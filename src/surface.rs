//! Stable, single-object linear NV12 storage for the Cedar VA backend.
//!
//! This is an original Rust implementation of the project's surface-store
//! interface. It calls only Linux/libc UAPIs; it does not link the C store.
//! Pixel planes are mapped only for explicit software upload, never copied here.
//! The caller serializes access and supplies valid C pointers. A backing with
//! a nonnegative fd owns that descriptor until `cc_surface_drop`.

use core::ffi::c_uint;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};

#[path = "surface_sys.rs"]
mod sys;

const SUCCESS: i32 = 0;
const INVALID_PARAMETER: i32 = 0x12;
const SURFACE_BUSY: i32 = 0x10;
const ALLOCATION_FAILED: i32 = 0x02;
const OPERATION_FAILED: i32 = 0x01;
const UNSUPPORTED_MEMORY_TYPE: i32 = 0x24;
const UNSUPPORTED_RT_FORMAT: i32 = 0x0e;

const VA_FOURCC_NV12: u32 = fourcc(b'N', b'V', b'1', b'2');
const DRM_FORMAT_R8: u32 = fourcc(b'R', b'8', b' ', b' ');
const DRM_FORMAT_GR88: u32 = fourcc(b'G', b'R', b'8', b'8');
const VA_EXPORT_SURFACE_SEPARATE_LAYERS: u32 = 4;

const fn fourcc(a: u8, b: u8, c: u8, d: u8) -> u32 {
    (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)
}

#[repr(C)]
pub struct CcBacking {
    pub fd: RawFd,
    pub size: u32,
    pub pitch: u32,
    pub uv_offset: u32,
    pub width: u32,
    pub height: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PrimeObject {
    pub fd: RawFd,
    pub size: u32,
    pub drm_format_modifier: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PrimeLayer {
    pub drm_format: u32,
    pub num_planes: u32,
    pub object_index: [u32; 4],
    pub offset: [u32; 4],
    pub pitch: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct VADRMPRIMESurfaceDescriptor {
    pub fourcc: u32,
    pub width: u32,
    pub height: u32,
    pub num_objects: u32,
    pub objects: [PrimeObject; 4],
    pub num_layers: u32,
    pub layers: [PrimeLayer; 4],
}

#[derive(Debug)]
struct Layout {
    size: u32,
    pitch: u32,
    uv_offset: u32,
    width: u32,
    height: u32,
}

fn layout(width: c_uint, height: c_uint) -> Result<Layout, i32> {
    if width == 0 || height == 0 || (width | height) & 1 != 0 {
        return Err(INVALID_PARAMETER);
    }
    let pitch = (width as u64).checked_add(31).ok_or(INVALID_PARAMETER)? & !31;
    let rows = (height as u64).checked_add(31).ok_or(INVALID_PARAMETER)? & !31;
    let uv_offset = pitch.checked_mul(rows).ok_or(INVALID_PARAMETER)?;
    if uv_offset > u32::MAX as u64 {
        return Err(INVALID_PARAMETER);
    }
    let bytes = uv_offset
        .checked_add(uv_offset / 2)
        .ok_or(INVALID_PARAMETER)?;
    let page = sys::page_size();
    if page <= 0 || page as u64 > u32::MAX as u64 {
        return Err(OPERATION_FAILED);
    }
    let size = bytes
        .checked_add(page as u64 - 1)
        .ok_or(INVALID_PARAMETER)?
        / page as u64
        * page as u64;
    if size > i32::MAX as u64 {
        return Err(INVALID_PARAMETER);
    }
    Ok(Layout {
        size: size as u32,
        pitch: pitch as u32,
        uv_offset: uv_offset as u32,
        width,
        height,
    })
}

fn backing(layout: Layout, fd: OwnedFd) -> CcBacking {
    CcBacking {
        fd: fd.into_raw_fd(),
        size: layout.size,
        pitch: layout.pitch,
        uv_offset: layout.uv_offset,
        width: layout.width,
        height: layout.height,
    }
}

/// Describe a software-upload destination without opening a device.
#[cfg(feature = "driver")]
pub(crate) fn upload_layout(width: u32, height: u32) -> Result<CcBacking, i32> {
    let l = layout(width, height)?;
    Ok(CcBacking {
        fd: -1,
        size: l.size,
        pitch: l.pitch,
        uv_offset: l.uv_offset,
        width: l.width,
        height: l.height,
    })
}

/// Allocate an independent CMA DMA-BUF for an explicit software upload.
#[cfg(feature = "driver")]
pub(crate) fn allocate_upload(layout: &CcBacking) -> Result<OwnedFd, i32> {
    for (path, _) in crate::cedar_encoder::CMA.iter() {
        let raw = sys::alloc_cma(layout.size, path);
        if raw < 0 {
            continue;
        }
        // SAFETY: a successful heap allocation returns a new owned descriptor.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        if sys::dma_buf_size(fd.as_raw_fd()) == i64::from(layout.size)
            // SAFETY: this only borrows the live allocated descriptor.
            && unsafe { crate::cedar_encoder::contiguous_exporter(fd.as_raw_fd()) }
        {
            return Ok(fd);
        }
    }
    Err(ALLOCATION_FAILED)
}

/// CPU access for the lifetime of one upload mapping.
#[cfg(feature = "driver")]
#[repr(u8)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum UploadAccess {
    #[default]
    ReadWrite = 0,
    Read = 1,
    Write = 2,
}

#[cfg(feature = "driver")]
impl UploadAccess {
    pub(crate) fn writes(self) -> bool {
        matches!(self, Self::ReadWrite | Self::Write)
    }
}

/// Map a DMA-BUF for one CPU access lease and acquire its CPU sync bracket.
///
/// The caller must keep the upload fd live and provide its declared size.
#[cfg(feature = "driver")]
pub(crate) unsafe fn upload_map(
    fd: RawFd,
    size: u32,
    access: UploadAccess,
) -> Result<*mut core::ffi::c_void, i32> {
    let ptr = sys::map_upload(fd, size, access);
    if ptr as usize == usize::MAX {
        return Err(OPERATION_FAILED);
    }
    if ptr.is_null() || sys::sync_upload_start(fd, access) != 0 {
        // SAFETY: mmap succeeded; no pointer or CPU lease was published.
        unsafe { sys::unmap_upload(ptr, size) };
        return Err(OPERATION_FAILED);
    }
    Ok(ptr)
}

/// Release the CPU sync bracket with the access used for `upload_map`.
/// Unmapping remains a separate operation.
#[cfg(feature = "driver")]
pub(crate) fn upload_end(fd: RawFd, access: UploadAccess) -> i32 {
    if sys::sync_upload_end(fd, access) == 0 {
        SUCCESS
    } else {
        OPERATION_FAILED
    }
}

/// Unmap exactly the live pointer/size pair returned for this upload lease.
#[cfg(feature = "driver")]
pub(crate) unsafe fn upload_munmap(ptr: *mut core::ffi::c_void, size: u32) -> i32 {
    if unsafe { sys::unmap_upload(ptr, size) } == 0 {
        SUCCESS
    } else {
        OPERATION_FAILED
    }
}

fn duplicate(fd: RawFd) -> Result<OwnedFd, i32> {
    // The helper borrows the source and returns a fresh CLOEXEC fd.
    match sys::dup(fd) {
        new if new >= 0 => Ok(unsafe { OwnedFd::from_raw_fd(new) }),
        -2 => Err(INVALID_PARAMETER),
        _ => Err(OPERATION_FAILED),
    }
}

/// Allocate a system DMA-heap buffer if this backing has no fd.
#[no_mangle]
pub unsafe extern "C" fn cc_surface_alloc(
    target: *mut CcBacking,
    width: c_uint,
    height: c_uint,
) -> i32 {
    // SAFETY: the C caller supplies a valid writable CcBacking.
    if unsafe { (*target).fd >= 0 } {
        return SUCCESS;
    }
    let l = match layout(width, height) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let fd = sys::alloc(l.size);
    if fd < 0 {
        return ALLOCATION_FAILED;
    }
    // SAFETY: successful allocation returns a fresh descriptor.
    unsafe { *target = backing(l, OwnedFd::from_raw_fd(fd)) };
    SUCCESS
}

/// Allocate a VA-owned P2 object with a private lower2 tail after both
/// conventional NV12 planes. An already allocated object is never replaced.
#[no_mangle]
pub unsafe extern "C" fn cc_surface_alloc_vp9_p2(
    target: *mut CcBacking,
    width: c_uint,
    height: c_uint,
    minimum_bytes: c_uint,
) -> i32 {
    unsafe {
        alloc_vp9_p2(
            &mut *target,
            width,
            height,
            minimum_bytes,
            sys::alloc,
            sys::dma_buf_size,
        )
    }
}

// Shared ownership and size checks for heap and mock allocations.
// `alloc` must return a newly owned descriptor on success.
pub(crate) unsafe fn alloc_vp9_p2(
    target: &mut CcBacking,
    width: c_uint,
    height: c_uint,
    minimum_bytes: c_uint,
    alloc: impl FnOnce(u32) -> RawFd,
    actual_size: impl FnOnce(RawFd) -> i64,
) -> i32 {
    if target.fd >= 0 {
        return if target.size >= minimum_bytes {
            SUCCESS
        } else {
            UNSUPPORTED_MEMORY_TYPE
        };
    }
    let mut l = match layout(width, height) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let fd = alloc(l.size.max(minimum_bytes));
    if fd < 0 {
        return ALLOCATION_FAILED;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // DMA-heap rounds to its allocation granularity; report the actual length.
    let actual = actual_size(fd.as_raw_fd());
    if actual < i64::from(l.size.max(minimum_bytes)) || actual > i64::from(i32::MAX) {
        return ALLOCATION_FAILED;
    }
    l.size = actual as u32;
    *target = backing(l, fd);
    SUCCESS
}

unsafe fn plane_matches(layer: *const PrimeLayer, plane: usize, pitch: u32, offset: u32) -> bool {
    // Form pointers directly to the active array entries, not references to
    // the whole arrays: the rest of a client descriptor may be uninitialized.
    unsafe {
        *core::ptr::addr_of!((*layer).object_index)
            .cast::<u32>()
            .add(plane)
            == 0
            && *core::ptr::addr_of!((*layer).pitch).cast::<u32>().add(plane) == pitch
            && *core::ptr::addr_of!((*layer).offset)
                .cast::<u32>()
                .add(plane)
                == offset
    }
}

/// Import exactly one readable/writable, linear DMA-BUF. Never replace an
/// already allocated backing. The caller retains its original descriptor fd.
#[no_mangle]
pub unsafe extern "C" fn cc_surface_import(
    target: *mut CcBacking,
    width: c_uint,
    height: c_uint,
    desc: *const VADRMPRIMESurfaceDescriptor,
) -> i32 {
    if unsafe { (*target).fd >= 0 } {
        return SURFACE_BUSY;
    }
    let l = match layout(width, height) {
        Ok(l) => l,
        Err(e) => return e,
    };
    // SAFETY: libva guarantees the complete PRIME2 descriptor in this ABI.
    // Access only active descriptor members, since C callers need not
    // initialize unused object and plane entries.
    let num_objects = unsafe { core::ptr::addr_of!((*desc).num_objects).read() };
    if num_objects != 1 {
        return UNSUPPORTED_MEMORY_TYPE;
    }
    let object = unsafe {
        core::ptr::addr_of!((*desc).objects)
            .cast::<PrimeObject>()
            .read()
    };
    if object.drm_format_modifier != 0 {
        return UNSUPPORTED_MEMORY_TYPE;
    }
    if unsafe { (*desc).fourcc } != VA_FOURCC_NV12 {
        return UNSUPPORTED_RT_FORMAT;
    }
    if unsafe { (*desc).width } != width
        || unsafe { (*desc).height } != height
        || object.fd < 0
        || object.size < l.size
        || object.size > i32::MAX as u32
    {
        return INVALID_PARAMETER;
    }
    let layers = unsafe { core::ptr::addr_of!((*desc).layers).cast::<PrimeLayer>() };
    let layout_valid = match unsafe { (*desc).num_layers } {
        1 => unsafe {
            (*layers).drm_format == VA_FOURCC_NV12
                && (*layers).num_planes == 2
                && plane_matches(layers, 0, l.pitch, 0)
                && plane_matches(layers, 1, l.pitch, l.uv_offset)
        },
        2 => unsafe {
            let uv = layers.add(1);
            (*layers).drm_format == DRM_FORMAT_R8
                && (*uv).drm_format == DRM_FORMAT_GR88
                && (*layers).num_planes == 1
                && (*uv).num_planes == 1
                && plane_matches(layers, 0, l.pitch, 0)
                && plane_matches(uv, 0, l.pitch, l.uv_offset)
        },
        _ => false,
    };
    if !layout_valid {
        return INVALID_PARAMETER;
    }
    let fd = match duplicate(object.fd) {
        Ok(fd) => fd,
        Err(e) => return e,
    };
    // O_RDWR does not prove a Cedar DMA attachment/mapping is supported.
    let actual = sys::dma_buf_size(fd.as_raw_fd());
    if actual == -1 {
        return UNSUPPORTED_MEMORY_TYPE;
    }
    if actual != object.size as i64 {
        return INVALID_PARAMETER;
    }
    let mut l = l;
    l.size = object.size;
    unsafe { *target = backing(l, fd) };
    SUCCESS
}

/// Close only the fd owned by this backing, then clear the complete object.
#[no_mangle]
pub unsafe extern "C" fn cc_surface_drop(target: *mut CcBacking) {
    let old = unsafe { (*target).fd };
    unsafe {
        *target = CcBacking {
            fd: -1,
            size: 0,
            pitch: 0,
            uv_offset: 0,
            width: 0,
            height: 0,
        };
    }
    if old >= 0 {
        drop(unsafe { OwnedFd::from_raw_fd(old) });
    }
}

#[no_mangle]
pub unsafe extern "C" fn cc_surface_prepare_write(target: *const CcBacking) -> i32 {
    match sys::poll_write(unsafe { (*target).fd }) {
        1 => SUCCESS,
        0 => SURFACE_BUSY,
        _ => OPERATION_FAILED,
    }
}

/// Return a new independent PRIME2 fd in `out`. The caller owns that fd.
#[no_mangle]
pub unsafe extern "C" fn cc_surface_export(
    target: *const CcBacking,
    flags: c_uint,
    out: *mut VADRMPRIMESurfaceDescriptor,
) -> i32 {
    let b = unsafe { &*target };
    let fd = match duplicate(b.fd) {
        Ok(fd) => fd,
        Err(_) => return OPERATION_FAILED,
    };
    let mut d = VADRMPRIMESurfaceDescriptor {
        fourcc: VA_FOURCC_NV12,
        width: b.width,
        height: b.height,
        num_objects: 1,
        ..Default::default()
    };
    d.objects[0] = PrimeObject {
        fd: fd.into_raw_fd(),
        size: b.size,
        drm_format_modifier: 0,
    };
    if flags & VA_EXPORT_SURFACE_SEPARATE_LAYERS != 0 {
        d.num_layers = 2;
        d.layers[0].drm_format = DRM_FORMAT_R8;
        d.layers[0].num_planes = 1;
        d.layers[0].pitch[0] = b.pitch;
        d.layers[1].drm_format = DRM_FORMAT_GR88;
        d.layers[1].num_planes = 1;
        d.layers[1].pitch[0] = b.pitch;
        d.layers[1].offset[0] = b.uv_offset;
    } else {
        d.num_layers = 1;
        d.layers[0].drm_format = VA_FOURCC_NV12;
        d.layers[0].num_planes = 2;
        d.layers[0].pitch[0] = b.pitch;
        d.layers[0].pitch[1] = b.pitch;
        d.layers[0].offset[1] = b.uv_offset;
    }
    unsafe { *out = d };
    SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    #[test]
    fn local_abi_and_layout() {
        assert_eq!(size_of::<CcBacking>(), 24);
        assert_eq!(core::mem::align_of::<CcBacking>(), 4);
        assert_eq!(size_of::<VADRMPRIMESurfaceDescriptor>(), 312);
        assert_eq!(core::mem::align_of::<VADRMPRIMESurfaceDescriptor>(), 8);
        assert_eq!(
            core::mem::offset_of!(VADRMPRIMESurfaceDescriptor, objects),
            16
        );
        assert_eq!(
            core::mem::offset_of!(VADRMPRIMESurfaceDescriptor, num_layers),
            80
        );
        assert_eq!(
            core::mem::offset_of!(VADRMPRIMESurfaceDescriptor, layers),
            84
        );
        assert_eq!(size_of::<PrimeObject>(), 16);
        assert_eq!(size_of::<PrimeLayer>(), 56);
        let l = layout(1920, 1088).unwrap();
        let page = sys::page_size() as u32;
        assert_eq!(
            (l.pitch, l.uv_offset, l.size),
            (1920, 2088960, 3133440u32.div_ceil(page) * page)
        );
        let l = layout(640, 480).unwrap();
        assert_eq!(
            (l.pitch, l.uv_offset, l.size),
            (640, 307200, 460800u32.div_ceil(page) * page)
        );
        assert_eq!(
            layout(u32::MAX - 1, u32::MAX - 1).unwrap_err(),
            INVALID_PARAMETER
        );
        #[cfg(feature = "driver")]
        {
            let b = upload_layout(642, 482).unwrap();
            assert_eq!(b.fd, -1);
            assert_eq!((b.width, b.height), (642, 482));
            assert_eq!((b.pitch, b.uv_offset), (672, 672 * 512));
            assert_eq!(b.size, (672u32 * 512 * 3 / 2).div_ceil(page) * page);
        }
    }

    #[test]
    fn descriptor_rejections_and_export() {
        let mut b = CcBacking {
            fd: -1,
            size: 0,
            pitch: 0,
            uv_offset: 0,
            width: 0,
            height: 0,
        };
        let d = VADRMPRIMESurfaceDescriptor::default();
        assert_eq!(
            unsafe { cc_surface_import(&mut b, 1920, 1088, &d) },
            UNSUPPORTED_MEMORY_TYPE
        );
        let mut out = VADRMPRIMESurfaceDescriptor::default();
        assert_eq!(
            unsafe { cc_surface_export(&b, 4, &mut out) },
            OPERATION_FAILED
        );
        assert_eq!(unsafe { cc_surface_prepare_write(&b) }, SURFACE_BUSY);
        unsafe { cc_surface_drop(&mut b) };
    }

    #[test]
    fn export_and_drop_preserve_independent_fd_ownership() {
        use std::fs::{File, OpenOptions};

        let source = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/null")
            .unwrap();
        let mut b = backing(layout(704, 576).unwrap(), source.into());
        let original_fd = b.fd;
        assert_eq!(unsafe { cc_surface_alloc(&mut b, 0, 0) }, SUCCESS);
        assert_eq!(b.fd, original_fd);
        assert_eq!(unsafe { cc_surface_prepare_write(&b) }, SUCCESS);
        let mut composed = VADRMPRIMESurfaceDescriptor::default();
        let mut separate = VADRMPRIMESurfaceDescriptor::default();
        assert_eq!(unsafe { cc_surface_export(&b, 0, &mut composed) }, SUCCESS);
        assert_eq!(
            unsafe { cc_surface_export(&b, VA_EXPORT_SURFACE_SEPARATE_LAYERS, &mut separate) },
            SUCCESS,
        );
        assert_eq!(composed.num_layers, 1);
        assert_eq!(composed.layers[0].offset[1], b.uv_offset);
        assert_eq!(separate.num_layers, 2);
        assert_eq!(separate.layers[1].offset[0], b.uv_offset);
        let mut empty = CcBacking { fd: -1, ..b };
        assert_eq!(
            unsafe { cc_surface_import(&mut empty, 704, 576, &composed) },
            UNSUPPORTED_MEMORY_TYPE, // /dev/null is not DMA-BUF.
        );
        assert_eq!(empty.fd, -1);
        assert_eq!(
            unsafe { cc_surface_import(&mut b, 704, 576, &composed) },
            SURFACE_BUSY,
        );
        unsafe { cc_surface_drop(&mut b) };
        assert_eq!((b.fd, b.size, b.width), (-1, 0, 0));
        for desc in [composed, separate] {
            assert_ne!(desc.objects[0].fd, original_fd);
            let file = unsafe { File::from_raw_fd(desc.objects[0].fd) };
            assert!(file.metadata().is_ok());
        }
    }
}
