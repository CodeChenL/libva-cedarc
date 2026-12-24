use super::*;
use crate::surface::{
    allocate_upload, upload_end, upload_layout, upload_map, upload_munmap, CcBacking, UploadAccess,
};
use crate::va_caps::{encode_upload_size, encode_upload_supports_uhd};
use std::os::fd::{IntoRawFd, OwnedFd, RawFd};

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum UploadState {
    Native = 0,
    CmaNeedsWrite,
    CmaReady,
}

/// One derived image and its private image buffer. These IDs never occupy the
/// generic Buffer array, whose data/context lifetime belongs to VA parameters.
/// All fields admit the zero representation used by Driver's calloc.
pub(super) struct UploadLease {
    image_id: VAImageID,
    buf_id: VABufferID,
    data_size: u32,
    map: *mut c_void,
    access: UploadAccess,
    sync_open: bool,
    failed_unmap: bool,
    restore_native: bool,
}

pub(super) fn hwupload_enabled() -> bool {
    const ENCODE: u32 = CC_CAP_ENC_H264 | CC_CAP_ENC_HEVC | CC_CAP_ENC_JPEG;
    caps_snapshot() & ENCODE != 0
}

pub(super) fn upload_access(flags: u32) -> Result<UploadAccess, VAStatus> {
    const READ_WRITE: u32 = VA_MAPBUFFER_FLAG_READ | VA_MAPBUFFER_FLAG_WRITE;
    match flags {
        VA_MAPBUFFER_FLAG_DEFAULT | READ_WRITE => Ok(UploadAccess::ReadWrite),
        VA_MAPBUFFER_FLAG_READ => Ok(UploadAccess::Read),
        VA_MAPBUFFER_FLAG_WRITE => Ok(UploadAccess::Write),
        _ => Err(FLAG),
    }
}

pub(super) unsafe fn upload_leased(s: *const Surface) -> bool {
    (*s).upload.image_id != 0
}

pub(super) unsafe fn upload_owned(s: *const Surface) -> bool {
    (*s).upload_state != UploadState::Native
}

/// An encode input is either an externally imported object or a completed
/// upload. A native/system DMA-BUF does not become an input merely by having
/// an fd, and an UploadCma is admitted only after a successful DMA END/unmap.
pub(super) unsafe fn upload_encode_input(s: *const Surface) -> bool {
    if upload_leased(s) || (*s).backing.fd < 0 {
        return false;
    }
    matches!(
        ((*s).imported, (*s).upload_state),
        (true, UploadState::Native) | (false, UploadState::CmaReady)
    )
}

fn image_format() -> VAImageFormat {
    VAImageFormat {
        fourcc: VA_FOURCC_NV12,
        byte_order: VA_LSB_FIRST,
        bits_per_pixel: 12,
        ..unsafe { std::mem::zeroed() }
    }
}

/// Check the target again at map time: a lease excludes normal state changes,
/// but this also keeps all direct state-machine tests and error paths honest.
unsafe fn eligible(s: *const Surface, new_lease: bool) -> VAStatus {
    if (*s).constructing || (new_lease && upload_leased(s)) {
        return BUSY;
    }
    if (*s).legacy_exported || (*s).enc_reconstruction_owner != 0 {
        return BUSY;
    }
    if (*s).imported
        || (*s).vp9_p2_target
        || (*s).hevc_main8_target
        || (*s).hevc_main10_target
        || (*s).legacy_decoded
        || !(*s).frame.picture.is_null()
    {
        return MEMORY;
    }
    if !upload_owned(s) && (*s).backing.fd >= 0 {
        // Native system-heap decode backing cannot be recycled as an input.
        MEMORY
    } else {
        0
    }
}

unsafe fn find_image(d: *mut Driver, id: VAImageID) -> *mut Surface {
    if d.is_null() || id == 0 {
        return null_mut();
    }
    let slots = (&raw mut (*d).surfaces).cast::<Surface>();
    (0..MAX_SURFACES)
        .map(|i| slots.add(i))
        .find(|&s| (*s).id != 0 && (*s).upload.image_id == id)
        .unwrap_or(null_mut())
}

