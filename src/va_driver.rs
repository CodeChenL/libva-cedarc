//! VA 1.22 frontend. All state and Cedar calls share one process-wide lock.
#![allow(non_upper_case_globals)]

use crate::cedar_decoder_abi::{
    self as cedar_abi, cc_codec_id, CC_CODEC_H264, CC_CODEC_H265, CC_CODEC_JPEG, CC_CODEC_MPEG2,
    CC_CODEC_MPEG4, CC_CODEC_VP8, CC_CODEC_VP9, CC_STREAM_CODEC_ID_ONLY,
};
use crate::ffi::{calloc, malloc};
use crate::stream_codec;
use crate::va_abi::*;
use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::ptr::{self, null, null_mut};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

mod objects;
mod submit;
mod upload;
mod g2d;
use objects::*;
use submit::*;
use upload::*;

macro_rules! statuses {
    ($($name:ident = $abi:ident),* $(,)?) => { $(const $name: VAStatus = $abi as VAStatus;)* };
}
statuses! {
    PARAM = VA_STATUS_ERROR_INVALID_PARAMETER,
    DISPLAY = VA_STATUS_ERROR_INVALID_DISPLAY,
    ALLOC = VA_STATUS_ERROR_ALLOCATION_FAILED,
    OPERATION = VA_STATUS_ERROR_OPERATION_FAILED,
    PROFILE = VA_STATUS_ERROR_UNSUPPORTED_PROFILE,
    ENTRY = VA_STATUS_ERROR_UNSUPPORTED_ENTRYPOINT,
    ATTR = VA_STATUS_ERROR_ATTR_NOT_SUPPORTED,
    CONFIG = VA_STATUS_ERROR_INVALID_CONFIG,
    LIMIT = VA_STATUS_ERROR_MAX_NUM_EXCEEDED,
    CONTEXT = VA_STATUS_ERROR_INVALID_CONTEXT,
    SURFACE = VA_STATUS_ERROR_INVALID_SURFACE,
    BUFFER = VA_STATUS_ERROR_INVALID_BUFFER,
    IMAGE = VA_STATUS_ERROR_INVALID_IMAGE,
    BUFFER_TYPE = VA_STATUS_ERROR_UNSUPPORTED_BUFFERTYPE,
    BUSY = VA_STATUS_ERROR_SURFACE_BUSY,
    TIMEOUT = VA_STATUS_ERROR_TIMEDOUT,
    MEMORY = VA_STATUS_ERROR_UNSUPPORTED_MEMORY_TYPE,
    FORMAT = VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT,
    IMAGE_FORMAT = VA_STATUS_ERROR_INVALID_IMAGE_FORMAT,
    FLAG = VA_STATUS_ERROR_FLAG_NOT_SUPPORTED,
    RESOLUTION = VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED,
    ENCODE = VA_STATUS_ERROR_ENCODING_ERROR,
    DECODE = VA_STATUS_ERROR_DECODING_ERROR,
    NO_SPACE = VA_STATUS_ERROR_NOT_ENOUGH_BUFFER,
    UNIMPLEMENTED = VA_STATUS_ERROR_UNIMPLEMENTED,
    UNSUPPORTED_FILTER = VA_STATUS_ERROR_UNSUPPORTED_FILTER,
}

const MAX_CONFIGS: usize = 8;
const MAX_SURFACES: usize = 64;
const MAX_SLICES: usize = 128;
const MAX_BUFFERS: usize = 2 * MAX_SLICES + 8;
const MAX_AU_BYTES: usize = 8 * 1024 * 1024;
const MAX_BUFFER_BYTES: usize = 24 * 1024 * 1024;
const MPEG4_MAX_AU_BYTES: usize = 1024 * 1024;
const DISPLAY_ATTRIB_GETTABLE: u32 = 0x0001;
// The VA display-copy attribute stores one bit per VA_EXEC_MODE_*.
const COPY_EXEC_MODES: i32 = (1 << VA_EXEC_MODE_DEFAULT)
    | (1 << VA_EXEC_MODE_POWER_SAVING)
    | (1 << VA_EXEC_MODE_PERFORMANCE);

#[derive(Clone, Copy)]
struct Config {
    id: VAConfigID,
    profile: VAProfile,
    entrypoint: VAEntrypoint,
    rate_control: u32,
}

struct Surface {
    id: VASurfaceID,
    width: u32,
    height: u32,
    bound: bool,
    context_bound: bool,
    surface_locked: bool,
    legacy_exported: bool,
    legacy_decoded: bool,
    imported: bool,
    vp9_p2_target: bool,
    hevc_main8_target: bool,
    hevc_main10_target: bool,
    enc_reconstruction_owner: VAContextID,
    vpp_target: bool,
    async_copying: bool,
    token: i64,
    vp8_generation: i64,
    vp9_generation: i64,
    result: VAStatus,
    constructing: bool,
    frame: cc_frame,
    backing: cc_backing,
    upload_state: UploadState,
    upload: UploadLease,
    /// This slot is an image created by `vaCreateImage`; it owns its backing
    /// and is never a decode or encode target.
    image_owned: bool,
    // Cached read-only CPU mapping for this backing. Reuse requires the same
    // fd and the same fstat identity; a replaced backing invalidates it.
    cpu_map: *mut c_void,
    cpu_map_size: u32,
    cpu_map_fd: i32,
    cpu_map_dev: u64,
    cpu_map_ino: u64,
}

struct Buffer {
    id: VABufferID,
    context: VAContextID,
    ty: VABufferType,
    size: u32,
    count: u32,
    capacity: u32,
    mapped: bool,
    copying: bool,
    encoding: bool,
    data: *mut c_void,
    pin: *mut DataGroup,
    coded: cc_va_enc_coded,
}

#[derive(Clone, Copy)]
struct ParamGroup {
    first: usize,
    count: usize,
}

struct DataGroup {
    data: *mut u8,
    size: usize,
    owner: *mut Buffer,
}

union Picture {
    h264: MaybeUninit<VAPictureParameterBufferH264>,
    hevc: MaybeUninit<VAPictureParameterBufferHEVC>,
    jpeg: MaybeUninit<VAPictureParameterBufferJPEGBaseline>,
    mpeg2: MaybeUninit<VAPictureParameterBufferMPEG2>,
    mpeg4: MaybeUninit<VAPictureParameterBufferMPEG4>,
    vp8: MaybeUninit<VAPictureParameterBufferVP8>,
    vp9: MaybeUninit<VADecPictureParameterBufferVP9>,
}

union Iq {
    h264: MaybeUninit<VAIQMatrixBufferH264>,
    hevc: MaybeUninit<VAIQMatrixBufferHEVC>,
    jpeg: MaybeUninit<VAIQMatrixBufferJPEGBaseline>,
    mpeg2: MaybeUninit<VAIQMatrixBufferMPEG2>,
}

