use super::*;
use crate::va_caps::{cc_rs_jpeg_decode_size, cc_rs_mpeg4_decode_size};

/// Empty-SBM polling: up to `FAST_EMPTY_POLLS` short waits (25 µs each, 2 ms
/// in total) before falling back to the original 2 ms cadence. Measured on
/// AVC High 1080p60: 143/150 AUs are ready within the first 25 µs, so the
/// coarser 250 µs step spent most of its wait idle.
/// H.264 idle-mapping reuse saturates at eight returned mappings for the
/// verified 1080p multi-B stream. Larger caches do not reduce IOVA churn.
const H264_IDLE_MAX: usize = 8;
/// VP8 uses seven surfaces in the verified 1080p60 pool and benefits from one
/// additional spare mapping during display return.
const VP8_IDLE_MAX: usize = 8;
/// Exact VP9 P0 UHD retained 12 returned mappings while reusing 594/620 AU
/// submissions in the 600-frame acceptance run.
const VP9_P0_IDLE_MAX: usize = 12;
/// Empty-SBM wait budget for the stream path: 80 fast waits (2 ms), then 60 fine
/// waits (12 ms), then 2 ms sleeps for the remaining steps (~520 ms worst case).
/// The legacy `DECODE_STEPS` (64) is smaller than `FAST_EMPTY_POLLS`, so the
/// fine and slow branches were unreachable and the whole budget was ~1.6 ms;
/// HEVC Main10 then failed on ~30% of first frames whenever the SBM publish
/// took longer than that (measured: 6/20 failures at 64 steps, 0/20 at 400).
const STREAM_DECODE_STEPS: usize = 400;
const FAST_EMPTY_POLLS: u32 = 80;
const FAST_EMPTY_NS: i64 = 25_000;
/// TEMPORARY A/B gate: after the 2 ms fast phase, keep polling at a finer
/// cadence instead of dropping to the 2 ms step. Codecs whose hardware time
/// exceeds 2 ms (MJPEG, VP8) otherwise pay up to one 2 ms step per AU.
const FINE_EMPTY_POLLS: u32 = 60;
const FINE_EMPTY_NS: i64 = 200_000;

fn fine_poll() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LIBVA_CEDARC_DEC_FINE_POLL").is_some_and(|v| v == "1"))
}

fn h264_idle_slots_from(value: Option<&std::ffi::OsStr>) -> usize {
    value
        .and_then(|value| value.to_str())
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| (1..=MAX_HELD).contains(value))
        .unwrap_or(H264_IDLE_MAX)
}

fn h264_idle_slots() -> usize {
    static SLOTS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *SLOTS.get_or_init(|| {
        h264_idle_slots_from(std::env::var_os("LIBVA_CEDARC_H264_IDLE_SLOTS").as_deref())
    })
}

#[cfg(all(test, feature = "surface"))]
#[path = "cedar_decoder_tests.rs"]
mod tests;

#[path = "cedar_decoder_asp.rs"]
mod asp;
use asp::*;
#[path = "asp_iova_policy.rs"]
mod asp_policy;
use asp_policy::{History as AspHistory, IDLE_LIMIT as ASP_IDLE_MAX};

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
// Main8 and both qualified Main10 paths use the full verified 11-surface
// output pool. Other HEVC paths retain four, and reordered Main10 now has
// the same verified eleven-slot ceiling.
const HEVC_IDLE_MAX: usize = 4;
const HEVC_IP_IDLE_MAX: usize = 11;
const HEVC_REORDERED_IDLE_MAX: usize = 11;
const MAIN8_IDLE_MAX: usize = 11;
const JPEG_IDLE_MAX: usize = 3;
const IOVA_OFF: u8 = 1;
const IOVA_ON: u8 = 2;

fn h264_reuse_default_dimensions(width: u32, height: u32) -> bool {
    (width <= 1920 && height <= 1088)
        || matches!((width, height), (3840, 2160) | (4096, 2304))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    dev: u64,
    ino: u64,
}

struct MappedAllocation {
    iommu: user_iommu_param,
    base: *mut c_void,
    size: u32,
    ve: *mut VeOpsS,
    ve_self: *mut c_void,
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
    // Per-lease completion and returns, shared by the JPEG, H.264/VP8 and ASP caches.
    hevc_complete: bool,
    hevc_display_returned: bool,
    hevc_decoder_returned: bool,
    phys_offset: u32,
    // Pool generation this lease was bound under; a reset or pool change
    // invalidates every older lease without touching the SDK scope.
    generation: u32,
    allocation: MappedAllocation,
    asp: AspLease,
    asp_proven: bool,
}

pub(super) struct Stream {
    api: *const cc_stream_codec_api,
    codec: cc_codec_id,
    ve: *mut VeOpsS,
    ve_self: *mut c_void,
    slots: [Slot; MAX_HELD],
    pending: *mut Slot,
    main8_deferred: bool, // Pending still names the old lease until the FBM request.
    selected: *mut VideoPicture,
    last_token: i64,
    vp8_confirmed: bool,
    vp9_p2: bool,
    hevc_main8: bool,
    hevc_main10: bool,
    hevc_ip_iova: u8,
    hevc_ip_length4: bool,
    hevc_idr_reset: bool,
    hevc_reordered: bool,
    hevc_deferred: bool,
    hevc_resetting_gop: bool,
    hevc_iova_audit: bool,
    hevc_fbm: *mut c_void,
    jpeg_iova_reuse: bool,
    jpeg_iova_stats: bool,
    jpeg_fbm: *mut c_void,
    asp_context: bool,
    asp_audit: bool,
    asp_reuse: bool,
    asp_predict_requested: bool,
    asp_predict_fallback: u8,
    asp_history: AspHistory,
    asp_fbm: *mut c_void,
    asp_phase: u8,
    asp_token: i64,
    asp_tombstones: [AspLease; MAX_HELD],
    asp_get_errors: u64,
    h264_iova_reuse: bool,
    h264_iova_audit: bool,
    #[cfg(feature = "driver")]
    h264_fbm_counts: Option<[crate::stream_codec::FbmCount; 3]>,
    h264_mark_all_display_returns: bool,
    h264_fbm: *mut c_void,
    h264_generation: u32,
    h264_idr_resets: u64,
    h264_bind_verified: u64,
    h264_complete_sets: u64,
    h264_dec_ret_sets: u64,
    h264_disp_ret_sets: u64,
    h264_reap_kept: u64,
    h264_reject: [u64; 9],
    failed: bool,
    drop_idle: bool,
    iova_gets: u64,
    iova_frees: u64,
    iova_hits: u64,
    iova_free_errors: u64,
    #[cfg(feature = "sbm-wakeup")]
    wake_registered: bool,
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
    mpeg2_sequence: [u8; MPEG2_SEQUENCE_BYTES],
}

