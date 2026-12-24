use super::*;
use crate::cedar_decoder_abi::{CC_VP9_P2_LOWER_OFFSET, CC_VP9_P2_ROWS, CC_VP9_P2_UV};
use crate::encode_config::{ENC_UHD, ENC_UHD_PITCH, ENC_UHD_SIZE, ENC_UHD_UV_OFFSET};
use crate::cedar_decoder_abi::{fstat, stat};
use crate::surface::{
    allocate_upload, upload_end, upload_layout, upload_map, upload_munmap, upload_sync_start,
    CcBacking, UploadAccess,
};
use crate::va_caps::{encode_upload_size, encode_upload_supports_uhd};
use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd, RawFd};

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
    read_only: bool,
    handle_fd: RawFd,
    handle_acquired: bool,
}

// The gate pins the display through detached work. A healthy active lease
// pins the fd and VMA. Only integer keys and values leave the public lock.
static UNMAP_GATE: Mutex<()> = Mutex::new(());
static UNMAP_TICKETS: Mutex<Vec<UnmapTicket>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct UnmapTicket {
    display: usize,
    image: VAImageID,
    buffer: VABufferID,
    surface: VASurfaceID,
    fd: RawFd,
    address: usize,
    size: u32,
    access: UploadAccess,
}

pub(super) fn lock_upload_unmap() -> MutexGuard<'static, ()> {
    UNMAP_GATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn unmap_tickets() -> MutexGuard<'static, Vec<UnmapTicket>> {
    UNMAP_TICKETS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn take_upload_unmap(display: usize, buffer: VABufferID) -> Option<UnmapTicket> {
    let mut tickets = unmap_tickets();
    let i = tickets.iter().position(|t| t.display == display && t.buffer == buffer)?;
    Some(tickets.swap_remove(i))
}

pub(super) fn clear_upload_unmaps(display: usize) {
    let mut tickets = unmap_tickets();
    tickets.retain(|ticket| ticket.display != display);
    // libva can unload the driver after terminate. Rust statics have no Drop.
    if tickets.is_empty() {
        *tickets = Vec::new();
    }
}

pub(super) unsafe fn overlap_owned_upload(d: *const Driver, s: *const Surface) -> bool {
    (*d).profile == VAProfileH264High && reusable_owned_upload(d, s)
}

pub(super) unsafe fn reusable_owned_upload(d: *const Driver, s: *const Surface) -> bool {
    !(*d).enc.is_null()
        && !(*s).imported
        && !(*s).image_owned
        && upload_owned(s)
        && matches!(
            ((*d).profile, ((*d).width, (*d).height), ((*s).width, (*s).height)),
            (VAProfileH264High, ENC_UHD, ENC_UHD)
                | (VAProfileH264High | VAProfileHEVCMain, (1920, 1088), (1920, 1080))
        )
}

unsafe fn unmap_ticket(display: usize, s: *const Surface) -> Option<UnmapTicket> {
    let b = (*s).backing;
    let u = &(*s).upload;
    if !u.sync_open || u.map.is_null() || u.failed_unmap || u.read_only
        || u.access != UploadAccess::Write || (*s).upload_state != UploadState::CmaNeedsWrite
        || (*s).imported || (*s).legacy_exported || b.fd < 0
        || (*s).image_owned
        || !matches!(((*s).width, (*s).height), ENC_UHD | (1920, 1080))
        || !upload_layout((*s).width, (*s).height).is_ok_and(|l| {
            (b.width, b.height, b.pitch, b.uv_offset, b.size, u.data_size)
                == (l.width, l.height, l.pitch, l.uv_offset, l.size, l.size)
        })
    {
        return None;
    }
    Some(UnmapTicket {
        display, image: u.image_id, buffer: u.buf_id, surface: (*s).id,
        fd: b.fd, address: u.map as usize, size: u.data_size, access: u.access,
    })
}

unsafe fn publish_upload_unmap(display: usize, d: *const Driver, s: *const Surface) {
    if overlap_owned_upload(d, s) {
        if let Some(ticket) = unmap_ticket(display, s) {
            unmap_tickets().push(ticket);
        }
    }
}

impl UnmapTicket {
    pub(super) fn run(
        self,
        end_sync: impl FnOnce(RawFd, UploadAccess) -> VAStatus,
        release_map: impl FnOnce(*mut c_void, u32) -> VAStatus,
    ) -> (VAStatus, VAStatus) {
        let end = {
            let _io = crate::cedar_encoder::lock_upload_iova_io();
            end_sync(self.fd, self.access)
        };
        let unmapped = release_map(self.address as *mut c_void, self.size);
        (end, unmapped)
    }

    pub(super) unsafe fn commit(self, d: *mut Driver, end: VAStatus, unmapped: VAStatus) -> VAStatus {
        let s = find_image_buffer(d, self.buffer);
        if s.is_null() || unmap_ticket(self.display, s) != Some(self) {
            return OPERATION;
        }
        unmap_with(d, s, |_, _| end, |_, _| unmapped)
    }
}

fn hwupload_enabled(caps: u32) -> bool {
    const ENCODE: u32 = CC_CAP_ENC_H264 | CC_CAP_ENC_HEVC | CC_CAP_ENC_JPEG;
    caps & ENCODE != 0
}