union Slices {
    h264: MaybeUninit<[cc_slice; MAX_SLICES]>,
    hevc: MaybeUninit<[cc_hevc_slice; MAX_SLICES]>,
    jpeg: MaybeUninit<[cc_jpeg_slice; MAX_SLICES]>,
    mpeg2: MaybeUninit<[cc_mpeg2_slice; MAX_SLICES]>,
    mpeg4: MaybeUninit<cc_mpeg4_slice>,
    vp8: MaybeUninit<VASliceParameterBufferVP8>,
    vp9: MaybeUninit<VASliceParameterBufferVP9>,
}

struct Submission {
    target: *mut Surface,
    pic: Picture,
    iq: Iq,
    huff: MaybeUninit<VAHuffmanTableBufferJPEGBaseline>,
    have_pic: bool,
    have_iq: bool,
    have_huff: bool,
    have_vp8_prob: bool,
    nslices: usize,
    nparams: usize,
    ndata: usize,
    bytes: usize,
    slices: Slices,
    params: [ParamGroup; MAX_SLICES],
    data: [DataGroup; MAX_SLICES],
}

struct VppSubmission {
    target: *mut Surface,
    source: VASurfaceID,
    source_region: g2d::Rect,
    output_region: g2d::Rect,
    transform_flags: u32,
    color_conversion: Option<g2d::ColorConversion>,
}

impl Default for VppSubmission {
    fn default() -> Self {
        Self {
            target: null_mut(),
            source: 0,
            source_region: g2d::Rect::default(),
            output_region: g2d::Rect::default(),
            transform_flags: 0,
            color_conversion: None,
        }
    }
}

const MAX_VPP_CONTEXTS: usize = 4;

struct VppContext {
    id: VAContextID,
    submission: VppSubmission,
    temp: cc_backing,
    rgb_temp: cc_backing,
}

struct Driver {
    last_id: u32,
    last_token: i64,
    configs: [Config; MAX_CONFIGS],
    surfaces: [Surface; MAX_SURFACES],
    /// One clean `vaCreateImage` destination retained between frames.
    // shortcut: one exact-size backing only; grow it only after copy profiling
    // shows a stable gain.
    image_cache: cc_backing,
    buffers: [Buffer; MAX_BUFFERS],
    buffer_bytes: usize,
    // Driver is calloc-initialized. Allocate the worker list only for async vaCopy.
    copy_workers: Option<Box<Vec<std::thread::JoinHandle<()>>>>,
    decoder: *mut cc_decoder,
    enc: *mut cc_va_enc,
    encoder: *mut cc_encoder,
    encoder_jpeg_quality: u32,
    encoder_in_flight: bool,
    context: VAContextID,
    profile: VAProfile,
    width: u32,
    height: u32,
    vp8_generation: i64,
    vp8_last: VASurfaceID,
    vp8_golden: VASurfaceID,
    vp8_alt: VASurfaceID,
    vp9_generation: i64,
    mpeg2_reference_token: i64,
    mpeg2_next_tr: u32,
    mpeg4: cc_mpeg4_stream,
    mpeg4_reference_token: i64,
    #[cfg(feature = "hevc")]
    hevc_main8_ps_cache: Option<Box<crate::hevc::Main8PsCache>>,
    #[cfg(feature = "hevc")]
    hevc_main10_reordered_ps_cache: Option<Box<crate::hevc::Main10ReorderedPsCache>>,
    #[cfg(feature = "hevc")]
    hevc_reorder: submit::HevcReorder,
    sub: Submission,
    vpp_contexts: [VppContext; MAX_VPP_CONTEXTS],
}

extern "C" {
    fn cc_stream_open_codec(out: *mut *mut cc_decoder, w: u32, h: u32, codec: cc_codec_id) -> i32;
    fn cc_stream_can_open_codec(codec: cc_codec_id) -> i32;
    fn free(p: *mut c_void);
}

static LOCK: Mutex<()> = Mutex::new(());
static WORK_DONE: Condvar = Condvar::new();
static RT_FORMAT_WARNING: OnceLock<()> = OnceLock::new();
const RT_FORMAT_ATTR: u32 = 0;
const SLICE_MODE_ATTR: u32 = 6;
const DEC_JPEG_ATTR: u32 = 7;
const VPP_SCALING_FAST: u32 = 0x100;
const VPP_SCALING_HQ: u32 = 0x200;
const VPP_SCALING_NL_ANAMORPHIC: u32 = 0x300;
const VPP_SCALING_MASK: u32 = 0xf00;
const VPP_SCALING_FLAGS: u32 =
    VPP_SCALING_FAST | VPP_SCALING_HQ | VPP_SCALING_NL_ANAMORPHIC;
const VPP_INTERPOLATION_NEAREST: u32 = 0x1000;
const VPP_INTERPOLATION_BILINEAR: u32 = 0x2000;
const VPP_INTERPOLATION_ADVANCED: u32 = 0x3000;
const VPP_INTERPOLATION_MASK: u32 = 0xf000;
const VPP_INTERPOLATION_FLAGS: u32 =
    VPP_INTERPOLATION_NEAREST | VPP_INTERPOLATION_BILINEAR | VPP_INTERPOLATION_ADVANCED;
const VPP_ROTATION_NONE: u32 = 0;
const VPP_ROTATION_90: u32 = 1;
const VPP_ROTATION_180: u32 = 2;
const VPP_ROTATION_270: u32 = 3;
const VPP_ROTATION_FLAGS: u32 = 0xf;
const VPP_MIRROR_NONE: u32 = 0;
const VPP_MIRROR_HORIZONTAL: u32 = 1;
const VPP_MIRROR_VERTICAL: u32 = 2;
const VPP_MIRROR_FLAGS: u32 = VPP_MIRROR_HORIZONTAL | VPP_MIRROR_VERTICAL;
static VPP_COLOR_STANDARDS: [VAProcColorStandardType; 14] = [
    VAProcColorStandardNone,
    VAProcColorStandardBT601,
    VAProcColorStandardBT709,
    VAProcColorStandardBT470M,
    VAProcColorStandardBT470BG,
    VAProcColorStandardSMPTE170M,
    VAProcColorStandardSMPTE240M,
    VAProcColorStandardGenericFilm,
    VAProcColorStandardSRGB,
    VAProcColorStandardSTRGB,
    VAProcColorStandardXVYCC601,
    VAProcColorStandardXVYCC709,
    VAProcColorStandardBT2020,
    VAProcColorStandardExplicit,
];
static VPP_PIXEL_FORMATS: [u32; 1] = [VA_FOURCC_NV12];
fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn wait_for_work(
    guard: MutexGuard<'static, ()>,
    timeout: u64,
    mut pending: impl FnMut() -> bool,
) -> MutexGuard<'static, ()> {
    if timeout == VA_TIMEOUT_INFINITE as u64 {
        return WORK_DONE.wait_while(guard, |_| pending()).unwrap_or_else(|e| e.into_inner());
    }
    WORK_DONE
        .wait_timeout_while(guard, Duration::from_nanos(timeout), |_| pending())
        .unwrap_or_else(|e| e.into_inner())
        .0
}

unsafe fn encoder_pending(ctx: VADriverContextP) -> bool {
    let d = state(ctx);
    !d.is_null() && (*d).encoder_in_flight
}