#[path = "cedar_decoder_reordered.rs"]
mod reordered;
use reordered::*;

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
        && (*p).pData1 == (*slot).mapping.cast::<c_char>().add((*slot).b.uv_offset as usize)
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
        || fbm.is_null()
        || p.is_null()
        || !(*s).selected.is_null()
        || (hevc && !(*s).hevc_fbm.is_null() && (*s).hevc_fbm != fbm)
        || (((*s).hevc_main8 || (*s).hevc_reordered) && (*s).failed)
        || ((*s).hevc_reordered && !reordered_bind_ready(s, slot, fbm, p))
        || ((*s).jpeg_iova_reuse
            && ((*s).failed
                || (*s).drop_idle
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
    if asp_tracking(s) && !asp_bind(s, slot, fbm, p, offset) {
        return -1;
    }
    if ((*s).hevc_main8 || (*s).hevc_ip_iova == IOVA_ON || (*s).jpeg_iova_reuse)
        && ((*s).failed || (*slot).phys_offset != offset)
    {
        (*s).failed = true;
        return -1;
    }
    if (*s).main8_deferred {
        if (*s).drop_idle
            || (*slot).fbm != fbm
            || (*s).hevc_fbm != fbm
            || !(*slot).hevc_complete
            || !(*slot).hevc_display_returned
            || !(*slot).hevc_decoder_returned
            || !(*slot).detached
            || !(*slot).picture.is_null()
            || !main8_live_mapping(slot, offset)
            || (0..MAX_HELD).any(|i| (*slot_at(s, i)).picture == p)
        {
            log!("cedarc HEVC Main8: deferred IDR lease unavailable token={}", (*s).last_token);
            (*s).failed = true;
            return -1;
        }
        (*slot).hevc_complete = false;
        (*slot).hevc_display_returned = false;
        (*slot).hevc_decoder_returned = false;
        (*slot).detached = false;
        (*s).main8_deferred = false;
        (*s).iova_hits += 1;
    }
    if (*s).hevc_deferred {
        (*s).hevc_deferred = false;
        (*slot).hevc_complete = false;
        (*slot).hevc_decoder_returned = false;
        (*slot).hevc_display_returned = false;
        (*slot).detached = false;
        (*s).iova_hits += 1;
    }
    (*slot).fbm = fbm;
    if shared_idle_enabled(s) {
        if (*s).h264_fbm.is_null() {
            (*s).h264_fbm = fbm;
        } else if (*s).h264_fbm != fbm {
            // A different pool invalidates every earlier lease; re-pin without
            // failing the AU, unlike the HEVC Main8 pin.
            (*s).h264_generation = (*s).h264_generation.wrapping_add(1);
            (*s).h264_fbm = fbm;
        }
        (*slot).generation = (*s).h264_generation;
    }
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
    if (*s).asp_audit {
        asp_event(
            s,
            "bind",
            &(*slot).asp,
            format_args!(
                "orig_fd={} orig_y={:#x} orig_uv={:#x} bound_y={:#x} bound_uv={:#x} bound_fd={} cfg_nv12={}",
                (*slot).orig_fd, (*slot).orig_phy_y, (*slot).orig_phy_uv,
                (*p).phyYBufAddr, (*p).phyCBufAddr, (*p).nBufFd, u8::from((*slot).asp_proven)
            ),
        );
    }
    if (*s).jpeg_iova_reuse {
        (*s).jpeg_fbm = fbm;
    }
    if shared_idle_enabled(s) {
        if !h264_bound_layout(slot, p) {
            (*s).failed = true;
            return -1;
        }
        (*s).h264_bind_verified += 1;
    }
    (*s).selected = p;
    if (*s).asp_predict_requested && (*slot).asp_proven {
        asp_remember_bind(s, slot);
    }
    0
}

unsafe extern "C" fn picture_returned(opaque: *mut c_void, fbm: *mut c_void, p: *mut VideoPicture) {
    let s = opaque.cast::<Stream>();
    let mut matched = false;
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).picture.is_null() && (*slot).picture == p && (*slot).fbm == fbm {
            if (*s).hevc_iova_audit {
                log!(
                    "HEVC IOVA sdk_return token={} slot={} selected={} complete={} display={} detached={}",
                    (*s).last_token,
                    i,
                    c_int::from((*s).selected == p),
                    c_int::from((*slot).hevc_complete),
                    c_int::from((*slot).hevc_display_returned),
                    c_int::from((*slot).detached),
                );
            }
            if (*s).h264_iova_audit && shared_idle_enabled(s) {
                log!(
                    "H264 IOVA sdk_return token={} slot={} selected={} complete={} display={} detached={}",
                    (*s).last_token,
                    i,
                    c_int::from((*s).selected == p),
                    c_int::from((*slot).hevc_complete),
                    c_int::from((*slot).hevc_display_returned),
                    c_int::from((*slot).detached),
                );
            }
            if asp_tracking(s) {
                asp_sdk_return(s, slot, p);
            }
            // Only the callback following SDK FbmReturnBuffer proves return.
            if (*s).hevc_reordered {
                if (*slot).hevc_decoder_returned || !reordered_backing_bound(s, slot, p) {
                    (*s).failed = true;
                    return;
                }
                (*slot).hevc_decoder_returned = true;
                reordered_detach_returned(s, slot);
                return;
            }
            if hevc_idle_enabled(s)
                || ((*s).jpeg_iova_reuse
                    && (*s).pending == slot
                    && (*s).selected == p
                    && (*s).jpeg_fbm == fbm)
                || (shared_idle_enabled(s) && (*s).h264_fbm == fbm)
            {
                (*slot).hevc_decoder_returned = true;
                (*s).h264_dec_ret_sets += 1;
            }
            detach(slot);
            asp_detach(s, slot, "sdk_return");
            matched = true;
            break;
        }
    }
    if (*s).hevc_reordered {
        (*s).failed = true;
    }
    if !matched && asp_tracking(s) && (*s).asp_phase == ASP_RUN {
        asp_ambiguous(s, fbm, p, "unmatched_sdk_return");
    }
}

unsafe extern "C" fn fbm_destroying(opaque: *mut c_void, fbm: *mut c_void) {
    let s = opaque.cast::<Stream>();
    revoke(s);
    if (*s).asp_audit {
        asp_event(
            s,
            "fbm_destroy",
            &AspLease::EMPTY,
            format_args!("destroy_fbm={fbm:p}"),
        );
    }
    if (*s).asp_reuse && (*s).asp_phase == ASP_RUN {
        (*s).failed = true;
        (*s).drop_idle = true;
        asp_ambiguous(s, fbm, null_mut(), "unsolicited_fbm_destroy");
    }
    if (*s).vp9_p2 {
        (*s).drop_idle = true;
    }
    if (*s).hevc_main10 && (*s).hevc_fbm == fbm {
        if (*s).hevc_ip_iova == IOVA_ON {
            (*s).drop_idle = true;
        }
        if (*s).hevc_reordered {
            (*s).hevc_fbm = null_mut();
            (*s).failed = true;
        } else if (*s).hevc_idr_reset {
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
    if shared_idle_enabled(s) && (*s).h264_fbm == fbm {
        // Every lease from this pool loses its evidence; the next bind re-pins.
        (*s).h264_generation = (*s).h264_generation.wrapping_add(1);
        (*s).h264_fbm = null_mut();
    }
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).picture.is_null() && (*slot).fbm == fbm {
            if (*s).selected == (*slot).picture {
                (*s).selected = null_mut();
            }
            detach(slot);
            asp_detach(s, slot, "fbm_destroy");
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
    let owned = !(*slot).allocation.ve.is_null();
    let free_iova = if owned {
        true
    } else if (*s).vp9_p2
        || (*s).hevc_main8
        || (*s).hevc_main10
        || jpeg_iova
        || shared_idle_enabled(s)
        || (*s).asp_reuse
    {
        (*slot).iova_mapped
    } else {
        (*slot).iommu.iommu_addr != 0
    };
    let (mapping, size, fd) = if owned {
        let allocation = &(*slot).allocation;
        (allocation.base, allocation.size, allocation.iommu.fd)
    } else {
        ((*slot).mapping, (*slot).b.size, (*slot).iommu.fd)
    };
    if free_iova {
        let (ve, ve_self, iommu) = if owned {
            // Release with the original GET parameters, including after a
            // reset invalidates the mutable slot ledger.
            (
                (*slot).allocation.ve,
                (*slot).allocation.ve_self,
                addr_of_mut!((*slot).allocation.iommu),
            )
        } else {
            ((*s).ve, (*s).ve_self, addr_of_mut!((*slot).iommu))
        };
        let rc = (*ve).freeIommuAddr.unwrap_unchecked()(ve_self, iommu);
        if (*s).vp9_p2
            || (*s).hevc_main8
            || (*s).hevc_ip_iova != 0
            || jpeg_iova
            || shared_idle_enabled(s)
            || (*s).asp_context
        {
            let free_failed = rc < 0 || ((jpeg_iova || (*s).asp_context) && rc != 0);
            (*s).iova_frees += 1;
            (*s).iova_free_errors += u64::from(free_failed);
            if free_failed && (!(*s).asp_context || (*s).asp_reuse) {
                (*s).failed = true;
                (*s).drop_idle = true;
            }
        }
        if (*s).asp_audit {
            asp_event(s, "free", &(*slot).asp, format_args!("rc={rc}"));
        }
        if (*s).hevc_main10 && rc < 0 {
            log!("cedarc HEVC Main10: FREE IOVA failed");
            (*s).failed = true;
        }
        if (*s).hevc_main8 && rc < 0 {
            log!("cedarc HEVC Main8: FREE IOVA failed");
        }
    }
    if !mapping.is_null() {
        munmap(mapping, size as usize);
    }
    let rc = close(fd);
    if (*s).asp_audit {
        asp_event(s, "close", &(*slot).asp, format_args!("rc={rc}"));
        asp_remember_display(s, slot);
    }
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

unsafe fn shared_idle_enabled(s: *const Stream) -> bool {
    // P2 checks split-10 at completion but needs the same pool and both
    // return events as the ordinary H.264/VP8/VP9 mappings.
    ((*s).codec == CC_CODEC_VP9 && (*s).vp9_p2)
        || ((*s).h264_iova_reuse
            && matches!((*s).codec, CC_CODEC_H264 | CC_CODEC_VP8 | CC_CODEC_VP9))
}

unsafe fn h264_bound_layout(slot: *const Slot, p: *mut VideoPicture) -> bool {
    !slot.is_null()
        && !p.is_null()
        && (*slot).picture == p
        && !(*slot).mapping.is_null()
        && (*p).pData0 == (*slot).mapping.cast()
        && (*p).pData1 == (*slot).mapping.cast::<c_char>().add((*slot).b.uv_offset as usize)
        && (*p).nBufFd == (*slot).iommu.fd
        && (*p).phyYBufAddr as u64
            == u64::from((*slot).iommu.iommu_addr.wrapping_sub((*slot).phys_offset))
}

unsafe fn h264_display_target(s: *mut Stream, p: *mut VideoPicture) -> *mut Slot {
    let pool = (*s).h264_fbm;
    if !shared_idle_enabled(s)
        || !(*s).h264_mark_all_display_returns
        || p.is_null()
        || pool.is_null()
    {
        return null_mut();
    }
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if (*slot).picture == p
            && (*slot).fbm == pool
            && (*slot).hevc_complete
            && !(*slot).detached
        {
            return slot;
        }
    }
    null_mut()
}

unsafe fn h264_mark_display_returned(s: *mut Stream, slot: *mut Slot) {
    if slot.is_null()
        || (*slot).fbm != (*s).h264_fbm
        || !(*slot).hevc_complete
        || (*slot).hevc_display_returned
    {
        return;
    }
    (*slot).hevc_display_returned = true;
    (*s).h264_disp_ret_sets += 1;
}

unsafe fn h264_mark_quiescent_display_returns(
    s: *mut Stream,
    counts: [c_int; 3],
) -> usize {
    if !shared_idle_enabled(s) || counts[1] != 0 {
        return 0;
    }
    let mut decoder_owned = 0;
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).mapping.is_null() && !(*slot).hevc_decoder_returned {
            decoder_owned += 1;
        }
    }
    if counts[0] != decoder_owned {
        return 0;
    }
    let mut marked = 0;
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).mapping.is_null()
            && (*slot).hevc_decoder_returned
            && !(*slot).hevc_display_returned
        {
            h264_mark_display_returned(s, slot);
            marked += usize::from((*slot).hevc_display_returned);
        }
    }
    marked
}