unsafe fn find_image_buffer(d: *mut Driver, id: VABufferID) -> *mut Surface {
    if d.is_null() || id == 0 {
        return null_mut();
    }
    let slots = (&raw mut (*d).surfaces).cast::<Surface>();
    (0..MAX_SURFACES)
        .map(|i| slots.add(i))
        .find(|&s| (*s).id != 0 && (*s).upload.buf_id == id)
        .unwrap_or(null_mut())
}

pub(super) unsafe fn upload_buffer_size(d: *mut Driver, id: VABufferID) -> Option<u32> {
    let s = find_image_buffer(d, id);
    if s.is_null() {
        None
    } else {
        Some((*s).upload.data_size)
    }
}

pub(super) unsafe extern "C" fn query_image_formats(
    _: VADriverContextP,
    formats: *mut VAImageFormat,
    n: *mut i32,
) -> VAStatus {
    if n.is_null() {
        return PARAM;
    }
    if !hwupload_enabled() {
        n.write(0);
        return 0;
    }
    n.write(1);
    if !formats.is_null() {
        formats.write(image_format());
    }
    0
}

unsafe fn derive(
    d: *mut Driver,
    surface: VASurfaceID,
    image: *mut VAImage,
    encode_uhd: bool,
    allocate: impl FnOnce(&CcBacking) -> Result<OwnedFd, VAStatus>,
) -> VAStatus {
    let s = find_surface(d, surface);
    if s.is_null() {
        return SURFACE;
    }
    let status = eligible(s, true);
    if status != 0 {
        return status;
    }
    if !encode_upload_size((*s).width, (*s).height, encode_uhd) {
        return RESOLUTION;
    }
    let (Ok(width), Ok(height)) = (u16::try_from((*s).width), u16::try_from((*s).height)) else {
        return RESOLUTION;
    };
    if !have_ids(d, 2) {
        return LIMIT;
    }
    let restore_native = !upload_owned(s);
    if (*s).backing.fd < 0 {
        let layout = match upload_layout((*s).width, (*s).height) {
            Ok(layout) => layout,
            Err(status) => return status,
        };
        let fd = match allocate(&layout) {
            Ok(fd) => fd,
            Err(status) => return status,
        };
        (*s).backing = cc_backing {
            fd: fd.into_raw_fd(),
            size: layout.size,
            pitch: layout.pitch,
            uv_offset: layout.uv_offset,
            width: layout.width,
            height: layout.height,
        };
        (*s).upload_state = UploadState::CmaNeedsWrite;
    }
    let backing = (*s).backing;
    (*d).last_id += 2;
    let lease = UploadLease {
        image_id: (*d).last_id - 1,
        buf_id: (*d).last_id,
        data_size: backing.size,
        restore_native,
        ..std::mem::zeroed()
    };
    let mut out = VAImage {
        image_id: lease.image_id,
        buf: lease.buf_id,
        format: image_format(),
        width,
        height,
        data_size: backing.size,
        num_planes: 2,
        ..std::mem::zeroed()
    };
    out.pitches[0] = backing.pitch;
    out.pitches[1] = backing.pitch;
    out.offsets[1] = backing.uv_offset;
    (*s).upload = lease;
    image.write(out);
    0
}

pub(super) unsafe extern "C" fn derive_image(
    ctx: VADriverContextP,
    surface: VASurfaceID,
    image: *mut VAImage,
) -> VAStatus {
    if !hwupload_enabled() {
        return UNIMPLEMENTED;
    }
    if image.is_null() {
        return PARAM;
    }
    let _lock = lock();
    let encode_uhd = encode_upload_supports_uhd(caps_snapshot());
    derive(state(ctx), surface, image, encode_uhd, allocate_upload)
}