unsafe fn wait_encoder_idle(ctx: VADriverContextP, guard: MutexGuard<'static, ()>) -> MutexGuard<'static, ()> {
    wait_for_work(guard, VA_TIMEOUT_INFINITE as u64, || encoder_pending(ctx))
}

fn notify_encoder_done() {
    WORK_DONE.notify_all();
}

// Lock acquisition and the requested object's work share a single timeout.
fn sync_work(timeout: u64, pending: impl FnMut() -> bool) -> Option<MutexGuard<'static, ()>> {
    if timeout == VA_TIMEOUT_INFINITE as u64 {
        return Some(wait_for_work(lock(), timeout, pending));
    }
    let start = Instant::now();
    let guard = sync_lock(timeout)?;
    let remaining = Duration::from_nanos(timeout).saturating_sub(start.elapsed());
    if remaining.is_zero() {
        Some(guard)
    } else {
        Some(wait_for_work(guard, remaining.as_nanos() as u64, pending))
    }
}

// A finite timeout includes lock wait, with one immediate try and then
// absolute monotonic wakes at most 1 ms apart, as in the archived C driver.
fn sync_lock(timeout: u64) -> Option<MutexGuard<'static, ()>> {
    if timeout == VA_TIMEOUT_INFINITE as u64 {
        return Some(lock());
    }
    let try_lock = || match LOCK.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    };
    if timeout == 0 {
        return try_lock();
    }
    let add_ns = |ts: cedar_abi::timespec, ns: u64| {
        let nsec = ts.tv_nsec + (ns % 1_000_000_000) as i64;
        cedar_abi::timespec {
            tv_sec: ts.tv_sec + (ns / 1_000_000_000) as i64 + nsec / 1_000_000_000,
            tv_nsec: nsec % 1_000_000_000,
        }
    };
    let key = |ts: cedar_abi::timespec| (ts.tv_sec, ts.tv_nsec);
    let clock = cedar_abi::CLOCK_MONOTONIC as i32;
    let mut now = cedar_abi::timespec { tv_sec: 0, tv_nsec: 0 };
    if unsafe { cedar_abi::clock_gettime(clock, &mut now) } != 0 {
        return None;
    }
    let deadline = add_ns(now, timeout);
    while key(now) < key(deadline) {
        if let Some(guard) = try_lock() {
            return Some(guard);
        }
        let retry = add_ns(now, 1_000_000);
        let wake = if key(retry) < key(deadline) { retry } else { deadline };
        let rc = unsafe {
            cedar_abi::clock_nanosleep(clock, cedar_abi::TIMER_ABSTIME as i32, &wake, null_mut())
        };
        if (rc != 0 && rc != cedar_abi::EINTR as i32)
            || unsafe { cedar_abi::clock_gettime(clock, &mut now) } != 0
        {
            return None;
        }
    }
    None
}

static CAPS: OnceLock<u32> = OnceLock::new();
fn caps_snapshot() -> u32 {
    *CAPS.get_or_init(|| unsafe {
        let env_is = |name: &str, value: &str| std::env::var_os(name).is_some_and(|v| v == value);
        let loaded = |codec| {
            if cc_stream_can_open_codec(codec) <= 0 {
                return false;
            }
            let caps = stream_codec::cc_stream_codec_caps(codec);
            if caps.is_null() || (*caps).status == CC_STREAM_CODEC_ID_ONLY {
                return false;
            }
            let mut api = null();
            stream_codec::cc_stream_codec_load(codec, &mut api) == 0 && !api.is_null()
        };
        let mut flags = 0;
        if !env_is("LIBVA_CEDARC_MODE", "legacy") {
            for (codec, bit) in [
                (CC_CODEC_H264, CC_CAP_H264_MAIN_BUILD),
                (CC_CODEC_JPEG, CC_CAP_JPEG),
                (CC_CODEC_VP8, CC_CAP_VP8),
                (CC_CODEC_MPEG4, CC_CAP_MPEG4),
                (CC_CODEC_VP9, CC_CAP_VP9),
            ] {
                if loaded(codec) {
                    flags |= bit;
                }
            }
            // The verified Simple profile subset accepts progressive I/P
            // pictures up to 704x576. A repeated sequence header delimits
            // each AU without draining the decoder or losing its reference.
            if loaded(CC_CODEC_MPEG2) {
                flags |= CC_CAP_MPEG2;
            }
            if flags & CC_CAP_MPEG4 != 0 && stream_codec::mpeg4_asp_runtime_ready() {
                flags |= CC_CAP_MPEG4_ASP;
            }
            if flags & CC_CAP_VP9 != 0 && stream_codec::cc_stream_vp9_p2_runtime_ready() > 0 {
                flags |= CC_CAP_VP9_P2;
            }
            if cc_stream_can_open_hevc_main8() > 0 {
                flags |= CC_CAP_HEVC;
            }
            if cc_stream_can_open_hevc_main10() > 0 {
                flags |= CC_CAP_HEVC_MAIN10;
            }
            if flags != 0 {
                flags |= CC_CAP_STREAM;
            }
        }
        for (p, bit) in [
            (CC_ENCODE_JPEG_BASELINE, CC_CAP_ENC_JPEG),
            (CC_ENCODE_H264_HIGH, CC_CAP_ENC_H264),
        ] {
            if cc_encode_available(p) > 0 {
                flags |= bit;
            }
        }
        if cc_encode_available(CC_ENCODE_HEVC_MAIN) > 0 {
            flags |= CC_CAP_ENC_HEVC;
        }
        flags
    })
}

fn uhd_import_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        !std::env::var_os("LIBVA_CEDARC_ENC_UHD_IMPORTED")
            .is_some_and(|value| value == "0")
    })
}

fn uhd_import_isolate_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| match std::env::var_os("LIBVA_CEDARC_ENC_UHD_IMPORT_ISOLATE") {
        Some(value) => value != "0",
        None => crate::cedar_encoder::iommu_dmabuf_import_enabled(),
    })
}

fn uhd_prime1_fallback_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("LIBVA_CEDARC_ENC_UHD_FORCE_PRIME1")
            .is_some_and(|value| value == "1")
    })
}

fn stream_mode() -> bool {
    caps_snapshot() & CC_CAP_STREAM != 0
}

fn encode_entrypoint(entry: VAEntrypoint) -> bool {
    matches!(entry, VAEntrypointEncSlice | VAEntrypointEncPicture)
}

fn video_proc_profile(profile: VAProfile) -> bool {
    profile == VAProfileNone
}

fn codec(profile: VAProfile) -> cc_codec_id {
    match profile {
        VAProfileHEVCMain | VAProfileHEVCMain10 => CC_CODEC_H265,
        VAProfileJPEGBaseline => CC_CODEC_JPEG,
        VAProfileMPEG2Simple | VAProfileMPEG2Main => CC_CODEC_MPEG2,
        VAProfileMPEG4Simple | VAProfileMPEG4AdvancedSimple => CC_CODEC_MPEG4,
        VAProfileVP8Version0_3 => CC_CODEC_VP8,
        VAProfileVP9Profile0 | VAProfileVP9Profile2 => CC_CODEC_VP9,
        _ => CC_CODEC_H264,
    }
}

