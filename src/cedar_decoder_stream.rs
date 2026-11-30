use super::*;
use crate::va_caps::{cc_rs_jpeg_decode_size, cc_rs_mpeg4_decode_size};

#[cfg(all(test, feature = "surface"))]
#[path = "cedar_decoder_tests.rs"]
mod tests;

macro_rules! log {
    ($($args:tt)*) => {{
        // Match the old diagnostic-only stderr writes: a broken stderr
        // must never unwind or abort through an SDK callback.
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($args)*);
    }};
}

pub(super) const P2_WIDTH: u32 = CC_VP9_P2_WIDTH;
pub(super) const P2_HEIGHT: u32 = CC_VP9_P2_HEIGHT;
pub(super) const P2_ROWS: u32 = CC_VP9_P2_ROWS;
const MAIN8_WIDTH: u32 = 3840;
const MAIN8_HEIGHT: u32 = 2160;
const MAIN8_ROWS: u32 = 2176;
const MAIN8_UV: u32 = MAIN8_WIDTH * MAIN8_ROWS;
const MAIN8_END: u32 = MAIN8_UV * 3 / 2;
const MAX_VP8_TAG: usize = 10;
const P2_IDLE_MAX: usize = 11;
const HEVC_IDLE_MAX: usize = 4;
const JPEG_IDLE_MAX: usize = 3;
const IOVA_OFF: u8 = 1;
const IOVA_ON: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    dev: u64,
    ino: u64,
}

struct Slot {
    b: Backing,
    iommu: user_iommu_param,
    identity: Identity,
    mapping: *mut c_void,
    fbm: *mut c_void,
    picture: *mut VideoPicture,
    orig_y: *mut c_char,
    orig_uv: *mut c_char,
    orig_phy_y: size_addr,
    orig_phy_uv: size_addr,
    orig_fd: c_int,
    detached: bool,
    iova_mapped: bool,
    // Per-lease completion and returns, also used by the JPEG cache.
    hevc_complete: bool,
    hevc_display_returned: bool,
    hevc_decoder_returned: bool,
    phys_offset: u32,
}

pub(super) struct Stream {
    api: *const cc_stream_codec_api,
    codec: cc_codec_id,
    ve: *mut VeOpsS,
    ve_self: *mut c_void,
    slots: [Slot; MAX_HELD],
    pending: *mut Slot,
    selected: *mut VideoPicture,
    last_token: i64,
    vp8_confirmed: bool,
    vp9_p2: bool,
    hevc_main8: bool,
    hevc_main10: bool,
    hevc_ip_iova: u8,
    hevc_ip_length4: bool,
    hevc_idr_reset: bool,
    hevc_fbm: *mut c_void,
    jpeg_iova_reuse: bool,
    jpeg_iova_stats: bool,
    jpeg_fbm: *mut c_void,
    failed: bool,
    drop_idle: bool,
    iova_gets: u64,
    iova_frees: u64,
    iova_hits: u64,
    iova_free_errors: u64,
    #[cfg(feature = "sbm-wakeup")]
    wake_owner: bool,
    #[cfg(feature = "sbm-wakeup")]
    wake_trace: bool,
    #[cfg(feature = "sbm-wakeup")]
    wake_armed: u64,
    #[cfg(feature = "sbm-wakeup")]
    wake_claimed: u64,
    #[cfg(feature = "sbm-wakeup")]
    wake_extra: u64,
}

unsafe fn slot_at(s: *mut Stream, i: usize) -> *mut Slot {
    addr_of_mut!((*s).slots).cast::<Slot>().add(i)
}

unsafe fn stream_of(d: *const Decoder) -> *mut Stream {
    if d.is_null() {
        null_mut()
    } else {
        (*d).stream
    }
}

unsafe fn phy_offset(s: *const Stream) -> u32 {
    // CdcVeGetPhyOffset is inline. The slots are checked at initialization.
    (*(*s).ve).getPhyOffset.unwrap_unchecked()((*s).ve_self)
}

unsafe fn detach(slot: *mut Slot) {
    let p = (*slot).picture;
    (*p).pData0 = (*slot).orig_y;
    (*p).pData1 = (*slot).orig_uv;
    (*p).phyYBufAddr = (*slot).orig_phy_y;
    (*p).phyCBufAddr = (*slot).orig_phy_uv;
    (*p).nBufFd = (*slot).orig_fd;
    (*slot).picture = null_mut();
    (*slot).detached = true;
}

unsafe fn split10_layout(p: *const VideoPicture, b: *const Backing, complete: bool) -> bool {
    let mut planes = picture_planes(p);
    let crop = picture_crop(p);
    // Byte Y/C planes plus the implicit lower2 tail; no third plane redirected.
    planes.linear_nv12 = c_int::from(
        (*p).ePixelFormat == PIXEL_FORMAT_NV12 as _
            && (*p).bEnableAfbcFlag == 0
            && (*p).nAfbcSize == 0
            && (*p).pData2.is_null()
            && (*p).pData3.is_null(),
    );
    (*p).nWidth == P2_WIDTH as _
        && (*p).nHeight == P2_ROWS as _
        && (*p).b10BitPicFlag == 1
        && (*p).nLower2BitBufSize == CC_VP9_P2_LOWER_SIZE as _
        && (*p).nLower2BitBufOffset == CC_VP9_P2_LOWER_OFFSET as _
        && (*p).nLower2BitBufStride == CC_VP9_P2_LOWER_STRIDE as _
        && (*p).nBufSize == CC_VP9_P2_SPLIT_END as _
        && (*b).size >= CC_VP9_P2_RESERVE
        && (*p).phyYBufAddr & 1023 == 0
        && cc_rust_bind_picture(&planes, b, (*p).phyYBufAddr as u64, (*p).phyCBufAddr as u64) != 0
        && ((!complete
            && crop.frame_error == 0
            && crop.left == 0
            && crop.top == 0
            && crop.right == 0
            && crop.bottom == 0)
            || cc_rust_picture_complete(&crop, P2_WIDTH, P2_HEIGHT) != 0)
}

unsafe fn split10_bound_layout(
    s: *const Stream,
    slot: *const Slot,
    p: *const VideoPicture,
) -> bool {
    let offset = phy_offset(s);
    p == (*slot).picture
        && (*p).pData0 == (*slot).mapping.cast()
        && (*p).nBufFd == (*slot).iommu.fd
        && (*p).phyYBufAddr as u64
            == u64::from((*slot).iommu.iommu_addr).wrapping_sub(u64::from(offset))
        && ((*s).hevc_ip_iova != IOVA_ON
            || (*p).pData1
                == (*slot)
                    .mapping
                    .cast::<c_char>()
                    .add((*slot).b.uv_offset as usize))
        && split10_layout(p, addr_of!((*slot).b), true)
}

unsafe fn main8_layout(p: *const VideoPicture, b: *const Backing, complete: bool) -> bool {
    let planes = picture_planes(p);
    let crop = picture_crop(p);
    (*p).nWidth == MAIN8_WIDTH as _
        && (*p).nHeight == MAIN8_ROWS as _
        && (*p).nBufSize == MAIN8_END as _
        && (*b).pitch == MAIN8_WIDTH
        && (*b).uv_offset == MAIN8_UV
        && (*b).size >= MAIN8_END
        && cc_rust_bind_picture(&planes, b, (*p).phyYBufAddr as u64, (*p).phyCBufAddr as u64) != 0
        && ((!complete
            && crop.frame_error == 0
            && (crop.left, crop.top, crop.right, crop.bottom) == (0, 0, 0, 0))
            || cc_rust_picture_complete(&crop, MAIN8_WIDTH, MAIN8_HEIGHT) != 0)
}