unsafe fn shared_idle_mapping(s: *const Stream, slot: *const Slot) -> bool {
    shared_idle_enabled(s)
        && returned_idle_mapping(s, slot, (*s).h264_fbm)
        && (*slot).generation == (*s).h264_generation
}

unsafe fn hevc_idle_mapping(s: *const Stream, slot: *const Slot) -> bool {
    hevc_idle_enabled(s) && returned_idle_mapping(s, slot, (*s).hevc_fbm)
        && (!(*s).hevc_reordered || reordered_mapping(s, slot))
}

unsafe fn jpeg_idle_mapping(s: *const Stream, slot: *const Slot) -> bool {
    (*s).jpeg_iova_reuse && returned_idle_mapping(s, slot, (*s).jpeg_fbm)
}

unsafe fn reap_slots(s: *mut Stream) {
    let h264_limit = match (*s).codec {
        CC_CODEC_VP8 => VP8_IDLE_MAX,
        CC_CODEC_VP9 if (*s).vp9_p2 => P2_IDLE_MAX,
        CC_CODEC_VP9 => VP9_P0_IDLE_MAX,
        _ => h264_idle_slots(),
    };
    let hevc_limit = if (*s).hevc_main8 {
        MAIN8_IDLE_MAX
    } else if !(*s).hevc_reordered
        && ((*s).hevc_ip_iova == IOVA_ON || wake_owns(s))
    {
        HEVC_IP_IDLE_MAX
    } else if (*s).hevc_reordered {
        HEVC_REORDERED_IDLE_MAX
    } else {
        HEVC_IDLE_MAX
    };
    let jpeg_iova = (*s).jpeg_iova_reuse || (*s).jpeg_iova_stats;
    let dropping_idle = (*s).drop_idle;
    let asp_keep = asp_predicted_idle_mask(s);
    let mut kept = 0;
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).detached || slot == (*s).pending {
            continue;
        }
        if shared_idle_enabled(s) && !shared_idle_mapping(s, slot) {
            // Diagnostic: which evidence is missing for this detached lease.
            let reason = if (*s).failed || (*s).drop_idle {
                0
            } else if !(*s).pending.is_null() || !(*s).selected.is_null() {
                1
            } else if (*slot).fbm != (*s).h264_fbm {
                2
            } else if (*slot).mapping.is_null()
                || !(*slot).iova_mapped
                || (*slot).iommu.fd < 0
            {
                3
            } else if !(*slot).hevc_complete {
                4
            } else if !(*slot).hevc_decoder_returned {
                5
            } else if !(*slot).hevc_display_returned {
                6
            } else if (*slot).generation != (*s).h264_generation {
                7
            } else {
                8
            };
            (*s).h264_reject[reason] += 1;
            if (*s).h264_iova_audit {
                log!(
                    "H264 IOVA reap token={} slot={} reason={} complete={} decoder={} display={} detached={} picture_null={} generation={}/{}",
                    (*s).last_token,
                    i,
                    reason,
                    c_int::from((*slot).hevc_complete),
                    c_int::from((*slot).hevc_decoder_returned),
                    c_int::from((*slot).hevc_display_returned),
                    c_int::from((*slot).detached),
                    c_int::from((*slot).picture.is_null()),
                    (*slot).generation,
                    (*s).h264_generation,
                );
            }
        }
        if hevc_idle_enabled(s) && !hevc_idle_mapping(s, slot) && (*s).hevc_iova_audit {
            let reason = if (*s).failed || (*s).drop_idle {
                "failed_dropidle"
            } else if !(*s).pending.is_null() || !(*s).selected.is_null() {
                "pending_selected"
            } else if (*slot).fbm != (*s).hevc_fbm {
                "fbm"
            } else if (*slot).mapping.is_null() || !(*slot).iova_mapped || (*slot).iommu.fd < 0 {
                "mapping_iova"
            } else if !(*slot).hevc_complete {
                "complete"
            } else if !(*slot).hevc_decoder_returned {
                "decoder_return"
            } else if !(*slot).hevc_display_returned {
                "display_return"
            } else if !(*slot).detached || !(*slot).picture.is_null() {
                "detached_picture"
            } else {
                "other"
            };
            log!(
                "HEVC IOVA reap token={} slot={} reason={} complete={} decoder={} display={} detached={} picture_null={}",
                (*s).last_token,
                i,
                reason,
                c_int::from((*slot).hevc_complete),
                c_int::from((*slot).hevc_decoder_returned),
                c_int::from((*slot).hevc_display_returned),
                c_int::from((*slot).detached),
                c_int::from((*slot).picture.is_null()),
            );
        }
        if asp_waiting_display(s, slot) {
            continue;
        }
        let asp_idle = kept < ASP_IDLE_MAX
            && asp_keep.is_none_or(|mask| mask & (1 << i) != 0)
            && asp_idle_mapping(s, slot);
        if (hevc_idle_mapping(s, slot) && kept < hevc_limit)
            || (jpeg_idle_mapping(s, slot) && kept < JPEG_IDLE_MAX)
            || (shared_idle_mapping(s, slot) && kept < h264_limit)
            || asp_idle
        {
            if shared_idle_enabled(s) {
                (*s).h264_reap_kept += 1;
            }
            if asp_idle && (*s).asp_audit && !(*slot).asp.idle_logged {
                asp_event(s, "idle", &(*slot).asp, format_args!("kept={}", kept + 1));
                (*slot).asp.idle_logged = true;
            }
            kept += 1;
        } else {
            dispose_slot(s, slot);
            if (jpeg_iova || (*s).asp_reuse) && !dropping_idle && (*s).failed {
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
    if (*s).main8_deferred {
        (*s).pending = null_mut();
        (*s).main8_deferred = false;
    }
    if (*s).jpeg_iova_reuse {
        // Deliberate reset invalidates the pin and all return evidence.
        (*s).jpeg_fbm = null_mut();
        (*s).selected = null_mut();
        (*s).drop_idle = true;
    }
    if shared_idle_enabled(s) {
        // A deliberate reset invalidates the pin and all return evidence.
        (*s).h264_generation = (*s).h264_generation.wrapping_add(1);
        (*s).h264_fbm = null_mut();
    }
    let phase = (*s).asp_phase;
    if asp_tracking(s) {
        if phase != ASP_CLOSE {
            (*s).asp_phase = ASP_RESET;
        }
        if (*s).asp_audit {
            asp_event(s, "reset", &AspLease::EMPTY, format_args!(""));
        }
    }
    // Caller holds SDK scope; quiesce references before restoring vendor
    // fields. FREE must precede destruction of the same VE context.
    (*(*s).api).reset.unwrap_unchecked()((*d).decoder);
    (*s).drop_idle = true;
    (*s).pending = null_mut();
    (*s).selected = null_mut();
    (*s).hevc_deferred = false;
    detach_bound(s);
    reap_slots(s);
    if asp_tracking(s) {
        asp_retire(s);
        if (*s).asp_phase == ASP_RESET {
            (*s).asp_history.clear();
        }
        (*s).asp_phase = phase;
    }
    if (*s).jpeg_iova_reuse {
        (*s).drop_idle = (*s).failed;
    }
}

unsafe fn detach_bound(s: *mut Stream) {
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).picture.is_null() {
            detach(slot);
            asp_detach(s, slot, "reset");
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
    asp_profile: bool,
) -> c_int {
    if out.is_null() {
        return -1;
    }
    out.write(null_mut());
    let main8 = matches!(hevc, HevcMode::Main8);
    let main10 = matches!(hevc, HevcMode::Main10);
    let h264_large =
        codec == CC_CODEC_H264 && matches!((w, h), (3840, 2160) | (4096, 2304));
    let vp9_p0_large = codec == CC_CODEC_VP9 && !p2 && (w, h) == (3840, 2160);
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
            w < 16
                || h < 16
                || (w | h) & 1 != 0
                || (!(h264_large || vp9_p0_large) && (w > 1920 || h > 1088))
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
    (*s).hevc_iova_audit =
        main10 && env_is("LIBVA_CEDARC_HEVC_IP_IOVA_AUDIT_VERBOSE", "1");
    (*s).jpeg_iova_stats = jpeg_1080p && env_is("LIBVA_CEDARC_JPEG_IOVA_STATS", "1");
    (*s).asp_context = asp_profile && codec == CC_CODEC_MPEG4 && (w, h) == crate::mpeg4_geometry::HD;
    (*s).asp_audit = (*s).asp_context && env_is("LIBVA_CEDARC_MPEG4_ASP_IOVA_AUDIT", "1");
    // Prediction defaults on; =0 opts out. The validated configuration is
    // 1920x1080 ASP with one linear NV12 output, a ready runtime and a checked
    // span. Other profiles and geometries have asp_context=false.
    (*s).asp_predict_requested =
        (*s).asp_context && !env_is("LIBVA_CEDARC_MPEG4_ASP_IOVA_PREDICT", "0");
    (*s).asp_token = -1;
    // Validated on AVC High 1080p60, Main 1080p30, Constrained Baseline 720p30,
    // High 1080p30 four-slice, exact 3840x2160 and 4096x2304.
    // The decoder opens at the coded size: 1080p is 1920x1088.
    (*s).h264_iova_reuse = match codec {
        CC_CODEC_H264 => match std::env::var_os("LIBVA_CEDARC_H264_IOVA_REUSE") {
            Some(value) => value != "0",
            None => h264_reuse_default_dimensions(w, h),
        },
        CC_CODEC_VP8 => match std::env::var_os("LIBVA_CEDARC_VP8_IOVA_REUSE") {
            Some(value) => value != "0",
            None => w <= 1920 && h <= 1088,
        },
        CC_CODEC_VP9 if !p2 && (w, h) == (3840, 2160) => {
            match std::env::var_os("LIBVA_CEDARC_VP9_IOVA_REUSE") {
                Some(value) => value != "0",
                None => true,
            }
        }
        _ => false,
    };
    (*s).h264_iova_audit =
        (*s).h264_iova_reuse && env_is("LIBVA_CEDARC_H264_IOVA_AUDIT_VERBOSE", "1");
    #[cfg(feature = "driver")]
    if codec == CC_CODEC_H264 && (*s).h264_iova_reuse {
        (*s).h264_fbm_counts = crate::stream_codec::fbm_counts(codec, api);
    }
    (*s).h264_mark_all_display_returns =
        codec == CC_CODEC_H264 && w <= 1920 && h <= 1088;
    (*s).last_token = -1;
    if main10 {
        (*s).hevc_ip_length4 = !env_is("LIBVA_CEDARC_HEVC_IP_LENGTH4", "0");
        (*s).hevc_ip_iova = match std::env::var_os("LIBVA_CEDARC_HEVC_IP_IOVA_REUSE").as_deref() {
            Some(v) if v == "0" => IOVA_OFF,
            Some(v) if v == "1" => IOVA_ON,
            _ if (*s).hevc_ip_length4 => IOVA_ON,
            _ => 0,
        };
    } else if main8 {
        // Annex B remains available for a diagnostic comparison.
        (*s).hevc_ip_length4 = !env_is("LIBVA_CEDARC_HEVC_MAIN8_LENGTH4", "0");
    }
    #[cfg(feature = "sbm-wakeup")]
    if main8 || main10 {
        (*s).wake_registered = true;
        (*s).wake_owner = wake::open(
            main10 && w == 3840 && h == 2160 && (*s).hevc_ip_length4 && (*s).hevc_ip_iova == IOVA_ON,
        );
        (*s).wake_trace = (*s).wake_owner
            && std::env::var_os("LIBVA_TRACE").is_some_and(|val| !val.is_empty());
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
            && (!(p2 || main8 || main10 || h264_large || vp9_p0_large) || single_linear_nv12)
        {
            (*s).jpeg_iova_reuse = jpeg_iova_ready && single_linear_nv12;
            (*s).ve = cfg.veOpsS;
            (*s).ve_self = cfg.pVeOpsSelf;
            #[cfg(feature = "runtime-loader")]
            {
                // Reuse defaults on; =0 opts out. Besides asp_context and the
                // runtime check, keep the linear-output and SPAN validations.
                (*s).asp_reuse = (*s).asp_context
                    && single_linear_nv12
                    && !env_is("LIBVA_CEDARC_MPEG4_ASP_IOVA_REUSE", "0")
                    && crate::stream_codec::mpeg4_asp_runtime_ready();
            }
            if (*s).asp_audit {
                asp_event(
                    s,
                    "open",
                    &AspLease::EMPTY,
                    format_args!(
                        "profile=3 entrypoint=1 width=1920 height=1080 reuse={} cfg_nv12={}",
                        u8::from((*s).asp_reuse), u8::from(single_linear_nv12)
                    ),
                );
            }
            if (*s).asp_context {
                asp_policy_event(s, "open");
            }
            out.write(d);
            return 0;
        }
        (*api).destroy.unwrap_unchecked()(decoder);
    }
    #[cfg(feature = "sbm-wakeup")]
    if (*s).wake_registered {
        wake::release((*s).wake_owner);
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
    stream_open(out, w, h, codec, false, HevcMode::None, false)
}

#[cfg(feature = "driver")]
pub(crate) unsafe fn stream_open_mpeg4_asp(out: *mut *mut Decoder, w: u32, h: u32) -> c_int {
    stream_open(out, w, h, CC_CODEC_MPEG4, false, HevcMode::None, true)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_open_vp9_p2(out: *mut *mut Decoder, w: u32, h: u32) -> c_int {
    stream_open(out, w, h, CC_CODEC_VP9, true, HevcMode::None, false)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_open_hevc_main8(
    out: *mut *mut Decoder,
    w: u32,
    h: u32,
) -> c_int {
    stream_open(out, w, h, CC_CODEC_H265, false, HevcMode::Main8, false)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_open_hevc_main10(
    out: *mut *mut Decoder,
    w: u32,
    h: u32,
) -> c_int {
    stream_open(out, w, h, CC_CODEC_H265, false, HevcMode::Main10, false)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_hevc_length4(d: *const Decoder) -> c_int {
    let s = stream_of(d);
    c_int::from(!s.is_null() && (*s).hevc_ip_length4)
}

#[cfg(all(test, feature = "driver", feature = "hevc"))]
pub(crate) fn with_test_hevc_length4(f: impl FnOnce(*mut Decoder)) {
    let mut stream: Stream = unsafe { zeroed() };
    stream.hevc_ip_length4 = true;
    let mut decoder = Decoder {
        stream: &raw mut stream,
        ..unsafe { zeroed() }
    };
    f(&raw mut decoder);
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

unsafe fn main8_live_mapping(slot: *const Slot, offset: u32) -> bool {
    let size = (*slot).b.size;
    !(*slot).mapping.is_null()
        && (*slot).iova_mapped
        && (*slot).phys_offset == offset
        && valid_span((*slot).iommu.iommu_addr, offset, MAIN8_END, false)
        && [(*slot).b.fd, (*slot).iommu.fd].into_iter().all(|fd| {
            identity(fd) == Some((*slot).identity) && lseek(fd, 0, SEEK_END as _) == i64::from(size)
        })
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
    if (*s).asp_reuse
        && (plane_end != SPAN
            || (*s).failed
            || (*s).drop_idle
            || !(*s).pending.is_null()
            || !(*s).selected.is_null())
    {
        return null_mut();
    }
    let check_offset = (*s).vp9_p2
        || (*s).hevc_main8
        || (*s).hevc_ip_iova == IOVA_ON
        || jpeg_reuse
        || shared_idle_enabled(s)
        || (*s).asp_reuse;
    let offset = if check_offset { phy_offset(s) } else { 0 };
    let (mut slot, mut idle): (*mut Slot, *mut Slot) = (null_mut(), null_mut());
    for i in 0..MAX_HELD {
        let it = slot_at(s, i);
        let jpeg_idle = jpeg_idle_mapping(s, it);
        let asp_idle = asp_idle_mapping(s, it);
        if jpeg_idle && (*it).b.fd == (*b).fd && (*it).identity != wanted {
            *busy = true; // A recycled fd must retire the old lease before a new GET.
            return null_mut();
        }
        if !(*it).mapping.is_null() && (*it).identity == wanted {
            if jpeg_idle || hevc_idle_mapping(s, it) || shared_idle_mapping(s, it) || asp_idle {
                if identity((*it).iommu.fd) != Some(wanted)
                    || lseek((*it).iommu.fd, 0, SEEK_END as _) != i64::from((*b).size)
                    || ((jpeg_idle || (*s).hevc_main8 || (shared_idle_enabled(s) && !(*s).vp9_p2))
                        && (*it).b.fd != (*b).fd)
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
                if asp_idle {
                    let previous = asp_slot_token(it);
                    asp_map(s, it, plane_end, Some(previous));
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
        if idle.is_null()
            && (hevc_idle_mapping(s, it)
                || jpeg_idle
                || shared_idle_mapping(s, it)
                || asp_idle)
        {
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
    if (jpeg_reuse || (*s).hevc_reordered) && identity(fd) != Some(wanted) {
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
        let rc = get((*s).ve_self, addr_of_mut!((*slot).iommu));
        if (*s).asp_context {
            (*s).iova_gets += 1;
            (*s).asp_get_errors += u64::from(rc != 0);
        }
        if asp_tracking(s) {
            asp_map(s, slot, plane_end, None);
            if (*s).asp_audit {
                asp_event(s, "get", &(*slot).asp, format_args!("rc={rc}"));
            }
        }
        if (*s).asp_reuse && rc != 0 {
            (*s).failed = true;
            // If a failing call wrote an address, free it during reset with
            // the live VE handle, without ever binding it.
            (*slot).iova_mapped = (*slot).iommu.iommu_addr != 0;
        } else if rc >= 0 {
            (*slot).iova_mapped = true;
            if (*s).hevc_reordered {
                (*slot).allocation = MappedAllocation {
                    iommu: (*slot).iommu,
                    base: map,
                    size: (*b).size,
                    ve: (*s).ve,
                    ve_self: (*s).ve_self,
                };
            }
            if (*s).vp9_p2
                || (*s).hevc_main8
                || (*s).hevc_ip_iova != 0
                || jpeg_iova
                || shared_idle_enabled(s)
            {
                (*s).iova_gets += 1;
            }
            if valid_span((*slot).iommu.iommu_addr, offset, plane_end, split10) {
                return slot;
            }
        }
    }
    if ((*s).hevc_main8 || jpeg_iova || (*s).asp_reuse) && (*slot).iova_mapped {
        // No FBM was bound, but a successful GET must still be freed during
        // the failure reset, using the live VE context.
        (*slot).detached = true;
        (*s).failed = true;
    } else {
        dispose_slot(s, slot);
    }
    null_mut()
}

unsafe fn main8_defer_busy_idr(s: *mut Stream, target: *const Backing) -> *mut Slot {
    if !(*s).hevc_main8
        || !(*s).hevc_ip_length4
        || (*s).failed
        || (*s).drop_idle
        || !(*s).pending.is_null()
        || !(*s).selected.is_null()
        || (*s).hevc_fbm.is_null()
    { return null_mut(); }
    let Some(wanted) = identity((*target).fd) else { return null_mut(); };
    let mut candidate: *mut Slot = null_mut();
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if !(*slot).mapping.is_null() && (*slot).identity == wanted {
            if !candidate.is_null() { return null_mut(); }
            candidate = slot;
        }
    }
    if candidate.is_null() { return null_mut(); }
    let p = (*candidate).picture;
    if (*candidate).b.fd == (*target).fd
        && same_geometry(addr_of!((*candidate).b), target)
        && !p.is_null()
        && !(*candidate).detached
        && (*candidate).hevc_complete
        && (*candidate).hevc_display_returned
        && !(*candidate).hevc_decoder_returned
        && main8_bound_layout(s, candidate, p)
        && main8_live_mapping(candidate, (*candidate).phys_offset)
    { candidate } else { null_mut() }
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

/// A length-prefixed (MP4) AU that starts a new GOP: every VCL NAL is an IDR
/// and the first VCL NAL is an IDR. Parameter sets may be absent because MP4
/// carries them in the sample description.
fn length4_independent_h264_idr(au: &[u8]) -> bool {
    let mut i = 0;
    let mut vcl = 0;
    while i + 4 < au.len() {
        let len = u32::from_be_bytes([au[i], au[i + 1], au[i + 2], au[i + 3]]) as usize;
        let start = i + 4;
        if len == 0 || start + len > au.len() {
            return false;
        }
        let nal = au[start];
        if nal & 128 != 0 {
            return false;
        }
        match nal & 31 {
            1..=5 => {
                // Only IDR slices may appear, and the first one must be an IDR.
                if nal & 31 != 5 || nal & 0x60 == 0 {
                    return false;
                }
                vcl += 1;
            }
            6 | 7 | 8 | 9 => (),
            _ => return false,
        }
        i = start + len;
    }
    vcl > 0 && i == au.len()
}

/// True when `au` is framed as consecutive 4-byte big-endian NAL lengths that
/// consume it exactly. Length-prefixed AUs can start with bytes that look like
/// an Annex B start code, so framing is decided by this walk, never by a prefix
/// comparison.
fn length4_framed(au: &[u8]) -> bool {
    let mut i = 0;
    while i + 4 <= au.len() {
        let len = u32::from_be_bytes([au[i], au[i + 1], au[i + 2], au[i + 3]]) as usize;
        let start = i + 4;
        if len == 0 || start + len > au.len() {
            return false;
        }
        i = start + len;
    }
    i == au.len() && !au.is_empty()
}

/// An independent H.264 IDR in either framing: Annex B with in-band parameter
/// sets, or a length-prefixed MP4 AU made only of IDR slices.
fn independent_h264_idr(au: &[u8]) -> bool {
    if length4_framed(au) {
        return length4_independent_h264_idr(au);
    }
    self_contained_h264_idr(au)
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

// The Simple packer writes both 64-byte matrices and a sequence extension.
const MPEG2_HEADER_BYTES: usize = 12 + 2 * 64;
const MPEG2_SEQUENCE_BYTES: usize = MPEG2_HEADER_BYTES + 10;
const HEVC_AUD: &[u8] = &[0, 0, 0, 1, 0x46, 1, 0x50];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mpeg2AuKind {
    I,
    P,
}

fn mpeg2_simple_au_kind(au: &[u8]) -> Option<Mpeg2AuKind> {
    if au.is_empty() {
        return None;
    }
    let (mut sequence, mut picture, mut slices) = (false, None, false);
    let mut i = 0;
    while i + 3 < au.len() {
        if au[i..i + 3] != [0, 0, 1] {
            i += 1;
            continue;
        }
        match au[i + 3] {
            0xb3 if !sequence && picture.is_none() => sequence = true,
            0xb3 => return None,
            0 if picture.is_some() || i + 5 >= au.len() => return None,
            0 => {
                picture = match (au[i + 5] >> 3) & 7 {
                    1 => Some(Mpeg2AuKind::I),
                    2 => Some(Mpeg2AuKind::P),
                    _ => return None,
                }
            }
            1..=0xaf if picture.is_some() => slices = true,
            1..=0xaf => return None,
            0xb8 if picture.is_none() && sequence => (),
            0xb8 | 0xb7 => return None,
            _ => (),
        }
        i += 4;
    }
    match (sequence, picture, slices) {
        (true, Some(Mpeg2AuKind::I), true) if au.starts_with(&[0, 0, 1, 0xb3]) => Some(Mpeg2AuKind::I),
        (false, Some(Mpeg2AuKind::P), true) if au.starts_with(&[0, 0, 1, 0]) => Some(Mpeg2AuKind::P),
        _ => None,
    }
}

// The SDK scanner needs at least 64 bytes around a following start code.
// H.262 permits a repeat sequence before a P. Never copy a GOP or picture.
fn mpeg2_boundary(
    au: &[u8],
    continuing: bool,
    sequence: &mut [u8; MPEG2_SEQUENCE_BYTES],
) -> Option<Mpeg2AuKind> {
    if au.len() > MAX_AU - sequence.len() {
        return None;
    }
    let kind = mpeg2_simple_au_kind(au)?;
    if kind == Mpeg2AuKind::I {
        let (header, tail) = au.split_first_chunk::<MPEG2_SEQUENCE_BYTES>()?;
        if !header[MPEG2_HEADER_BYTES..].starts_with(&[0, 0, 1, 0xb5])
            || header[MPEG2_HEADER_BYTES + 4] >> 4 != 1
            || !tail.starts_with(&[0, 0, 1, 0xb8])
        {
            return None;
        }
        *sequence = *header;
    } else if !continuing || !sequence.starts_with(&[0, 0, 1, 0xb3]) {
        return None;
    }
    Some(kind)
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

fn main8_length4_vps(bytes: &[u8]) -> bool {
    // Both serializers start with a VPS with a two-byte header and RBSP.
    bytes.len() >= 7
        && bytes[4..6] == [0x40, 1]
        && (3..=bytes.len() - 4)
            .contains(&(u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize))
}

#[cfg(all(test, feature = "driver", feature = "hevc"))]
#[test]
fn hevc_main8_length4_p_sbm_wrap() {
    use crate::hevc::Main8PsCache;
    use crate::va_abi::{
        cc_hevc_au_length4, cc_hevc_au_length4_p_prefix, cc_hevc_slice,
        VAIQMatrixBufferHEVC, VAPictureHEVC, VAPictureParameterBufferHEVC, VAProfileHEVCMain,
        VA_PICTURE_HEVC_INVALID, VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE,
    };

    struct Ring {
        bytes: Vec<u8>,
        start: usize,
        requests: Vec<(c_int, c_int)>,
        submissions: Vec<(VideoStreamDataInfo, c_int)>,
    }
    unsafe extern "C" fn request(
        opaque: *mut VideoDecoder,
        len: c_int,
        head: *mut *mut c_char,
        first: *mut c_int,
        ring: *mut *mut c_char,
        second: *mut c_int,
        index: c_int,
    ) -> c_int {
        let r = &mut *opaque.cast::<Ring>();
        r.requests.push((len, index));
        let base = r.bytes.as_mut_ptr();
        head.write(base.add(r.start).cast());
        first.write((r.bytes.len() - r.start) as c_int);
        ring.write(base.cast());
        second.write(r.start as c_int);
        0
    }
    unsafe extern "C" fn submit(
        opaque: *mut VideoDecoder, data: *mut VideoStreamDataInfo, index: c_int,
    ) -> c_int {
        (*opaque.cast::<Ring>()).submissions.push((data.read(), index));
        0
    }

    unsafe fn check_ring(expected: &[u8], pn: usize, prefix: &[u8], vcl: &[u8]) {
        // Contiguous destination, wrap in the VCL length, and wrap in the payload.
        let len = expected.len();
        for tail in [len + 1, pn - 2, pn + 6] {
            let mut r = Ring {
                bytes: vec![0xff; len + 11],
                start: len + 11 - tail,
                requests: Vec::new(),
                submissions: Vec::new(),
            };
            let calls = SbmCalls { decoder: (&raw mut r).cast(), request, submit };
            let token = 73;
            assert_eq!(queue_au(calls, prefix.as_ptr(), prefix.len(), vcl.as_ptr(), vcl.len(), &[], token), 0);
            let first = tail.min(len);
            assert_eq!(&r.bytes[r.start..r.start + first], &expected[..first]);
            assert_eq!(&r.bytes[..len - first], &expected[first..]);
            assert_eq!(r.bytes[(r.start + len) % r.bytes.len()], 0xff);
            assert_eq!(r.requests, [(len as c_int, 0)]);
            assert_eq!(r.submissions.len(), 1);
            let (info, idx) = &r.submissions[0];
            assert_eq!(*idx, 0);
            assert_eq!(info.pData, r.bytes.as_mut_ptr().add(r.start).cast());
            assert_eq!((info.nLength, info.nPts, info.nPcr), (len as c_int, token, -1));
            assert_eq!((info.bIsFirstPart, info.bIsLastPart, info.bValid), (1, 1, 1));
        }
    }

    unsafe {
        // Same direct-RPS P header as tests/test_hevc.c, with extra dummy payload for wrap.
        let vcl = [2, 1, 0xd0, 0x8b, 0xb8, 0x95, 0x96, 0x97];
        let mut p: VAPictureParameterBufferHEVC = zeroed();
        p.CurrPic.picture_id = 1;
        p.CurrPic.pic_order_cnt = 1;
        p.pic_width_in_luma_samples = 3840;
        p.pic_height_in_luma_samples = 2160;
        p.log2_diff_max_min_luma_coding_block_size = 2;
        p.log2_diff_max_min_transform_block_size = 3;
        p.sps_max_dec_pic_buffering_minus1 = 4;
        p.num_short_term_ref_pic_sets = 1;
        p.pic_fields.bits.set_chroma_format_idc(1);
        p.st_rps_bits = 7;
        for r in &mut p.ReferenceFrames {
            r.flags = VA_PICTURE_HEVC_INVALID;
        }
        p.ReferenceFrames[0] = VAPictureHEVC {
            picture_id: 2,
            flags: VA_PICTURE_HEVC_RPS_ST_CURR_BEFORE,
            ..zeroed()
        };
        let mut s: cc_hevc_slice = zeroed();
        s.data = vcl.as_ptr();
        s.size = vcl.len();
        s.param.slice_data_size = vcl.len() as u32;
        s.param.slice_data_byte_offset = 5;
        s.param.LongSliceFlags.fields.set_LastSliceOfPic(1);
        s.param.LongSliceFlags.fields.set_slice_type(1);
        let mut cache = Main8PsCache::default();
        let mut storage = null();
        let mut check = |cache: &mut Main8PsCache, p: &VAPictureParameterBufferHEVC,
                         iq: *const VAIQMatrixBufferHEVC, s: &cc_hevc_slice, hit| {
            let (mut full, mut len, mut prefix, mut pn) = (null_mut(), 0, null_mut(), 0);
            assert_eq!(cc_hevc_au_length4(VAProfileHEVCMain, p, iq, s, 1, &mut full, &mut len), 0);
            assert_eq!(cc_hevc_au_length4_p_prefix(VAProfileHEVCMain, p, iq, s, &mut prefix, &mut pn), 0);
            let expected = core::slice::from_raw_parts(full, len);
            let uncached = core::slice::from_raw_parts(prefix, pn);
            let vcl = core::slice::from_raw_parts(s.data, s.size);
            assert_eq!(len, pn + s.size);
            check_ring(expected, pn, &[], expected);
            check_ring(expected, pn, uncached, vcl);
            assert_eq!(cache.submit(p, iq, s, |prefix, data, actual_hit| {
                assert_eq!(actual_hit, hit);
                assert_eq!(prefix, uncached);
                assert_eq!(data.as_ptr(), s.data);
                assert_eq!(&prefix[pn - 4..], &(s.size as u32).to_be_bytes());
                if hit {
                    assert_eq!(prefix.as_ptr(), storage);
                }
                storage = prefix.as_ptr();
                check_ring(expected, pn, prefix, data);
                Ok(())
            }), Ok(()));
            free(prefix.cast());
            free(full.cast());
        };
        check(&mut cache, &p, null(), &s, false);

        // Change POC, VA surface IDs and VCL length without changing the sets.
        let vcl = [2, 1, 0xd1, 0x0b, 0xb8, 0x95, 0x96, 0x97, 0x98];
        p.CurrPic.pic_order_cnt = 2;
        p.CurrPic.picture_id = 3;
        p.ReferenceFrames[0].pic_order_cnt = 1;
        p.ReferenceFrames[0].picture_id = 1;
        s.data = vcl.as_ptr();
        s.size = vcl.len();
        s.param.slice_data_size = vcl.len() as u32;
        check(&mut cache, &p, null(), &s, true);

        // A changed PPS ID (ue(1) in the header) misses, while a rejected
        // submission for that key leaves the prior entry usable.
        let new_pps = [2, 1, 0xa4, 0x42, 0xee, 0x95, 0x96, 0x97, 0x98];
        s.data = new_pps.as_ptr();
        assert_eq!(cache.submit(&p, null(), &s, |_, _, hit| {
            assert!(!hit);
            Err(-5)
        }), Err(-5));
        s.data = vcl.as_ptr();
        check(&mut cache, &p, null(), &s, true);
        s.data = new_pps.as_ptr();
        check(&mut cache, &p, null(), &s, false);
        p.init_qp_minus26 = 1;
        check(&mut cache, &p, null(), &s, false);

        // Only scaling-list data used in the SPS participates in the key.
        let mut iq: VAIQMatrixBufferHEVC = zeroed();
        iq.ScalingListDC16x16 = [16; 6];
        iq.ScalingListDC32x32 = [16; 2];
        check(&mut cache, &p, &iq, &s, true);
        p.pic_fields.bits.set_scaling_list_enabled_flag(1);
        check(&mut cache, &p, &iq, &s, false);
        iq.ScalingList4x4[0][0] = 16;
        check(&mut cache, &p, &iq, &s, false);

        // A would-be hit must still check the current slice's header boundary.
        s.param.slice_data_byte_offset -= 1;
        assert_eq!(cache.submit(&p, &iq, &s, |_, _, _| panic!("invalid slice queued")), Err(-22));
        s.param.slice_data_byte_offset += 1;
        check(&mut cache, &p, &iq, &s, true);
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
    reordered: bool,
) -> c_int {
    let s = stream_of(d);
    let jpeg_reuse = !s.is_null() && (*s).jpeg_iova_reuse;
    let jpeg_iova = jpeg_reuse || (!s.is_null() && (*s).jpeg_iova_stats);
    let asp = !s.is_null() && asp_tracking(s);
    let asp_reuse = asp && (*s).asp_reuse;
    if asp {
        (*s).asp_token = token;
    }
    let main8 = !s.is_null() && (*s).hevc_main8;
    let hevc_prefix = hevc_single_p
        && prefix_len != 0
        && !independent_idr
        && !s.is_null()
        && (*s).codec == CC_CODEC_H265
        && ((*s).hevc_main10 || main8)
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
        || (!reordered && (*s).hevc_reordered)
        || (jpeg_iova && prefix_len != 0)
    {
        if jpeg_iova || asp_reuse {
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
    let hevc = main8 || (*s).hevc_main10;
    if (hevc && prefix_len + len > MAX_AU - HEVC_AUD.len())
        || (main8 && ((prefix_len != 0 && !hevc_prefix) || (independent_idr && !(*s).hevc_ip_length4)))
    {
        cc_stream_discard_hevc_ip_idle(d);
        return -1;
    }
    let data_bytes = core::slice::from_raw_parts(data, len);
    if main8 {
        let framed = if hevc_prefix {
            // The packer already validated the VCL; check the two span boundaries.
            let bytes = core::slice::from_raw_parts(prefix, prefix_len);
            bytes.split_last_chunk::<4>().is_some_and(|(headers, vcl_size)| {
                main8_length4_vps(headers) && u32::from_be_bytes(*vcl_size) as usize == len
            })
        } else if (*s).hevc_ip_length4 {
            main8_length4_vps(data_bytes)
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
    #[cfg(feature = "driver")]
    if reordered {
        if (*s).codec != CC_CODEC_H265
            || !(*s).hevc_main10
            || !(*s).hevc_ip_length4
            || (*s).hevc_ip_iova != IOVA_ON
            || (*d).width != P2_WIDTH
            || (*d).height != P2_HEIGHT
            || (!(*s).hevc_reordered && (!independent_idr || (*s).last_token >= 0))
        {
            return -1;
        }
        if independent_idr {
            let Some(read_counts) = crate::stream_codec::hevc_fbm_counts(api) else {
                log!("cedarc HEVC Main10: private FBM counters unavailable");
                return -1;
            };
            if (*s).hevc_reordered
                && !reset_reordered_gop(d, &scope, |pool| read_counts.map(|count| count(pool)))
            {
                log!("cedarc HEVC Main10: old GOP reset unproven token={token}");
                (*s).failed = true;
                set_scope(&scope);
                reset_bindings(d);
                set_scope(null());
                return -1;
            }
            (*s).hevc_reordered = true;
        }
    }
    let mpeg2_kind = if (*s).codec == CC_CODEC_MPEG2 {
        let continuing = (*s).last_token >= 0;
        let Some(kind) = mpeg2_boundary(data_bytes, continuing, &mut (*s).mpeg2_sequence) else {
            return -1;
        };
        if kind == Mpeg2AuKind::I && continuing {
            set_scope(&scope);
            reset(decoder);
            set_scope(null());
            reap_slots(s);
        }
        Some(kind)
    } else {
        None
    };
    let mpeg2_trace =
        mpeg2_kind.is_some()
            && std::env::var_os("LIBVA_CEDARC_MPEG2_TRACE").is_some_and(|value| value == "1");
    let mut busy = false;
    let mut slot = map_target(d, target, &mut busy);
    if mpeg2_trace {
        log!(
            "cedarc MPEG-2 trace: map token={token} kind={} target_fd={} slot={} busy={}",
            if mpeg2_kind == Some(Mpeg2AuKind::I) { "I" } else { "P" },
            (*target).fd,
            c_int::from(!slot.is_null()),
            c_int::from(busy),
        );
    }
    let main8_deferred = if slot.is_null() && busy && main8 && independent_idr {
        slot = main8_defer_busy_idr(s, target);
        !slot.is_null()
    } else { false };
    if reordered && slot.is_null() && busy && !independent_idr {
        slot = reordered_defer_same_target(s, target);
        (*s).hevc_deferred = !slot.is_null();
    }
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
        && independent_h264_idr(data_bytes)
    {
        // Independent Annex B IDR: let Cedar return old-GOP DPB references.
        // VA still owns all underlying buffers, including previous exports.
        if shared_idle_enabled(s) {
            (*s).h264_generation = (*s).h264_generation.wrapping_add(1);
            (*s).h264_fbm = null_mut();
            (*s).h264_idr_resets += 1;
        }
        set_scope(&scope);
        reset(decoder);
        set_scope(null());
        reap_slots(s);
        busy = false;
        slot = map_target(d, target, &mut busy);
    }
    if slot.is_null() && (*s).hevc_main10 && !reordered {
        log!(
            "cedarc HEVC Main10 I/P: map_target failed token={token} busy={} independent_idr={}",
            c_int::from(busy),
            c_int::from(independent_idr)
        );
        slot = hevc_ip_retry_busy_idr(d, &scope, target, independent_idr, busy, token);
    }
    if slot.is_null() {
        if reordered || jpeg_iova || asp_reuse || (main8 && (*s).failed) {
            if reordered {
                log!("cedarc HEVC Main10: reorder target unavailable token={token} busy={busy}");
                if busy {
                    log_reordered_busy(s, target, token);
                }
                (*s).failed = true;
            }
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
    (*s).main8_deferred = main8_deferred;
    (*s).selected = null_mut();
    (*s).vp8_confirmed = false;
    set_scope(&scope);

    #[cfg(feature = "sbm-wakeup")]
    let mut armed = if (*s).hevc_main10 && (*s).wake_owner && hevc_prefix {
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
    let suffix: &[u8] = if mpeg2_kind.is_some() {
        &(*s).mpeg2_sequence
    } else if hevc && !(*s).hevc_ip_length4 {
        HEVC_AUD
    } else {
        &[]
    };
    let mut ok = false;
    let queued = queue_au(calls, prefix, prefix_len, data, len, suffix, token);
    if queued != 0 {
        if (*s).hevc_main10 {
            log!("cedarc HEVC Main10 I/P: queue failed token={token}");
        }
        if main8 {
            log!("cedarc HEVC Main8: queue failed token={token}");
        }
    } else {
        if reordered && !independent_idr && !(*s).failed {
            // Give the frame SBM worker time to publish this AU before the first decode.
            let delay = timespec {
                tv_sec: 0,
                tv_nsec: 125_000,
            };
            nanosleep(&delay, null_mut());
        }
        let decode = (*api).decode.unwrap_unchecked();
        let mut last = -1;
        // The empty-SBM answer normally resolves well inside the 2 ms cadence,
        // so poll shortly first and only then fall back: the overshoot of a
        // fixed 2 ms wait is otherwise pure per-AU latency.
        let mut empty = 0u32;
        for step in 0..STREAM_DECODE_STEPS {
            if (*s).failed {
                break;
            }
            let mut r = decode(decoder, 0, 0, 0, 0);
            last = r;
            #[cfg(feature = "sbm-wakeup")]
            if armed != 0
                && !(*s).failed
                && step + 1 < STREAM_DECODE_STEPS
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
                r = decode(decoder, 0, 0, 0, 0);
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
                if reordered {
                    ok = !(*s).hevc_deferred && reordered_bound(s, slot, p);
                    (*slot).hevc_complete = ok;
                } else if (*s).vp9_p2 || (*s).hevc_main10 {
                    ok = split10_bound_layout(s, slot, p);
                    if (*s).vp9_p2 {
                        (*slot).hevc_complete = ok;
                    }
                    if !ok {
                        split10_rejected(s, "completed FBM layout", p);
                    }
                } else if main8 {
                    ok = main8_bound_layout(s, slot, p);
                } else {
                    ok = cc_rust_picture_complete(&picture_crop(p), (*d).width, (*d).height) != 0;
                    if shared_idle_enabled(s) {
                        // Caching evidence only; it never fails the AU. The SDK
                        // restores the picture descriptor when it returns the
                        // buffer, so completion proves the lease, not the
                        // descriptor: bind-time verification is recorded
                        // separately in `h264_bind_verified`.
                        (*slot).hevc_complete = ok && !(*slot).mapping.is_null()
                            && (*slot).iova_mapped
                            && (*slot).iommu.fd >= 0
                            && (*slot).generation == (*s).h264_generation;
                        (*s).h264_complete_sets += u64::from((*slot).hevc_complete);
                    }
                }
                if asp && ok {
                    asp_complete(s, slot, p, r);
                }
                break;
            }
            if r == VDECODE_RESULT_NO_BITSTREAM {
                if mpeg2_kind.is_some() {
                    break;
                }
                empty += 1;
                if empty <= FAST_EMPTY_POLLS {
                    let delay = timespec {
                        tv_sec: 0,
                        tv_nsec: FAST_EMPTY_NS,
                    };
                    nanosleep(&delay, null_mut());
                } else if fine_poll() && empty <= FAST_EMPTY_POLLS + FINE_EMPTY_POLLS {
                    let delay = timespec {
                        tv_sec: 0,
                        tv_nsec: FINE_EMPTY_NS,
                    };
                    nanosleep(&delay, null_mut());
                } else {
                    sleep_ms(2);
                }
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
        if mpeg2_trace && !ok {
            log!(
                "cedarc MPEG-2 trace: decode failed token={token} kind={} rc={last} empty={empty} \
                 selected={} slot={}",
                if mpeg2_kind == Some(Mpeg2AuKind::I) { "I" } else { "P" },
                c_int::from(!(*s).selected.is_null()),
                c_int::from(!slot.is_null()),
            );
        }
    }
    revoke(s);

    let get = (*api).get_picture.unwrap_unchecked();
    let put = (*api).put_picture.unwrap_unchecked();
    if ok && reordered {
        ok = reordered_display(d, s);
    } else if ok && hevc {
        let shown = get(decoder, 0);
        if (*s).hevc_iova_audit {
            log!(
                "HEVC IOVA display token={} shown={} selected={} current_slot=selected complete={} decoder={} display={} detached={}",
                (*s).last_token,
                c_int::from(!shown.is_null()),
                c_int::from(shown == (*s).selected),
                c_int::from((*slot).hevc_complete),
                c_int::from((*slot).hevc_decoder_returned),
                c_int::from((*slot).hevc_display_returned),
                c_int::from((*slot).detached),
            );
        }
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
        if (*s).hevc_iova_audit && !shown.is_null() {
            log!(
                "HEVC IOVA display_after_put token={} complete={} decoder={} display={} detached={} picture_null={}",
                (*s).last_token,
                c_int::from((*slot).hevc_complete),
                c_int::from((*slot).hevc_decoder_returned),
                c_int::from((*slot).hevc_display_returned),
                c_int::from((*slot).detached),
                c_int::from((*slot).picture.is_null()),
            );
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
    let mut h264_shown = 0;
    let mut h264_display_matches = false;
    for _ in 0..MAX_HELD {
        if hevc || !ok || ((jpeg_reuse || asp_reuse) && (*s).failed) {
            break;
        }
        let p = get(decoder, 0);
        if p.is_null() || ((jpeg_reuse || asp_reuse) && (*s).failed) {
            break;
        }
        // Record the exact slot before put(): put() may detach it synchronously,
        // and reordered display commonly differs from the current selected AU.
        let h264_display = if shared_idle_enabled(s) {
            h264_display_target(s, p)
        } else {
            null_mut()
        };
        if (*s).h264_iova_audit {
            let slot_index = (0..MAX_HELD)
                .find(|&i| slot_at(s, i) == h264_display);
            log!(
                "H264 IOVA display token={} shown={} selected={} target_slot={} complete={} decoder={} display={} detached={}",
                (*s).last_token,
                c_int::from(!p.is_null()),
                c_int::from(p == (*s).selected),
                slot_index.map_or(-1, |i| i as c_int),
                c_int::from(!h264_display.is_null() && (*h264_display).hevc_complete),
                c_int::from(!h264_display.is_null() && (*h264_display).hevc_decoder_returned),
                c_int::from(!h264_display.is_null() && (*h264_display).hevc_display_returned),
                c_int::from(!h264_display.is_null() && (*h264_display).detached),
            );
        }
        let rc = if asp {
            asp_display_put(s, decoder, p, put)
        } else {
            put(decoder, p)
        };
        if rc != 0 {
            ok = false;
        } else {
            if jpeg_reuse {
                // SDK return may have restored the descriptor. Only compare identity.
                jpeg_shown += 1;
                jpeg_display_matches = p == (*s).selected;
            }
            if (*s).h264_mark_all_display_returns {
                h264_mark_display_returned(s, h264_display);
            }
            if (*s).h264_iova_audit && !h264_display.is_null() {
                log!(
                    "H264 IOVA display_after_put token={} complete={} decoder={} display={} detached={} picture_null={}",
                    (*s).last_token,
                    c_int::from((*h264_display).hevc_complete),
                    c_int::from((*h264_display).hevc_decoder_returned),
                    c_int::from((*h264_display).hevc_display_returned),
                    c_int::from((*h264_display).detached),
                    c_int::from((*h264_display).picture.is_null()),
                );
            }
            if shared_idle_enabled(s) {
                h264_shown += 1;
                h264_display_matches = p == (*s).selected;
            }
        }
    }
    #[cfg(feature = "driver")]
    if shared_idle_enabled(s) && ok && !(*s).failed && !(*s).h264_fbm.is_null() {
        if let Some(counts) = (*s).h264_fbm_counts {
            let pool = (*s).h264_fbm;
            let [decoder_count, display_count, empty_count] = [
                unsafe { counts[0](pool) },
                unsafe { counts[1](pool) },
                unsafe { counts[2](pool) },
            ];
            let (mut mapped, mut decoder_owned, mut returned) = (0, 0, 0);
            for i in 0..MAX_HELD {
                let slot = slot_at(s, i);
                if !(*slot).mapping.is_null() {
                    mapped += 1;
                    if (*slot).hevc_decoder_returned {
                        returned += 1;
                    } else {
                        decoder_owned += 1;
                    }
                }
            }
            if (*s).h264_iova_audit {
                log!(
                    "H264 IOVA ledger token={} sdk={}/{}/{} slots mapped={} decoder={} returned={}",
                    (*s).last_token,
                    decoder_count,
                    display_count,
                    empty_count,
                    mapped,
                    decoder_owned,
                    returned,
                );
            }
            if ok && !(*s).failed {
                let marked =
                    h264_mark_quiescent_display_returns(s, [decoder_count, display_count, empty_count]);
                if marked != 0 && (*s).h264_iova_audit {
                    log!(
                        "H264 IOVA quiescent_return token={} marked={}",
                        (*s).last_token,
                        marked,
                    );
                }
            }
        }
    }
    if jpeg_reuse && ok && !(*s).failed && jpeg_shown == 1 && jpeg_display_matches {
        (*slot).hevc_complete = true;
        (*slot).hevc_display_returned = true;
    }
    if shared_idle_enabled(s)
        && ok
        && !(*s).failed
        && h264_shown == 1
        && h264_display_matches
    {
        h264_mark_display_returned(s, slot);
    }
    let jpeg_missing_returns =
        jpeg_reuse && !((*slot).hevc_decoder_returned && (*slot).hevc_display_returned);
    if (*slot).picture.is_null() {
        (*slot).detached = true;
    }
    (*s).pending = null_mut();
    (*s).selected = null_mut();
    (*s).hevc_deferred = false;
    (*s).main8_deferred = false;
    if ((*s).vp9_p2 || hevc || jpeg_iova || asp_reuse) && (!ok || (*s).failed) {
        reset_bindings(d);
        ok = false;
    } else if jpeg_missing_returns {
        // Keep the existing completion result, but retire an unproven lease.
        reset_bindings(d);
        ok = !(*s).failed;
    } else {
        reap_slots(s);
        if ((*s).vp9_p2 || main8 || (*s).hevc_ip_iova == IOVA_ON || jpeg_iova || asp_reuse)
            && (*s).failed
        {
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
        d, prefix, prefix_len, data, len, token, target, false, false, false,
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
    stream_submit_spans(d, prefix, prefix_len, data, len, token, target, false, true, false)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_submit_hevc_idr(
    d: *mut Decoder,
    au: *const u8,
    len: usize,
    token: i64,
    target: *mut Backing,
) -> c_int {
    stream_submit_spans(d, null(), 0, au, len, token, target, true, false, false)
}

#[cfg(feature = "driver")]
pub(crate) unsafe fn stream_submit_hevc_reordered(
    d: *mut Decoder,
    au: *const u8,
    len: usize,
    token: i64,
    target: *mut Backing,
    independent_idr: bool,
) -> c_int {
    stream_submit_spans(d, null(), 0, au, len, token, target, independent_idr, false, true)
}

#[no_mangle]
pub unsafe extern "C" fn cc_stream_close(d: *mut Decoder) {
    let s = stream_of(d);
    if s.is_null() {
        return;
    }
    #[cfg(feature = "sbm-wakeup")]
    if (*s).wake_registered {
        wake::disable();
    }
    let api = (*s).api;
    let set_scope = (*api).scope.unwrap_unchecked();
    let scope = decoder_scope(s);
    let decoder = (*d).decoder;
    set_scope(&scope);
    if asp_tracking(s) {
        (*s).asp_phase = ASP_CLOSE;
    }
    if (*s).vp9_p2
        || (*s).hevc_main8
        || (*s).hevc_ip_iova == IOVA_ON
        || (*s).jpeg_iova_reuse
        || (*s).jpeg_iova_stats
        || (*s).h264_iova_reuse
        || asp_tracking(s)
    {
        reset_bindings(d);
    } else {
        (*api).reset.unwrap_unchecked()(decoder);
        detach_bound(s);
        reap_slots(s);
    }
    if (*s).asp_audit {
        asp_event(s, "destroy", &AspLease::EMPTY, format_args!(""));
    }
    (*api).destroy.unwrap_unchecked()(decoder);
    set_scope(null());
    #[cfg(feature = "sbm-wakeup")]
    if (*s).wake_registered {
        wake::release((*s).wake_owner);
        (*s).wake_registered = false;
    }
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
    if (*s).asp_context {
        let (reuse, get_errors) = (u8::from((*s).asp_reuse), (*s).asp_get_errors);
        asp_write_record(format!("ASP_IOVA event=summary ctx={s:p} phase=close reuse={reuse} get={gets} free={frees} hits={hits} get_errors={get_errors} free_errors={free_errors}"));
        asp_policy_event(s, "summary");
    }
    if (*s).h264_iova_reuse
        && (env_is("LIBVA_CEDARC_H264_IOVA_STATS", "1")
            || env_is("LIBVA_CEDARC_VP8_IOVA_STATS", "1")
            || env_is("LIBVA_CEDARC_VP9_IOVA_STATS", "1"))
    {
        log!(
            "H264_IOVA get={gets} free={frees} hits={hits} free_errors={free_errors} idr_resets={} bind_verified={} complete_sets={} dec_ret_sets={} disp_ret_sets={} reap_kept={} reject[failed_dropidle,pending_selected,fbm,mapping_iova,complete,dec_ret,disp_ret,generation,other]={:?}",
            (*s).h264_idr_resets,
            (*s).h264_bind_verified,
            (*s).h264_complete_sets,
            (*s).h264_dec_ret_sets,
            (*s).h264_disp_ret_sets,
            (*s).h264_reap_kept,
            (*s).h264_reject,
        );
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