// The caller holds LOCK, and libva owns/serializes the context lifetime.
unsafe fn state(ctx: VADriverContextP) -> *mut Driver {
    if ctx.is_null() {
        null_mut()
    } else {
        (*ctx).pDriverData.cast()
    }
}

unsafe fn find_vpp_context(d: *mut Driver, id: VAContextID) -> *mut VppContext {
    if d.is_null() || id == 0 {
        return null_mut();
    }
    let slots = (&raw mut (*d).vpp_contexts).cast::<VppContext>();
    (0..MAX_VPP_CONTEXTS)
        .map(|i| slots.add(i))
        .find(|slot| (**slot).id == id)
        .unwrap_or(null_mut())
}

unsafe fn free_vpp_context_slot(d: *mut Driver) -> *mut VppContext {
    if d.is_null() {
        return null_mut();
    }
    let slots = (&raw mut (*d).vpp_contexts).cast::<VppContext>();
    (0..MAX_VPP_CONTEXTS)
        .map(|i| slots.add(i))
        .find(|slot| (**slot).id == 0)
        .unwrap_or(null_mut())
}

unsafe fn reset_vpp_context_slot(slot: *mut VppContext) {
    slot.write(VppContext {
        id: 0,
        submission: VppSubmission::default(),
        temp: cc_backing {
            fd: -1,
            ..std::mem::zeroed()
        },
        rgb_temp: cc_backing {
            fd: -1,
            ..std::mem::zeroed()
        },
    });
}

unsafe fn has_active_vpp_submission(d: *const Driver) -> bool {
    let slots = (&raw const (*d).vpp_contexts).cast::<VppContext>();
    (0..MAX_VPP_CONTEXTS)
        .any(|i| !(*slots.add(i)).submission.target.is_null())
}

unsafe fn find_surface(d: *mut Driver, id: VASurfaceID) -> *mut Surface {
    if d.is_null() || id == 0 {
        return null_mut();
    }
    let slots = (&raw mut (*d).surfaces).cast::<Surface>();
    (0..MAX_SURFACES)
        .map(|i| slots.add(i))
        .find(|s| (**s).id == id)
        .unwrap_or(null_mut())
}

unsafe fn find_buffer(d: *mut Driver, id: VABufferID) -> *mut Buffer {
    if d.is_null() || id == 0 {
        return null_mut();
    }
    let slots = (&raw mut (*d).buffers).cast::<Buffer>();
    (0..MAX_BUFFERS)
        .map(|i| slots.add(i))
        .find(|b| (**b).id == id)
        .unwrap_or(null_mut())
}

unsafe fn config(d: *mut Driver, id: VAConfigID) -> Option<Config> {
    if d.is_null() || id == 0 {
        return None;
    }
    (*d).configs.iter().find(|x| x.id == id).copied()
}

unsafe fn have_ids(d: *const Driver, n: u32) -> bool {
    n < VA_INVALID_ID - (*d).last_id
}

fn check_codec(profile: VAProfile, entry: VAEntrypoint) -> VAStatus {
    let mut entries = [0; CC_CAP_MAX_ENTRIES as usize];
    let n =
        unsafe { cc_rs_caps_entrypoints(caps_snapshot(), profile, entries.as_mut_ptr()) } as usize;
    if entries[..n].contains(&(entry as i32)) {
        0
    } else if n != 0 {
        ENTRY
    } else {
        PROFILE
    }
}

unsafe fn config_attrs(p: VAProfile, entry: VAEntrypoint, out: *mut VAConfigAttrib) -> i32 {
    let mut raw = [cc_rs_caps_config_attr { kind: 0, value: 0 }; CC_CAP_MAX_CONFIG_ATTRS as usize];
    let n = cc_rs_caps_config_attrs(p, encode_entrypoint(entry), raw.as_mut_ptr());
    for (i, v) in raw[..n as usize].iter().enumerate() {
        out.add(i).write(VAConfigAttrib {
            type_: v.kind,
            value: v.value,
        });
    }
    n as i32
}

unsafe extern "C" fn query_profiles(
    _: VADriverContextP,
    out: *mut VAProfile,
    n: *mut i32,
) -> VAStatus {
    if out.is_null() || n.is_null() {
        return PARAM;
    }
    n.write(cc_rs_caps_profiles(caps_snapshot(), out) as i32);
    0
}

unsafe extern "C" fn query_entrypoints(
    _: VADriverContextP,
    p: VAProfile,
    out: *mut VAEntrypoint,
    n: *mut i32,
) -> VAStatus {
    if out.is_null() || n.is_null() {
        return PARAM;
    }
    let mut raw = [0; CC_CAP_MAX_ENTRIES as usize];
    let count = cc_rs_caps_entrypoints(caps_snapshot(), p, raw.as_mut_ptr());
    for (i, &entry) in raw[..count as usize].iter().enumerate() {
        out.add(i).write(entry as VAEntrypoint);
    }
    n.write(count as i32);
    if count == 0 {
        PROFILE
    } else {
        0
    }
}

unsafe extern "C" fn get_config_attrs(
    _: VADriverContextP,
    p: VAProfile,
    entry: VAEntrypoint,
    attrs: *mut VAConfigAttrib,
    n: i32,
) -> VAStatus {
    let status = check_codec(p, entry);
    if status != 0 {
        return status;
    }
    if n < 0 || (n != 0 && attrs.is_null()) {
        return PARAM;
    }
    let mut supported = [VAConfigAttrib { type_: 0, value: 0 }; CC_CAP_MAX_CONFIG_ATTRS as usize];
    let count = config_attrs(p, entry, supported.as_mut_ptr());
    for i in 0..n as usize {
        let attr = attrs.add(i);
        let kind = (*attr).type_;
        (*attr).value = supported[..count as usize]
            .iter()
            .find(|v| v.type_ == kind)
            .map_or(VA_ATTRIB_NOT_SUPPORTED, |v| v.value);
    }
    0
}