unsafe fn main8_bound_layout(s: *const Stream, slot: *const Slot, p: *const VideoPicture) -> bool {
    let offset = phy_offset(s);
    let y = (*slot).iommu.iommu_addr.wrapping_sub(offset);
    p == (*slot).picture
        && (*slot).fbm == (*s).hevc_fbm
        && (*slot).iova_mapped
        && (*slot).phys_offset == offset
        && valid_span((*slot).iommu.iommu_addr, offset, MAIN8_END, false)
        && !(*slot).mapping.is_null()
        && (*p).nBufFd == (*slot).iommu.fd
        && identity((*p).nBufFd) == Some((*slot).identity)
        && (*p).pData0 == (*slot).mapping.cast()
        && (*p).pData1 == (*slot).mapping.cast::<c_char>().add(MAIN8_UV as usize)
        && (*p).phyYBufAddr as u64 == u64::from(y)
        && (*p).phyCBufAddr as u64 == u64::from(y) + u64::from(MAIN8_UV)
        && main8_layout(p, addr_of!((*slot).b), true)
}

unsafe fn split10_rejected(s: *const Stream, stage: &str, p: *const VideoPicture) {
    let label = if (*s).hevc_main10 {
        "HEVC Main10"
    } else {
        "VP9 P2"
    };
    log!(
        "cedarc {label}: rejected {stage}: format={} size={}x{} pitch={} buf={} \
         crop={},{}..{},{} split10={} lower={}/{}/{} AFBC={}/{}",
        (*p).ePixelFormat,
        (*p).nWidth,
        (*p).nHeight,
        (*p).nLineStride,
        (*p).nBufSize,
        (*p).nLeftOffset,
        (*p).nTopOffset,
        (*p).nRightOffset,
        (*p).nBottomOffset,
        (*p).b10BitPicFlag,
        (*p).nLower2BitBufSize,
        (*p).nLower2BitBufOffset,
        (*p).nLower2BitBufStride,
        (*p).bEnableAfbcFlag,
        (*p).nAfbcSize,
    );
}

unsafe extern "C" fn bind_picture(
    opaque: *mut c_void,
    fbm: *mut c_void,
    p: *mut VideoPicture,
) -> c_int {
    let s = opaque.cast::<Stream>();
    let slot = (*s).pending;
    let hevc = (*s).hevc_main8 || (*s).hevc_main10;
    if slot.is_null()
        || !(*s).selected.is_null()
        || (hevc && !(*s).hevc_fbm.is_null() && (*s).hevc_fbm != fbm)
        || ((*s).hevc_main8 && ((*s).failed || fbm.is_null() || p.is_null()))
        || ((*s).jpeg_iova_reuse
            && ((*s).failed
                || (*s).drop_idle
                || fbm.is_null()
                || p.is_null()
                || (!(*s).jpeg_fbm.is_null() && (*s).jpeg_fbm != fbm)))
    {
        if (*s).vp9_p2 {
            log!("cedarc VP9 P2: FBM binding is absent or ambiguous");
        }
        if (*s).hevc_main10 {
            log!("cedarc HEVC Main10: absent or multiple FBM targets");
        }
        if (*s).hevc_main8 {
            log!("cedarc HEVC Main8: absent or multiple FBM targets");
        }
        (*s).failed = true;
        return -1;
    }
    let split10 = (*s).vp9_p2 || (*s).hevc_main10;
    let valid = if split10 {
        split10_layout(p, addr_of!((*slot).b), false)
            && (*p).nBufFd >= 0
            && lseek((*p).nBufFd, 0, SEEK_END as _) >= i64::from(CC_VP9_P2_SPLIT_END)
    } else if (*s).hevc_main8 {
        main8_layout(p, addr_of!((*slot).b), false)
    } else {
        cc_rust_bind_picture(
            &picture_planes(p),
            addr_of!((*slot).b),
            (*p).phyYBufAddr as u64,
            (*p).phyCBufAddr as u64,
        ) != 0
    };
    if !valid {
        if split10 {
            split10_rejected(s, "FBM request before binding", p);
        }
        if (*s).hevc_main8 {
            log!("cedarc HEVC Main8: rejected FBM layout before binding");
        }
        (*s).failed = true;
        return -1;
    }
    let offset = phy_offset(s);
    if ((*s).hevc_main8 || (*s).hevc_ip_iova == IOVA_ON || (*s).jpeg_iova_reuse)
        && ((*s).failed || (*slot).phys_offset != offset)
    {
        (*s).failed = true;
        return -1;
    }
    (*slot).fbm = fbm;
    if hevc {
        (*s).hevc_fbm = fbm;
    }
    (*slot).picture = p;
    (*slot).orig_y = (*p).pData0;
    (*slot).orig_uv = (*p).pData1;
    (*slot).orig_phy_y = (*p).phyYBufAddr;
    (*slot).orig_phy_uv = (*p).phyCBufAddr;
    (*slot).orig_fd = (*p).nBufFd;
    (*p).pData0 = (*slot).mapping.cast();
    (*p).pData1 = (*slot)
        .mapping
        .cast::<c_char>()
        .add((*slot).b.uv_offset as usize);
    // Reference setup reloads these fields. The implicit lower2 offset is
    // (C-Y)+pitch*rows/2, relative to the live Y base.
    (*p).phyYBufAddr = (*slot).iommu.iommu_addr.wrapping_sub(offset) as _;
    (*p).phyCBufAddr = (*p).phyYBufAddr.wrapping_add((*slot).b.uv_offset as _);
    (*p).nBufFd = (*slot).iommu.fd;
    if (*s).jpeg_iova_reuse {
        (*s).jpeg_fbm = fbm;
    }
    (*s).selected = p;
    0
}

unsafe extern "C" fn picture_returned(opaque: *mut c_void, fbm: *mut c_void, p: *mut VideoPicture) {
    let s = opaque.cast::<Stream>();
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).picture.is_null() && (*slot).picture == p && (*slot).fbm == fbm {
            // Only the callback following SDK FbmReturnBuffer proves return.
            if hevc_idle_enabled(s)
                || ((*s).jpeg_iova_reuse
                    && (*s).pending == slot
                    && (*s).selected == p
                    && (*s).jpeg_fbm == fbm)
            {
                (*slot).hevc_decoder_returned = true;
            }
            detach(slot);
            break;
        }
    }
}