fn image_formats_enabled(caps: u32) -> bool {
    const DECODE: u32 = CC_CAP_H264_MAIN_BUILD
        | CC_CAP_JPEG
        | CC_CAP_VP8
        | CC_CAP_VP9
        | CC_CAP_HEVC
        | CC_CAP_HEVC_MAIN10
        | CC_CAP_VP9_P2
        | CC_CAP_MPEG2
        | CC_CAP_MPEG4
        | CC_CAP_MPEG4_ASP;
    hwupload_enabled(caps) || caps & DECODE != 0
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

pub(super) unsafe fn upload_io_busy(s: *const Surface) -> bool {
    (*s).upload.sync_open
        || !(*s).upload.map.is_null()
        || (*s).upload.handle_acquired
}

pub(super) unsafe fn upload_owned(s: *const Surface) -> bool {
    (*s).upload_state != UploadState::Native
}

pub(super) unsafe fn retire_upload_mapping(d: *mut Driver, s: *const Surface) {
    if !d.is_null()
        && !(*d).encoder.is_null()
        && !(*s).image_owned
        && (*s).backing.fd >= 0
    {
        crate::cedar_encoder::retire_surface_input((*d).encoder.cast(), (*s).backing.fd);
    }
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

unsafe fn acquire_buffer_handle_with(
    d: *mut Driver,
    id: VABufferID,
    info: *mut VABufferInfo,
    allow_imported: bool,
    duplicate: impl FnOnce(RawFd) -> Result<OwnedFd, i32>,
) -> VAStatus {
    if info.is_null() {
        return PARAM;
    }
    let b = &mut *info;
    if b.handle != 0
        || b.type_ != 0
        || b.mem_size != 0
        || b.va_reserved.iter().any(|&value| value != 0)
    {
        return PARAM;
    }
    // The input is a set of acceptable types. Return only the selected type.
    if b.mem_type != 0 && b.mem_type & VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME == 0 {
        return MEMORY;
    }
    let s = find_image_buffer(d, id);
    if s.is_null() {
        return BUFFER;
    }
    let u = &mut (*s).upload;
    if !allow_imported
        || (*s).image_owned
        || (*s).imported
        || (*s).surface_locked
        || u.read_only
        || u.handle_acquired
        || u.sync_open
        || !u.map.is_null()
        || (*s).upload_state != UploadState::CmaReady
    {
        return if (*s).surface_locked
            || u.handle_acquired
            || u.sync_open
            || !u.map.is_null()
        {
            BUSY
        } else {
            MEMORY
        };
    }
    let backing = (*s).backing;
    if backing.fd < 0
        || ((*s).width, (*s).height) != ENC_UHD
        || ((backing.width, backing.height), backing.pitch, backing.uv_offset, backing.size, u.data_size)
            != (ENC_UHD, ENC_UHD_PITCH, ENC_UHD_UV_OFFSET, ENC_UHD_SIZE, ENC_UHD_SIZE)
    {
        return MEMORY;
    }
    let fd = match duplicate(backing.fd) {
        Ok(fd) => fd,
        Err(status) => return status,
    };
    u.handle_fd = fd.into_raw_fd();
    u.handle_acquired = true;
    b.handle = u.handle_fd as usize;
    b.type_ = VAImageBufferType;
    b.mem_type = VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME;
    b.mem_size = u.data_size as usize;
    0
}

pub(super) unsafe extern "C" fn acquire_buffer_handle(
    ctx: VADriverContextP,
    id: VABufferID,
    info: *mut VABufferInfo,
) -> VAStatus {
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    acquire_buffer_handle_with(
        d,
        id,
        info,
        uhd_import_enabled(),
        crate::surface::duplicate_upload_fd,
    )
}

unsafe fn release_buffer_handle_locked(d: *mut Driver, id: VABufferID) -> VAStatus {
    let s = find_image_buffer(d, id);
    if s.is_null() || !(*s).upload.handle_acquired {
        return BUFFER;
    }
    close_acquired_handle(s);
    0
}

pub(super) unsafe fn close_acquired_handle(s: *mut Surface) {
    if !s.is_null() && (*s).upload.handle_acquired {
        let fd = (*s).upload.handle_fd;
        (*s).upload.handle_fd = 0;
        (*s).upload.handle_acquired = false;
        drop(OwnedFd::from_raw_fd(fd));
    }
}

pub(super) unsafe extern "C" fn release_buffer_handle(
    ctx: VADriverContextP,
    id: VABufferID,
) -> VAStatus {
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    release_buffer_handle_locked(d, id)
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
    let caps = caps_snapshot();
    if !image_formats_enabled(caps) {
        n.write(0);
        return 0;
    }
    // libva sizes the list via vaMaxNumImageFormats. num_formats is output-only.
    n.write(1);
    if !formats.is_null() {
        formats.write(image_format());
    }
    0
}

/// EndPicture publishes successful native stream output in this very backing.
/// The existing image lease keeps BeginPicture and surface destruction out.
unsafe fn decoded_image_size(s: *const Surface, profile: VAProfile) -> Result<u32, VAStatus> {
    if (*s).constructing || upload_leased(s) || (*s).enc_reconstruction_owner != 0 {
        return Err(BUSY);
    }
    let vp9_p2 = profile == VAProfileVP9Profile2;
    let hevc_main8 = profile == VAProfileHEVCMain;
    let hevc_main10 = profile == VAProfileHEVCMain10;
    if (*s).token <= 0 || (*s).result != 0 || (vp9_p2 && (*s).vp9_generation <= 0) {
        return Err(DECODE);
    }
    let b = (*s).backing;
    if upload_owned(s)
        || (*s).imported
        || (*s).legacy_decoded
        || (*s).legacy_exported
        || !(*s).frame.picture.is_null()
        || (*s).vp9_p2_target != vp9_p2
        || (*s).hevc_main8_target != hevc_main8
        || (*s).hevc_main10_target != hevc_main10
        || b.fd < 0
        || (hevc_main8 && !hevc_main8_surface(s))
    {
        return Err(MEMORY);
    }
    let (w, h, pitch, uv) = (b.width, b.height, b.pitch, b.uv_offset);
    let size = if vp9_p2 || hevc_main10 {
        // mmap rounds up to a page. Expose the high-eight-bit planes only
        // when the lower-two-bit tail starts on a runtime page boundary.
        let page = cedar_abi::sysconf(cedar_abi::_SC_PAGESIZE as _);
        if w != CC_VP9_P2_WIDTH
            || !matches!(h, CC_VP9_P2_HEIGHT | CC_VP9_P2_ROWS)
            || pitch != CC_VP9_P2_WIDTH
            || uv != CC_VP9_P2_UV
            || b.size < CC_VP9_P2_RESERVE
            || page <= 0
            || i64::from(CC_VP9_P2_LOWER_OFFSET) % page as i64 != 0
        {
            return Err(MEMORY);
        }
        CC_VP9_P2_LOWER_OFFSET
    } else {
        b.size
    };
    if (w, h) != ((*s).width, (*s).height)
        || w == 0
        || h == 0
        || (w | h) & 1 != 0
        || pitch < w
        || u64::from(pitch) * u64::from(h) > u64::from(uv)
        || u64::from(uv) + u64::from(pitch) * u64::from(h / 2) > u64::from(size)
    {
        return Err(MEMORY);
    }
    Ok(size)
}

unsafe fn derive(
    d: *mut Driver,
    surface: VASurfaceID,
    image: *mut VAImage,
    encode_uhd: Option<bool>,
    allocate: impl FnOnce(&CcBacking) -> Result<OwnedFd, VAStatus>,
) -> VAStatus {
    let s = find_surface(d, surface);
    if s.is_null() || (*s).image_owned {
        return SURFACE;
    }
    if (*s).async_copying || super::submit::vpp_owns_surface(d, s) {
        return BUSY;
    }
    let imported_image = (*s).imported;
    let mpeg4_readback = matches!(
        ((*d).profile, ((*d).width, (*d).height)),
        (
            VAProfileMPEG4Simple,
            crate::mpeg4_geometry::HD | crate::mpeg4_geometry::SD
        ) | (VAProfileMPEG4AdvancedSimple, crate::mpeg4_geometry::HD)
    );
    let decoded_read_only = (*s).bound
        && !(*d).decoder.is_null()
        && (mpeg4_readback
            || matches!(
                (*d).profile,
                VAProfileH264High
                    | VAProfileH264Main
                    | VAProfileH264Baseline
                    | VAProfileH264ConstrainedBaseline
                    | VAProfileJPEGBaseline
                    | VAProfileVP8Version0_3
                    | VAProfileVP9Profile0
                    | VAProfileMPEG2Simple
                    | VAProfileHEVCMain
                    | VAProfileHEVCMain10
                    | VAProfileVP9Profile2
            ));
    let imported_image_size = if imported_image {
        if decoded_read_only {
            return MEMORY;
        }
        if (*s).constructing
            || upload_leased(s)
            || upload_io_busy(s)
            || (*s).surface_locked
            || (*s).enc_reconstruction_owner != 0
            || (*d).encoder_in_flight
        {
            return BUSY;
        }
        if upload_owned(s)
            || (*s).legacy_decoded
            || (*s).legacy_exported
            || !(*s).frame.picture.is_null()
            || !super::g2d::valid_nv12_backing(&(*s).backing)
        {
            return MEMORY;
        }
        Some((*s).backing.size)
    } else {
        None
    };
    let read_only = decoded_read_only;
    let read_size = if imported_image_size.is_some() {
        imported_image_size
    } else if read_only {
        match decoded_image_size(s, (*d).profile) {
            Ok(size) => Some(size),
            Err(status) => return status,
        }
    } else if let Some(uhd) = encode_uhd {
        let status = eligible(s, true);
        if status != 0 {
            return status;
        }
        if !encode_upload_size((*s).width, (*s).height, uhd) {
            return RESOLUTION;
        }
        None
    } else {
        return UNIMPLEMENTED;
    };
    let (w, h) = (*s).visible_size();
    let (Ok(width), Ok(height)) = (u16::try_from(w), u16::try_from(h)) else {
        return RESOLUTION;
    };
    if !have_ids(d, 2) {
        return LIMIT;
    }
    let restore_native = !read_only && !imported_image && !upload_owned(s);
    if !read_only && (*s).backing.fd < 0 {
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
    let data_size = read_size.unwrap_or(backing.size);
    (*d).last_id += 2;
    let lease = UploadLease {
        image_id: (*d).last_id - 1,
        buf_id: (*d).last_id,
        data_size,
        restore_native,
        read_only,
        ..std::mem::zeroed()
    };
    let mut out = VAImage {
        image_id: lease.image_id,
        buf: lease.buf_id,
        format: image_format(),
        width,
        height,
        data_size,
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

/// VE2 normally uses system-heap DMA-BUFs with an IOMMU. The CMA fallback
/// needs one contiguous allocation, which can fail even with enough free
/// pages. Let the encoder and uploader release leases between attempts.
/// Limit retries because each allocation can itself block on compaction.
/// Non-UHD uploads retry once. UHD uploads have a separate budget for
/// the larger backing and longer wait between attempts.
const UPLOAD_ALLOC_ATTEMPTS: u32 = 2;
const UPLOAD_UHD_ALLOC_ATTEMPTS: u32 = 6;
const UPLOAD_ALLOC_WAIT_NS: u64 = 12_000_000;
const UPLOAD_ALLOC_SLEEP_MS: u64 = 4;
const UPLOAD_UHD_ALLOC_SLEEP_MS: u64 = 20;

/// `derive` leaves the driver, the surface and the output image untouched when
/// the allocation fails, so a retry re-runs the same eligibility checks.
unsafe fn derive_retry(
    ctx: VADriverContextP,
    surface: VASurfaceID,
    image: *mut VAImage,
    encode_uhd: Option<bool>,
    mut allocate: impl FnMut(&CcBacking) -> Result<OwnedFd, VAStatus>,
    attempts: u32,
    mut pause: impl FnMut(MutexGuard<'static, ()>) -> MutexGuard<'static, ()>,
    mut guard: MutexGuard<'static, ()>,
) -> VAStatus {
    let mut attempt = 1;
    loop {
        let d = state(ctx);
        if d.is_null() {
            return DISPLAY;
        }
        let status = derive(d, surface, image, encode_uhd, &mut allocate);
        if status != ALLOC || attempt >= attempts {
            return status;
        }
        attempt += 1;
        guard = pause(guard);
    }
}

pub(super) unsafe extern "C" fn derive_image(
    ctx: VADriverContextP,
    surface: VASurfaceID,
    image: *mut VAImage,
) -> VAStatus {
    if image.is_null() {
        return PARAM;
    }
    let mut guard = lock_surface_idle(ctx, surface);
    let mut d = state(ctx);
    if !d.is_null() {
        let s = find_surface(d, surface);
        if !s.is_null() && (*s).imported && (*d).encoder_in_flight {
            guard = wait_encoder_idle(ctx, guard);
            d = state(ctx);
        }
    }
    let caps = caps_snapshot();
    let encode_uhd = hwupload_enabled(caps).then(|| encode_upload_supports_uhd(caps));
    let uhd = encode_uhd == Some(true)
        && !d.is_null()
        && ((*d).width, (*d).height) == ENC_UHD;
    derive_retry(
        ctx,
        surface,
        image,
        encode_uhd,
        allocate_upload,
        if uhd {
            UPLOAD_UHD_ALLOC_ATTEMPTS
        } else {
            UPLOAD_ALLOC_ATTEMPTS
        },
        |guard| {
            // Waiting with the lock released lets the encoder finish the
            // in-flight frame and the client return an upload lease, which
            // frees and coalesces CMA before the next attempt.
            let guard = wait_for_work(guard, UPLOAD_ALLOC_WAIT_NS, || encoder_pending(ctx));
            drop(guard);
            std::thread::sleep(std::time::Duration::from_millis(if uhd {
                UPLOAD_UHD_ALLOC_SLEEP_MS
            } else {
                UPLOAD_ALLOC_SLEEP_MS
            }));
            lock()
        },
        guard,
    )
}

unsafe fn lock_surface_finish(
    ctx: VADriverContextP,
    surface: VASurfaceID,
    image: VAImage,
    fourcc: *mut u32,
    luma_stride: *mut u32,
    chroma_u_stride: *mut u32,
    chroma_v_stride: *mut u32,
    luma_offset: *mut u32,
    chroma_u_offset: *mut u32,
    chroma_v_offset: *mut u32,
    buffer_name: *mut u32,
    buffer: *mut *mut c_void,
) -> VAStatus {
    let read_only = {
        let _lock = lock();
        let d = state(ctx);
        let s = find_surface(d, surface);
        if s.is_null() {
            return SURFACE;
        }
        if (*s).surface_locked
            || (*s).upload.image_id != image.image_id
            || (*s).upload.buf_id != image.buf
        {
            return BUSY;
        }
        (*s).upload.read_only
    };

    let mut mapped = null_mut();
    if !buffer.is_null() {
        let flags = if read_only {
            VA_MAPBUFFER_FLAG_READ
        } else {
            VA_MAPBUFFER_FLAG_DEFAULT
        };
        let status = super::objects::map_buffer2(ctx, image.buf, &mut mapped, flags);
        if status != 0 {
            let _ = destroy_image(ctx, image.image_id);
            return status;
        }
    }

    let mark = {
        let _lock = lock();
        let d = state(ctx);
        let s = find_surface(d, surface);
        if s.is_null() {
            SURFACE
        } else if (*s).surface_locked
            || (*s).upload.image_id != image.image_id
            || (*s).upload.buf_id != image.buf
        {
            BUSY
        } else {
            (*s).surface_locked = true;
            0
        }
    };
    if mark != 0 {
        if !mapped.is_null() {
            let _ = super::objects::unmap_buffer(ctx, image.buf);
        }
        let _ = destroy_image(ctx, image.image_id);
        return mark;
    }

    fourcc.write(image.format.fourcc);
    luma_stride.write(image.pitches[0]);
    chroma_u_stride.write(image.pitches[1]);
    chroma_v_stride.write(image.pitches[2]);
    luma_offset.write(image.offsets[0]);
    chroma_u_offset.write(image.offsets[1]);
    chroma_v_offset.write(image.offsets[2]);
    if !buffer_name.is_null() {
        buffer_name.write(image.buf);
    }
    if !buffer.is_null() {
        buffer.write(mapped);
    }
    0
}

pub(super) unsafe extern "C" fn lock_surface(
    ctx: VADriverContextP,
    surface: VASurfaceID,
    fourcc: *mut u32,
    luma_stride: *mut u32,
    chroma_u_stride: *mut u32,
    chroma_v_stride: *mut u32,
    luma_offset: *mut u32,
    chroma_u_offset: *mut u32,
    chroma_v_offset: *mut u32,
    buffer_name: *mut u32,
    buffer: *mut *mut c_void,
) -> VAStatus {
    if ctx.is_null() {
        return DISPLAY;
    }
    if [
        fourcc,
        luma_stride,
        chroma_u_stride,
        chroma_v_stride,
        luma_offset,
        chroma_u_offset,
        chroma_v_offset,
    ]
    .iter()
    .any(|ptr| ptr.is_null())
    {
        return PARAM;
    }
    let mut image: VAImage = std::mem::zeroed();
    let status = derive_image(ctx, surface, &mut image);
    if status != 0 {
        return status;
    }
    lock_surface_finish(
        ctx,
        surface,
        image,
        fourcc,
        luma_stride,
        chroma_u_stride,
        chroma_v_stride,
        luma_offset,
        chroma_u_offset,
        chroma_v_offset,
        buffer_name,
        buffer,
    )
}

pub(super) unsafe extern "C" fn unlock_surface(
    ctx: VADriverContextP,
    surface: VASurfaceID,
) -> VAStatus {
    if ctx.is_null() {
        return DISPLAY;
    }
    let (image, buffer, mapped) = {
        let _lock = lock();
        let d = state(ctx);
        let s = find_surface(d, surface);
        if s.is_null() {
            return SURFACE;
        }
        if !(*s).surface_locked || (*s).upload.image_id == 0 {
            return PARAM;
        }
        (
            (*s).upload.image_id,
            (*s).upload.buf_id,
            (*s).upload.sync_open || !(*s).upload.map.is_null(),
        )
    };
    if mapped {
        let status = super::objects::unmap_buffer(ctx, buffer);
        if status != 0 {
            return status;
        }
    }
    let _lock = lock();
    let d = state(ctx);
    let s = find_surface(d, surface);
    if s.is_null() {
        return SURFACE;
    }
    if !(*s).surface_locked || (*s).upload.image_id != image {
        return OPERATION;
    }
    let status = release_image(d, image);
    if status == 0 && (*s).id == surface {
        (*s).surface_locked = false;
    }
    status
}

unsafe fn release_image(d: *mut Driver, id: VAImageID) -> VAStatus {
    let s = find_image(d, id);
    if s.is_null() {
        return IMAGE;
    }
    if (*s).upload.handle_acquired {
        return BUSY;
    }
    if (*s).upload.sync_open || !(*s).upload.map.is_null() {
        if !(*s).upload.failed_unmap {
            return BUSY;
        }
        // Clients can destroy the image without retrying a failed unmap.
        // Retry cleanup, without marking a previously failed write ready.
        let status = unmap(d, s);
        if (*s).upload.sync_open || !(*s).upload.map.is_null() {
            return status;
        }
    }
    let recycle_image = (*s).image_owned && !(*s).upload.failed_unmap;
    // An unused or read-only probe must not permanently reserve CMA or change
    // a native surface's eligibility for reconstruction or decode.
    if (*s).upload.restore_native {
        retire_upload_mapping(d, s);
        cc_surface_drop(&raw mut (*s).backing);
        (*s).upload_state = UploadState::Native;
    }
    (*s).upload = std::mem::zeroed();
    if (*s).image_owned {
        if recycle_image {
            let backing = (*s).backing;
            (*s).backing.fd = -1;
            cache_image_backing(d, backing);
        } else {
            cc_surface_drop(&raw mut (*s).backing);
        }
        s.write(std::mem::zeroed());
    }
    0
}

unsafe fn take_image_backing(d: *mut Driver, layout: &CcBacking) -> Option<cc_backing> {
    let cached = (*d).image_cache;
    if cached.size == 0 {
        return None;
    }
    (*d).image_cache = std::mem::zeroed();
    if cached.fd >= 0
        && (cached.size, cached.pitch, cached.uv_offset, cached.width, cached.height)
            == (
                layout.size,
                layout.pitch,
                layout.uv_offset,
                layout.width,
                layout.height,
            )
    {
        return Some(cached);
    }
    let mut cached = cached;
    cc_surface_drop(&mut cached);
    None
}

unsafe fn cache_image_backing(d: *mut Driver, backing: cc_backing) {
    let old = (*d).image_cache;
    (*d).image_cache = backing;
    if old.size != 0 {
        let mut old = old;
        cc_surface_drop(&mut old);
    }
}

/// `vaCreateImage`: an image that owns a DMA-BUF, used as the destination
/// of `vaGetImage`. It is never a decode or encode target.
pub(super) unsafe extern "C" fn create_image(
    ctx: VADriverContextP,
    format: *mut VAImageFormat,
    width: i32,
    height: i32,
    image: *mut VAImage,
) -> VAStatus {
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    if format.is_null() || image.is_null() || width <= 0 || height <= 0 {
        return PARAM;
    }
    if (*format).fourcc != image_format().fourcc {
        return FORMAT;
    }
    let (w, h) = (width as u32, height as u32);
    let layout = match upload_layout(w, h) {
        Ok(layout) => layout,
        Err(status) => return status,
    };
    let (Ok(iw), Ok(ih)) = (u16::try_from(w), u16::try_from(h)) else {
        return RESOLUTION;
    };
    if !have_ids(d, 3) {
        return LIMIT;
    }
    let slots = (&raw mut (*d).surfaces).cast::<Surface>();
    let Some(s) = (0..MAX_SURFACES)
        .map(|i| slots.add(i))
        .find(|&s| (*s).id == 0)
    else {
        return LIMIT;
    };
    let backing = match take_image_backing(d, &layout) {
        Some(backing) => backing,
        None => {
            let fd = match allocate_upload(&layout) {
                Ok(fd) => fd,
                Err(status) => return status,
            };
            cc_backing {
                fd: fd.into_raw_fd(),
                size: layout.size,
                pitch: layout.pitch,
                uv_offset: layout.uv_offset,
                width: layout.width,
                height: layout.height,
            }
        }
    };
    (*d).last_id += 3;
    let lease = UploadLease {
        image_id: (*d).last_id - 2,
        buf_id: (*d).last_id - 1,
        data_size: layout.size,
        restore_native: false,
        read_only: false,
        ..std::mem::zeroed()
    };
    s.write(std::mem::zeroed());
    (*s).id = (*d).last_id;
    (*s).width = w;
    (*s).height = h;
    (*s).backing = backing;
    (*s).upload_state = UploadState::CmaNeedsWrite;
    (*s).image_owned = true;
    let mut out = VAImage {
        image_id: lease.image_id,
        buf: lease.buf_id,
        format: image_format(),
        width: iw,
        height: ih,
        data_size: layout.size,
        num_planes: 2,
        ..std::mem::zeroed()
    };
    out.pitches[0] = layout.pitch;
    out.pitches[1] = layout.pitch;
    out.offsets[1] = layout.uv_offset;
    (*s).upload = lease;
    image.write(out);
    0
}

fn rect_fits(origin: (u32, u32), size: (u32, u32), bounds: (u32, u32)) -> bool {
    u64::from(origin.0) + u64::from(size.0) <= u64::from(bounds.0)
        && u64::from(origin.1) + u64::from(size.1) <= u64::from(bounds.1)
}

// Explicit VA image/surface copies share the same NV12 row and DMA sync rules.
// The caller holds both backings for the duration of this operation.
pub(super) unsafe fn copy_nv12_with(
    src: &cc_backing,
    src_origin: (u32, u32),
    dst: &cc_backing,
    dst_origin: (u32, u32),
    size: (u32, u32),
    mut map: impl FnMut(RawFd, u32, UploadAccess) -> Result<*mut c_void, VAStatus>,
    mut end: impl FnMut(RawFd, UploadAccess) -> VAStatus,
    mut unmap: impl FnMut(*mut c_void, u32) -> VAStatus,
) -> VAStatus {
    if !g2d::valid_nv12_backing(src)
        || !g2d::valid_nv12_backing(dst)
        || !rect_fits(src_origin, size, (src.width, src.height))
        || !rect_fits(dst_origin, size, (dst.width, dst.height))
    {
        return RESOLUTION;
    }
    match (backing_identity(src.fd), backing_identity(dst.fd)) {
        (Some(a), Some(b)) if a == b => return PARAM,
        (Some(_), Some(_)) => {}
        _ => return OPERATION,
    }
    let src_ptr = match map(src.fd, src.size, UploadAccess::Read) {
        Ok(ptr) if !ptr.is_null() => ptr.cast::<u8>(),
        _ => return OPERATION,
    };
    let dst_ptr = match map(dst.fd, dst.size, UploadAccess::Write) {
        Ok(ptr) if !ptr.is_null() => ptr.cast::<u8>(),
        _ => {
            end(src.fd, UploadAccess::Read);
            unmap(src_ptr.cast(), src.size);
            return OPERATION;
        }
    };
    let (sx, sy) = src_origin;
    let (dx, dy) = dst_origin;
    for (src_base, dst_base, divisor) in [(0, 0, 1), (src.uv_offset, dst.uv_offset, 2)] {
        let src_first = src_base + (sy / divisor) * src.pitch + sx;
        let dst_first = dst_base + (dy / divisor) * dst.pitch + dx;
        for row in 0..size.1 / divisor {
            ptr::copy_nonoverlapping(
                src_ptr.add((src_first + row * src.pitch) as usize),
                dst_ptr.add((dst_first + row * dst.pitch) as usize),
                size.0 as usize,
            );
        }
    }
    let src_end = end(src.fd, UploadAccess::Read);
    let src_unmap = unmap(src_ptr.cast(), src.size);
    let dst_end = end(dst.fd, UploadAccess::Write);
    let dst_unmap = unmap(dst_ptr.cast(), dst.size);
    if src_end != 0 || src_unmap != 0 || dst_end != 0 || dst_unmap != 0 {
        return OPERATION;
    }
    0
}

pub(super) unsafe fn copy_nv12(
    src: &cc_backing,
    src_origin: (u32, u32),
    dst: &cc_backing,
    dst_origin: (u32, u32),
    size: (u32, u32),
) -> VAStatus {
    copy_nv12_with(
        src, src_origin, dst, dst_origin, size,
        |fd, size, access| upload_map(fd, size, access),
        upload_end,
        |ptr, size| upload_munmap(ptr, size),
    )
}

unsafe fn copy_image_region(
    src: &cc_backing,
    src_origin: (u32, u32),
    dst: *mut Surface,
    dst_origin: (u32, u32),
    size: (u32, u32),
) -> VAStatus {
    let status = copy_nv12(src, src_origin, &(*dst).backing, dst_origin, size);
    finish_surface_copy(dst, status)
}

/// `vaGetImage`: copy a rectangle of a surface into an image created by
/// `vaCreateImage`. Both sides are mapped directly for the copy; no lease is
/// taken on the source and the image keeps its own sync bracket.
pub(super) unsafe extern "C" fn get_image(
    ctx: VADriverContextP,
    surface: VASurfaceID,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    image: VAImageID,
) -> VAStatus {
    let _lock = lock_surface_idle(ctx, surface);
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    let src = find_surface(d, surface);
    let dst = find_image(d, image);
    if src.is_null() || (*src).image_owned {
        return SURFACE;
    }
    if dst.is_null() || !(*dst).image_owned {
        return IMAGE;
    }
    if x < 0 || y < 0 || width == 0 || height == 0
        || (x as u32 | y as u32 | width | height) & 1 != 0
    {
        return PARAM;
    }
    if let Err(status) = check_copy_source(src) {
        return status;
    }
    let origin = (x as u32, y as u32);
    let size = (width, height);
    let bounds = (*src).visible_size();
    if !rect_fits(origin, size, bounds) || width > (*dst).width || height > (*dst).height {
        return RESOLUTION;
    }
    if (*src).surface_locked
        || upload_io_busy(src)
        || (*src).enc_reconstruction_owner != 0
        || super::submit::vpp_owns_surface(d, src)
    {
        return BUSY;
    }
    if (*dst).upload.sync_open || !(*dst).upload.map.is_null() {
        return BUSY;
    }
    if (*src).backing.fd < 0 || (*dst).backing.fd < 0 {
        return OPERATION;
    }
    copy_image_region(&(*src).backing, origin, dst, (0, 0), size)
}

/// `vaPutImage`: copy a rectangle of an image created by `vaCreateImage` into
/// a VA-owned surface or a validated imported linear NV12 object. A VA-owned
/// destination gets its own DMA-BUF when it has none yet. The copy stays
/// on the original imported object and preserves rows outside the request.
/// Scaling, format conversion, decoded targets and a destination another path
/// is using are refused.
unsafe fn put(
    d: *mut Driver,
    draw: VASurfaceID,
    image: VAImageID,
    src_x: i32,
    src_y: i32,
    src_w: u32,
    src_h: u32,
    dest_x: i32,
    dest_y: i32,
    dest_w: u32,
    dest_h: u32,
    allocate: impl FnOnce(&CcBacking) -> Result<OwnedFd, VAStatus>,
) -> VAStatus {
    let dst = find_surface(d, draw);
    let src = find_image(d, image);
    if dst.is_null() || (*dst).image_owned {
        return SURFACE;
    }
    if src.is_null() || !(*src).image_owned {
        return IMAGE;
    }
    if src_x < 0
        || src_y < 0
        || dest_x < 0
        || dest_y < 0
        || src_w == 0
        || src_h == 0
        || (src_w | src_h) & 1 != 0
        || src_x % 2 != 0
        || src_y % 2 != 0
        || dest_x % 2 != 0
        || dest_y % 2 != 0
        || dest_w != src_w
        || dest_h != src_h
    {
        return PARAM;
    }
    if (*dst).constructing
        || ((*dst).bound && !(*d).decoder.is_null())
        || (*dst).surface_locked
        || (*dst).legacy_exported
        || (*dst).enc_reconstruction_owner != 0
        || upload_leased(dst)
        || upload_io_busy(dst)
        || super::submit::vpp_owns_surface(d, dst)
        || (*d).encoder_in_flight
    {
        return BUSY;
    }
    if (*dst).vp9_p2_target
        || (*dst).hevc_main8_target
        || (*dst).hevc_main10_target
        || (*dst).legacy_decoded
        || !(*dst).frame.picture.is_null()
    {
        return MEMORY;
    }
    if (*src).upload.sync_open || !(*src).upload.map.is_null() {
        return BUSY;
    }
    let sb = (*src).backing;
    let (sx, sy, dx, dy) = (src_x as u32, src_y as u32, dest_x as u32, dest_y as u32);
    if !rect_fits((sx, sy), (src_w, src_h), (sb.width, sb.height)) {
        return RESOLUTION;
    }
    // The destination rectangle stays inside the surface geometry, so an
    // invalid request never allocates CMA.
    if !rect_fits((dx, dy), (dest_w, dest_h), ((*dst).width, (*dst).height)) {
        return RESOLUTION;
    }
    if (*dst).imported && (*dst).backing.fd < 0 {
        return MEMORY;
    }
    if (*dst).backing.fd < 0 {
        let layout = match upload_layout((*dst).width, (*dst).height) {
            Ok(layout) => layout,
            Err(status) => return status,
        };
        let fd = match allocate(&layout) {
            Ok(fd) => fd,
            Err(status) => return status,
        };
        (*dst).backing = cc_backing {
            fd: fd.into_raw_fd(),
            size: layout.size,
            pitch: layout.pitch,
            uv_offset: layout.uv_offset,
            width: layout.width,
            height: layout.height,
        };
        (*dst).upload_state = UploadState::CmaNeedsWrite;
    } else if !(*dst).imported && !upload_owned(dst) {
        // A native/system DMA-BUF is not this driver's upload surface.
        return MEMORY;
    }
    if sb.fd < 0 || (*dst).backing.fd < 0 {
        return OPERATION;
    }
    copy_image_region(&sb, (sx, sy), dst, (dx, dy), (src_w, src_h))
}

pub(super) unsafe extern "C" fn put_image(
    ctx: VADriverContextP,
    draw: VASurfaceID,
    image: VAImageID,
    src_x: i32,
    src_y: i32,
    src_w: u32,
    src_h: u32,
    dest_x: i32,
    dest_y: i32,
    dest_w: u32,
    dest_h: u32,
) -> VAStatus {
    let _lock = lock_surface_idle(ctx, draw);
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    put(
        d, draw, image, src_x, src_y, src_w, src_h, dest_x, dest_y, dest_w, dest_h,
        allocate_upload,
    )
}

pub(super) unsafe extern "C" fn destroy_image(ctx: VADriverContextP, id: VAImageID) -> VAStatus {
    let mut guard = lock();
    loop {
        let d = state(ctx);
        let s = find_image(d, id);
        if !s.is_null() && (*s).surface_locked {
            return BUSY;
        }
        if !s.is_null() && !d.is_null() && (*d).encoder_in_flight {
            if ((*s).upload.sync_open || !(*s).upload.map.is_null()) && !(*s).upload.failed_unmap {
                return BUSY;
            }
            // Pace UHD upload release against the active VE2 frame so dynamic
            // client pools (e.g. FFmpeg hwupload) overlap derive/map/copy/unmap
            // without accumulating >3 simultaneous 12.5 MiB CMA buffers.
            if (*s).upload.restore_native
                || (*s).upload.failed_unmap
                || (!(*s).upload.read_only && ((*s).width, (*s).height) == ENC_UHD)
            {
                guard = wait_encoder_idle(ctx, guard);
                continue;
            }
        }
        return release_image(d, id);
    }
}

pub(super) unsafe extern "C" fn set_image_palette(
    ctx: VADriverContextP,
    id: VAImageID,
    palette: *mut u8,
) -> VAStatus {
    if ctx.is_null() || palette.is_null() {
        return PARAM;
    }
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    if find_image(d, id).is_null() {
        return IMAGE;
    }
    // The image format table contains only NV12, which has no palette.
    IMAGE_FORMAT
}

/// fstat identity of a backing fd. A cached mapping pins its dma-buf, so the
/// inode cannot be recycled while the entry lives.
pub(super) unsafe fn backing_identity(fd: i32) -> Option<(u64, u64)> {
    let mut st = MaybeUninit::<stat>::uninit();
    (fstat(fd, st.as_mut_ptr()) == 0).then(|| {
        let st = st.assume_init();
        (st.st_dev as u64, st.st_ino as u64)
    })
}

/// Take the cached read-only mapping when it provably belongs to this backing.
unsafe fn take_cpu_map(s: *mut Surface, size: u32) -> *mut c_void {
    let ptr = (*s).cpu_map;
    if ptr.is_null() {
        return null_mut();
    }
    (*s).cpu_map = null_mut();
    let fd = (*s).backing.fd;
    let usable = (*s).cpu_map_fd == fd
        && (*s).cpu_map_size == size
        && backing_identity(fd) == Some(((*s).cpu_map_dev, (*s).cpu_map_ino));
    if usable {
        return ptr;
    }
    let _ = upload_munmap(ptr, (*s).cpu_map_size);
    (*s).cpu_map_size = 0;
    null_mut()
}

/// Return a released read-only mapping to the per-surface cache.
unsafe fn keep_cpu_map(s: *mut Surface, ptr: *mut c_void, size: u32) {
    if !(*s).cpu_map.is_null() {
        let _ = upload_munmap((*s).cpu_map, (*s).cpu_map_size);
    }
    (*s).cpu_map = ptr;
    (*s).cpu_map_size = size;
    (*s).cpu_map_fd = (*s).backing.fd;
    if let Some((dev, ino)) = backing_identity((*s).backing.fd) {
        (*s).cpu_map_dev = dev;
        (*s).cpu_map_ino = ino;
    } else {
        (*s).cpu_map_dev = 0;
        (*s).cpu_map_ino = 0;
    }
}

/// Drop a cached mapping before its surface slot is recycled.
pub(super) unsafe fn purge_cpu_map(s: *mut Surface) {
    if !(*s).cpu_map.is_null() {
        let _ = upload_munmap((*s).cpu_map, (*s).cpu_map_size);
        (*s).cpu_map = null_mut();
        (*s).cpu_map_size = 0;
    }
}

unsafe fn map(
    s: *mut Surface,
    out: *mut *mut c_void,
    access: UploadAccess,
    map_backing: impl FnOnce(RawFd, u32, UploadAccess) -> Result<*mut c_void, VAStatus>,
) -> VAStatus {
    if upload_io_busy(s) {
        return BUSY;
    }
    let read_only = (*s).upload.read_only;
    let imported_image = (*s).imported && !(*s).image_owned;
    if read_only {
        if access.writes() {
            return FLAG;
        }
    } else if !imported_image {
        let status = eligible(s, false);
        if status != 0 {
            return status;
        }
    }
    if (*s).backing.fd < 0 {
        return OPERATION;
    }
    if access.writes() && !imported_image {
        (*s).upload_state = UploadState::CmaNeedsWrite;
    }
    let cached = if read_only {
        take_cpu_map(s, (*s).upload.data_size)
    } else {
        null_mut()
    };
    let mapped = if cached.is_null() {
        match map_backing((*s).backing.fd, (*s).upload.data_size, access) {
            Ok(map) => map,
            Err(status) => {
                if !read_only && !imported_image {
                    (*s).upload_state = UploadState::CmaNeedsWrite;
                }
                return status;
            }
        }
    } else {
        // The mapping is reused; the START invalidate is still required.
        if upload_sync_start((*s).backing.fd, access) != 0 {
            keep_cpu_map(s, cached, (*s).upload.data_size);
            return OPERATION;
        }
        cached
    };
    (*s).upload.map = mapped;
    (*s).upload.access = access;
    (*s).upload.sync_open = true;
    (*s).upload.failed_unmap = false;
    out.write(mapped);
    0
}

/// Return None for an ordinary parameter/coded buffer ID. Image mappings use
/// raw field pointers only; no exclusive Surface/Driver borrow crosses mmap or
/// DMA-BUF ioctls, and the generic coded mapping implementation is untouched.
pub(super) unsafe fn upload_map_buffer(
    ctx: VADriverContextP,
    id: VABufferID,
    out: *mut *mut c_void,
    access: UploadAccess,
    guard: &mut Option<MutexGuard<'static, ()>>,
) -> Option<VAStatus> {
    let display = ctx as usize;
    let d = state(ctx);
    let s = find_image_buffer(d, id);
    if s.is_null() {
        return None;
    }
    out.write(null_mut());
    let status = map(s, out, access, |fd, size, access| {
        upload_map(fd, size, access)
    });
    if status != 0 && !(*s).upload.read_only && (*s).upload_state == UploadState::CmaNeedsWrite {
        if !d.is_null() && (*d).encoder_in_flight {
            if let Some(g) = guard.take() {
                *guard = Some(wait_encoder_idle(ctx, g));
            }
            let d = state(ctx);
            let s = find_image_buffer(d, id);
            if !s.is_null() {
                retire_upload_mapping(d, s);
            }
        } else {
            retire_upload_mapping(d, s);
        }
    } else if status == 0 {
        publish_upload_unmap(display, d, s);
    }
    Some(status)
}

unsafe fn unmap(d: *mut Driver, s: *mut Surface) -> VAStatus {
    unmap_with(d, s, upload_end, |p, n| upload_munmap(p, n))
}

unsafe fn unmap_with(
    d: *mut Driver,
    s: *mut Surface,
    end_sync: impl FnOnce(RawFd, UploadAccess) -> VAStatus,
    release_map: impl FnOnce(*mut c_void, u32) -> VAStatus,
) -> VAStatus {
    let imported_image = (*s).imported && !(*s).image_owned;
    if !(*s).upload.sync_open && (*s).upload.map.is_null() {
        return BUFFER;
    }
    // A cached read-only mapping also opens a new START on every CPU access.
    let end = if (*s).upload.sync_open {
        end_sync((*s).backing.fd, (*s).upload.access)
    } else {
        0
    };
    if end == 0 {
        (*s).upload.sync_open = false;
    }
    // Always attempt to release the CPU mapping, even when END fails.
    let unmapped = if (*s).upload.map.is_null() {
        0
    } else if (*s).upload.read_only {
        // A read-only decode image keeps its mapping for the next lease on the
        // same backing instead of unmapping it every frame.
        keep_cpu_map(s, (*s).upload.map, (*s).upload.data_size);
        0
    } else {
        release_map((*s).upload.map, (*s).upload.data_size)
    };
    (*s).upload.failed_unmap |= end != 0 || unmapped != 0;
    if unmapped == 0 {
        (*s).upload.map = null_mut();
    }
    // A decode image borrows the backing from its surface and SDK. Keep an
    // unsuccessful READ END pending for retry instead of closing that backing.
    if !(*s).upload.read_only && !imported_image {
        if (*s).upload.failed_unmap {
            (*s).upload_state = UploadState::CmaNeedsWrite;
        }
        if unmapped == 0 {
            (*s).upload.sync_open = false;
            if (*s).upload.failed_unmap {
                // Retire the failed backing before a later write can start.
                retire_upload_mapping(d, s);
                cc_surface_drop(&raw mut (*s).backing);
            } else if (*s).upload.access.writes() {
                (*s).upload_state = UploadState::CmaReady;
                (*s).upload.restore_native = false;
            }
        }
    }
    if end == 0 && unmapped == 0 && (*s).upload.access.writes() && !(*s).upload.failed_unmap {
        (*s).result = 0;
        (*s).token = 0;
    }
    if end != 0 {
        end
    } else {
        unmapped
    }
}

pub(super) unsafe fn upload_unmap_needs_encoder_idle(d: *mut Driver, id: VABufferID) -> bool {
    let s = find_image_buffer(d, id);
    !s.is_null() && !(*s).upload.read_only
}

pub(super) unsafe fn upload_unmap_buffer_with(
    d: *mut Driver,
    id: VABufferID,
    end_sync: impl FnOnce(RawFd, UploadAccess) -> VAStatus,
    release_map: impl FnOnce(*mut c_void, u32) -> VAStatus,
) -> Option<VAStatus> {
    let s = find_image_buffer(d, id);
    if s.is_null() {
        None
    } else {
        Some(unmap_with(d, s, end_sync, release_map))
    }
}

/// Teardown invalidates client mappings, but still orders DMA END before
/// munmap and before the owned DMA-BUF fd is closed by cc_surface_drop.
pub(super) unsafe fn cleanup_uploads(d: *mut Driver) {
    let slots = (&raw mut (*d).surfaces).cast::<Surface>();
    for i in 0..MAX_SURFACES {
        let s = slots.add(i);
        close_acquired_handle(s);
        if (*s).upload.sync_open || !(*s).upload.map.is_null() {
            let _ = unmap(d, s);
        }
        // A final read-only unmap can itself populate the cache.
        purge_cpu_map(s);
    }
}

#[cfg(test)]
pub(super) unsafe fn derive_for_test(d: *mut Driver, surface: VASurfaceID, image: *mut VAImage) -> VAStatus {
    derive(d, surface, image, Some(true), |_| Err(ALLOC))
}

#[cfg(test)]
pub(super) unsafe fn map_for_test(
    display: usize,
    d: *mut Driver,
    s: *mut Surface,
    out: *mut *mut c_void,
    access: UploadAccess,
) -> VAStatus {
    let status = map(s, out, access, |_, _, _| Ok(0x3000usize as *mut c_void));
    if status == 0 {
        publish_upload_unmap(display, d, s);
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::va_caps::{HEVC_MAX, HEVC_POOL_MAX};
    use std::cell::Cell;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    static DETACHED_FIXTURE: Mutex<()> = Mutex::new(());

    #[test]
    fn image_formats_follow_every_supported_decode_and_encode_path() {
        for cap in [CC_CAP_VP9, CC_CAP_MPEG2, CC_CAP_ENC_JPEG, CC_CAP_ENC_H264] {
            assert!(image_formats_enabled(cap));
        }
        assert!(!image_formats_enabled(0));
        assert!(!image_formats_enabled(CC_CAP_STREAM));
    }

    #[test]
    fn lock_surface_preserves_lease_and_requires_unlock_before_destroy() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            (*s).id = 1;
            (*s).width = 640;
            (*s).height = 480;
            (*s).upload = UploadLease {
                image_id: 2,
                buf_id: 3,
                data_size: 460_800,
                read_only: true,
                ..std::mem::zeroed()
            };
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            let mut image: VAImage = std::mem::zeroed();
            image.image_id = 2;
            image.buf = 3;
            image.format.fourcc = VA_FOURCC_NV12;
            image.pitches = [640, 640, 0];
            image.offsets = [0, 307_200, 0];
            image.num_planes = 2;

            assert_eq!(
                lock_surface(
                    null_mut(),
                    1,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                ),
                DISPLAY
            );
            assert_eq!(
                lock_surface(
                    &mut ctx,
                    1,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                ),
                PARAM
            );

            let mut fourcc = 0;
            let mut luma_stride = 0;
            let mut chroma_u_stride = 0;
            let mut chroma_v_stride = 1;
            let mut luma_offset = 1;
            let mut chroma_u_offset = 0;
            let mut chroma_v_offset = 1;
            let mut buffer_name = 0;
            assert_eq!(
                lock_surface_finish(
                    &mut ctx,
                    1,
                    image,
                    &mut fourcc,
                    &mut luma_stride,
                    &mut chroma_u_stride,
                    &mut chroma_v_stride,
                    &mut luma_offset,
                    &mut chroma_u_offset,
                    &mut chroma_v_offset,
                    &mut buffer_name,
                    null_mut(),
                ),
                0
            );
            assert_eq!(
                (
                    fourcc,
                    luma_stride,
                    chroma_u_stride,
                    chroma_v_stride,
                    luma_offset,
                    chroma_u_offset,
                    chroma_v_offset,
                    buffer_name,
                ),
                (VA_FOURCC_NV12, 640, 640, 0, 0, 307_200, 0, 3)
            );
            assert!((*s).surface_locked);
            assert_eq!(destroy_image(&mut ctx, 2), BUSY);
            assert_eq!(unlock_surface(null_mut(), 1), DISPLAY);
            assert_eq!(unlock_surface(&mut ctx, 1), 0);
            assert!(!(*s).surface_locked);
            assert_eq!((*s).upload.image_id, 0);
            assert_eq!(release_image(d, 2), IMAGE);
            free(d.cast());
        }
    }

    #[test]
    fn palette_is_rejected_for_the_nv12_image_table() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            (*s).id = 1;
            (*s).upload.image_id = 2;
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            let mut palette = [0u8; 8];
            assert_eq!(
                set_image_palette(null_mut(), 2, palette.as_mut_ptr()),
                PARAM
            );
            assert_eq!(set_image_palette(&mut ctx, 2, null_mut()), PARAM);
            assert_eq!(set_image_palette(&mut ctx, 3, palette.as_mut_ptr()), IMAGE);
            assert_eq!(
                set_image_palette(&mut ctx, 2, palette.as_mut_ptr()),
                IMAGE_FORMAT
            );
            free(d.cast());
        }
    }

    #[test]
    fn uhd_image_buffer_handle_round_trips_one_duplicate() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            let (source, _source_peer) = UnixStream::pair().unwrap();
            let handle = source.try_clone().unwrap();
            let source_fd = source.into_raw_fd();
            let handle_fd = handle.into_raw_fd();
            (*s).id = 1;
            ((*s).width, (*s).height) = ENC_UHD;
            (*s).backing = cc_backing {
                fd: source_fd,
                width: ENC_UHD.0,
                height: ENC_UHD.1,
                pitch: ENC_UHD_PITCH,
                size: ENC_UHD_SIZE,
                uv_offset: ENC_UHD_UV_OFFSET,
            };
            (*s).upload_state = UploadState::CmaReady;
            (*s).upload = UploadLease {
                image_id: 4,
                buf_id: 5,
                data_size: ENC_UHD_SIZE,
                ..std::mem::zeroed()
            };

            let mut info: VABufferInfo = std::mem::zeroed();
            info.mem_type = VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME | VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2;
            assert_eq!(
                acquire_buffer_handle_with(d, 5, &mut info, true, |fd| {
                    assert_eq!(fd, source_fd);
                    Ok(OwnedFd::from_raw_fd(handle_fd))
                }),
                0
            );
            assert_eq!(info.handle, handle_fd as usize);
            assert_eq!(info.type_, VAImageBufferType);
            assert_eq!(info.mem_type, VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME);
            assert_eq!(info.mem_size, ENC_UHD_SIZE as usize);
            assert!((*s).upload.handle_acquired);
            let source_id = backing_identity(source_fd).unwrap();
            assert_eq!(backing_identity(handle_fd), Some(source_id));
            let mut ptr = null_mut();
            assert_eq!(map(s, &mut ptr, UploadAccess::Read, |_, _, _| unreachable!()), BUSY);
            assert_eq!(release_image(d, 4), BUSY);
            assert_eq!(release_buffer_handle_locked(d, 5), 0);
            assert!(!(*s).upload.handle_acquired);
            assert_ne!(backing_identity(handle_fd), Some(source_id));
            assert_eq!(backing_identity(source_fd), Some(source_id));

            let mut disabled: VABufferInfo = std::mem::zeroed();
            disabled.mem_type = VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME;
            assert_eq!(
                acquire_buffer_handle_with(d, 5, &mut disabled, false, |_| {
                    panic!("the default-off path must not duplicate the fd")
                }),
                MEMORY
            );

            let mut wrong: VABufferInfo = std::mem::zeroed();
            wrong.mem_type = VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2;
            assert_eq!(
                acquire_buffer_handle_with(d, 5, &mut wrong, true, |_| {
                    panic!("unsupported memory type must not duplicate the fd")
                }),
                MEMORY
            );

            (*s).surface_locked = true;
            let mut locked: VABufferInfo = std::mem::zeroed();
            locked.mem_type = VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME;
            assert_eq!(
                acquire_buffer_handle_with(d, 5, &mut locked, true, |_| {
                    panic!("a locked surface must not duplicate the fd")
                }),
                BUSY
            );
            (*s).surface_locked = false;

            cc_surface_drop(&raw mut (*s).backing);
            free(d.cast());
        }
    }

    unsafe fn mapped_uhd_fixture() -> Box<VADriverContext> {
        let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
        assert!(!d.is_null());
        let mut ctx: Box<VADriverContext> = Box::new(std::mem::zeroed());
        ctx.pDriverData = d.cast();
        (*d).profile = VAProfileH264High;
        ((*d).width, (*d).height) = ENC_UHD;
        (*d).context = 3;
        assert_eq!(cc_va_enc_create(&raw mut (*d).enc, VAProfileH264High,
            VAEntrypointEncSlice, VA_RC_CBR, 0, ENC_UHD.0, ENC_UHD.1), 0);
        let (fd, _) = UnixStream::pair().unwrap();
        let s = (&raw mut (*d).surfaces).cast::<Surface>();
        (*s).id = 1;
        ((*s).width, (*s).height) = ENC_UHD;
        (*s).backing = cc_backing {
            fd: fd.into_raw_fd(),
            width: ENC_UHD.0, height: ENC_UHD.1, pitch: ENC_UHD_PITCH,
            size: ENC_UHD_SIZE, uv_offset: ENC_UHD_UV_OFFSET,
        };
        (*s).upload_state = UploadState::CmaNeedsWrite;
        (*s).upload = UploadLease {
            image_id: 4, buf_id: 5, data_size: ENC_UHD_SIZE,
            map: 0x1000usize as *mut c_void, access: UploadAccess::Write,
            sync_open: true, ..std::mem::zeroed()
        };
        publish_upload_unmap((&mut *ctx as *mut VADriverContext) as usize, d, s);
        ctx
    }

    #[test]
    fn closing_a_display_preserves_other_tickets_and_releases_idle_storage() {
        let _gate = lock_upload_unmap();
        let _public = lock();
        let ticket = UnmapTicket {
            display: 1, image: 3, buffer: 4, surface: 5, fd: 6,
            address: 0x1000, size: 4096, access: UploadAccess::Write,
        };
        let other = UnmapTicket { display: 2, ..ticket };
        unmap_tickets().extend([ticket, other]);
        clear_upload_unmaps(1);
        assert!(take_upload_unmap(1, 4).is_none());
        assert!(take_upload_unmap(2, 4) == Some(other));
        clear_upload_unmaps(2);
        let tickets = unmap_tickets();
        assert!(!tickets.is_empty() || tickets.capacity() == 0);
    }

    #[test]
    fn detached_1080p_upload_requires_owned_validated_nv12() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).enc = std::ptr::NonNull::dangling().as_ptr();
            ((*d).width, (*d).height) = (1920, 1088);
            let s = &raw mut (*d).surfaces[0];
            ((*s).width, (*s).height) = (1920, 1080);
            let l = upload_layout(1920, 1080).unwrap();
            (*s).backing = cc_backing {
                fd: 10, width: l.width, height: l.height, pitch: l.pitch,
                size: l.size, uv_offset: l.uv_offset,
            };
            (*s).id = 1;
            (*s).upload_state = UploadState::CmaNeedsWrite;
            (*s).upload = UploadLease {
                image_id: 2, buf_id: 3, data_size: l.size, sync_open: true,
                map: std::ptr::NonNull::dangling().as_ptr(),
                access: UploadAccess::Write, ..std::mem::zeroed()
            };
            for profile in [VAProfileH264High, VAProfileHEVCMain] {
                (*d).profile = profile;
                assert!(reusable_owned_upload(d, s));
                assert_eq!(overlap_owned_upload(d, s), profile == VAProfileH264High);
                assert!(unmap_ticket(1, s).is_some());
                (*s).imported = true;
                assert!(!reusable_owned_upload(d, s));
                assert!(!overlap_owned_upload(d, s));
                assert!(unmap_ticket(1, s).is_none());
                (*s).imported = false;
                (*s).backing.uv_offset = 1920 * 1080;
                assert!(unmap_ticket(1, s).is_none());
                (*s).backing.uv_offset = l.uv_offset;
            }
            (*d).profile = VAProfileJPEGBaseline;
            assert!(!overlap_owned_upload(d, s));
            (*d).profile = VAProfileH264High;
            (*d).height = 1086;
            assert!(!overlap_owned_upload(d, s));
            free(d.cast());
        }
    }

    #[test]
    fn detached_upload_runs_before_public_lock_and_pins_display() {
        let _fixture = DETACHED_FIXTURE.lock().unwrap();
        unsafe {
            let public = lock();
            let mut ctx = mapped_uhd_fixture();
            let display = (&mut *ctx as *mut VADriverContext) as usize;
            let d = state(display as VADriverContextP);
            let s = find_surface(d, 1);
            let fd = (*s).backing.fd;
            let timeout = Duration::from_secs(3);
            let (entered, in_end) = mpsc::channel();
            let (resume, wait_resume) = mpsc::channel();
            let (released, saw_release) = mpsc::channel();
            let (started, saw_start) = mpsc::channel();
            let (terminated, saw_terminate) = mpsc::channel();
            thread::scope(|scope| {
                let unmap = scope.spawn(move || {
                    objects::unmap_buffer_with(display as VADriverContextP, 5, |held, mode| {
                        assert!(held == fd && mode == UploadAccess::Write);
                        entered.send(()).unwrap();
                        wait_resume.recv_timeout(timeout).unwrap();
                        0
                    }, |ptr, len| {
                        assert_eq!((ptr as usize, len), (0x1000, ENC_UHD_SIZE));
                        // The I/O guard must have been released after END.
                        assert!(crate::cedar_encoder::upload_iova_io_available());
                        released.send(()).unwrap();
                        0
                    })
                });
                in_end.recv_timeout(timeout).expect("END must run with LOCK held by this thread");
                assert!(!upload_encode_input(s));
                assert_eq!(release_image(d, 4), BUSY);
                drop(public);
                let mut surface = 1;
                assert_eq!(objects::destroy_surfaces(display as VADriverContextP, &mut surface, 1), BUSY);
                assert_eq!(submit::begin_picture(display as VADriverContextP, 3, surface), SURFACE);
                assert_eq!(destroy_context(display as VADriverContextP, 3), 0);
                let terminate = scope.spawn(move || {
                    started.send(()).unwrap();
                    let rc = objects::terminate(display as VADriverContextP);
                    terminated.send(rc).unwrap();
                });
                saw_start.recv_timeout(timeout).unwrap();
                assert_eq!(saw_terminate.recv_timeout(Duration::from_millis(30)),
                           Err(mpsc::RecvTimeoutError::Timeout));
                let commit_lock = lock();
                resume.send(()).unwrap();
                saw_release.recv_timeout(timeout).expect("munmap must run before commit takes LOCK");
                assert!(!upload_encode_input(s));
                drop(commit_lock);
                assert_eq!(unmap.join().unwrap(), 0);
                assert_eq!(saw_terminate.recv_timeout(timeout).unwrap(), 0);
                terminate.join().unwrap();
            });
            assert!(ctx.pDriverData.is_null());
        }
    }

    #[test]
    fn detached_failures_retry_only_pending_work_and_consume_ticket() {
        let _fixture = DETACHED_FIXTURE.lock().unwrap();
        unsafe {
            let public = lock();
            let mut ctx = mapped_uhd_fixture();
            let d = state(&mut *ctx);
            let s = find_surface(d, 1);
            let fd = (*s).backing.fd;
            drop(public);
            let calls = Cell::new(0);
            assert_eq!(objects::unmap_buffer_with(&mut *ctx, 5, |held, _| {
                assert_eq!(held, fd);
                calls.set(1);
                OPERATION
            }, |_, _| {
                assert_eq!(calls.get(), 1);
                OPERATION
            }), OPERATION);
            assert!((*s).upload.failed_unmap && (*s).upload.sync_open && !(*s).upload.map.is_null());
            assert!(!upload_encode_input(s));
            assert_eq!(objects::unmap_buffer_with(&mut *ctx, 5, |held, _| {
                assert_eq!(held, fd);
                calls.set(2);
                0
            }, |_, _| {
                assert_eq!(calls.get(), 2);
                0
            }), 0);
            assert_eq!((*s).backing.fd, -1);
            assert_eq!(objects::unmap_buffer_with(&mut *ctx, 5,
                |_, _| panic!("no pending END"), |_, _| panic!("no pending munmap")), BUFFER);
            assert_eq!(objects::terminate(&mut *ctx), 0);
        }
    }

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
            let decoded = recon.add(2);
            (*decoded).id = 7;
            (*decoded).token = 34;
            (*decoded).hevc_main10_target = true;
            ((*decoded).width, (*decoded).height) = HEVC_POOL_MAX;
            let (fd, _peer) = UnixStream::pair().unwrap();
            (*decoded).backing = cc_backing {
                fd: fd.into_raw_fd(),
                size: CC_VP9_P2_RESERVE,
                width: HEVC_POOL_MAX.0,
                height: HEVC_POOL_MAX.1,
                pitch: CC_VP9_P2_WIDTH,
                uv_offset: CC_VP9_P2_UV,
            };

            let mut image: VAImage = std::mem::zeroed();
            assert_eq!(
                derive(d, 1, &mut image, Some(false), |_| panic!(
                    "live recon must not allocate"
                )),
                BUSY
            );
            assert_eq!(destroy_context(&mut va, context + 1), CONTEXT);
            assert_eq!((*recon).enc_reconstruction_owner, context);
            assert_eq!(destroy_context(&mut va, context), 0);
            assert_eq!((*unrelated).enc_reconstruction_owner, context + 1);
            assert_eq!((*decoded).token, 34);
            (*d).context = 8;
            (*d).profile = VAProfileHEVCMain;
            let mut desc: VADRMPRIMESurfaceDescriptor = std::mem::zeroed();
            assert_eq!(
                export_surface(
                    &mut va, 7, VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                    VA_EXPORT_SURFACE_READ_ONLY, (&raw mut desc).cast(),
                ),
                0
            );
            assert_eq!((desc.width, desc.height), HEVC_MAX);
            drop(OwnedFd::from_raw_fd(desc.objects[0].fd));
            cc_surface_drop(&raw mut (*decoded).backing);
            (*d).context = 0;
            assert_eq!(
                ((*recon).id, (*recon).backing.fd, (*recon).token),
                (1, -1, 0)
            );
            assert!(!(*recon).bound);
            assert!(!upload_encode_input(recon));

            let (fd, _peer) = UnixStream::pair().unwrap();
            assert_eq!(derive(d, 1, &mut image, Some(false), |_| Ok(fd.into())), 0);
            assert_eq!((image.width, image.height), (320, 256));
            assert!(!upload_encode_input(recon)); // No pixel write has happened.
            assert_eq!(release_image(d, image.image_id), 0);
            assert_eq!((*recon).backing.fd, -1);
            free(d.cast());
        }
    }

    #[test]
    fn put_image_refuses_everything_but_an_owned_surface_and_created_image() {
        fn unexpected_alloc(_: &CcBacking) -> Result<OwnedFd, VAStatus> {
            panic!("unexpected allocation")
        }
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            let image_backing = cc_backing {
                fd: -1,
                width: 64,
                height: 64,
                pitch: 64,
                size: 64 * 64 * 3 / 2,
                uv_offset: 64 * 64,
            };
            (*d).last_id = 4;
            (*s).id = 1;
            ((*s).width, (*s).height) = (64, 64);
            (*s).backing = cc_backing { fd: -1, ..image_backing };
            let image = s.add(1);
            (*image).id = 2;
            ((*image).width, (*image).height) = (64, 64);
            (*image).backing = image_backing;
            (*image).upload_state = UploadState::CmaNeedsWrite;
            (*image).image_owned = true;
            (*image).upload.image_id = 3;
            macro_rules! call {
                ($draw:expr, $image:expr, $rect:expr, $alloc:expr) => {{
                    let r = $rect;
                    put(d, $draw, $image, r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, $alloc)
                }};
            }
            let full = (0, 0, 64, 64, 0, 0, 64, 64);

            // Neither side may be missing, and the roles are not interchangeable.
            assert_eq!(call!(9, 3, full, unexpected_alloc), SURFACE);
            assert_eq!(call!(1, 9, full, unexpected_alloc), IMAGE);
            assert_eq!(call!(2, 3, full, unexpected_alloc), SURFACE);
            (*s).image_owned = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), SURFACE);
            (*s).image_owned = false;

            // No scaling, no odd offsets, no empty rectangles.
            assert_eq!(call!(1, 3, (0, 0, 64, 64, 0, 0, 32, 64), unexpected_alloc), PARAM);
            assert_eq!(call!(1, 3, (0, 0, 64, 64, 0, 0, 64, 32), unexpected_alloc), PARAM);
            assert_eq!(call!(1, 3, (1, 0, 64, 64, 0, 0, 64, 64), unexpected_alloc), PARAM);
            assert_eq!(call!(1, 3, (0, 0, 64, 64, 0, 1, 64, 64), unexpected_alloc), PARAM);
            assert_eq!(call!(1, 3, (0, 0, 0, 64, 0, 0, 0, 64), unexpected_alloc), PARAM);
            assert_eq!(call!(1, 3, (-2, 0, 64, 64, 0, 0, 64, 64), unexpected_alloc), PARAM);
            assert_eq!(call!(1, 3, (0, 0, 63, 64, 0, 0, 63, 64), unexpected_alloc), PARAM);
            assert_eq!(call!(1, 3, (0, 0, 64, 63, 0, 0, 64, 63), unexpected_alloc), PARAM);

            // Rectangles must stay inside the image and the surface geometry,
            // and neither check may allocate.
            let huge = u32::MAX - 1;
            assert_eq!(call!(1, 3, (2, 0, huge, 2, 2, 0, huge, 2), unexpected_alloc), RESOLUTION);
            (*image).backing.pitch = 128;
            assert_eq!(call!(1, 3, (64, 0, 2, 2, 0, 0, 2, 2), unexpected_alloc), RESOLUTION);
            (*image).backing.pitch = 64;
            assert_eq!(call!(1, 3, (0, 0, 64, 66, 0, 0, 64, 66), unexpected_alloc), RESOLUTION);
            assert_eq!(call!(1, 3, (2, 0, 64, 64, 0, 0, 64, 64), unexpected_alloc), RESOLUTION);
            assert_eq!(call!(1, 3, (0, 0, 64, 64, 2, 0, 64, 64), unexpected_alloc), RESOLUTION);
            assert_eq!(call!(1, 3, (0, 0, 64, 64, 0, 2, 64, 64), unexpected_alloc), RESOLUTION);

            // A destination another path is using stays refused.
            (*s).upload.image_id = 7;
            assert_eq!(call!(1, 3, full, unexpected_alloc), BUSY);
            (*s).upload.image_id = 0;
            (*s).upload.sync_open = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), BUSY);
            (*s).upload.sync_open = false;
            (*s).enc_reconstruction_owner = 5;
            assert_eq!(call!(1, 3, full, unexpected_alloc), BUSY);
            (*s).enc_reconstruction_owner = 0;
            (*d).encoder_in_flight = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), BUSY);
            (*d).encoder_in_flight = false;
            (*s).surface_locked = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), BUSY);
            (*s).surface_locked = false;
            let vpp = &raw mut (*d).vpp_contexts[0];
            (*vpp).submission.target = s;
            assert_eq!(call!(1, 3, full, unexpected_alloc), BUSY);
            (*vpp).submission.target = null_mut();
            (*s).constructing = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), BUSY);
            (*s).constructing = false;

            // Layouts this driver cannot write linearly stay refused.
            (*s).hevc_main10_target = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), MEMORY);
            (*s).hevc_main10_target = false;
            (*s).legacy_decoded = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), MEMORY);
            (*s).legacy_decoded = false;
            (*s).imported = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), MEMORY);
            (*s).imported = false;
            (*s).backing.fd = 0;
            assert_eq!(call!(1, 3, full, unexpected_alloc), MEMORY);
            (*s).backing.fd = -1;

            // A source that is still mapped is refused.
            (*image).upload.sync_open = true;
            assert_eq!(call!(1, 3, full, unexpected_alloc), BUSY);
            (*image).upload.sync_open = false;

            // The destination gets its own CMA backing on demand.
            assert_eq!(call!(1, 3, full, |_| Err(ALLOC)), ALLOC);
            assert_eq!((*s).backing.fd, -1);
            let (fd, _peer) = UnixStream::pair().unwrap();
            assert_eq!(call!(1, 3, full, |_| Ok(fd.into())), OPERATION);
            assert!((*s).backing.fd >= 0);
            assert!(matches!((*s).upload_state, UploadState::CmaNeedsWrite));
            cc_surface_drop(&raw mut (*s).backing);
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
            assert_eq!(derive(d, 1, &mut image, Some(false), |_| Err(ALLOC)), ALLOC);
            assert_eq!(((*d).last_id, image.image_id), (1, 0));
            assert_eq!((*s).backing.fd, -1);
            assert!(!upload_leased(s));
            assert!(!upload_owned(s));
            let (fd, _peer) = UnixStream::pair().unwrap();
            assert_eq!(derive(d, 1, &mut image, Some(false), |_| Ok(fd.into())), 0);
            assert_eq!((image.image_id, image.buf), (2, 3));
            assert_eq!((image.width, image.height), (320, 248));
            assert_eq!(image.format.fourcc, VA_FOURCC_NV12);
            assert_eq!(image.format.byte_order, VA_LSB_FIRST);
            assert_eq!(image.pitches, [320, 320, 0]);
            assert_eq!(image.offsets, [0, 320 * 256, 0]);
            assert_eq!(upload_buffer_size(d, image.buf), Some(image.data_size));
            assert!((*s).backing.fd >= 0);
            assert!(!upload_encode_input(s));
            assert_eq!(
                derive(d, 1, &mut image, Some(false), unexpected_alloc),
                BUSY
            );
            assert_eq!(release_image(d, image.image_id), 0);
            assert_eq!((*s).backing.fd, -1);
            assert!(!upload_owned(s));
            assert!(!upload_leased(s));
            assert!(find_image_buffer(d, image.buf).is_null());
            assert_eq!(release_image(d, image.image_id), IMAGE);
            ((*s).width, (*s).height) = (3840, 2160);
            assert_eq!(
                derive(d, 1, &mut image, Some(false), unexpected_alloc),
                RESOLUTION
            );
            assert_eq!((*d).last_id, 3);
            assert!(!upload_leased(s));
            let (fd, _peer) = UnixStream::pair().unwrap();
            assert_eq!(derive(d, 1, &mut image, Some(true), |_| Ok(fd.into())), 0);
            assert_eq!((image.width, image.height), (3840, 2160));
            assert_eq!(image.pitches, [3840, 3840, 0]);
            assert_eq!(image.offsets, [0, 3840 * 2176, 0]);
            assert_eq!(release_image(d, image.image_id), 0);
            ((*s).width, (*s).height) = (320, 248);
            (*d).last_id = VA_INVALID_ID - 2;
            assert_eq!(
                derive(d, 1, &mut image, Some(false), unexpected_alloc),
                LIMIT
            );
            assert!(!upload_leased(s));
            (*s).legacy_decoded = true;
            assert_eq!(
                derive(d, 1, &mut image, Some(false), unexpected_alloc),
                MEMORY
            );
            free(d.cast());
        }
    }

    #[test]
    fn imported_linear_nv12_derives_writable_without_replacing_backing() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).last_id = 1;
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            let (fd, _peer) = UnixStream::pair().unwrap();
            let fd = fd.into_raw_fd();
            s.write(Surface {
                id: 1,
                width: 64,
                height: 32,
                imported: true,
                backing: cc_backing {
                    fd,
                    size: 8192,
                    pitch: 128,
                    uv_offset: 4096,
                    width: 64,
                    height: 32,
                },
                upload_state: UploadState::Native,
                ..std::mem::zeroed()
            });
            let mut image: VAImage = std::mem::zeroed();
            assert_eq!(
                derive(d, 1, &mut image, Some(false), |_| {
                    panic!("imported derive must use the original backing")
                }),
                0
            );
            assert_eq!((image.image_id, image.buf), (2, 3));
            assert_eq!((image.width, image.height), (64, 32));
            assert_eq!(image.data_size, 8192);
            assert_eq!(image.pitches, [128, 128, 0]);
            assert_eq!(image.offsets, [0, 4096, 0]);
            assert_eq!((*s).backing.fd, fd);
            assert!(!(*s).upload.read_only);
            assert!(!(*s).upload.restore_native);
            assert!(!upload_owned(s));
            assert!(!upload_encode_input(s));

            let mut out = null_mut();
            for access in [
                UploadAccess::ReadWrite,
                UploadAccess::Write,
                UploadAccess::Read,
            ] {
                assert_eq!(map_for_test(0, d, s, &mut out, access), 0);
                assert_eq!(out, 0x3000usize as *mut c_void);
                assert_eq!(
                    unmap_with(
                        d,
                        s,
                        |_, ended| {
                            assert!(ended == access);
                            0
                        },
                        |_, _| 0,
                    ),
                    0
                );
                assert!(matches!((*s).upload_state, UploadState::Native));
                assert_eq!((*s).backing.fd, fd);
            }

            // A failed END remains retryable and never drops the imported fd.
            assert_eq!(map_for_test(0, d, s, &mut out, UploadAccess::Write), 0);
            assert_eq!(
                unmap_with(d, s, |_, _| OPERATION, |_, _| 0),
                OPERATION
            );
            assert!((*s).upload.failed_unmap);
            assert!((*s).upload.sync_open);
            assert_eq!((*s).backing.fd, fd);
            assert_eq!(
                unmap_with(d, s, |_, _| 0, |_, _| {
                    panic!("the failed END already released the CPU mapping")
                }),
                0
            );
            assert_eq!((*s).backing.fd, fd);
            assert_eq!(release_image(d, image.image_id), 0);
            assert_eq!((*s).backing.fd, fd);
            assert!(!upload_leased(s));
            assert!(!upload_owned(s));
            assert!(upload_encode_input(s));

            (*s).surface_locked = true;
            assert_eq!(
                derive(d, 1, &mut image, Some(false), |_| {
                    panic!("busy imported derive must not allocate")
                }),
                BUSY
            );
            (*s).surface_locked = false;
            (*d).encoder_in_flight = true;
            assert_eq!(
                derive(d, 1, &mut image, Some(false), |_| {
                    panic!("busy encoder must not allocate")
                }),
                BUSY
            );
            (*d).encoder_in_flight = false;
            (*s).backing.pitch = 63;
            assert_eq!(
                derive(d, 1, &mut image, Some(false), |_| {
                    panic!("invalid imported layout must not allocate")
                }),
                MEMORY
            );
            (*s).backing.pitch = 128;
            cc_surface_drop(&raw mut (*s).backing);
            free(d.cast());
        }
    }

    #[test]
    fn get_image_refuses_active_source_ownership() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let src = (&raw mut (*d).surfaces).cast::<Surface>();
            let dst = src.add(1);
            let (src_fd, _src_peer) = UnixStream::pair().unwrap();
            let (dst_fd, _dst_peer) = UnixStream::pair().unwrap();
            src.write(Surface {
                id: 1,
                width: 64,
                height: 32,
                imported: true,
                backing: cc_backing {
                    fd: src_fd.into_raw_fd(),
                    size: 8192,
                    pitch: 128,
                    uv_offset: 4096,
                    width: 64,
                    height: 32,
                },
                upload_state: UploadState::Native,
                ..std::mem::zeroed()
            });
            dst.write(Surface {
                id: 2,
                width: 64,
                height: 32,
                image_owned: true,
                backing: cc_backing {
                    fd: dst_fd.into_raw_fd(),
                    size: 8192,
                    pitch: 64,
                    uv_offset: 2048,
                    width: 64,
                    height: 32,
                },
                upload_state: UploadState::CmaReady,
                ..std::mem::zeroed()
            });
            (*dst).upload.image_id = 3;
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            macro_rules! call {
                () => {
                    get_image(&mut ctx, 1, 0, 0, 64, 32, 3)
                };
            }

            assert_eq!(get_image(&mut ctx, 1, 2, 0, 64, 32, 3), RESOLUTION);
            assert_eq!(get_image(&mut ctx, 1, 0, 0, 64, 31, 3), PARAM);
            assert_eq!(get_image(&mut ctx, 1, 2, 0, u32::MAX - 1, 32, 3), RESOLUTION);
            (*src).constructing = true;
            assert_eq!(call!(), BUSY);
            (*src).constructing = false;
            (*src).result = DECODE;
            assert_eq!(call!(), DECODE);
            (*src).result = 0;
            (*src).surface_locked = true;
            assert_eq!(call!(), BUSY);
            (*src).surface_locked = false;
            (*src).upload.sync_open = true;
            assert_eq!(call!(), BUSY);
            (*src).upload.sync_open = false;
            (*src).enc_reconstruction_owner = 7;
            assert_eq!(call!(), BUSY);
            (*src).enc_reconstruction_owner = 0;
            let vpp = &raw mut (*d).vpp_contexts[0];
            (*vpp).submission.target = src;
            (*vpp).submission.source = 1;
            assert_eq!(call!(), BUSY);
            (*vpp).submission.target = null_mut();
            (*vpp).submission.source = 0;

            cc_surface_drop(&raw mut (*src).backing);
            cc_surface_drop(&raw mut (*dst).backing);
            free(d.cast());
        }
    }

    #[test]
    fn upload_allocation_failure_retries_then_recovers_or_reports() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            (*d).last_id = 1;
            (*s).id = 1;
            (*s).width = 320;
            (*s).height = 248;
            (*s).backing.fd = -1;

            // Fragmentation clears: the third attempt allocates, no ID leaks.
            let calls = Cell::new(0u32);
            let pauses = Cell::new(0u32);
            let mut image: VAImage = std::mem::zeroed();
            let status = derive_retry(
                &mut ctx,
                1,
                &mut image,
                Some(false),
                |_| {
                    calls.set(calls.get() + 1);
                    if calls.get() < 3 {
                        Err(ALLOC)
                    } else {
                        let (fd, _peer) = UnixStream::pair().unwrap();
                        Ok(fd.into())
                    }
                },
                4,
                |guard| {
                    pauses.set(pauses.get() + 1);
                    guard
                },
                lock(),
            );
            assert_eq!(status, 0);
            assert_eq!((calls.get(), pauses.get()), (3, 2));
            assert_eq!(((*d).last_id, image.image_id, image.buf), (3, 2, 3));
            assert!((*s).backing.fd >= 0);
            assert_eq!(release_image(d, image.image_id), 0);
            assert_eq!((*s).backing.fd, -1);

            // A persistent failure still reports ALLOCATION_FAILED after the
            // bounded attempts, without changing any state.
            let calls = Cell::new(0u32);
            let pauses = Cell::new(0u32);
            let mut image: VAImage = std::mem::zeroed();
            let status = derive_retry(
                &mut ctx,
                1,
                &mut image,
                Some(false),
                |_| {
                    calls.set(calls.get() + 1);
                    Err(ALLOC)
                },
                3,
                |guard| {
                    pauses.set(pauses.get() + 1);
                    guard
                },
                lock(),
            );
            assert_eq!(status, ALLOC);
            assert_eq!((calls.get(), pauses.get()), (3, 2));
            assert_eq!(((*d).last_id, image.image_id), (3, 0));
            assert_eq!((*s).backing.fd, -1);
            assert!(!upload_leased(s));
            let display = &raw mut ctx;
            assert_eq!(
                derive_retry(
                    display, 1, &mut image, Some(false), |_| Err(ALLOC), 2,
                    |guard| {
                        drop(guard);
                        assert_eq!(terminate(display), 0);
                        lock()
                    },
                    lock(),
                ),
                DISPLAY
            );
            assert!(ctx.pDriverData.is_null());
        }
    }

    #[test]
    fn completed_decode_derives_and_maps_its_own_backing_read_only() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).last_id = 1;
            (*d).decoder = std::ptr::NonNull::dangling().as_ptr();
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            (*s).id = 1;
            (*s).bound = true;
            let (fd, _peer) = UnixStream::pair().unwrap();
            let fd = fd.into_raw_fd();
            let mut pixel = 0u8;
            let ptr = (&raw mut pixel).cast::<c_void>();
            let mut out = null_mut();
            let mut image: VAImage = std::mem::zeroed();
            for (profile, width, height) in [
                (VAProfileH264High, 1920, 1080),
                (VAProfileJPEGBaseline, 1920, 1080),
                (VAProfileMPEG4Simple, 1920, 1080),
                (VAProfileMPEG4AdvancedSimple, 1920, 1080),
                (VAProfileMPEG4Simple, 720, 576),
                (VAProfileVP8Version0_3, 1920, 1080),
                (VAProfileVP9Profile0, 1920, 1080),
                (VAProfileMPEG2Simple, 704, 576),
                (VAProfileHEVCMain, HEVC_MAX.0, HEVC_MAX.1),
                (VAProfileHEVCMain, HEVC_POOL_MAX.0, HEVC_POOL_MAX.1),
                (VAProfileHEVCMain10, CC_VP9_P2_WIDTH, CC_VP9_P2_HEIGHT),
                (VAProfileHEVCMain10, CC_VP9_P2_WIDTH, CC_VP9_P2_ROWS),
                (VAProfileVP9Profile2, CC_VP9_P2_WIDTH, CC_VP9_P2_ROWS),
            ] {
                let hevc_main8 = profile == VAProfileHEVCMain;
                (*d).profile = profile;
                ((*d).width, (*d).height) = if hevc_main8
                    || matches!(profile, VAProfileHEVCMain10 | VAProfileVP9Profile2)
                {
                    HEVC_MAX
                } else {
                    (width, height)
                };
                ((*s).width, (*s).height) = (width, height);
                let hevc_main10 = profile == VAProfileHEVCMain10;
                let vp9_p2 = profile == VAProfileVP9Profile2;
                let split10 = hevc_main10 || vp9_p2;
                let layout = upload_layout(width, height).unwrap();
                let bytes = if split10 {
                    CC_VP9_P2_LOWER_OFFSET
                } else {
                    layout.size
                };
                (*s).backing = cc_backing {
                    fd,
                    size: if split10 { CC_VP9_P2_RESERVE } else { bytes },
                    pitch: layout.pitch,
                    uv_offset: layout.uv_offset,
                    width,
                    height,
                };
                (*s).vp9_p2_target = vp9_p2;
                (*s).hevc_main8_target = hevc_main8;
                (*s).hevc_main10_target = hevc_main10;
                let alloc = |_: &CcBacking| panic!("decoded image must use the original backing");
                (*s).token = 0;
                assert_eq!(derive(d, 1, &mut image, None, alloc), DECODE);
                (*s).token = 1;
                (*s).constructing = true;
                assert_eq!(derive(d, 1, &mut image, None, alloc), BUSY);
                (*s).constructing = false;
                (*s).result = DECODE;
                assert_eq!(derive(d, 1, &mut image, None, alloc), DECODE);
                (*s).result = 0;
                if vp9_p2 {
                    assert_eq!(derive(d, 1, &mut image, None, alloc), DECODE);
                    (*s).vp9_generation = 1;
                }
                (*s).hevc_main10_target = !hevc_main10;
                assert_eq!(derive(d, 1, &mut image, None, alloc), MEMORY);
                (*s).hevc_main10_target = hevc_main10;
                (*s).hevc_main8_target = !hevc_main8;
                assert_eq!(derive(d, 1, &mut image, None, alloc), MEMORY);
                (*s).hevc_main8_target = hevc_main8;
                if hevc_main8 || split10 {
                    (*s).backing.uv_offset -= width;
                    assert_eq!(derive(d, 1, &mut image, None, alloc), MEMORY);
                    (*s).backing.uv_offset += width;
                }
                if hevc_main8 {
                    (*s).backing.size += 1;
                    assert_eq!(derive(d, 1, &mut image, None, alloc), MEMORY);
                    (*s).backing.size -= 1;
                    (*s).imported = true;
                    assert_eq!(derive(d, 1, &mut image, None, alloc), MEMORY);
                    (*s).imported = false;
                }
                if split10 {
                    let page = cedar_abi::sysconf(cedar_abi::_SC_PAGESIZE as _);
                    if page <= 0 || i64::from(CC_VP9_P2_LOWER_OFFSET) % page as i64 != 0 {
                        assert_eq!(derive(d, 1, &mut image, None, alloc), MEMORY);
                        continue;
                    }
                }
                assert_eq!(derive(d, 1, &mut image, None, alloc), 0);
                assert_eq!(
                    (u32::from(image.width), u32::from(image.height)),
                    ((*d).width, (*d).height)
                );
                assert_eq!(image.format.fourcc, VA_FOURCC_NV12);
                let pitch = width.next_multiple_of(32);
                assert_eq!(image.pitches, [pitch, pitch, 0]);
                assert_eq!(image.offsets, [0, pitch * height.next_multiple_of(32), 0]);
                assert_eq!(image.data_size, bytes);
                assert_eq!(upload_buffer_size(d, image.buf), Some(bytes));
                for flags in [
                    VA_MAPBUFFER_FLAG_DEFAULT,
                    VA_MAPBUFFER_FLAG_WRITE,
                    VA_MAPBUFFER_FLAG_READ | VA_MAPBUFFER_FLAG_WRITE,
                ] {
                    let access = upload_access(flags).ok().unwrap();
                    assert_eq!(
                        map(s, &mut out, access, |_, _, _| panic!("not writable")),
                        FLAG
                    );
                }
                assert_eq!(
                    map(s, &mut out, UploadAccess::Read, |f, n, access| {
                        assert_eq!((f, n), (fd, bytes));
                        assert!(matches!(access, UploadAccess::Read));
                        Ok(ptr)
                    }),
                    0
                );
                assert_eq!(out, ptr);
                assert_eq!(release_image(d, image.image_id), BUSY);
                for status in [OPERATION, 0] {
                    assert_eq!(
                        unmap_with(
                            d, s,
                            |f, access| {
                                assert_eq!(f, fd);
                                assert!(matches!(access, UploadAccess::Read));
                                status
                            },
                            |_, _| panic!("the mapping stays cached while END is retried"),
                        ),
                        status
                    );
                    assert_eq!((*s).upload.sync_open, status != 0);
                    assert!((*s).upload.map.is_null());
                }
                assert_eq!((*s).backing.fd, fd);
                assert_eq!(release_image(d, image.image_id), 0);
                assert!(!upload_leased(s));
                assert!(!upload_owned(s));
                assert_eq!((*s).backing.fd, fd);
                if split10 {
                    assert_eq!((*s).backing.size, CC_VP9_P2_RESERVE);
                }
                // Reclaim the mock pointer without passing stack memory to munmap.
                assert_eq!(take_cpu_map(s, bytes), ptr);
            }
            cc_surface_drop(&raw mut (*s).backing);
            free(d.cast());
        }
    }

    unsafe fn readback_map(fd: RawFd, size: u32) -> *mut c_void {
        let map = cedar_abi::mmap(
            null_mut(), size as _, cedar_abi::PROT_READ as _, cedar_abi::MAP_SHARED as _, fd, 0,
        );
        assert_ne!(map as usize, usize::MAX);
        map
    }

    #[test]
    fn read_only_cpu_map_cache_reuses_only_the_same_backing() {
        unsafe {
            let mut surface: Surface = std::mem::zeroed();
            let s = &raw mut surface;
            let fd = cedar_abi::memfd_create(c"map-cache".as_ptr(), cedar_abi::MFD_CLOEXEC as _);
            assert!(fd >= 0);
            assert_eq!(cedar_abi::ftruncate(fd, 8192), 0);
            (*s).backing.fd = fd;
            let ptr = readback_map(fd, 4096);

            assert!(take_cpu_map(s, 4096).is_null());
            keep_cpu_map(s, ptr, 4096);
            assert_eq!(take_cpu_map(s, 4096), ptr);

            // Reusing a longer map would lose its original munmap length.
            keep_cpu_map(s, ptr, 4096);
            assert!(take_cpu_map(s, 8192).is_null());
            keep_cpu_map(s, readback_map(fd, 8192), 8192);
            assert!(take_cpu_map(s, 4096).is_null());

            // A replaced backing (different fd) invalidates the entry.
            keep_cpu_map(s, readback_map(fd, 4096), 4096);
            (*s).cpu_map_fd = -1;
            assert!(take_cpu_map(s, 4096).is_null());

            keep_cpu_map(s, readback_map(fd, 4096), 4096);
            purge_cpu_map(s);
            assert!((*s).cpu_map.is_null());
            assert_eq!((*s).cpu_map_size, 0);
            cc_surface_drop(&raw mut (*s).backing);
        }
    }

    #[test]
    fn display_teardown_releases_idle_readback_mappings() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let s = &raw mut (*d).surfaces[0];
            let fd = cedar_abi::memfd_create(c"readback".as_ptr(), cedar_abi::MFD_CLOEXEC as _);
            assert!(fd >= 0);
            assert_eq!(cedar_abi::ftruncate(fd, 4096), 0);
            // Another thread can reuse the address as soon as munmap returns.
            let inode = backing_identity(fd).unwrap().1.to_string();
            let mapped = || std::fs::read_to_string("/proc/self/maps").unwrap().lines().any(|line| {
                line.contains("/memfd:readback") && line.split_whitespace().nth(4) == Some(&inode)
            });
            (*s).backing.fd = fd;
            keep_cpu_map(s, readback_map(fd, 4096), 4096);
            assert!(mapped());
            cleanup_uploads(d);
            assert!((*s).cpu_map.is_null());
            assert_eq!((*s).cpu_map_size, 0);
            assert!(!mapped());
            cc_surface_drop(&raw mut (*s).backing);
            free(d.cast());
        }
    }

    #[test]
    fn image_backing_cache_is_geometry_exact_and_bounded() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let (fd, mut peer) = UnixStream::pair().unwrap();
            let fd = fd.into_raw_fd();
            let cached = cc_backing {
                fd,
                size: 4096,
                pitch: 64,
                uv_offset: 2048,
                width: 64,
                height: 32,
            };
            cache_image_backing(d, cached);

            let mismatch = CcBacking {
                fd: -1,
                size: cached.size,
                pitch: cached.pitch,
                uv_offset: cached.uv_offset,
                width: 128,
                height: cached.height,
            };
            assert!(take_image_backing(d, &mismatch).is_none());
            peer.set_nonblocking(true).unwrap();
            assert_eq!(std::io::Read::read(&mut peer, &mut [0]).unwrap(), 0);

            let (fd, _peer) = UnixStream::pair().unwrap();
            let fd = fd.into_raw_fd();
            cache_image_backing(d, cc_backing { fd, ..cached });
            let layout = CcBacking {
                fd: -1,
                size: cached.size,
                pitch: cached.pitch,
                uv_offset: cached.uv_offset,
                width: cached.width,
                height: cached.height,
            };
            let cached = take_image_backing(d, &layout).expect("matching backing");
            assert_eq!(cached.fd, fd);
            let mut cached = cached;
            cc_surface_drop(&mut cached);
            assert_eq!((*d).image_cache.size, 0);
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
            let d = null_mut(); // This fixture has only an upload surface.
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
                data_size: 4096,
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
            assert_eq!(unmap_with(d, s, end_read, |_, _| 0), 0);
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
                    d, s,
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
            assert_eq!(unmap_with(d, s, end_read, |_, _| 0), 0);
            assert!(!upload_encode_input(s)); // live image still excludes Begin
            (*s).upload.image_id = 0;
            assert!(upload_encode_input(s));
            assert_eq!((*s).backing.fd, fd);
            (*s).upload.image_id = 2;
            assert_eq!(map(s, &mut out, read, map_read), 0);
            assert_eq!(unmap_with(d, s, end_read, |_, _| OPERATION), OPERATION);
            assert_eq!((*s).upload.map, ptr);
            assert_eq!(unmap_with(d, s, |_, _| panic!("END already ran"), |_, _| 0), 0);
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
                    d, s,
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