unsafe extern "C" fn create_config(
    ctx: VADriverContextP,
    p: VAProfile,
    entry: VAEntrypoint,
    attrs: *mut VAConfigAttrib,
    n: i32,
    id: *mut VAConfigID,
) -> VAStatus {
    let status = check_codec(p, entry);
    if status != 0 {
        return status;
    }
    let encode = encode_entrypoint(entry);
    if id.is_null()
        || n < 0
        || n as u32 > cc_rs_caps_config_request_limit(p, encode)
        || (n != 0 && attrs.is_null())
    {
        return PARAM;
    }
    let mut raw =
        [cc_rs_caps_config_attr { kind: 0, value: 0 }; CC_CAP_MAX_CONFIG_REQUEST as usize];
    for (i, v) in raw[..n as usize].iter_mut().enumerate() {
        let a = attrs.add(i);
        *v = cc_rs_caps_config_attr {
            kind: (*a).type_,
            value: (*a).value,
        };
    }
    let mut rate_control = 0;
    let status = if video_proc_profile(p) {
        vpp_config_status(&raw[..n as usize])
    } else if encode {
        cc_rs_caps_config_rate_control(p, encode, raw.as_ptr(), n as u32, &mut rate_control)
    } else {
        if raw[..n as usize]
            .iter()
            .any(|attr| attr.kind == RT_FORMAT_ATTR && attr.value != 1)
        {
            RT_FORMAT_WARNING.get_or_init(|| {
                log!(
                    "libva-cedarc: warning: requested 10-bit RT format is unavailable; \
                     CedarC exposes a high-8-bit NV12 view. Use an 8-bit VA config."
                );
            });
        }
        decode_config_status(p, &raw[..n as usize])
    };
    if status != 0 {
        return status;
    }
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() || !have_ids(d, 1) {
        return LIMIT;
    }
    let Some(slot) = (*d).configs.iter_mut().find(|v| v.id == 0) else {
        return LIMIT;
    };
    (*d).last_id += 1;
    *slot = Config {
        id: (*d).last_id,
        profile: p,
        entrypoint: entry,
        rate_control,
    };
    id.write(slot.id);
    0
}

pub(super) fn decode_config_status(profile: VAProfile, attrs: &[cc_rs_caps_config_attr]) -> VAStatus {
    for attr in attrs {
        let accepted = match attr.kind {
            RT_FORMAT_ATTR if attr.value != 1 => return FORMAT,
            RT_FORMAT_ATTR => true,
            SLICE_MODE_ATTR => attr.value == 1,
            DEC_JPEG_ATTR => profile == VAProfileJPEGBaseline && attr.value == 1,
            _ => false,
        };
        if !accepted {
            return ATTR;
        }
    }
    0
}

fn vpp_config_status(attrs: &[cc_rs_caps_config_attr]) -> VAStatus {
    let mut have_rt_format = false;
    for attr in attrs {
        if attr.kind != RT_FORMAT_ATTR {
            return ATTR;
        }
        if attr.value != 1 || have_rt_format {
            return PARAM;
        }
        have_rt_format = true;
    }
    0
}

#[cfg(test)]
mod frontend_tests {
    use super::*;

    fn attrs(items: &[(u32, u32)]) -> Vec<cc_rs_caps_config_attr> {
        items.iter().map(|&(kind, value)| cc_rs_caps_config_attr { kind, value }).collect()
    }

    #[test]
    fn standard_queries_reject_missing_required_outputs() {
        unsafe {
            let mut count = -1;
            let mut profile = VAProfileNone;
            let mut entrypoint = VAEntrypointVLD;
            let mut config_attr = VAConfigAttrib { type_: 0, value: 0 };

            assert_eq!(query_profiles(null_mut(), null_mut(), &mut count), PARAM);
            assert_eq!(query_profiles(null_mut(), &mut profile, null_mut()), PARAM);
            assert_eq!(
                query_entrypoints(null_mut(), VAProfileH264High, null_mut(), &mut count),
                PARAM
            );
            assert_eq!(
                query_entrypoints(null_mut(), VAProfileH264High, &mut entrypoint, null_mut()),
                PARAM
            );
            assert_eq!(
                query_config(
                    null_mut(),
                    1,
                    null_mut(),
                    &mut entrypoint,
                    &mut config_attr,
                    &mut count
                ),
                PARAM
            );
            assert_eq!(
                query_surface_attrs(null_mut(), 1, null_mut(), null_mut()),
                PARAM
            );
            assert_eq!(
                query_subpicture_formats(null_mut(), null_mut(), null_mut(), null_mut()),
                PARAM
            );
            assert_eq!(
                query_display_attrs(null_mut(), null_mut(), null_mut()),
                PARAM
            );
            assert_eq!(
                query_vpp_filters(null_mut(), 1, null_mut(), null_mut()),
                PARAM
            );
            assert_eq!(
                query_vpp_filter_caps(null_mut(), 1, 0, null_mut(), null_mut()),
                PARAM
            );
            assert_eq!(
                query_vpp_pipeline_caps(null_mut(), 1, null_mut(), 0, null_mut()),
                PARAM
            );
        }
    }

    #[test]
    fn decode_config_accepts_documented_attributes_only() {
        assert_eq!(decode_config_status(VAProfileH264High, &attrs(&[(0, 1)])), 0);
        assert_eq!(decode_config_status(VAProfileH264High, &attrs(&[(6, 1)])), 0);
        assert_eq!(decode_config_status(VAProfileJPEGBaseline, &attrs(&[(0, 1), (7, 1)])), 0);
        assert_eq!(decode_config_status(VAProfileH264High, &attrs(&[(7, 1)])), ATTR);
        assert_eq!(decode_config_status(VAProfileH264High, &attrs(&[(0, 2)])), FORMAT);
        assert_eq!(decode_config_status(VAProfileHEVCMain10, &attrs(&[(0, 1)])), 0);
        assert_eq!(decode_config_status(VAProfileHEVCMain10, &attrs(&[])), 0);
    }

    #[test]
    fn video_proc_config_accepts_only_the_nv12_rt_format() {
        assert_eq!(vpp_config_status(&attrs(&[])), 0);
        assert_eq!(vpp_config_status(&attrs(&[(0, 1)])), 0);
        assert_eq!(vpp_config_status(&attrs(&[(0, 2)])), PARAM);
        assert_eq!(vpp_config_status(&attrs(&[(0, 1), (0, 1)])), PARAM);
        assert_eq!(vpp_config_status(&attrs(&[(6, 1)])), ATTR);
    }

    #[test]
    fn display_copy_attribute_advertises_supported_modes() {
        unsafe {
            let mut count = -1;
            assert_eq!(query_display_attrs(null_mut(), null_mut(), &mut count), 0);
            assert_eq!(count, 1);
            assert_eq!(query_display_attrs(null_mut(), null_mut(), null_mut()), PARAM);

            let mut attr: VADisplayAttribute = std::mem::zeroed();
            count = 1;
            assert_eq!(query_display_attrs(null_mut(), &mut attr, &mut count), 0);
            assert_eq!(attr.type_, VADisplayAttribCopy);
            assert_eq!(attr.flags, DISPLAY_ATTRIB_GETTABLE);
            assert_eq!((attr.min_value, attr.max_value), (COPY_EXEC_MODES, COPY_EXEC_MODES));
            assert_eq!(get_display_attrs(null_mut(), &mut attr, 1), 0);
            assert_eq!(
                (attr.type_, attr.min_value, attr.max_value, attr.value, attr.flags),
                (
                    VADisplayAttribCopy,
                    COPY_EXEC_MODES,
                    COPY_EXEC_MODES,
                    COPY_EXEC_MODES,
                    DISPLAY_ATTRIB_GETTABLE,
                )
            );

            count = 0;
            assert_eq!(query_display_attrs(null_mut(), &mut attr, &mut count), 0);
            assert_eq!(count, 1);
            assert_eq!(attr.type_, VADisplayAttribCopy);
            assert_eq!(get_display_attrs(null_mut(), null_mut(), 1), PARAM);
            assert_eq!(get_display_attrs(null_mut(), null_mut(), -1), PARAM);
            assert_eq!(set_display_attrs(null_mut(), null_mut(), 0), 0);
            assert_eq!(set_display_attrs(null_mut(), null_mut(), 1), PARAM);
            assert_eq!(set_display_attrs(null_mut(), &mut attr, 1), ATTR);
            attr.type_ = VADisplayAttribCopy + 1;
            assert_eq!(get_display_attrs(null_mut(), &mut attr, 1), ATTR);
        }
    }