unsafe extern "C" fn fbm_destroying(opaque: *mut c_void, fbm: *mut c_void) {
    let s = opaque.cast::<Stream>();
    revoke(s);
    if (*s).vp9_p2 {
        (*s).drop_idle = true;
    }
    if (*s).hevc_main10 && (*s).hevc_fbm == fbm {
        if (*s).hevc_ip_iova == IOVA_ON {
            (*s).drop_idle = true;
        }
        if (*s).hevc_idr_reset {
            (*s).hevc_fbm = null_mut();
        } else {
            (*s).failed = true; // No unsolicited pool changes.
        }
    }
    if (*s).hevc_main8 && (*s).hevc_fbm == fbm {
        (*s).failed = true; // A new pool must never replace the pinned pool.
        (*s).drop_idle = true; // Reap only after returning from the SDK.
    }
    if (*s).jpeg_iova_reuse && !fbm.is_null() && (*s).jpeg_fbm == fbm {
        (*s).failed = true;
        (*s).drop_idle = true;
        // SDK return may already have detached the selected picture.
        (*s).selected = null_mut();
    }
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).picture.is_null() && (*slot).fbm == fbm {
            if (*s).selected == (*slot).picture {
                (*s).selected = null_mut();
            }
            detach(slot);
        }
    }
}

unsafe extern "C" fn vp8_result(opaque: *mut c_void, status: c_int) {
    let s = opaque.cast::<Stream>();
    // A later successful ISR cannot hide an earlier failure.
    if (*s).codec != CC_CODEC_VP8
        || (*s).pending.is_null()
        || (*s).selected.is_null()
        || status != 1
    {
        (*s).failed = true;
    } else {
        (*s).vp8_confirmed = true;
    }
}

fn decoder_scope(s: *mut Stream) -> cc_fbm_scope {
    cc_fbm_scope {
        opaque: s.cast(),
        request: Some(bind_picture),
        returned: Some(picture_returned),
        destroy: Some(fbm_destroying),
        vp8_result: Some(vp8_result),
    }
}

unsafe fn dispose_slot(s: *mut Stream, slot: *mut Slot) {
    let jpeg_iova = (*s).jpeg_iova_reuse || (*s).jpeg_iova_stats;
    let free_iova = if (*s).vp9_p2 || (*s).hevc_main8 || (*s).hevc_main10 || jpeg_iova {
        (*slot).iova_mapped
    } else {
        (*slot).iommu.iommu_addr != 0
    };
    if free_iova {
        let rc =
            (*(*s).ve).freeIommuAddr.unwrap_unchecked()((*s).ve_self, addr_of_mut!((*slot).iommu));
        if (*s).vp9_p2 || (*s).hevc_main8 || (*s).hevc_ip_iova != 0 || jpeg_iova {
            let free_failed = rc < 0 || (jpeg_iova && rc != 0);
            (*s).iova_frees += 1;
            (*s).iova_free_errors += u64::from(free_failed);
            if free_failed {
                (*s).failed = true;
                (*s).drop_idle = true;
            }
        }
        if (*s).hevc_main10 && rc < 0 {
            log!("cedarc HEVC Main10: FREE IOVA failed");
            (*s).failed = true;
        }
        if (*s).hevc_main8 && rc < 0 {
            log!("cedarc HEVC Main8: FREE IOVA failed");
        }
    }
    if !(*slot).mapping.is_null() {
        munmap((*slot).mapping, (*slot).b.size as usize);
    }
    close((*slot).iommu.fd);
    slot.write(zeroed());
}

unsafe fn hevc_idle_enabled(s: *const Stream) -> bool {
    (*s).hevc_main8 || (*s).hevc_ip_iova == IOVA_ON
}

unsafe fn returned_idle_mapping(s: *const Stream, slot: *const Slot, fbm: *mut c_void) -> bool {
    !fbm.is_null()
        && !(*s).failed
        && !(*s).drop_idle
        && (*s).pending.is_null()
        && (*s).selected.is_null()
        && (*slot).fbm == fbm
        && !(*slot).mapping.is_null()
        && (*slot).iova_mapped
        && (*slot).iommu.fd >= 0
        && (*slot).hevc_complete
        && (*slot).hevc_decoder_returned
        && (*slot).hevc_display_returned
        && (*slot).detached
        && (*slot).picture.is_null()
}

unsafe fn hevc_idle_mapping(s: *const Stream, slot: *const Slot) -> bool {
    hevc_idle_enabled(s) && returned_idle_mapping(s, slot, (*s).hevc_fbm)
}

unsafe fn jpeg_idle_mapping(s: *const Stream, slot: *const Slot) -> bool {
    (*s).jpeg_iova_reuse && returned_idle_mapping(s, slot, (*s).jpeg_fbm)
}

unsafe fn reap_slots(s: *mut Stream) {
    let hevc_limit = if !(*s).hevc_main8 && wake_owns(s) {
        11
    } else {
        HEVC_IDLE_MAX
    };
    let jpeg_iova = (*s).jpeg_iova_reuse || (*s).jpeg_iova_stats;
    let dropping_idle = (*s).drop_idle;
    let mut kept = 0;
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).detached || slot == (*s).pending {
            continue;
        }
        if ((*s).vp9_p2 && !(*s).drop_idle && kept < P2_IDLE_MAX)
            || (hevc_idle_mapping(s, slot) && kept < hevc_limit)
            || (jpeg_idle_mapping(s, slot) && kept < JPEG_IDLE_MAX)
        {
            kept += 1;
        } else {
            dispose_slot(s, slot);
            if jpeg_iova && !dropping_idle && (*s).failed {
                break; // Reset before releasing the remaining leases.
            }
        }
    }
    // A FREE error can occur after earlier idle entries were kept.
    if hevc_idle_enabled(s) && (*s).failed && kept != 0 {
        reap_slots(s);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_discard_vp9_idle(d: *mut Decoder) {
    let s = stream_of(d);
    if s.is_null() || !(*s).vp9_p2 {
        return;
    }
    (*s).drop_idle = true;
    reap_slots(s);
    (*s).drop_idle = (*s).failed;
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_discard_hevc_ip_idle(d: *mut Decoder) {
    let s = stream_of(d);
    if s.is_null() {
        return;
    }
    revoke(s);
    if !hevc_idle_enabled(s) {
        return;
    }
    let drop_idle = (*s).drop_idle;
    (*s).drop_idle = true;
    reap_slots(s);
    (*s).drop_idle = drop_idle || (*s).failed;
}

unsafe fn reset_bindings(d: *mut Decoder) {
    let s = (*d).stream;
    revoke(s);
    if (*s).jpeg_iova_reuse {
        // Deliberate reset invalidates the pin and all return evidence.
        (*s).jpeg_fbm = null_mut();
        (*s).selected = null_mut();
        (*s).drop_idle = true;
    }
    // Caller holds SDK scope; quiesce references before restoring vendor
    // fields. FREE must precede destruction of the same VE context.
    (*(*s).api).reset.unwrap_unchecked()((*d).decoder);
    (*s).drop_idle = true;
    (*s).pending = null_mut();
    (*s).selected = null_mut();
    detach_bound(s);
    reap_slots(s);
    if (*s).jpeg_iova_reuse {
        (*s).drop_idle = (*s).failed;
    }
}

unsafe fn detach_bound(s: *mut Stream) {
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).picture.is_null() {
            detach(slot);
        }
    }
}

fn env_is(name: &str, value: &str) -> bool {
    std::env::var_os(name).is_some_and(|option| option == value)
}

unsafe fn wake_owns(_s: *const Stream) -> bool {
    #[cfg(feature = "sbm-wakeup")]
    {
        return (*_s).wake_owner;
    }
    #[cfg(not(feature = "sbm-wakeup"))]
    {
        false
    }
}