unsafe fn release_image(d: *mut Driver, id: VAImageID) -> VAStatus {
    let s = find_image(d, id);
    if s.is_null() {
        return IMAGE;
    }
    if !(*s).upload.map.is_null() {
        if !(*s).upload.failed_unmap {
            return BUSY;
        }
        // FFmpeg does not retry a failed unmap before destroying the image.
        // Retry cleanup, but never mark a previously failed write ready.
        let status = unmap(s);
        if !(*s).upload.map.is_null() {
            return status;
        }
    }
    // An unused or read-only probe must not permanently reserve CMA or change
    // a native surface's eligibility for reconstruction or decode.
    if (*s).upload.restore_native {
        cc_surface_drop(&raw mut (*s).backing);
        (*s).upload_state = UploadState::Native;
    }
    (*s).upload = std::mem::zeroed();
    0
}

pub(super) unsafe extern "C" fn destroy_image(ctx: VADriverContextP, id: VAImageID) -> VAStatus {
    if !hwupload_enabled() {
        return UNIMPLEMENTED;
    }
    let _lock = lock();
    release_image(state(ctx), id)
}

unsafe fn map(
    s: *mut Surface,
    out: *mut *mut c_void,
    access: UploadAccess,
    map_backing: impl FnOnce(RawFd, u32, UploadAccess) -> Result<*mut c_void, VAStatus>,
) -> VAStatus {
    if !(*s).upload.map.is_null() {
        return BUSY;
    }
    let status = eligible(s, false);
    if status != 0 {
        return status;
    }
    if (*s).backing.fd < 0 {
        return OPERATION;
    }
    if access.writes() {
        (*s).upload_state = UploadState::CmaNeedsWrite;
    }
    let mapped = match map_backing((*s).backing.fd, (*s).backing.size, access) {
        Ok(map) => map,
        Err(status) => {
            (*s).upload_state = UploadState::CmaNeedsWrite;
            return status;
        }
    };
    (*s).upload.map = mapped;
    (*s).upload.access = access;
    (*s).upload.sync_open = true;
    (*s).upload.failed_unmap = false;
    out.write(mapped);
    0
}

/// Return None for an ordinary parameter/coded buffer ID. Upload mappings use
/// raw field pointers only; no exclusive Surface/Driver borrow crosses mmap or
/// DMA-BUF ioctls, and the generic coded mapping implementation is untouched.
pub(super) unsafe fn upload_map_buffer(
    d: *mut Driver,
    id: VABufferID,
    out: *mut *mut c_void,
    access: UploadAccess,
) -> Option<VAStatus> {
    let s = find_image_buffer(d, id);
    if s.is_null() {
        return None;
    }
    out.write(null_mut());
    Some(map(s, out, access, |fd, size, access| {
        upload_map(fd, size, access)
    }))
}

unsafe fn unmap(s: *mut Surface) -> VAStatus {
    unmap_with(s, upload_end, |p, n| upload_munmap(p, n))
}

unsafe fn unmap_with(
    s: *mut Surface,
    end_sync: impl FnOnce(RawFd, UploadAccess) -> VAStatus,
    release_map: impl FnOnce(*mut c_void, u32) -> VAStatus,
) -> VAStatus {
    if (*s).upload.map.is_null() {
        return BUFFER;
    }
    let end = if (*s).upload.sync_open {
        end_sync((*s).backing.fd, (*s).upload.access)
    } else {
        0
    };
    if end == 0 {
        (*s).upload.sync_open = false;
    }
    // Always attempt to release the CPU mapping, even when END fails.
    let unmapped = release_map((*s).upload.map, (*s).backing.size);
    (*s).upload.failed_unmap |= end != 0 || unmapped != 0;
    if (*s).upload.failed_unmap {
        (*s).upload_state = UploadState::CmaNeedsWrite;
    }
    if unmapped == 0 {
        (*s).upload.map = null_mut();
        (*s).upload.sync_open = false;
        if (*s).upload.failed_unmap {
            // Retire the failed backing before a later write can start; its
            // origin remains upload-only even with no descriptor today.
            cc_surface_drop(&raw mut (*s).backing);
        } else if (*s).upload.access.writes() {
            (*s).upload_state = UploadState::CmaReady;
            (*s).upload.restore_native = false;
        }
    }
    if end != 0 {
        end
    } else {
        unmapped
    }
}