    #[test]
    fn empty_vpp_capabilities_are_explicit_and_context_checked() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).context = 7;
            (*d).profile = VAProfileH264High;
            (*d).vpp_contexts[0].id = 9;
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();

            let mut filters = [0 as VAProcFilterType; 1];
            let mut count = filters.len() as u32;
            assert_eq!(
                query_vpp_filters(&mut ctx, 9, filters.as_mut_ptr(), &mut count),
                0
            );
            assert_eq!(count, 0);

            count = 3;
            assert_eq!(
                query_vpp_filter_caps(
                    &mut ctx,
                    9,
                    0,
                    null_mut(),
                    &mut count
                ),
                UNSUPPORTED_FILTER
            );
            assert_eq!(count, 0);

            let mut caps: VAProcPipelineCaps = std::mem::zeroed();
            std::ptr::write_bytes(
                (&raw mut caps).cast::<u8>(),
                0xff,
                size_of::<VAProcPipelineCaps>(),
            );
            assert_eq!(
                query_vpp_pipeline_caps(&mut ctx, 9, null_mut(), 0, &mut caps),
                0
            );
            let mut ignored_filter = VA_INVALID_ID;
            assert_eq!(
                query_vpp_pipeline_caps(&mut ctx, 9, &mut ignored_filter, 0, &mut caps),
                0
            );
            assert_eq!(
                (
                    caps.pipeline_flags,
                    caps.filter_flags,
                    caps.rotation_flags,
                    caps.mirror_flags,
                    caps.min_input_width,
                    caps.min_input_height,
                    caps.max_input_width,
                    caps.max_input_height,
                ),
                (
                    0,
                    if g2d::available() {
                        VPP_SCALING_FLAGS | VPP_INTERPOLATION_FLAGS
                    } else {
                        0
                    },
                    if g2d::available() {
                        VPP_ROTATION_FLAGS
                    } else {
                        0
                    },
                    if g2d::available() {
                        VPP_MIRROR_FLAGS
                    } else {
                        0
                    },
                    16,
                    16,
                    4096,
                    3840
                )
            );
            assert_eq!(
                (
                    caps.num_input_color_standards,
                    caps.num_output_color_standards,
                    caps.num_input_pixel_formats,
                    caps.num_output_pixel_formats,
                ),
                (14, 14, 1, 1)
            );
            assert!(!caps.input_color_standards.is_null());
            assert!(!caps.output_color_standards.is_null());
            assert!(!caps.input_pixel_format.is_null());
            assert!(!caps.output_pixel_format.is_null());

            let mut filter_buffer = 1;
            assert_eq!(
                query_vpp_pipeline_caps(&mut ctx, 9, null_mut(), 1, &mut caps),
                PARAM
            );
            assert_eq!(
                query_vpp_pipeline_caps(&mut ctx, 9, &mut filter_buffer, 1, &mut caps),
                UNSUPPORTED_FILTER
            );
            assert_eq!(
                query_vpp_filters(&mut ctx, 10, filters.as_mut_ptr(), &mut count),
                CONTEXT
            );
            assert_eq!(
                query_vpp_filters(&mut ctx, 7, filters.as_mut_ptr(), &mut count),
                CONTEXT
            );
            (*d).vpp_contexts[0].id = 0;
            assert_eq!(
                query_vpp_filters(&mut ctx, 9, filters.as_mut_ptr(), &mut count),
                CONTEXT
            );
            free(d.cast());
        }
    }

    #[test]
    fn empty_subpicture_query_requires_a_live_display() {
        unsafe {
            let mut count = 1;
            assert_eq!(
                query_subpicture_formats(null_mut(), null_mut(), null_mut(), &mut count),
                PARAM
            );
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            assert_eq!(
                query_subpicture_formats(&mut ctx, null_mut(), null_mut(), &mut count),
                0
            );
            assert_eq!(count, 0);
            assert_eq!(
                query_subpicture_formats(&mut ctx, null_mut(), null_mut(), null_mut()),
                PARAM
            );
            free(d.cast());
        }
    }

    #[test]
    fn legacy_surface_attribute_query_matches_the_current_table() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).configs[0] = Config {
                id: 1,
                profile: VAProfileH264High,
                entrypoint: VAEntrypointVLD,
                rate_control: 0,
            };
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();

            let mut count = 0;
            assert_eq!(
                query_surface_attrs(&mut ctx, 1, null_mut(), &mut count),
                0
            );
            assert!(count > 0);
            let mut current = vec![std::mem::zeroed::<VASurfaceAttrib>(); count as usize];
            assert_eq!(
                query_surface_attrs(&mut ctx, 1, current.as_mut_ptr(), &mut count),
                0
            );
            let mut legacy = vec![std::mem::zeroed::<VASurfaceAttrib>(); count as usize];
            assert_eq!(
                get_surface_attrs(&mut ctx, 1, legacy.as_mut_ptr(), count),
                0
            );
            for (a, b) in legacy.iter().zip(&current) {
                assert_eq!((a.type_, a.flags), (b.type_, b.flags));
                assert_eq!(a.value.type_, b.value.type_);
                if a.value.type_ == VAGenericValueTypeInteger {
                    assert_eq!(a.value.value.i, b.value.value.i);
                }
            }
            assert_eq!(
                get_surface_attrs(&mut ctx, 1, legacy.as_mut_ptr(), count - 1),
                LIMIT
            );
            free(d.cast());
        }
    }
}

unsafe extern "C" fn destroy_config(ctx: VADriverContextP, id: VAConfigID) -> VAStatus {
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() || id == 0 {
        return CONFIG;
    }
    let Some(slot) = (*d).configs.iter_mut().find(|v| v.id == id) else {
        return CONFIG;
    };
    slot.id = 0;
    0
}

unsafe extern "C" fn query_config(
    ctx: VADriverContextP,
    id: VAConfigID,
    p: *mut VAProfile,
    entry: *mut VAEntrypoint,
    attrs: *mut VAConfigAttrib,
    n: *mut i32,
) -> VAStatus {
    if p.is_null() || entry.is_null() || attrs.is_null() || n.is_null() {
        return PARAM;
    }
    let cfg = {
        let _lock = lock();
        config(state(ctx), id)
    };
    let Some(cfg) = cfg else { return CONFIG };
    p.write(cfg.profile);
    entry.write(cfg.entrypoint);
    let count = config_attrs(cfg.profile, cfg.entrypoint, attrs);
    n.write(count);
    if encode_entrypoint(cfg.entrypoint) {
        for i in 0..count as usize {
            let a = attrs.add(i);
            if (*a).type_ == VAConfigAttribRateControl {
                (*a).value = cfg.rate_control;
            }
        }
    }
    0
}