unsafe fn revoke(_s: *const Stream) {
    #[cfg(feature = "sbm-wakeup")]
    if (*_s).wake_owner {
        wake::revoke();
    }
}

#[no_mangle]
pub extern "C" fn cc_stream_can_open_codec(codec: cc_codec_id) -> c_int {
    // Unverified codec/FBM pairings are not advertised.
    c_int::from(matches!(
        codec,
        CC_CODEC_H264
            | CC_CODEC_JPEG
            | CC_CODEC_MPEG2
            | CC_CODEC_VP9
            | CC_CODEC_VP8
            | CC_CODEC_MPEG4
    ))
}

#[no_mangle]
pub extern "C" fn cc_stream_can_open_hevc_main10() -> c_int {
    unsafe { hevc_matched_runtime_ready() }
}

#[no_mangle]
pub extern "C" fn cc_stream_can_open_hevc_main8() -> c_int {
    unsafe { hevc_matched_runtime_ready() }
}

enum HevcMode {
    None,
    Main8,
    Main10,
}

unsafe fn stream_open(
    out: *mut *mut Decoder,
    w: u32,
    h: u32,
    codec: cc_codec_id,
    p2: bool,
    hevc: HevcMode,
) -> c_int {
    if out.is_null() {
        return -1;
    }
    out.write(null_mut());
    let main8 = matches!(hevc, HevcMode::Main8);
    let main10 = matches!(hevc, HevcMode::Main10);
    if main8 {
        if codec != CC_CODEC_H265
            || w != MAIN8_WIDTH
            || h != MAIN8_HEIGHT
            || cc_stream_can_open_hevc_main8() == 0
        {
            return -1;
        }
    } else if main10 {
        if codec != CC_CODEC_H265 || w != 3840 || h != 2160 || cc_stream_can_open_hevc_main10() == 0
        {
            return -1;
        }
    } else if cc_stream_can_open_codec(codec) == 0
        || (if p2 {
            codec != CC_CODEC_VP9
                || w != P2_WIDTH
                || h != P2_HEIGHT
                || cc_stream_vp9_p2_runtime_ready() == 0
        } else {
            w < 16 || h < 16 || (w | h) & 1 != 0 || w > 1920 || h > 1088
        })
    {
        return -1;
    }
    if codec == CC_CODEC_JPEG && !cc_rs_jpeg_decode_size(w, h) {
        return -1;
    }
    if codec == CC_CODEC_MPEG2 && ((w | h) & 31 != 0 || w > 704 || h > 576) {
        return -1;
    }
    if codec == CC_CODEC_MPEG4 {
        let caps = cc_stream_codec_caps(codec);
        if !cc_rs_mpeg4_decode_size(w, h)
            || caps.is_null()
            || (*caps).cedar_format != VIDEO_CODEC_FORMAT_XVID
            || CStr::from_ptr((*caps).plugin) != c"libawmpeg4normal.so"
        {
            return -1;
        }
    }
    let mut api = null();
    if cc_stream_codec_load(codec, &mut api) != 0 {
        return -1;
    }
    let jpeg_1080p = codec == CC_CODEC_JPEG && (w, h) == (1920, 1080);
    #[cfg(feature = "runtime-loader")]
    let jpeg_iova_ready = jpeg_1080p
        && crate::stream_codec::jpeg_iova_runtime_ready()
        && !env_is("LIBVA_CEDARC_JPEG_IOVA_REUSE", "0");
    #[cfg(not(feature = "runtime-loader"))]
    let jpeg_iova_ready = false;
    let d = calloc(1, size_of::<Decoder>() as _).cast::<Decoder>();
    if d.is_null() {
        return -1;
    }
    let s = calloc(1, size_of::<Stream>() as _).cast::<Stream>();
    if s.is_null() {
        free(d.cast());
        return -1;
    }
    (*d).stream = s;
    (*d).width = w;
    (*d).height = h;
    (*s).api = api;
    (*s).codec = codec;
    (*s).vp9_p2 = p2;
    (*s).hevc_main8 = main8;
    (*s).hevc_main10 = main10;
    (*s).jpeg_iova_stats = jpeg_1080p && env_is("LIBVA_CEDARC_JPEG_IOVA_STATS", "1");
    (*s).last_token = -1;
    if main10 {
        (*s).hevc_ip_length4 = !env_is("LIBVA_CEDARC_HEVC_IP_LENGTH4", "0");
        (*s).hevc_ip_iova = match std::env::var_os("LIBVA_CEDARC_HEVC_IP_IOVA_REUSE").as_deref() {
            Some(v) if v == "0" => IOVA_OFF,
            Some(v) if v == "1" => IOVA_ON,
            _ if (*s).hevc_ip_length4 => IOVA_ON,
            _ => 0,
        };
        #[cfg(feature = "sbm-wakeup")]
        {
            (*s).wake_owner = wake::open(
                w == 3840 && h == 2160 && (*s).hevc_ip_length4 && (*s).hevc_ip_iova == IOVA_ON,
            );
            (*s).wake_trace = (*s).wake_owner
                && std::env::var_os("LIBVA_TRACE").is_some_and(|val| !val.is_empty());
        }
    } else if main8 {
        // Annex B remains available for a diagnostic comparison.
        (*s).hevc_ip_length4 = !env_is("LIBVA_CEDARC_HEVC_MAIN8_LENGTH4", "0");
    }
    // A successful loader call validates the API slots for process lifetime.
    let decoder = (*api).create.unwrap_unchecked()();
    (*d).decoder = decoder;
    if !decoder.is_null() {
        let mut info: VideoStreamInfo = zeroed();
        info.eCodecFormat = (*(*api).caps).cedar_format as _;
        info.nWidth = w as _;
        info.nHeight = h as _;
        info.bIsFramePackage = 1;
        let mut cfg: VConfig = zeroed();
        cfg.eOutputPixelFormat = PIXEL_FORMAT_NV12 as _;
        cfg.eCtlAfbcMode = DISABLE_AFBC_ALL_SIZE as _;
        cfg.nVbvBufferSize = VBV_SIZE;
        if p2 {
            cfg.bConvertVp910bitTo8bit = 1;
            cfg.eSecOutputPixelFormat = PIXEL_FORMAT_NV12 as _;
        }
        if codec == CC_CODEC_H264 {
            // Packetized path removes VCL lookahead without draining the DPB.
            cfg.commonConfigFlag = IS_MIRACAST_STREAM as _;
        }
        // JPEG FBM aligns to 16; keep the original SOF height unpadded.
        cfg.nAlignStride = if codec == CC_CODEC_JPEG { 16 } else { 32 };
        cfg.nDisplayHoldingFrameBufferNum = 2;
        cfg.nDecodeSmoothFrameBufferNum = 2;
        let initialized = (*api).init.unwrap_unchecked()(decoder, &mut info, &mut cfg) == 0;
        let single_linear_nv12 = cfg.bSecOutputEn == 0
            && cfg.bScaleDownEn == 0
            && cfg.bRotationEn == 0
            && cfg.nHorizonScaleDownRatio == 0
            && cfg.nVerticalScaleDownRatio == 0
            && cfg.nSecHorizonScaleDownRatio == 0
            && cfg.nSecVerticalScaleDownRatio == 0
            && cfg.eOutputPixelFormat == PIXEL_FORMAT_NV12 as _
            && cfg.eCtlAfbcMode == DISABLE_AFBC_ALL_SIZE as _;
        if initialized
            && !cfg.veOpsS.is_null()
            && !cfg.pVeOpsSelf.is_null()
            && (*cfg.veOpsS).getIommuAddr.is_some()
            && (*cfg.veOpsS).freeIommuAddr.is_some()
            && (*cfg.veOpsS).getPhyOffset.is_some()
            && (!(p2 || main8 || main10) || single_linear_nv12)
        {
            (*s).jpeg_iova_reuse = jpeg_iova_ready && single_linear_nv12;
            (*s).ve = cfg.veOpsS;
            (*s).ve_self = cfg.pVeOpsSelf;
            out.write(d);
            return 0;
        }
        (*api).destroy.unwrap_unchecked()(decoder);
    }
    free(s.cast());
    free(d.cast());
    -1
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_open_codec(
    out: *mut *mut Decoder,
    w: u32,
    h: u32,
    codec: cc_codec_id,
) -> c_int {
    stream_open(out, w, h, codec, false, HevcMode::None)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_open_vp9_p2(out: *mut *mut Decoder, w: u32, h: u32) -> c_int {
    stream_open(out, w, h, CC_CODEC_VP9, true, HevcMode::None)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_open_hevc_main8(
    out: *mut *mut Decoder,
    w: u32,
    h: u32,
) -> c_int {
    stream_open(out, w, h, CC_CODEC_H265, false, HevcMode::Main8)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_open_hevc_main10(
    out: *mut *mut Decoder,
    w: u32,
    h: u32,
) -> c_int {
    stream_open(out, w, h, CC_CODEC_H265, false, HevcMode::Main10)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_hevc_length4(d: *const Decoder) -> c_int {
    let s = stream_of(d);
    c_int::from(!s.is_null() && (*s).hevc_ip_length4)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_open(
    out: *mut *mut Decoder,
    w: u32,
    h: u32,
    hevc: c_int,
) -> c_int {
    cc_stream_open_codec(
        out,
        w,
        h,
        if hevc != 0 {
            CC_CODEC_H265
        } else {
            CC_CODEC_H264
        },
    )
}

unsafe fn identity(fd: c_int) -> Option<Identity> {
    let mut st = MaybeUninit::<stat>::uninit();
    (fstat(fd, st.as_mut_ptr()) == 0).then(|| Identity {
        dev: (*st.as_ptr()).st_dev as u64,
        ino: (*st.as_ptr()).st_ino as u64,
    })
}

unsafe fn same_geometry(a: *const Backing, b: *const Backing) -> bool {
    (*a).size == (*b).size
        && (*a).pitch == (*b).pitch
        && (*a).uv_offset == (*b).uv_offset
        && (*a).width == (*b).width
        && (*a).height == (*b).height
}

fn valid_span(iova: u32, offset: u32, end: u32, aligned: bool) -> bool {
    cc_rust_iova_span(iova, offset, end) != 0 && (!aligned || iova.wrapping_sub(offset) & 1023 == 0)
}

unsafe fn map_target(d: *mut Decoder, b: *const Backing, busy: &mut bool) -> *mut Slot {
    let s = (*d).stream;
    let split10 = (*s).vp9_p2 || (*s).hevc_main10;
    let jpeg_reuse = (*s).jpeg_iova_reuse;
    let jpeg_iova = jpeg_reuse || (*s).jpeg_iova_stats;
    let mut plane_end = 0;
    let layout = if split10 {
        if !(*s).pending.is_null()
            || !matches!((*b).height, P2_HEIGHT | P2_ROWS)
            || (*b).size < CC_VP9_P2_RESERVE
        {
            return null_mut();
        }
        let layout = cc_rust_stream_backing(b, P2_WIDTH, (*b).height, &mut plane_end);
        plane_end = CC_VP9_P2_RESERVE;
        layout
    } else if (*s).hevc_main8 {
        if (*s).failed
            || !(*s).pending.is_null()
            || !matches!((*b).height, MAIN8_HEIGHT | MAIN8_ROWS)
        {
            return null_mut();
        }
        let layout = cc_rust_stream_backing(b, MAIN8_WIDTH, (*b).height, &mut plane_end);
        if plane_end != MAIN8_END {
            return null_mut();
        }
        layout
    } else if (*s).codec == CC_CODEC_JPEG {
        cc_rust_jpeg_stream_backing(b, (*d).width, (*d).height, &mut plane_end)
    } else {
        cc_rust_stream_backing(b, (*d).width, (*d).height, &mut plane_end)
    };
    if layout != 0 {
        return null_mut();
    }
    let Some(wanted) = identity((*b).fd) else {
        return null_mut();
    };
    if lseek((*b).fd, 0, SEEK_END as _) != i64::from((*b).size) {
        return null_mut();
    }
    let check_offset = (*s).vp9_p2 || (*s).hevc_main8 || (*s).hevc_ip_iova == IOVA_ON || jpeg_reuse;
    let offset = if check_offset { phy_offset(s) } else { 0 };
    let (mut slot, mut idle): (*mut Slot, *mut Slot) = (null_mut(), null_mut());
    for i in 0..MAX_HELD {
        let it = slot_at(s, i);
        let p2_idle =
            (*s).vp9_p2 && (*it).detached && (*it).picture.is_null() && it != (*s).pending;
        let jpeg_idle = jpeg_idle_mapping(s, it);
        if jpeg_idle && (*it).b.fd == (*b).fd && (*it).identity != wanted {
            *busy = true; // A recycled fd must retire the old lease before a new GET.
            return null_mut();
        }
        if !(*it).mapping.is_null() && (*it).identity == wanted {
            if jpeg_idle || hevc_idle_mapping(s, it) {
                if identity((*it).iommu.fd) != Some(wanted)
                    || lseek((*it).iommu.fd, 0, SEEK_END as _) != i64::from((*b).size)
                    || ((jpeg_idle || (*s).hevc_main8) && (*it).b.fd != (*b).fd)
                    || (*it).phys_offset != offset
                    || !same_geometry(addr_of!((*it).b), b)
                    || !valid_span((*it).iommu.iommu_addr, offset, plane_end, split10)
                {
                    if jpeg_idle {
                        *busy = true;
                    }
                    return null_mut();
                }
                (*it).b = b.read();
                (*it).hevc_complete = false;
                (*it).hevc_display_returned = false;
                (*it).hevc_decoder_returned = false;
                if jpeg_idle {
                    (*it).fbm = null_mut();
                }
            } else if p2_idle {
                if (*s).drop_idle
                    || !(*it).iova_mapped
                    || (*it).iommu.fd < 0
                    || (*it).phys_offset != offset
                    || !same_geometry(addr_of!((*it).b), b)
                    || !valid_span((*it).iommu.iommu_addr, offset, plane_end, true)
                {
                    return null_mut();
                }
            } else {
                *busy = true; // The object still backs a decoder reference.
                return null_mut();
            }
            (*it).detached = false;
            (*s).iova_hits += 1;
            return it;
        }
        if (*it).mapping.is_null() && slot.is_null() {
            slot = it;
        }
        if idle.is_null() && (p2_idle || hevc_idle_mapping(s, it) || jpeg_idle) {
            idle = it;
        }
    }
    if slot.is_null() && !idle.is_null() {
        dispose_slot(s, idle);
        if (*s).failed {
            return null_mut();
        }
        slot = idle;
    }
    if slot.is_null() {
        return null_mut();
    }
    let fd = fcntl((*b).fd, F_DUPFD_CLOEXEC as _, 3 as c_int);
    if fd < 0 {
        return null_mut();
    }
    if jpeg_reuse && identity(fd) != Some(wanted) {
        close(fd);
        return null_mut();
    }
    (*slot).iommu.fd = fd;
    (*slot).b = b.read();
    (*slot).identity = wanted;
    let map = mmap(
        null_mut(),
        (*b).size as usize,
        (PROT_READ | PROT_WRITE) as _,
        MAP_SHARED as _,
        fd,
        0,
    );
    if !map.is_null() && map as usize != usize::MAX {
        (*slot).mapping = map;
        let offset = if check_offset { offset } else { phy_offset(s) };
        (*slot).phys_offset = offset;
        let get = (*(*s).ve).getIommuAddr.unwrap_unchecked();
        if get((*s).ve_self, addr_of_mut!((*slot).iommu)) >= 0 {
            (*slot).iova_mapped = true;
            if (*s).vp9_p2 || (*s).hevc_main8 || (*s).hevc_ip_iova != 0 || jpeg_iova {
                (*s).iova_gets += 1;
            }
            if valid_span((*slot).iommu.iommu_addr, offset, plane_end, split10) {
                return slot;
            }
        }
    }
    if ((*s).hevc_main8 || jpeg_iova) && (*slot).iova_mapped {
        // No FBM was bound, but a successful GET must still be freed during
        // the failure reset, using the live VE context.
        (*slot).detached = true;
        (*s).failed = true;
    } else {
        dispose_slot(s, slot);
    }
    null_mut()
}

unsafe fn hevc_ip_retry_busy_idr(
    d: *mut Decoder,
    scope: *const cc_fbm_scope,
    target: *const Backing,
    independent_idr: bool,
    busy: bool,
    token: i64,
) -> *mut Slot {
    let s = (*d).stream;
    if !independent_idr
        || !busy
        || !(*s).hevc_main10
        || (*s).failed
        || !(*s).pending.is_null()
        || !(*s).selected.is_null()
        || (*s).hevc_fbm.is_null()
    {
        return null_mut();
    }
    let Some(wanted) = identity((*target).fd) else {
        return null_mut();
    };
    let mut matches = 0;
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if (*slot).mapping.is_null() || hevc_idle_mapping(s, slot) {
            continue;
        }
        if !(*slot).hevc_complete
            || !(*slot).hevc_display_returned
            || (*slot).detached
            || (*slot).picture.is_null()
            || (*slot).fbm != (*s).hevc_fbm
            || !(*slot).iova_mapped
            || identity((*slot).iommu.fd) != Some((*slot).identity)
            || lseek((*slot).iommu.fd, 0, SEEK_END as _) != i64::from((*slot).b.size)
            || !split10_bound_layout(s, slot, (*slot).picture)
        {
            return null_mut();
        }
        if (*slot).identity == wanted {
            if !same_geometry(addr_of!((*slot).b), target) {
                return null_mut();
            }
            matches += 1;
        }
    }
    if matches != 1 {
        return null_mut();
    }

    // No new AU, all writes complete and all render queue nodes returned.
    // Reset only vendor state; old VA objects, fds and pixels are unchanged.
    log!("cedarc HEVC Main10 I/P: reset/retry busy IDR token={token}");
    let set_scope = (*(*s).api).scope.unwrap_unchecked();
    set_scope(scope);
    (*s).hevc_idr_reset = true;
    reset_bindings(d);
    (*s).hevc_idr_reset = false;
    (*s).hevc_fbm = null_mut(); // Pin the sole pool at the next valid bind.
    set_scope(null());
    if (*s).failed {
        return null_mut();
    }
    if (*s).hevc_ip_iova == IOVA_ON {
        (*s).drop_idle = false;
    }
    let slot = map_target(d, target, &mut false);
    if slot.is_null() {
        (*s).failed = true;
    }
    slot
}

fn self_contained_h264_idr(au: &[u8]) -> bool {
    let (mut sps, mut pps, mut idr) = (false, false, false);
    let mut i = 0;
    while i + 3 < au.len() {
        if au[i..i + 3] != [0, 0, 1] {
            i += 1;
            continue;
        }
        let nal = au[i + 3];
        if nal & 128 != 0 {
            return false;
        }
        match nal & 31 {
            7 if !idr => sps = true,
            8 if !idr && sps => pps = true,
            5 if pps && nal & 0x60 != 0 => idr = true,
            6 | 9 => (), // SEI and AUD
            _ => return false,
        }
        i += 4;
    }
    idr
}

// Independent intra only: drain with EOS, never reuse this path for a P/B.
fn self_contained_mpeg2_i(au: &[u8]) -> bool {
    let (mut sequence, mut picture, mut slices) = (false, false, false);
    let mut i = 0;
    while i + 3 < au.len() {
        if au[i..i + 3] != [0, 0, 1] {
            i += 1;
            continue;
        }
        match au[i + 3] {
            0xb3 if !sequence && !picture => sequence = true,
            0 if sequence && !picture && i + 5 < au.len() && (au[i + 5] >> 3) & 7 == 1 => {
                picture = true
            }
            0 | 0xb3 => return false,
            1..=0xaf if picture => slices = true,
            1..=0xaf => return false,
            _ => (),
        }
        i += 4;
    }
    picture && slices
}

unsafe fn valid_vp8_packet(d: *const Decoder, tag: &[u8], prefix_len: usize, len: usize) -> bool {
    if tag.len() < 3 {
        return false;
    }
    let key = tag[0] & 1 == 0;
    let header = if key { 10 } else { 3 };
    if tag.len() < header || (prefix_len != 0 && prefix_len != header) {
        return false;
    }
    let size = usize::from(tag[0] >> 5) | usize::from(tag[1]) << 3 | usize::from(tag[2]) << 11;
    if size == 0 || size > len + prefix_len - header || tag[0] & 0x0e != 0 {
        return false;
    }
    if key {
        // Nonzero display scale chooses a different vendor FBM path.
        tag[3..6] == [0x9d, 1, 0x2a]
            && u32::from(u16::from_le_bytes([tag[6], tag[7]])) == (*d).width
            && u32::from(u16::from_le_bytes([tag[8], tag[9]])) == (*d).height
    } else {
        (*(*d).stream).last_token >= 0
    }
}

unsafe fn stream_submit_spans(
    d: *mut Decoder,
    prefix: *const u8,
    prefix_len: usize,
    data: *const u8,
    len: usize,
    token: i64,
    target: *mut Backing,
    independent_idr: bool,
    hevc_single_p: bool,
) -> c_int {
    let s = stream_of(d);
    let jpeg_reuse = !s.is_null() && (*s).jpeg_iova_reuse;
    let jpeg_iova = jpeg_reuse || (!s.is_null() && (*s).jpeg_iova_stats);
    let hevc_prefix = hevc_single_p
        && prefix_len != 0
        && !independent_idr
        && !s.is_null()
        && (*s).codec == CC_CODEC_H265
        && (*s).hevc_main10
        && (*s).hevc_ip_length4
        && (*d).width == 3840
        && (*d).height == 2160;
    if s.is_null()
        || data.is_null()
        || target.is_null()
        || len == 0
        || (hevc_single_p && !hevc_prefix)
        || prefix_len > if hevc_prefix { MAX_AU } else { MAX_VP8_TAG }
        || (prefix_len != 0 && prefix.is_null())
        || len > MAX_AU - prefix_len
        || prefix_len + len < 5
        || (*s).failed
        || token <= (*s).last_token
        || (jpeg_iova && prefix_len != 0)
    {
        if jpeg_iova {
            let set_scope = (*(*s).api).scope.unwrap_unchecked();
            let scope = decoder_scope(s);
            set_scope(&scope);
            reset_bindings(d);
            set_scope(null());
        } else {
            cc_stream_discard_hevc_ip_idle(d);
        }
        return -1;
    }
    let main8 = (*s).hevc_main8;
    let hevc = main8 || (*s).hevc_main10;
    if (hevc && prefix_len + len > MAX_AU - 7) || (main8 && (prefix_len != 0 || independent_idr)) {
        cc_stream_discard_hevc_ip_idle(d);
        return -1;
    }
    let data_bytes = core::slice::from_raw_parts(data, len);
    if main8 {
        let framed = if (*s).hevc_ip_length4 {
            // The full-AU serializer writes a VPS first, with a two-byte header and RBSP.
            len >= 7
                && data_bytes[4..6] == [0x40, 1]
                && (3..=len - 4)
                    .contains(&(u32::from_be_bytes(data_bytes[..4].try_into().unwrap()) as usize))
        } else {
            data_bytes.starts_with(&[0, 0, 0, 1]) || data_bytes.starts_with(&[0, 0, 1])
        };
        if !framed {
            cc_stream_discard_hevc_ip_idle(d);
            return -1;
        }
    }
    if (*s).codec == CC_CODEC_VP8 {
        let tag = if prefix_len != 0 {
            core::slice::from_raw_parts(prefix, prefix_len)
        } else {
            data_bytes
        };
        if !valid_vp8_packet(d, tag, prefix_len, len) {
            return -1;
        }
    } else if prefix_len != 0 && !hevc_prefix {
        cc_stream_discard_hevc_ip_idle(d);
        return -1;
    }
    let api = (*s).api;
    let set_scope = (*api).scope.unwrap_unchecked();
    let reset = (*api).reset.unwrap_unchecked();
    let scope = decoder_scope(s);
    let decoder = (*d).decoder;
    let mpeg_intra = (*s).codec == CC_CODEC_MPEG2;
    if mpeg_intra && !self_contained_mpeg2_i(data_bytes) {
        return -1;
    }
    if mpeg_intra && (*s).last_token >= 0 {
        set_scope(&scope);
        reset(decoder);
        set_scope(null());
        reap_slots(s);
    }
    let mut busy = false;
    let mut slot = map_target(d, target, &mut busy);
    if slot.is_null() && busy && jpeg_reuse {
        // Retire an incompatible lease on the live VE handle before a fresh GET.
        set_scope(&scope);
        reset_bindings(d);
        set_scope(null());
        if (*s).failed {
            return -1;
        }
        slot = map_target(d, target, &mut false);
    }
    if slot.is_null()
        && busy
        && (*(*api).caps).cedar_format == VIDEO_CODEC_FORMAT_H264
        && self_contained_h264_idr(data_bytes)
    {
        // Independent Annex B IDR: let Cedar return old-GOP DPB references.
        // VA still owns all underlying buffers, including previous exports.
        set_scope(&scope);
        reset(decoder);
        set_scope(null());
        reap_slots(s);
        busy = false;
        slot = map_target(d, target, &mut busy);
    }
    if slot.is_null() && (*s).hevc_main10 {
        log!(
            "cedarc HEVC Main10 I/P: map_target failed token={token} busy={} independent_idr={}",
            c_int::from(busy),
            c_int::from(independent_idr)
        );
        slot = hevc_ip_retry_busy_idr(d, &scope, target, independent_idr, busy, token);
    }
    if slot.is_null() {
        if jpeg_iova || (main8 && (*s).failed) {
            set_scope(&scope);
            reset_bindings(d);
            set_scope(null());
        }
        cc_stream_discard_vp9_idle(d);
        cc_stream_discard_hevc_ip_idle(d);
        return -1;
    }
    (*s).last_token = token;
    (*s).pending = slot;
    (*s).selected = null_mut();
    (*s).vp8_confirmed = false;
    set_scope(&scope);

    #[cfg(feature = "sbm-wakeup")]
    let mut armed = if (*s).wake_owner && hevc_prefix {
        wake::arm()
    } else {
        0
    };
    #[cfg(feature = "sbm-wakeup")]
    if armed != 0 && (*s).wake_trace {
        (*s).wake_armed += 1;
    }

    let calls = SbmCalls {
        decoder,
        request: (*api).request.unwrap_unchecked(),
        submit: (*api).submit.unwrap_unchecked(),
    };
    let hevc_boundary = hevc && !(*s).hevc_ip_length4;
    let mut ok = false;
    if queue_au(calls, prefix, prefix_len, data, len, hevc_boundary, token) != 0 {
        if (*s).hevc_main10 {
            log!("cedarc HEVC Main10 I/P: queue failed token={token}");
        }
        if main8 {
            log!("cedarc HEVC Main8: queue failed token={token}");
        }
    } else {
        let decode = (*api).decode.unwrap_unchecked();
        let mut last = -1;
        for step in 0..DECODE_STEPS {
            if (*s).failed {
                break;
            }
            let mut r = decode(decoder, c_int::from(mpeg_intra), 0, 0, 0);
            last = r;
            #[cfg(feature = "sbm-wakeup")]
            if armed != 0
                && !(*s).failed
                && step + 1 < DECODE_STEPS
                && r == VDECODE_RESULT_NO_BITSTREAM
            {
                let generation = core::mem::take(&mut armed);
                let Some(deadline) = wake::first_empty(generation) else {
                    continue;
                };
                if (*s).wake_trace {
                    (*s).wake_claimed += 1;
                }
                if (*s).failed {
                    break;
                }
                if !wake::before(&deadline) {
                    wake::wait_deadline(&deadline);
                    continue;
                }
                r = decode(decoder, c_int::from(mpeg_intra), 0, 0, 0);
                last = r;
                if (*s).wake_trace {
                    (*s).wake_extra += 1;
                }
                if matches!(
                    r,
                    VDECODE_RESULT_NO_BITSTREAM | VDECODE_RESULT_OK | VDECODE_RESULT_CONTINUE
                ) {
                    wake::wait_deadline(&deadline);
                    continue;
                }
            }
            #[cfg(not(feature = "sbm-wakeup"))]
            let _ = (&mut r, step);
            if matches!(
                r,
                VDECODE_RESULT_FRAME_DECODED | VDECODE_RESULT_KEYFRAME_DECODED
            ) {
                let p = (*s).selected;
                // One outstanding AU. Identity is from the bind hook plus
                // codec completion, never display release, reorder or PTS.
                if (*s).failed || ((*s).codec == CC_CODEC_VP8 && !(*s).vp8_confirmed) || p.is_null()
                {
                    break;
                }
                if (*s).vp9_p2 || (*s).hevc_main10 {
                    ok = split10_bound_layout(s, slot, p);
                    if !ok {
                        split10_rejected(s, "completed FBM layout", p);
                    }
                } else if main8 {
                    ok = main8_bound_layout(s, slot, p);
                } else {
                    ok = cc_rust_picture_complete(&picture_crop(p), (*d).width, (*d).height) != 0;
                }
                break;
            }
            if r == VDECODE_RESULT_NO_BITSTREAM {
                if mpeg_intra {
                    break;
                }
                sleep_ms(2);
            } else if !matches!(r, VDECODE_RESULT_OK | VDECODE_RESULT_CONTINUE) {
                break;
            }
        }
        if (*s).hevc_main10 && !ok {
            log!(
                "cedarc HEVC Main10 I/P: decode failed token={token} rc={last} bound={}",
                c_int::from(!(*s).selected.is_null())
            );
        }
        if main8 && !ok {
            log!(
                "cedarc HEVC Main8: no valid completion token={token} rc={last} bound={}",
                c_int::from(!(*s).selected.is_null())
            );
        }
    }
    revoke(s);

    let get = (*api).get_picture.unwrap_unchecked();
    let put = (*api).put_picture.unwrap_unchecked();
    if ok && hevc {
        let shown = get(decoder, 0);
        ok = !shown.is_null()
            && shown == (*s).selected
            && if main8 {
                main8_bound_layout(s, slot, shown)
            } else {
                split10_bound_layout(s, slot, shown)
            };
        if !shown.is_null() && put(decoder, shown) != 0 {
            ok = false;
        }
        if ok {
            let shown = get(decoder, 0);
            if !shown.is_null() {
                put(decoder, shown);
                ok = false;
            }
        }
        if ok && !(*s).failed {
            (*slot).hevc_complete = true;
            (*slot).hevc_display_returned = true;
        } else if main8 {
            log!("cedarc HEVC Main8: display failed token={token} (requires unique bound target and successful return)");
        } else {
            log!("cedarc HEVC Main10 I/P: display failed token={token} (requires unique bound target and successful return)");
        }
    }
    // Output queue bookkeeping only; never used to establish readiness.
    let mut jpeg_shown = 0;
    let mut jpeg_display_matches = false;
    for _ in 0..MAX_HELD {
        if hevc || !ok || (jpeg_reuse && (*s).failed) {
            break;
        }
        let p = get(decoder, 0);
        if p.is_null() || (jpeg_reuse && (*s).failed) {
            break;
        }
        if put(decoder, p) != 0 {
            ok = false;
        } else if jpeg_reuse {
            // SDK return may have restored the descriptor. Only compare identity.
            jpeg_shown += 1;
            jpeg_display_matches = p == (*s).selected;
        }
    }
    if jpeg_reuse && ok && !(*s).failed && jpeg_shown == 1 && jpeg_display_matches {
        (*slot).hevc_complete = true;
        (*slot).hevc_display_returned = true;
    }
    let jpeg_missing_returns =
        jpeg_reuse && !((*slot).hevc_decoder_returned && (*slot).hevc_display_returned);
    if (*slot).picture.is_null() {
        (*slot).detached = true;
    }
    (*s).pending = null_mut();
    (*s).selected = null_mut();
    if ((*s).vp9_p2 || hevc || jpeg_iova) && (!ok || (*s).failed) {
        reset_bindings(d);
        ok = false;
    } else if jpeg_missing_returns {
        // Keep the existing completion result, but retire an unproven lease.
        reset_bindings(d);
        ok = !(*s).failed;
    } else {
        reap_slots(s);
        if ((*s).vp9_p2 || main8 || (*s).hevc_ip_iova == IOVA_ON || jpeg_iova) && (*s).failed {
            reset_bindings(d);
            ok = false;
        }
    }
    if (*s).vp9_p2 && ok {
        (*s).drop_idle = false;
    }
    set_scope(null());
    if ok {
        0
    } else {
        (*s).failed = true;
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_submit(
    d: *mut Decoder,
    au: *const u8,
    len: usize,
    token: i64,
    target: *mut Backing,
) -> c_int {
    cc_stream_submit_spans(d, null(), 0, au, len, token, target)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_submit_spans(
    d: *mut Decoder,
    prefix: *const u8,
    prefix_len: usize,
    data: *const u8,
    len: usize,
    token: i64,
    target: *mut Backing,
) -> c_int {
    stream_submit_spans(
        d, prefix, prefix_len, data, len, token, target, false, false,
    )
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_submit_hevc_length4_p(
    d: *mut Decoder,
    prefix: *const u8,
    prefix_len: usize,
    data: *const u8,
    len: usize,
    token: i64,
    target: *mut Backing,
) -> c_int {
    stream_submit_spans(d, prefix, prefix_len, data, len, token, target, false, true)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_submit_hevc_idr(
    d: *mut Decoder,
    au: *const u8,
    len: usize,
    token: i64,
    target: *mut Backing,
) -> c_int {
    stream_submit_spans(d, null(), 0, au, len, token, target, true, false)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_close(d: *mut Decoder) {
    let s = stream_of(d);
    if s.is_null() {
        return;
    }
    #[cfg(feature = "sbm-wakeup")]
    if (*s).wake_owner {
        wake::disable();
    }
    let api = (*s).api;
    let set_scope = (*api).scope.unwrap_unchecked();
    let scope = decoder_scope(s);
    let decoder = (*d).decoder;
    set_scope(&scope);
    if (*s).vp9_p2
        || (*s).hevc_main8
        || (*s).hevc_ip_iova == IOVA_ON
        || (*s).jpeg_iova_reuse
        || (*s).jpeg_iova_stats
    {
        reset_bindings(d);
    } else {
        (*api).reset.unwrap_unchecked()(decoder);
        detach_bound(s);
        reap_slots(s);
    }
    (*api).destroy.unwrap_unchecked()(decoder);
    set_scope(null());
    let (gets, frees, hits, free_errors) = (
        (*s).iova_gets,
        (*s).iova_frees,
        (*s).iova_hits,
        (*s).iova_free_errors,
    );
    if (*s).vp9_p2 && env_is("LIBVA_CEDARC_VP9_IOVA_STATS", "1") {
        log!("VP9 P2 IOVA: get={gets} free={frees} hits={hits} free_errors={free_errors}");
    }
    if (*s).hevc_main8 && env_is("LIBVA_CEDARC_MAIN8_IOVA_STATS", "1") {
        log!("MAIN8_IOVA get={gets} free={frees} hits={hits} free_errors={free_errors}");
    }
    if (*s).jpeg_iova_stats {
        log!("JPEG_IOVA get={gets} free={frees} hits={hits} free_errors={free_errors}");
    }
    if (*s).hevc_ip_iova != 0 {
        log!(
            "HEVC I/P IOVA: cache={} get={gets} free={frees} hits={hits} free_errors={free_errors}",
            c_int::from((*s).hevc_ip_iova == IOVA_ON)
        );
    }
    #[cfg(feature = "sbm-wakeup")]
    if (*s).wake_trace {
        log!(
            "HEVC I/P wake: armed={} claimed={} extra={}",
            (*s).wake_armed,
            (*s).wake_claimed,
            (*s).wake_extra
        );
    }
    free(s.cast());
    free(d.cast());
}
