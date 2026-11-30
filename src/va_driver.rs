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
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};

mod objects;
mod submit;
mod upload;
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
    FLAG = VA_STATUS_ERROR_FLAG_NOT_SUPPORTED,
    RESOLUTION = VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED,
    ENCODE = VA_STATUS_ERROR_ENCODING_ERROR,
    DECODE = VA_STATUS_ERROR_DECODING_ERROR,
    NO_SPACE = VA_STATUS_ERROR_NOT_ENOUGH_BUFFER,
    UNIMPLEMENTED = VA_STATUS_ERROR_UNIMPLEMENTED,
}

const MAX_CONFIGS: usize = 8;
const MAX_SURFACES: usize = 64;
const MAX_SLICES: usize = 128;
const MAX_BUFFERS: usize = 2 * MAX_SLICES + 8;
const MAX_AU_BYTES: usize = 8 * 1024 * 1024;
const MAX_BUFFER_BYTES: usize = 24 * 1024 * 1024;
const MPEG4_MAX_AU_BYTES: usize = 1024 * 1024;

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
    legacy_exported: bool,
    legacy_decoded: bool,
    imported: bool,
    vp9_p2_target: bool,
    hevc_main8_target: bool,
    hevc_main10_target: bool,
    enc_reconstruction_owner: VAContextID,
    token: i64,
    vp8_generation: i64,
    vp9_generation: i64,
    result: VAStatus,
    constructing: bool,
    frame: cc_frame,
    backing: cc_backing,
    upload_state: UploadState,
    upload: UploadLease,
}

struct Buffer {
    id: VABufferID,
    ty: VABufferType,
    size: u32,
    count: u32,
    capacity: u32,
    mapped: bool,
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

struct Driver {
    last_id: u32,
    last_token: i64,
    configs: [Config; MAX_CONFIGS],
    surfaces: [Surface; MAX_SURFACES],
    buffers: [Buffer; MAX_BUFFERS],
    buffer_bytes: usize,
    decoder: *mut cc_decoder,
    enc: *mut cc_va_enc,
    encoder: *mut cc_encoder,
    encoder_jpeg_quality: u32,
    context: VAContextID,
    profile: VAProfile,
    width: u32,
    height: u32,
    vp8_generation: i64,
    vp8_last: VASurfaceID,
    vp8_golden: VASurfaceID,
    vp8_alt: VASurfaceID,
    vp9_generation: i64,
    mpeg4: cc_mpeg4_stream,
    mpeg4_reference_token: i64,
    sub: Submission,
}

extern "C" {
    fn cc_stream_open_codec(out: *mut *mut cc_decoder, w: u32, h: u32, codec: cc_codec_id) -> i32;
    fn cc_stream_can_open_codec(codec: cc_codec_id) -> i32;
    fn free(p: *mut c_void);
}

static LOCK: Mutex<()> = Mutex::new(());
fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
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
            // The independent-I experiment resets/drains per picture; VA
            // EndPicture does not signal a real end of stream.
            if env_is("LIBVA_CEDARC_MPEG2", "1") && loaded(CC_CODEC_MPEG2) {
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
        if env_is("LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL", "1")
            && cc_encode_available(CC_ENCODE_HEVC_MAIN) > 0
        {
            flags |= CC_CAP_ENC_HEVC;
        }
        flags
    })
}

fn stream_mode() -> bool {
    caps_snapshot() & CC_CAP_STREAM != 0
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
    (*ctx).pDriverData.cast()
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
    let n = cc_rs_caps_config_attrs(p, entry != VAEntrypointVLD, raw.as_mut_ptr());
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
    let encode = entry != VAEntrypointVLD;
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
    let status =
        cc_rs_caps_config_rate_control(p, encode, raw.as_ptr(), n as u32, &mut rate_control);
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
    if cfg.entrypoint != VAEntrypointVLD {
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
    let encode = cfg.entrypoint != VAEntrypointVLD;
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

unsafe fn empty_count(n: *mut i32) -> VAStatus {
    if n.is_null() {
        return PARAM;
    }
    n.write(0);
    0
}

unsafe extern "C" fn query_subpicture_formats(
    _: VADriverContextP,
    _: *mut VAImageFormat,
    _: *mut u32,
    n: *mut u32,
) -> VAStatus {
    if n.is_null() {
        return PARAM;
    }
    n.write(0);
    0
}
unsafe extern "C" fn query_display_attrs(
    _: VADriverContextP,
    _: *mut VADisplayAttribute,
    n: *mut i32,
) -> VAStatus {
    empty_count(n)
}

macro_rules! unsupported {
    ($($name:ident($($arg:ty),* $(,)?));* $(;)?) => {$(
        unsafe extern "C" fn $name(_: VADriverContextP, $(_: $arg),*) -> VAStatus { UNIMPLEMENTED }
    )*};
}
unsupported! {
    put_surface(VASurfaceID, *mut c_void, i16, i16, u16, u16, i16, i16, u16, u16, *mut VARectangle, u32, u32);
    create_image(*mut VAImageFormat, i32, i32, *mut VAImage);
    set_image_palette(VAImageID, *mut u8);
    get_image(VASurfaceID, i32, i32, u32, u32, VAImageID);
    put_image(VASurfaceID, VAImageID, i32, i32, u32, u32, i32, i32, u32, u32);
    create_subpicture(VAImageID, *mut VASubpictureID);
    destroy_subpicture(VASubpictureID);
    set_subpicture_image(VASubpictureID, VAImageID);
    set_subpicture_chromakey(VASubpictureID, u32, u32, u32);
    set_subpicture_alpha(VASubpictureID, f32);
    associate_subpicture(VASubpictureID, *mut VASurfaceID, i32, i16, i16, u16, u16, i16, i16, u16, u16, u32);
    deassociate_subpicture(VASubpictureID, *mut VASurfaceID, i32);
    display_attrs(*mut VADisplayAttribute, i32);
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
        vaBeginPicture: Some(begin_picture),
        vaRenderPicture: Some(render_picture),
        vaEndPicture: Some(end_picture),
        vaSyncSurface: Some(sync_surface),
        vaSyncSurface2: Some(sync_surface2),
        vaSyncBuffer: Some(sync_buffer),
        vaQuerySurfaceStatus: Some(query_surface_status),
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
        vaGetDisplayAttributes: Some(display_attrs),
        vaSetDisplayAttributes: Some(display_attrs),
        // The ABI represents unset callbacks as nullable function pointers,
        // and the remaining reserved storage is integer/pointer data.
        ..unsafe { std::mem::zeroed() }
    }
}

/// # Safety
/// `ctx` and its writable table are owned by libva and valid at initialization.
#[no_mangle]
pub unsafe extern "C" fn __vaDriverInit_1_22(ctx: VADriverContextP) -> VAStatus {
    if ctx.is_null() || (*ctx).vtable.is_null() {
        return DISPLAY;
    }
    // Stable private tables, never moved; all fields admit an all-zero initial
    // representation, and imported/allocated fd slots get their own sentinel.
    let d = calloc(1, size_of::<Driver>());
    if d.is_null() {
        return ALLOC;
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
    0
}