unsafe extern "C" fn query_surface_attrs(
    ctx: VADriverContextP,
    id: VAConfigID,
    attrs: *mut VASurfaceAttrib,
    n: *mut u32,
) -> VAStatus {
    if n.is_null() {
        return PARAM;
    }
    let cfg = {
        let _lock = lock();
        config(state(ctx), id)
    };
    let Some(cfg) = cfg else { return CONFIG };
    let capacity = if attrs.is_null() { 0 } else { *n };
    let encode = encode_entrypoint(cfg.entrypoint);
    let caps = caps_snapshot();
    let count = cc_rs_caps_surface_attrs(caps, cfg.profile, encode, null_mut());
    n.write(count);
    if attrs.is_null() {
        return 0;
    }
    if capacity < count {
        return LIMIT;
    }
    let mut raw = [cc_rs_caps_surface_attr {
        kind: 0,
        flags: 0,
        value: 0,
    }; CC_CAP_MAX_SURFACE_ATTRS as usize];
    cc_rs_caps_surface_attrs(caps, cfg.profile, encode, raw.as_mut_ptr());
    for (i, v) in raw[..count as usize].iter().enumerate() {
        let value = if v.kind == VASurfaceAttribExternalBufferDescriptor {
            VAGenericValue {
                type_: VAGenericValueTypePointer,
                value: _VAGenericValue__bindgen_ty_1 { p: null_mut() },
            }
        } else {
            VAGenericValue {
                type_: VAGenericValueTypeInteger,
                value: _VAGenericValue__bindgen_ty_1 { i: v.value as i32 },
            }
        };
        attrs.add(i).write(VASurfaceAttrib {
            type_: v.kind,
            flags: v.flags,
            value,
        });
    }
    0
}

unsafe extern "C" fn get_surface_attrs(
    ctx: VADriverContextP,
    id: VAConfigID,
    attrs: *mut VASurfaceAttrib,
    count: u32,
) -> VAStatus {
    let mut requested = count;
    query_surface_attrs(ctx, id, attrs, &mut requested)
}

unsafe extern "C" fn query_subpicture_formats(
    ctx: VADriverContextP,
    _: *mut VAImageFormat,
    _: *mut u32,
    n: *mut u32,
) -> VAStatus {
    if ctx.is_null() || n.is_null() {
        return PARAM;
    }
    let _lock = lock();
    if state(ctx).is_null() {
        return DISPLAY;
    }
    n.write(0);
    0
}
unsafe extern "C" fn query_display_attrs(
    ctx: VADriverContextP,
    attrs: *mut VADisplayAttribute,
    n: *mut i32,
) -> VAStatus {
    if n.is_null() {
        return PARAM;
    }
    n.write(1);
    if !attrs.is_null() {
        attrs.write(std::mem::zeroed());
        (*attrs).type_ = VADisplayAttribCopy;
        return get_display_attrs(ctx, attrs, 1);
    }
    0
}

unsafe extern "C" fn get_display_attrs(
    _: VADriverContextP,
    attrs: *mut VADisplayAttribute,
    n: i32,
) -> VAStatus {
    if n < 0 || (n != 0 && attrs.is_null()) {
        return PARAM;
    }
    for i in 0..n as usize {
        let attr = attrs.add(i);
        if (*attr).type_ == VADisplayAttribCopy {
            (*attr).flags = DISPLAY_ATTRIB_GETTABLE;
            (*attr).min_value = COPY_EXEC_MODES;
            (*attr).max_value = COPY_EXEC_MODES;
            (*attr).value = COPY_EXEC_MODES;
        } else {
            return ATTR;
        }
    }
    0
}

unsafe extern "C" fn set_display_attrs(
    _: VADriverContextP,
    attrs: *mut VADisplayAttribute,
    n: i32,
) -> VAStatus {
    if n < 0 || (n != 0 && attrs.is_null()) {
        PARAM
    } else if n == 0 {
        0
    } else {
        ATTR
    }
}

unsafe fn valid_vpp_context(ctx: VADriverContextP, id: VAContextID) -> VAStatus {
    if ctx.is_null() {
        return DISPLAY;
    }
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    if id == 0 || find_vpp_context(d, id).is_null() {
        CONTEXT
    } else {
        0
    }
}

unsafe extern "C" fn query_vpp_filters(
    ctx: VADriverContextP,
    id: VAContextID,
    _filters: *mut VAProcFilterType,
    n: *mut u32,
) -> VAStatus {
    if n.is_null() {
        return PARAM;
    }
    let _lock = lock();
    let status = valid_vpp_context(ctx, id);
    if status != 0 {
        return status;
    }
    n.write(0);
    0
}

unsafe extern "C" fn query_vpp_filter_caps(
    ctx: VADriverContextP,
    id: VAContextID,
    _filter: VAProcFilterType,
    _caps: *mut c_void,
    n: *mut u32,
) -> VAStatus {
    if n.is_null() {
        return PARAM;
    }
    let _lock = lock();
    let status = valid_vpp_context(ctx, id);
    if status != 0 {
        return status;
    }
    n.write(0);
    UNSUPPORTED_FILTER
}

unsafe extern "C" fn query_vpp_pipeline_caps(
    ctx: VADriverContextP,
    id: VAContextID,
    filters: *mut VABufferID,
    count: u32,
    caps: *mut VAProcPipelineCaps,
) -> VAStatus {
    if caps.is_null() {
        return PARAM;
    }
    if count != 0 && filters.is_null() {
        return PARAM;
    }
    let _lock = lock();
    let status = valid_vpp_context(ctx, id);
    if status != 0 {
        return status;
    }
    if count != 0 {
        return UNSUPPORTED_FILTER;
    }
    // Stock FFmpeg passes an uninitialized VAProcPipelineCaps and treats the
    // array pointers as driver-owned outputs. Clear the structure before
    // installing the static lists so this compatibility path never reads
    // indeterminate caller bytes.
    caps.write(std::mem::zeroed());
    (*caps).min_input_width = 16;
    (*caps).min_input_height = 16;
    (*caps).max_input_width = crate::va_caps::VPP_MAX.0;
    (*caps).max_input_height = crate::va_caps::VPP_MAX.1;
    (*caps).min_output_width = 16;
    (*caps).min_output_height = 16;
    (*caps).max_output_width = crate::va_caps::VPP_MAX.0;
    (*caps).max_output_height = crate::va_caps::VPP_MAX.1;
    (*caps).input_color_standards = VPP_COLOR_STANDARDS.as_ptr().cast_mut();
    (*caps).num_input_color_standards = VPP_COLOR_STANDARDS.len() as u32;
    (*caps).output_color_standards = VPP_COLOR_STANDARDS.as_ptr().cast_mut();
    (*caps).num_output_color_standards = VPP_COLOR_STANDARDS.len() as u32;
    (*caps).input_pixel_format = VPP_PIXEL_FORMATS.as_ptr().cast_mut();
    (*caps).num_input_pixel_formats = VPP_PIXEL_FORMATS.len() as u32;
    (*caps).output_pixel_format = VPP_PIXEL_FORMATS.as_ptr().cast_mut();
    (*caps).num_output_pixel_formats = VPP_PIXEL_FORMATS.len() as u32;
    if g2d::available() {
        (*caps).filter_flags = VPP_SCALING_FLAGS | VPP_INTERPOLATION_FLAGS;
        (*caps).rotation_flags = VPP_ROTATION_FLAGS;
        (*caps).mirror_flags = VPP_MIRROR_FLAGS;
    }
    0
}