pub(super) unsafe fn upload_unmap_buffer(d: *mut Driver, id: VABufferID) -> Option<VAStatus> {
    let s = find_image_buffer(d, id);
    if s.is_null() {
        None
    } else {
        Some(unmap(s))
    }
}

/// Teardown invalidates client mappings, but still orders DMA END before
/// munmap and before the owned DMA-BUF fd is closed by cc_surface_drop.
pub(super) unsafe fn cleanup_uploads(d: *mut Driver) {
    let slots = (&raw mut (*d).surfaces).cast::<Surface>();
    for i in 0..MAX_SURFACES {
        let s = slots.add(i);
        if !(*s).upload.map.is_null() {
            let _ = unmap(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::os::unix::net::UnixStream;

    // The public context destructor is linked, but this fixture uses no
    // vendor encoder or decoder handles.
    #[export_name = "VideoEncDestroy"]
    extern "C" fn unexpected_encoder_destroy(_: *mut c_void) {
        unreachable!("fixture has no vendor encoder")
    }

    #[export_name = "VideoEncoderFreeVeIommuAddr"]
    extern "C" fn unexpected_encoder_free_iova(_: *mut c_void, _: *mut c_void) {
        unreachable!("fixture has no vendor encoder mapping")
    }

    #[export_name = "DestroyVideoDecoder"]
    extern "C" fn unexpected_decoder_destroy(_: *mut c_void) {
        unreachable!("fixture has no vendor decoder")
    }

    #[export_name = "ReturnPicture"]
    extern "C" fn unexpected_return_picture(_: *mut c_void, _: *mut c_void) -> i32 {
        unreachable!("fixture has no vendor picture")
    }

    #[test]
    fn destroy_encode_context_releases_reconstruction_for_upload() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let mut va: VADriverContext = std::mem::zeroed();
            va.pDriverData = d.cast();
            let context = 3;
            (*d).context = context;
            (*d).last_id = context;
            (*d).profile = VAProfileH264High;
            assert_eq!(
                cc_va_enc_create(
                    &raw mut (*d).enc,
                    VAProfileH264High,
                    VAEntrypointEncSlice,
                    VA_RC_CBR,
                    0,
                    320,
                    256,
                ),
                0
            );
            let recon = (&raw mut (*d).surfaces).cast::<Surface>();
            let unrelated = recon.add(1);
            ((*recon).id, (*recon).width, (*recon).height) = (1, 320, 256);
            (*recon).bound = true;
            (*recon).backing.fd = -1;
            // Model the logical ownership set after packet validation/publication.
            (*recon).enc_reconstruction_owner = context;
            (*unrelated).id = 2;
            (*unrelated).backing.fd = -1;
            (*unrelated).enc_reconstruction_owner = context + 1;

            let mut image: VAImage = std::mem::zeroed();
            assert_eq!(
                derive(d, 1, &mut image, false, |_| panic!("live recon must not allocate")),
                BUSY
            );
            assert_eq!(destroy_context(&mut va, context + 1), CONTEXT);
            assert_eq!((*recon).enc_reconstruction_owner, context);
            assert_eq!(destroy_context(&mut va, context), 0);
            assert_eq!((*unrelated).enc_reconstruction_owner, context + 1);
            assert_eq!(
                ((*recon).id, (*recon).backing.fd, (*recon).token),
                (1, -1, 0)
            );
            assert!(!(*recon).bound);
            assert!(!upload_encode_input(recon));

            let (fd, _peer) = UnixStream::pair().unwrap();
            assert_eq!(derive(d, 1, &mut image, false, |_| Ok(fd.into())), 0);
            assert_eq!((image.width, image.height), (320, 256));
            assert!(!upload_encode_input(recon)); // No pixel write has happened.
            assert_eq!(release_image(d, image.image_id), 0);
            assert_eq!((*recon).backing.fd, -1);
            free(d.cast());
        }
    }

    #[test]
    fn derive_requires_backing_and_returns_unused_probe() {
        fn unexpected_alloc(_: &CcBacking) -> Result<OwnedFd, VAStatus> {
            panic!("unexpected allocation")
        }
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            (*d).last_id = 1;
            (*s).id = 1;
            (*s).width = 320;
            (*s).height = 248;
            (*s).backing.fd = -1;
            let mut image: VAImage = std::mem::zeroed();
            assert_eq!(derive(d, 1, &mut image, false, |_| Err(ALLOC)), ALLOC);
            assert_eq!(((*d).last_id, image.image_id), (1, 0));
            assert_eq!((*s).backing.fd, -1);
            assert!(!upload_leased(s));
            assert!(!upload_owned(s));
            let (fd, _peer) = UnixStream::pair().unwrap();
            assert_eq!(derive(d, 1, &mut image, false, |_| Ok(fd.into())), 0);
            assert_eq!((image.image_id, image.buf), (2, 3));
            assert_eq!((image.width, image.height), (320, 248));
            assert_eq!(image.format.fourcc, VA_FOURCC_NV12);
            assert_eq!(image.format.byte_order, VA_LSB_FIRST);
            assert_eq!(image.pitches, [320, 320, 0]);
            assert_eq!(image.offsets, [0, 320 * 256, 0]);
            assert_eq!(upload_buffer_size(d, image.buf), Some(image.data_size));
            assert!((*s).backing.fd >= 0);
            assert!(!upload_encode_input(s));
            assert_eq!(derive(d, 1, &mut image, false, unexpected_alloc), BUSY);
            assert_eq!(release_image(d, image.image_id), 0);
            assert_eq!((*s).backing.fd, -1);
            assert!(!upload_owned(s));
            assert!(!upload_leased(s));
            assert!(find_image_buffer(d, image.buf).is_null());
            assert_eq!(release_image(d, image.image_id), IMAGE);
            ((*s).width, (*s).height) = (3840, 2160);
            assert_eq!(
                derive(d, 1, &mut image, false, unexpected_alloc),
                RESOLUTION
            );
            assert_eq!((*d).last_id, 3);
            assert!(!upload_leased(s));
            let (fd, _peer) = UnixStream::pair().unwrap();
            assert_eq!(derive(d, 1, &mut image, true, |_| Ok(fd.into())), 0);
            assert_eq!((image.width, image.height), (3840, 2160));
            assert_eq!(image.pitches, [3840, 3840, 0]);
            assert_eq!(image.offsets, [0, 3840 * 2176, 0]);
            assert_eq!(release_image(d, image.image_id), 0);
            ((*s).width, (*s).height) = (320, 248);
            (*d).last_id = VA_INVALID_ID - 2;
            assert_eq!(derive(d, 1, &mut image, false, unexpected_alloc), LIMIT);
            assert!(!upload_leased(s));
            (*s).legacy_decoded = true;
            assert_eq!(derive(d, 1, &mut image, false, unexpected_alloc), MEMORY);
            free(d.cast());
        }
    }

    #[test]
    fn unmap_requires_end_and_release_before_encode() {
        let rw = VA_MAPBUFFER_FLAG_READ | VA_MAPBUFFER_FLAG_WRITE;
        assert!(matches!(upload_access(rw), Ok(UploadAccess::ReadWrite)));
        assert!(matches!(
            upload_access(VA_MAPBUFFER_FLAG_DEFAULT),
            Ok(UploadAccess::ReadWrite)
        ));
        assert!(matches!(upload_access(rw | 4), Err(FLAG)));
        let read = upload_access(VA_MAPBUFFER_FLAG_READ).ok().unwrap();
        let write = upload_access(VA_MAPBUFFER_FLAG_WRITE).ok().unwrap();
        unsafe {
            let mut surface: Surface = std::mem::zeroed();
            let s = &raw mut surface;
            let (fd, _peer) = UnixStream::pair().unwrap();
            let fd = fd.into_raw_fd();
            let mut byte = 0u8;
            let ptr = (&raw mut byte).cast::<c_void>();
            let mut out = null_mut();
            (*s).backing.fd = fd;
            (*s).backing.size = 4096;
            assert!(!upload_encode_input(s)); // ordinary fd-backed surface
            (*s).upload = UploadLease {
                image_id: 2,
                buf_id: 3,
                restore_native: true,
                ..std::mem::zeroed()
            };
            (*s).upload_state = UploadState::CmaNeedsWrite;
            let map_read = |f, n, access| {
                assert_eq!((f, n), (fd, 4096));
                assert!(matches!(access, UploadAccess::Read));
                Ok(ptr)
            };
            let end_read = |f, access| {
                assert_eq!(f, fd);
                assert!(matches!(access, UploadAccess::Read));
                0
            };
            assert_eq!(map(s, &mut out, read, map_read), 0);
            assert_eq!(out, ptr);
            assert_eq!(unmap_with(s, end_read, |_, _| 0), 0);
            assert!((*s).upload.restore_native);
            assert!(matches!((*s).upload_state, UploadState::CmaNeedsWrite));

            let map_write = |f, n, access| {
                assert_eq!((f, n), (fd, 4096));
                assert!(matches!(access, UploadAccess::Write));
                Ok(ptr)
            };
            assert_eq!(map(s, &mut out, write, map_write), 0);
            let sequence = Cell::new(0);
            assert_eq!(
                unmap_with(
                    s,
                    |f, access| {
                        assert_eq!(f, fd);
                        assert!(matches!(access, UploadAccess::Write));
                        sequence.set(1);
                        0
                    },
                    |p, n| {
                        assert_eq!((p, n, sequence.get()), (ptr, 4096, 1));
                        0
                    },
                ),
                0
            );
            assert!(!(*s).upload.restore_native);
            assert_eq!(map(s, &mut out, read, map_read), 0);
            assert_eq!(unmap_with(s, end_read, |_, _| 0), 0);
            assert!(!upload_encode_input(s)); // live image still excludes Begin
            (*s).upload.image_id = 0;
            assert!(upload_encode_input(s));
            assert_eq!((*s).backing.fd, fd);
            (*s).upload.image_id = 2;
            assert_eq!(map(s, &mut out, read, map_read), 0);
            assert_eq!(unmap_with(s, end_read, |_, _| OPERATION), OPERATION);
            assert_eq!((*s).upload.map, ptr);
            assert_eq!(unmap_with(s, |_, _| panic!("END already ran"), |_, _| 0), 0);
            (*s).upload.image_id = 0;
            assert!(!upload_encode_input(s));
            assert!(upload_owned(s));
            assert_eq!((*s).backing.fd, -1);

            let (fd, _peer) = UnixStream::pair().unwrap();
            (*s).backing.fd = fd.into_raw_fd();
            (*s).backing.size = 4096;
            (*s).upload.image_id = 2;
            (*s).upload.map = ptr;
            (*s).upload.sync_open = true;
            (*s).upload.failed_unmap = false;
            assert_eq!(
                unmap_with(
                    s,
                    |_, _| OPERATION,
                    |p, n| {
                        assert_eq!((p, n), (ptr, 4096));
                        0
                    }
                ),
                OPERATION
            );
            (*s).upload.image_id = 0;
            assert!(!upload_encode_input(s));
            assert!(upload_owned(s));
            assert_eq!((*s).backing.fd, -1);
        }
    }
}