macro_rules! unsupported {
    ($($name:ident($($arg:ty),* $(,)?));* $(;)?) => {$(
        unsafe extern "C" fn $name(_: VADriverContextP, $(_: $arg),*) -> VAStatus { UNIMPLEMENTED }
    )*};
}
unsupported! {
    put_surface(VASurfaceID, *mut c_void, i16, i16, u16, u16, i16, i16, u16, u16, *mut VARectangle, u32, u32);
    create_subpicture(VAImageID, *mut VASubpictureID);
    destroy_subpicture(VASubpictureID);
    set_subpicture_image(VASubpictureID, VAImageID);
    set_subpicture_chromakey(VASubpictureID, u32, u32, u32);
    set_subpicture_alpha(VASubpictureID, f32);
    associate_subpicture(VASubpictureID, *mut VASurfaceID, i32, i16, i16, u16, u16, i16, i16, u16, u16, u32);
    deassociate_subpicture(VASubpictureID, *mut VASurfaceID, i32);
}

fn vtable() -> VADriverVTable {
    VADriverVTable {
        vaTerminate: Some(terminate),
        vaQueryConfigProfiles: Some(query_profiles),
        vaQueryConfigEntrypoints: Some(query_entrypoints),
        vaGetConfigAttributes: Some(get_config_attrs),
        vaCreateConfig: Some(create_config),
        vaDestroyConfig: Some(destroy_config),
        vaQueryConfigAttributes: Some(query_config),
        vaCreateSurfaces: Some(create_surfaces_legacy),
        vaCreateSurfaces2: Some(create_surfaces),
        vaGetSurfaceAttributes: Some(get_surface_attrs),
        vaQuerySurfaceAttributes: Some(query_surface_attrs),
        vaDestroySurfaces: Some(destroy_surfaces),
        vaCreateContext: Some(create_context),
        vaDestroyContext: Some(destroy_context),
        vaCreateBuffer: Some(create_buffer),
        vaBufferSetNumElements: Some(buffer_num_elements),
        vaMapBuffer: Some(map_buffer),
        vaMapBuffer2: Some(map_buffer2),
        vaUnmapBuffer: Some(unmap_buffer),
        vaDestroyBuffer: Some(destroy_buffer),
        vaBufferInfo: Some(buffer_info),
        vaLockSurface: Some(lock_surface),
        vaUnlockSurface: Some(unlock_surface),
        vaBeginPicture: Some(begin_picture),
        vaRenderPicture: Some(render_picture),
        vaEndPicture: Some(end_picture),
        vaSyncSurface: Some(sync_surface),
        vaSyncSurface2: Some(sync_surface2),
        vaSyncBuffer: Some(sync_buffer),
        vaCopy: Some(copy_objects),
        vaQuerySurfaceStatus: Some(query_surface_status),
        vaQuerySurfaceError: Some(query_surface_error),
        vaAcquireBufferHandle: Some(acquire_buffer_handle),
        vaReleaseBufferHandle: Some(release_buffer_handle),
        vaExportSurfaceHandle: Some(export_surface),
        vaPutSurface: Some(put_surface),
        vaQueryImageFormats: Some(query_image_formats),
        vaCreateImage: Some(create_image),
        vaDeriveImage: Some(derive_image),
        vaDestroyImage: Some(destroy_image),
        vaSetImagePalette: Some(set_image_palette),
        vaGetImage: Some(get_image),
        vaPutImage: Some(put_image),
        vaQuerySubpictureFormats: Some(query_subpicture_formats),
        vaCreateSubpicture: Some(create_subpicture),
        vaDestroySubpicture: Some(destroy_subpicture),
        vaSetSubpictureImage: Some(set_subpicture_image),
        vaSetSubpictureChromakey: Some(set_subpicture_chromakey),
        vaSetSubpictureGlobalAlpha: Some(set_subpicture_alpha),
        vaAssociateSubpicture: Some(associate_subpicture),
        vaDeassociateSubpicture: Some(deassociate_subpicture),
        vaQueryDisplayAttributes: Some(query_display_attrs),
        vaGetDisplayAttributes: Some(get_display_attrs),
        vaSetDisplayAttributes: Some(set_display_attrs),
        // The ABI represents unset callbacks as nullable function pointers,
        // and the remaining reserved storage is integer/pointer data.
        ..unsafe { std::mem::zeroed() }
    }
}

/// # Safety
/// `ctx` and its writable table are owned by libva and valid at initialization.
#[no_mangle]
pub unsafe extern "C" fn __vaDriverInit_1_22(ctx: VADriverContextP) -> VAStatus {
    if ctx.is_null() || (*ctx).vtable.is_null() || (*ctx).vtable_vpp.is_null() {
        return DISPLAY;
    }
    // Stable private tables, never moved; all fields admit an all-zero initial
    // representation, and imported/allocated fd slots get their own sentinel.
    let d = calloc(1, size_of::<Driver>());
    if d.is_null() {
        return ALLOC;
    }
    let typed = d.cast::<Driver>();
    (*typed).image_cache.fd = -1;
    let vpp_slots = (&raw mut (*typed).vpp_contexts).cast::<VppContext>();
    for slot in 0..MAX_VPP_CONTEXTS {
        reset_vpp_context_slot(vpp_slots.add(slot));
    }
    let counts = cc_rs_caps_max_counts(caps_snapshot());
    (*ctx).pDriverData = d;
    (*ctx).version_major = 1;
    (*ctx).version_minor = 22;
    (*ctx).str_vendor = c"CedarC VA-API (Rust migration; CedarC vendor ABI)".as_ptr();
    (*ctx).max_profiles = counts.profiles as i32;
    (*ctx).max_entrypoints = counts.entrypoints as i32;
    (*ctx).max_attributes = counts.attributes as i32;
    (*ctx).max_image_formats = 1;
    (*ctx).max_subpic_formats = 1;
    (*ctx).max_display_attributes = 1;
    (*ctx).vtable.write(vtable());
    (*ctx).vtable_vpp.write(VADriverVTableVPP {
        version: VA_DRIVER_VTABLE_VPP_VERSION,
        vaQueryVideoProcFilters: Some(query_vpp_filters),
        vaQueryVideoProcFilterCaps: Some(query_vpp_filter_caps),
        vaQueryVideoProcPipelineCaps: Some(query_vpp_pipeline_caps),
        reserved: [0; 16],
    });
    0
}
