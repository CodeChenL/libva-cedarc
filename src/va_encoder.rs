//! VA encode submission state and projection from libva 2.22 records.
//! The driver owns VA objects; this context remembers only their IDs.

use super::{
    jpeg_packet_span, jpeg_quality, rate_control, validate_h264, validate_hevc, video_objects,
    video_references, H264Request, HevcRequest, Hrd, Huffman, Quant, Rate, RateState, Video,
    VideoRef, VideoResult,
};
use crate::va_abi::*;
use std::alloc::{alloc, dealloc, Layout};
use std::ffi::c_void;
use std::io::Write;
use std::mem::{size_of, MaybeUninit};
use std::ptr::{self, addr_of, addr_of_mut};

const INVALID_PARAMETER: VAStatus = VA_STATUS_ERROR_INVALID_PARAMETER as VAStatus;
const INVALID_CONTEXT: VAStatus = VA_STATUS_ERROR_INVALID_CONTEXT as VAStatus;
const INVALID_SURFACE: VAStatus = VA_STATUS_ERROR_INVALID_SURFACE as VAStatus;
const UNSUPPORTED_PROFILE: VAStatus = VA_STATUS_ERROR_UNSUPPORTED_PROFILE as VAStatus;
const UNSUPPORTED_BUFFER: VAStatus = VA_STATUS_ERROR_UNSUPPORTED_BUFFERTYPE as VAStatus;
const UNSUPPORTED: VAStatus = VA_STATUS_ERROR_ATTR_NOT_SUPPORTED as VAStatus;
const ENCODING_ERROR: VAStatus = VA_STATUS_ERROR_ENCODING_ERROR as VAStatus;

extern "C" {
    fn cc_encode_validate_config(config: *const cc_encode_config) -> i32;
    fn cc_encode_validate_video_packet(
        config: *const cc_encode_config,
        packet: *const cc_encode_packet,
        expected_key: bool,
        have_pps: bool,
        previous_pps: u32,
        pps: *mut u32,
    ) -> i32;
}

#[derive(Clone, Copy)]
union Sequence {
    h264: MaybeUninit<VAEncSequenceParameterBufferH264>,
    hevc: MaybeUninit<VAEncSequenceParameterBufferHEVC>,
}

union Picture {
    h264: MaybeUninit<VAEncPictureParameterBufferH264>,
    hevc: MaybeUninit<VAEncPictureParameterBufferHEVC>,
    jpeg: MaybeUninit<VAEncPictureParameterBufferJPEG>,
}

union Slice {
    h264: MaybeUninit<VAEncSliceParameterBufferH264>,
    hevc: MaybeUninit<VAEncSliceParameterBufferHEVC>,
    jpeg: MaybeUninit<VAEncSliceParameterBufferJPEG>,
}

#[derive(Clone, Copy, Default)]
struct Seq {
    params: Option<Sequence>,
    fps: u32,
}

#[derive(Default)]
struct PictureBuffers {
    pic: Option<Picture>,
    slice: Option<Slice>,
    quant: Option<MaybeUninit<VAQMatrixBufferJPEG>>,
    huff: Option<MaybeUninit<VAHuffmanTableBufferJPEGBaseline>>,
    rate: Option<MaybeUninit<VAEncMiscParameterRateControl>>,
    hrd: Option<MaybeUninit<VAEncMiscParameterHRD>>,
    fps: Option<u32>,
    seq_set: bool,
}

struct Encoder {
    profile: cc_encode_profile,
    width: u32,
    height: u32,
    active: Seq,
    next: Seq,
    config: cc_encode_config,
    pending_config: cc_encode_config,
    verify: cc_encode_h264_verify_fn,
    verify_opaque: *mut c_void,
    picture: PictureBuffers,
    input: VASurfaceID,
    previous: VASurfaceID,
    pending_recon: VASurfaceID,
    frame_index: u32,
    pending_index: u32,
    pps_id: u32,
    pending_pps_id: u32,
    headers_valid: bool,
    packet_valid: bool,
    jpeg_quant: Quant,
    started: bool,
    pending: bool,
    pending_key: bool,
    error: VAStatus,
}

#[allow(non_upper_case_globals)]
fn profile(va: VAProfile) -> Option<cc_encode_profile> {
    Some(match va {
        VAProfileH264Baseline => CC_ENCODE_H264_BASELINE,
        VAProfileH264ConstrainedBaseline => CC_ENCODE_H264_CONSTRAINED_BASELINE,
        VAProfileH264Main => CC_ENCODE_H264_MAIN,
        VAProfileH264High => CC_ENCODE_H264_HIGH,
        VAProfileHEVCMain => CC_ENCODE_HEVC_MAIN,
        VAProfileJPEGBaseline => CC_ENCODE_JPEG_BASELINE,
        _ => return None,
    })
}

fn experimental_h264(p: cc_encode_profile) -> bool {
    matches!(
        p,
        CC_ENCODE_H264_BASELINE | CC_ENCODE_H264_CONSTRAINED_BASELINE | CC_ENCODE_H264_MAIN
    )
}

fn empty_config() -> cc_encode_config {
    // The generated record contains integers, a nullable function and a raw pointer.
    unsafe { std::mem::zeroed() }
}

#[allow(non_upper_case_globals)]
fn buffer_layout(profile: cc_encode_profile, ty: VABufferType, size: u32, count: u32) -> VAStatus {
    let jpeg = profile == CC_ENCODE_JPEG_BASELINE;
    let hevc = profile == CC_ENCODE_HEVC_MAIN;
    let size = size as usize;
    let want = match ty {
        VAEncCodedBufferType => {
            return if count == 1 && size != 0 {
                0
            } else {
                INVALID_PARAMETER
            };
        }
        VAEncSequenceParameterBufferType if jpeg => return UNSUPPORTED_BUFFER,
        VAEncSequenceParameterBufferType if hevc => size_of::<VAEncSequenceParameterBufferHEVC>(),
        VAEncSequenceParameterBufferType => size_of::<VAEncSequenceParameterBufferH264>(),
        VAEncPictureParameterBufferType if jpeg => size_of::<VAEncPictureParameterBufferJPEG>(),
        VAEncPictureParameterBufferType if hevc => size_of::<VAEncPictureParameterBufferHEVC>(),
        VAEncPictureParameterBufferType => size_of::<VAEncPictureParameterBufferH264>(),
        VAEncSliceParameterBufferType if count > 1 => return UNSUPPORTED,
        VAEncSliceParameterBufferType if jpeg => size_of::<VAEncSliceParameterBufferJPEG>(),
        VAEncSliceParameterBufferType if hevc => size_of::<VAEncSliceParameterBufferHEVC>(),
        VAEncSliceParameterBufferType => size_of::<VAEncSliceParameterBufferH264>(),
        VAEncMiscParameterBufferType => {
            return if count == 1 && (size_of::<VAEncMiscParameterBuffer>()..=4096).contains(&size) {
                0
            } else {
                INVALID_PARAMETER
            };
        }
        VAQMatrixBufferType if jpeg => size_of::<VAQMatrixBufferJPEG>(),
        VAHuffmanTableBufferType if jpeg => size_of::<VAHuffmanTableBufferJPEGBaseline>(),
        _ => return UNSUPPORTED_BUFFER,
    };
    if count == 1 && size == want {
        0
    } else {
        INVALID_PARAMETER
    }
}

// VA buffer payloads need not be aligned or have initialized reserved, padding
// or inactive fields. Snapshot as raw bytes, then project only needed fields.
unsafe fn snapshot<T>(data: *const c_void) -> MaybeUninit<T> {
    let mut record = MaybeUninit::<T>::uninit();
    unsafe {
        ptr::copy_nonoverlapping(
            data.cast::<u8>(),
            record.as_mut_ptr().cast(),
            size_of::<T>(),
        )
    };
    record
}

impl Encoder {
    fn new(profile: cc_encode_profile, width: u32, height: u32) -> Self {
        Self {
            profile,
            width,
            height,
            active: Seq::default(),
            next: Seq::default(),
            config: empty_config(),
            pending_config: empty_config(),
            verify: None,
            verify_opaque: ptr::null_mut(),
            picture: PictureBuffers::default(),
            input: 0,
            previous: VA_INVALID_SURFACE,
            pending_recon: 0,
            frame_index: 0,
            pending_index: 0,
            pps_id: 0,
            pending_pps_id: 0,
            headers_valid: false,
            packet_valid: false,
            jpeg_quant: [[0; 64]; 2],
            started: false,
            pending: false,
            pending_key: false,
            error: 0,
        }
    }

    fn jpeg(&self) -> bool {
        self.profile == CC_ENCODE_JPEG_BASELINE
    }

    #[allow(non_upper_case_globals)]
    unsafe fn add_misc(&mut self, size: usize, data: *const c_void) -> VAStatus {
        let jpeg = self.jpeg();
        let p = &mut self.picture;
        let ty = unsafe { data.cast::<VAEncMiscParameterType>().read_unaligned() };
        let header = size_of::<VAEncMiscParameterBuffer>();
        let data = unsafe { data.cast::<u8>().add(header).cast() };
        let size = size - header;
        unsafe {
            match ty {
                VAEncMiscParameterTypeFrameRate => {
                    if p.fps.is_some() || size != size_of::<VAEncMiscParameterFrameRate>() {
                        return INVALID_PARAMETER;
                    }
                    let raw = snapshot::<VAEncMiscParameterFrameRate>(data);
                    let fr = raw.as_ptr();
                    let num = (*fr).framerate & 0xffff;
                    let den = ((*fr).framerate >> 16).max(1);
                    if num == 0 {
                        return INVALID_PARAMETER;
                    }
                    if (*fr).framerate_flags.value != 0 || (!jpeg && num % den != 0) {
                        return UNSUPPORTED;
                    }
                    p.fps = Some(num / den);
                }
                VAEncMiscParameterTypeRateControl if !jpeg => {
                    if p.rate.is_some() || size != size_of::<VAEncMiscParameterRateControl>() {
                        return INVALID_PARAMETER;
                    }
                    p.rate = Some(snapshot(data));
                }
                VAEncMiscParameterTypeHRD if !jpeg => {
                    if p.hrd.is_some() || size != size_of::<VAEncMiscParameterHRD>() {
                        return INVALID_PARAMETER;
                    }
                    p.hrd = Some(snapshot(data));
                }
                _ => return UNSUPPORTED,
            }
        }
        0
    }

    #[allow(non_upper_case_globals)]
    unsafe fn add(
        &mut self,
        ty: VABufferType,
        size: u32,
        count: u32,
        data: *const c_void,
    ) -> VAStatus {
        let layout = buffer_layout(self.profile, ty, size, count);
        if layout != 0 {
            return layout;
        }
        if data.is_null() {
            return INVALID_PARAMETER;
        }
        let jpeg = self.jpeg();
        let hevc = self.profile == CC_ENCODE_HEVC_MAIN;
        let p = &mut self.picture;
        unsafe {
            match ty {
                VAEncSequenceParameterBufferType if !p.seq_set => {
                    self.next.params = Some(if hevc {
                        Sequence {
                            hevc: snapshot(data),
                        }
                    } else {
                        Sequence {
                            h264: snapshot(data),
                        }
                    });
                    p.seq_set = true;
                }
                VAEncPictureParameterBufferType if p.pic.is_none() => {
                    p.pic = Some(if jpeg {
                        Picture {
                            jpeg: snapshot(data),
                        }
                    } else if hevc {
                        Picture {
                            hevc: snapshot(data),
                        }
                    } else {
                        Picture {
                            h264: snapshot(data),
                        }
                    });
                }
                VAEncSliceParameterBufferType if p.slice.is_none() => {
                    p.slice = Some(if jpeg {
                        Slice {
                            jpeg: snapshot(data),
                        }
                    } else if hevc {
                        Slice {
                            hevc: snapshot(data),
                        }
                    } else {
                        Slice {
                            h264: snapshot(data),
                        }
                    });
                }
                VAQMatrixBufferType if p.quant.is_none() => p.quant = Some(snapshot(data)),
                VAHuffmanTableBufferType if p.huff.is_none() => p.huff = Some(snapshot(data)),
                VAEncMiscParameterBufferType => return self.add_misc(size as usize, data),
                VAEncSliceParameterBufferType => return UNSUPPORTED,
                VAEncSequenceParameterBufferType
                | VAEncPictureParameterBufferType
                | VAQMatrixBufferType
                | VAHuffmanTableBufferType => return INVALID_PARAMETER,
                _ => return UNSUPPORTED_BUFFER,
            }
        }
        0
    }

    fn finish(
        &mut self,
        r: &mut cc_va_enc_request,
        pic: &Picture,
        slice: &Slice,
        input_width: u32,
        input_height: u32,
    ) -> VAStatus {
        if let Some(fps) = self.picture.fps {
            self.next.fps = fps;
        }
        let jpeg = self.jpeg();
        // The union tag is the fixed encoder profile, established by `add`.
        let status = unsafe {
            if jpeg {
                jpeg_picture(
                    self.width,
                    self.height,
                    pic.jpeg.as_ptr(),
                    slice.jpeg.as_ptr(),
                    &self.picture,
                    &mut self.jpeg_quant,
                    r,
                )
            } else {
                let q = self.next.params.as_ref().unwrap();
                let mut result = VideoResult {
                    width: r.config.width,
                    height: r.config.height,
                    reference: r.reference_surface,
                    ..VideoResult::default()
                };
                let status = if self.profile == CC_ENCODE_HEVC_MAIN {
                    let req = project_hevc(
                        self,
                        q.hevc.as_ptr(),
                        pic.hevc.as_ptr(),
                        slice.hevc.as_ptr(),
                    );
                    let status = validate_hevc(&req, &mut result);
                    if status == 0 {
                        r.config.hevc_loop_filter_across_slices =
                            req.loop_filter_across_slices;
                    }
                    status
                } else {
                    let req = project_h264(
                        self,
                        q.h264.as_ptr(),
                        pic.h264.as_ptr(),
                        slice.h264.as_ptr(),
                    );
                    validate_h264(&req, &mut result)
                };
                if status == 0
                    && self.profile == CC_ENCODE_HEVC_MAIN
                    && (self.width, self.height) == (1920, 1088)
                    && (input_width, input_height) == (1920, 1080)
                {
                    result.width = input_width;
                    result.height = input_height;
                }
                apply_video(r, &result);
                if status == 0 && experimental_h264(self.profile) {
                    r.config.verify_experimental_h264 = self.verify;
                    r.config.verify_opaque = self.verify_opaque;
                }
                status
            }
        };
        if status != 0 {
            return status;
        }
        let status = video_objects(r.input_surface, r.reconstructed_surface, r.coded_buf);
        if status != 0 {
            return status;
        }
        if !jpeg {
            r.config.fps = self.next.fps;
            let status = self.validate_rate(&mut r.config);
            if status != 0 {
                return status;
            }
            if self.profile == CC_ENCODE_HEVC_MAIN {
                r.config.qp_init = unsafe { (*pic.hevc.as_ptr()).pic_init_qp.into() };
                if r.config.qp_min == 0 && r.config.qp_max == 0 {
                    r.config.qp_min = 10;
                    r.config.qp_max = 51;
                } else if r.config.qp_max == 0 {
                    r.config.qp_max = 51;
                }
                if r.config.qp_max > 51
                    || r.config.qp_min >= r.config.qp_max
                    || !(r.config.qp_min..=r.config.qp_max).contains(&r.config.qp_init)
                {
                    return UNSUPPORTED;
                }
            }
            if self.config.fps != 0 && !same_video_config(&self.config, &r.config) {
                return UNSUPPORTED;
            }
            let status = video_references(
                r.input.force_key,
                r.input_surface,
                r.reconstructed_surface,
                r.reference_surface,
                self.previous,
                self.frame_index,
                r.config.gop,
            );
            if status != 0 {
                return status;
            }
        }
        match unsafe { cc_encode_validate_config(&r.config) } {
            0 => {}
            -95 => return UNSUPPORTED,
            _ => return INVALID_PARAMETER,
        }
        self.pending_config = r.config;
        self.pending_recon = r.reconstructed_surface;
        self.pending_key = r.input.force_key;
        self.pending_index = if self.pending_key {
            0
        } else {
            self.frame_index.wrapping_add(1)
        };
        self.packet_valid = false;
        self.pending = true;
        0
    }

    fn validate_rate(&self, cfg: &mut cc_encode_config) -> VAStatus {
        let rate = self.picture.rate.as_ref().map(|raw| unsafe {
            use crate::va_abi::_VAEncMiscParameterRateControl__bindgen_ty_1__bindgen_ty_1 as Bits;
            let r = raw.as_ptr();
            let mut flags = _VAEncMiscParameterRateControl__bindgen_ty_1 {
                value: (*r).rc_flags.value,
            };
            let mb_rate_control = Bits::mb_rate_control_raw(addr_of!((*r).rc_flags.bits));
            Bits::set_mb_rate_control_raw(addr_of_mut!(flags.bits), 0);
            Rate {
                bitrate: (*r).bits_per_second,
                min_qp: (*r).min_qp,
                max_qp: (*r).max_qp,
                initial_qp: (*r).initial_qp,
                flags: flags.value,
                mb_rate_control,
                target_frame_size: (*r).target_frame_size,
                basic_unit_size: (*r).basic_unit_size,
                window_size: (*r).window_size,
            }
        });
        let hrd = self.picture.hrd.as_ref().map(|raw| unsafe {
            let r = raw.as_ptr();
            Hrd {
                fullness: (*r).initial_buffer_fullness,
                size: (*r).buffer_size,
            }
        });
        let mut state = RateState {
            bitrate: cfg.bitrate,
            min_qp: self.config.qp_min,
            max_qp: self.config.qp_max,
            initial_qp: self.config.qp_init,
        };
        let status = rate_control(rate.as_ref(), hrd.as_ref(), self.config.bitrate, &mut state);
        cfg.bitrate = state.bitrate;
        cfg.qp_min = state.min_qp;
        cfg.qp_max = state.max_qp;
        cfg.qp_init = state.initial_qp;
        status
    }
}

fn same_video_config(a: &cc_encode_config, b: &cc_encode_config) -> bool {
    a.fps == b.fps
        && a.gop == b.gop
        && a.bitrate == b.bitrate
        && a.width == b.width
        && a.height == b.height
        && a.pitch == b.pitch
        && a.level == b.level
        && a.qp_min == b.qp_min
        && a.qp_max == b.qp_max
        && a.qp_init == b.qp_init
        && a.hevc_loop_filter_across_slices == b.hevc_loop_filter_across_slices
}

fn apply_video(r: &mut cc_va_enc_request, v: &VideoResult) {
    r.config.width = v.width;
    r.input.width = v.width;
    r.config.height = v.height;
    r.input.height = v.height;
    r.config.gop = v.gop;
    r.config.bitrate = v.bitrate;
    r.config.level = v.level;
    r.input.force_key = v.key != 0;
    r.reconstructed_surface = v.recon;
    r.reference_surface = v.reference;
    r.coded_buf = v.coded_buf;
}

// All C entry points are context-local and serialized per va_encode.h.
// A non-null context must come from `cc_va_enc_create` and still be live.
#[no_mangle]
unsafe extern "C" fn cc_va_enc_create(
    out: *mut *mut cc_va_enc,
    va: VAProfile,
    entry: VAEntrypoint,
    rc: u32,
    packed: u32,
    width: u32,
    height: u32,
) -> VAStatus {
    if out.is_null() {
        return INVALID_PARAMETER;
    }
    unsafe { out.write(ptr::null_mut()) };
    let Some(profile) = profile(va) else {
        return UNSUPPORTED_PROFILE;
    };
    let jpeg = profile == CC_ENCODE_JPEG_BASELINE;
    if entry
        != if jpeg {
            VAEntrypointEncPicture
        } else {
            VAEntrypointEncSlice
        }
    {
        return VA_STATUS_ERROR_UNSUPPORTED_ENTRYPOINT as VAStatus;
    }
    if packed != 0
        || if jpeg {
            rc != VA_RC_NONE && rc != VA_RC_CQP
        } else {
            rc != VA_RC_CBR
        }
    {
        return UNSUPPORTED;
    }
    if width == 0
        || height == 0
        || (width | height) & 1 != 0
        || width > u16::MAX as u32
        || height > u16::MAX as u32
    {
        return VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED as VAStatus;
    }
    let p = unsafe { alloc(Layout::new::<Encoder>()) }.cast::<Encoder>();
    if p.is_null() {
        return VA_STATUS_ERROR_ALLOCATION_FAILED as VAStatus;
    }
    unsafe {
        p.write(Encoder::new(profile, width, height));
        out.write(p.cast());
    }
    0
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_destroy(enc: *mut cc_va_enc) {
    let p = enc.cast::<Encoder>();
    if !p.is_null() {
        unsafe {
            ptr::drop_in_place(p);
            dealloc(p.cast(), Layout::new::<Encoder>());
        }
    }
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_set_h264_verifier(
    enc: *mut cc_va_enc,
    verify: cc_encode_h264_verify_fn,
    opaque: *mut c_void,
) -> VAStatus {
    let Some(enc) = (unsafe { enc.cast::<Encoder>().as_mut() }) else {
        return INVALID_CONTEXT;
    };
    if enc.started || enc.pending || enc.config.fps != 0 {
        return INVALID_CONTEXT;
    }
    if verify.is_none() || !experimental_h264(enc.profile) {
        return INVALID_PARAMETER;
    }
    enc.verify = verify;
    enc.verify_opaque = opaque;
    0
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_begin(enc: *mut cc_va_enc, input: VASurfaceID) -> VAStatus {
    let Some(enc) = (unsafe { enc.cast::<Encoder>().as_mut() }) else {
        return INVALID_CONTEXT;
    };
    if enc.started || enc.pending {
        return INVALID_CONTEXT;
    }
    if input == VA_INVALID_SURFACE {
        return INVALID_SURFACE;
    }
    enc.started = true;
    enc.input = input;
    enc.next = enc.active;
    enc.picture = PictureBuffers::default();
    enc.error = 0;
    0
}

#[no_mangle]
extern "C" fn cc_va_enc_buffer_layout(
    va: VAProfile,
    ty: VABufferType,
    size: u32,
    count: u32,
) -> VAStatus {
    profile(va).map_or(UNSUPPORTED_PROFILE, |p| buffer_layout(p, ty, size, count))
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_add(
    enc: *mut cc_va_enc,
    ty: VABufferType,
    size: u32,
    count: u32,
    data: *const c_void,
) -> VAStatus {
    let Some(enc) = (unsafe { enc.cast::<Encoder>().as_mut() }) else {
        return INVALID_CONTEXT;
    };
    if !enc.started {
        return INVALID_CONTEXT;
    }
    if enc.error == 0 {
        enc.error = unsafe { enc.add(ty, size, count, data) };
    }
    enc.error
}

unsafe fn finish_geometry(
    enc: *mut cc_va_enc,
    pitch: u32,
    input_width: u32,
    input_height: u32,
    r: *mut cc_va_enc_request,
) -> VAStatus {
    let Some(enc) = (unsafe { enc.cast::<Encoder>().as_mut() }) else {
        return INVALID_CONTEXT;
    };
    if !enc.started {
        return INVALID_CONTEXT;
    }
    enc.started = false;
    if enc.error != 0 {
        return enc.error;
    }
    if r.is_null() || (!enc.jpeg() && enc.next.params.is_none()) {
        return INVALID_PARAMETER;
    }
    let (Some(pic), Some(slice)) = (enc.picture.pic.take(), enc.picture.slice.take()) else {
        return INVALID_PARAMETER;
    };
    let mut config = empty_config();
    config.profile = enc.profile;
    config.width = enc.width;
    config.height = enc.height;
    config.pitch = pitch;
    unsafe {
        r.write(cc_va_enc_request {
            config,
            input: cc_encode_input {
                fd: -1,
                size: 0,
                pitch,
                y_offset: 0,
                uv_offset: 0,
                width: input_width,
                height: input_height,
                pts: 0,
                force_key: false,
            },
            input_surface: enc.input,
            reference_surface: VA_INVALID_SURFACE,
            reconstructed_surface: 0,
            coded_buf: 0,
        });
        enc.finish(&mut *r, &pic, &slice, input_width, input_height)
    }
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_finish(
    enc: *mut cc_va_enc,
    pitch: u32,
    r: *mut cc_va_enc_request,
) -> VAStatus {
    let Some(context) = (unsafe { enc.cast::<Encoder>().as_ref() }) else {
        return INVALID_CONTEXT;
    };
    unsafe {
        finish_geometry(
            enc,
            pitch,
            context.width,
            context.height,
            r,
        )
    }
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_finish_geometry(
    enc: *mut cc_va_enc,
    pitch: u32,
    input_width: u32,
    input_height: u32,
    r: *mut cc_va_enc_request,
) -> VAStatus {
    unsafe { finish_geometry(enc, pitch, input_width, input_height, r) }
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_abort(enc: *mut cc_va_enc) {
    if let Some(enc) = unsafe { enc.cast::<Encoder>().as_mut() } {
        enc.started = false;
    }
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_commit(enc: *mut cc_va_enc, success: bool) {
    let Some(enc) = (unsafe { enc.cast::<Encoder>().as_mut() }) else {
        return;
    };
    if !enc.pending {
        return;
    }
    enc.pending = false;
    if success && enc.packet_valid {
        enc.active = enc.next;
        enc.config = enc.pending_config;
        enc.frame_index = enc.pending_index;
        enc.previous = enc.pending_recon;
        if !enc.jpeg() {
            enc.pps_id = enc.pending_pps_id;
            enc.headers_valid = true;
        }
    } else {
        enc.previous = VA_INVALID_SURFACE;
        enc.headers_valid = false;
    }
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_forget_surface(enc: *mut cc_va_enc, surface: VASurfaceID) {
    if let Some(enc) = unsafe { enc.cast::<Encoder>().as_mut() } {
        if enc.previous == surface {
            enc.previous = VA_INVALID_SURFACE;
        }
    }
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_validate_packet(
    enc: *mut cc_va_enc,
    packet: *const cc_encode_packet,
) -> VAStatus {
    let Some(enc) = (unsafe { enc.cast::<Encoder>().as_mut() }) else {
        return INVALID_CONTEXT;
    };
    if !enc.pending {
        return INVALID_CONTEXT;
    }
    enc.packet_valid = false;
    let status = unsafe {
        if packet.is_null()
            || (*packet).data.is_null()
            || (*packet).size == 0
            || (*packet).key_frame != enc.pending_key
        {
            return ENCODING_ERROR;
        }
        if enc.jpeg() {
            let tables = enc
                .picture
                .huff
                .as_ref()
                .map(|raw| project_huffman(raw.as_ptr()));
            jpeg_packet_span(
                (*packet).data,
                (*packet).size,
                enc.pending_config.width,
                enc.pending_config.height,
                enc.picture.quant.as_ref().map(|_| &enc.jpeg_quant),
                tables.as_ref(),
            )
        } else if cc_encode_validate_video_packet(
            &enc.pending_config,
            packet,
            enc.pending_key,
            enc.headers_valid,
            enc.pps_id,
            &mut enc.pending_pps_id,
        ) != 0
        {
            if enc.profile == CC_ENCODE_HEVC_MAIN {
                trace_rejected_hevc_packet(packet);
            }
            ENCODING_ERROR
        } else {
            0
        }
    };
    enc.packet_valid = status == 0;
    status
}

unsafe fn trace_rejected_hevc_packet(packet: *const cc_encode_packet) {
    use std::sync::OnceLock;

    static ONCE: OnceLock<()> = OnceLock::new();
    if std::env::var_os("LIBVA_CEDARC_HEVC_PACKET_TRACE").as_deref()
        != Some(std::ffi::OsStr::new("1"))
    {
        return;
    }
    ONCE.get_or_init(|| {
        if packet.is_null() || unsafe { (*packet).data.is_null() } {
            return;
        }
        let size = unsafe { (*packet).size };
        if size == 0 || size > 1024 * 1024 {
            log!("cedarc: rejected HEVC packet size={size} is not traceable");
            return;
        }
        let data = unsafe { std::slice::from_raw_parts((*packet).data, size) };
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(stderr, "cedarc: rejected HEVC packet size={size} hex:");
        for chunk in data.chunks(64) {
            for byte in chunk {
                let _ = write!(stderr, "{byte:02x}");
            }
            let _ = writeln!(stderr);
        }
    });
}

unsafe fn project_h264_ref(p: *const VAPictureH264, active: bool) -> VideoRef {
    unsafe {
        VideoRef {
            id: (*p).picture_id,
            flags: (*p).flags,
            frame_idx: if active { (*p).frame_idx } else { 0 },
            poc: if active { (*p).TopFieldOrderCnt } else { 0 },
            bottom_poc: if active { (*p).BottomFieldOrderCnt } else { 0 },
        }
    }
}

unsafe fn project_hevc_ref(p: *const VAPictureHEVC, active: bool) -> VideoRef {
    unsafe {
        VideoRef {
            id: (*p).picture_id,
            flags: (*p).flags,
            frame_idx: 0,
            poc: if active { (*p).pic_order_cnt } else { 0 },
            bottom_poc: 0,
        }
    }
}

unsafe fn project_h264(
    enc: &Encoder,
    q: *const VAEncSequenceParameterBufferH264,
    p: *const VAEncPictureParameterBufferH264,
    s: *const VAEncSliceParameterBufferH264,
) -> H264Request {
    use crate::va_abi::{
        _VAEncPictureParameterBufferH264__bindgen_ty_1__bindgen_ty_1 as Pic,
        _VAEncSequenceParameterBufferH264__bindgen_ty_1__bindgen_ty_1 as Seq,
        _VAEncSequenceParameterBufferH264__bindgen_ty_2__bindgen_ty_1 as Vui,
    };
    unsafe {
        let seq = addr_of!((*q).seq_fields.bits);
        let pic = addr_of!((*p).pic_fields.bits);
        let vui_bits = addr_of!((*q).vui_fields.bits);
        let idr = Pic::idr_pic_flag_raw(pic);
        let cropping = u32::from((*q).frame_cropping_flag);
        let vui = u32::from((*q).vui_parameters_present_flag);
        let aspect = if vui != 0 {
            Vui::aspect_ratio_info_present_flag_raw(vui_bits)
        } else {
            0
        };
        let timing = if vui != 0 {
            Vui::timing_info_present_flag_raw(vui_bits)
        } else {
            0
        };
        let aspect_idc = if aspect != 0 {
            u32::from((*q).aspect_ratio_idc)
        } else {
            0
        };
        H264Request {
            common: Video {
                width: enc.width,
                height: enc.height,
                seq_width: (*q).picture_width_in_mbs.into(),
                seq_height: (*q).picture_height_in_mbs.into(),
                chroma: Seq::chroma_format_idc_raw(seq),
                intra_period: (*q).intra_period,
                idr_period: (*q).intra_idr_period,
                ip_period: (*q).ip_period.into(),
                bitrate: (*q).bits_per_second,
                level: (*q).level_idc.into(),
                pps_id: (*p).pic_parameter_set_id.into(),
                slice_pps_id: (*s).pic_parameter_set_id.into(),
                slice_address: (*s).macroblock_address,
                slice_count: (*s).num_macroblocks,
                slice_type: (*s).slice_type.into(),
                idr,
                reference: Pic::reference_pic_flag_raw(pic),
                pic_qp: (*p).pic_init_qp.into(),
                coded_buf: (*p).coded_buf,
                current: project_h264_ref(addr_of!((*p).CurrPic), true),
            },
            profile: enc.profile,
            fps: enc.next.fps,
            sps_id: (*q).seq_parameter_set_id.into(),
            pps_sps_id: (*p).seq_parameter_set_id.into(),
            max_refs: (*q).max_num_ref_frames,
            frame_mbs_only: Seq::frame_mbs_only_flag_raw(seq),
            poc_type: Seq::pic_order_cnt_type_raw(seq),
            cropping,
            crop_left: if cropping != 0 {
                (*q).frame_crop_left_offset
            } else {
                0
            },
            crop_right: if cropping != 0 {
                (*q).frame_crop_right_offset
            } else {
                0
            },
            crop_top: if cropping != 0 {
                (*q).frame_crop_top_offset
            } else {
                0
            },
            crop_bottom: if cropping != 0 {
                (*q).frame_crop_bottom_offset
            } else {
                0
            },
            vui,
            aspect_present: aspect,
            aspect_idc,
            sar_width: if aspect_idc == 255 {
                (*q).sar_width.into()
            } else {
                0
            },
            sar_height: if aspect_idc == 255 {
                (*q).sar_height.into()
            } else {
                0
            },
            timing_present: timing,
            num_units_in_tick: if timing != 0 {
                (*q).num_units_in_tick
            } else {
                0
            },
            time_scale: if timing != 0 { (*q).time_scale } else { 0 },
            frame_num: (*p).frame_num.into(),
            macroblock_info: (*s).macroblock_info,
            cabac: Pic::entropy_coding_mode_flag_raw(pic),
            transform_8x8: Pic::transform_8x8_mode_flag_raw(pic),
            seq_options: [
                Seq::mb_adaptive_frame_field_flag_raw(seq),
                Seq::seq_scaling_matrix_present_flag_raw(seq),
                (*q).bit_depth_luma_minus8.into(),
                (*q).bit_depth_chroma_minus8.into(),
            ],
            pic_options: [
                (*p).last_picture.into(),
                Pic::weighted_pred_flag_raw(pic),
                Pic::weighted_bipred_idc_raw(pic),
                Pic::constrained_intra_pred_flag_raw(pic),
                Pic::pic_scaling_matrix_present_flag_raw(pic),
                Pic::redundant_pic_cnt_present_flag_raw(pic),
                Pic::pic_order_present_flag_raw(pic),
                (*p).chroma_qp_index_offset as u32,
                (*p).second_chroma_qp_index_offset as u32,
                (*p).num_ref_idx_l0_active_minus1.into(),
                (*p).num_ref_idx_l1_active_minus1.into(),
            ],
            slice_options: [
                (*s).slice_qp_delta as u32,
                (*s).num_ref_idx_l0_active_minus1.into(),
                (*s).num_ref_idx_l1_active_minus1.into(),
                (*s).cabac_init_idc.into(),
                (*s).disable_deblocking_filter_idc.into(),
                (*s).slice_alpha_c0_offset_div2 as u32,
                (*s).slice_beta_offset_div2 as u32,
                (*s).luma_weight_l0_flag.into(),
                (*s).chroma_weight_l0_flag.into(),
                (*s).luma_weight_l1_flag.into(),
                (*s).chroma_weight_l1_flag.into(),
            ],
            refs: std::array::from_fn(|i| {
                project_h264_ref(addr_of!((*p).ReferenceFrames[i]), i == 0 && idr == 0)
            }),
            l0: std::array::from_fn(|i| {
                project_h264_ref(addr_of!((*s).RefPicList0[i]), i == 0 && idr == 0)
            }),
            l1: std::array::from_fn(|i| project_h264_ref(addr_of!((*s).RefPicList1[i]), false)),
        }
    }
}

unsafe fn project_hevc(
    enc: &Encoder,
    q: *const VAEncSequenceParameterBufferHEVC,
    p: *const VAEncPictureParameterBufferHEVC,
    s: *const VAEncSliceParameterBufferHEVC,
) -> HevcRequest {
    use crate::va_abi::{
        _VAEncPictureParameterBufferHEVC__bindgen_ty_1__bindgen_ty_1 as Pic,
        _VAEncSequenceParameterBufferHEVC__bindgen_ty_1__bindgen_ty_1 as Seq,
        _VAEncSliceParameterBufferHEVC__bindgen_ty_1__bindgen_ty_1 as SliceBits,
    };
    unsafe {
        let seq = addr_of!((*q).seq_fields.bits);
        let pic = addr_of!((*p).pic_fields.bits);
        let slice = addr_of!((*s).slice_fields.bits);
        let idr = Pic::idr_pic_flag_raw(pic);
        HevcRequest {
            common: Video {
                width: enc.width,
                height: enc.height,
                seq_width: (*q).pic_width_in_luma_samples.into(),
                seq_height: (*q).pic_height_in_luma_samples.into(),
                chroma: Seq::chroma_format_idc_raw(seq),
                intra_period: (*q).intra_period,
                idr_period: (*q).intra_idr_period,
                ip_period: (*q).ip_period,
                bitrate: (*q).bits_per_second,
                level: (*q).general_level_idc.into(),
                pps_id: (*p).slice_pic_parameter_set_id.into(),
                slice_pps_id: (*s).slice_pic_parameter_set_id.into(),
                slice_address: (*s).slice_segment_address,
                slice_count: (*s).num_ctu_in_slice,
                slice_type: (*s).slice_type.into(),
                idr,
                reference: Pic::reference_pic_flag_raw(pic),
                pic_qp: (*p).pic_init_qp.into(),
                coded_buf: (*p).coded_buf,
                current: project_hevc_ref(addr_of!((*p).decoded_curr_pic), false),
            },
            profile_idc: (*q).general_profile_idc.into(),
            amp: Seq::amp_enabled_flag_raw(seq),
            sao: Seq::sample_adaptive_offset_enabled_flag_raw(seq),
            min_cb_log2_minus3: (*q).log2_min_luma_coding_block_size_minus3.into(),
            cb_log2_delta: (*q).log2_diff_max_min_luma_coding_block_size.into(),
            min_tb_log2_minus2: (*q).log2_min_transform_block_size_minus2.into(),
            tb_log2_delta: (*q).log2_diff_max_min_transform_block_size.into(),
            transform_depth_inter: (*q).max_transform_hierarchy_depth_inter.into(),
            transform_depth_intra: (*q).max_transform_hierarchy_depth_intra.into(),
            coding_type: Pic::coding_type_raw(pic),
            nal_type: (*p).nal_unit_type.into(),
            collocated_idx: (*p).collocated_ref_pic_index.into(),
            cu_qp_delta: Pic::cu_qp_delta_enabled_flag_raw(pic),
            loop_filter_across_slices: Pic::pps_loop_filter_across_slices_enabled_flag_raw(pic),
            hierarchical_level_plus1: (*p).hierarchical_level_plus1.into(),
            merge_candidates: (*s).max_num_merge_cand.into(),
            last_slice: SliceBits::last_slice_of_pic_flag_raw(slice),
            sao_luma: SliceBits::slice_sao_luma_flag_raw(slice),
            sao_chroma: SliceBits::slice_sao_chroma_flag_raw(slice),
            seq_options: [
                (*q).general_tier_flag.into(),
                Seq::bit_depth_luma_minus8_raw(seq),
                Seq::bit_depth_chroma_minus8_raw(seq),
                Seq::separate_colour_plane_flag_raw(seq),
                Seq::scaling_list_enabled_flag_raw(seq),
                Seq::pcm_enabled_flag_raw(seq),
                Seq::strong_intra_smoothing_enabled_flag_raw(seq),
                Seq::pcm_loop_filter_disabled_flag_raw(seq),
                Seq::hierachical_flag_raw(seq),
                (*q).scc_fields.value,
                (*q).vui_parameters_present_flag.into(),
                Seq::sps_temporal_mvp_enabled_flag_raw(seq),
            ],
            pic_options: [
                (*p).last_picture.into(),
                Pic::dependent_slice_segments_enabled_flag_raw(pic),
                Pic::constrained_intra_pred_flag_raw(pic),
                Pic::sign_data_hiding_enabled_flag_raw(pic),
                (*p).diff_cu_qp_delta_depth.into(),
                Pic::transform_skip_enabled_flag_raw(pic),
                Pic::weighted_pred_flag_raw(pic),
                Pic::weighted_bipred_flag_raw(pic),
                Pic::transquant_bypass_enabled_flag_raw(pic),
                Pic::tiles_enabled_flag_raw(pic),
                Pic::entropy_coding_sync_enabled_flag_raw(pic),
                Pic::loop_filter_across_tiles_enabled_flag_raw(pic),
                Pic::scaling_list_data_present_flag_raw(pic),
                Pic::screen_content_flag_raw(pic),
                Pic::enable_gpu_weighted_prediction_raw(pic),
                Pic::no_output_of_prior_pics_flag_raw(pic),
                (*p).scc_fields.value.into(),
                (*p).ctu_max_bitsize_allowed.into(),
                (*p).num_ref_idx_l0_default_active_minus1.into(),
                (*p).num_ref_idx_l1_default_active_minus1.into(),
                (*p).pps_cb_qp_offset as u32,
                (*p).pps_cr_qp_offset as u32,
                (*p).log2_parallel_merge_level_minus2.into(),
                0,
            ],
            slice_options: [
                (*s).slice_qp_delta as u32,
                (*s).slice_cb_qp_offset as u32,
                (*s).slice_cr_qp_offset as u32,
                (*s).slice_beta_offset_div2 as u32,
                (*s).slice_tc_offset_div2 as u32,
                (*s).num_ref_idx_l0_active_minus1.into(),
                (*s).num_ref_idx_l1_active_minus1.into(),
                SliceBits::dependent_slice_segment_flag_raw(slice),
                SliceBits::colour_plane_id_raw(slice),
                SliceBits::slice_temporal_mvp_enabled_flag_raw(slice),
                SliceBits::mvd_l1_zero_flag_raw(slice),
                SliceBits::cabac_init_flag_raw(slice),
                SliceBits::slice_deblocking_filter_disabled_flag_raw(slice),
                SliceBits::slice_loop_filter_across_slices_enabled_flag_raw(slice),
                (*s).pred_weight_table_bit_length,
                (*s).pred_weight_table_bit_offset,
                0,
            ],
            refs: std::array::from_fn(|i| {
                project_hevc_ref(addr_of!((*p).reference_frames[i]), i == 0 && idr == 0)
            }),
            l0: std::array::from_fn(|i| {
                project_hevc_ref(addr_of!((*s).ref_pic_list0[i]), i == 0 && idr == 0)
            }),
            l1: std::array::from_fn(|i| project_hevc_ref(addr_of!((*s).ref_pic_list1[i]), false)),
        }
    }
}

fn sum_counts(counts: &[u8; 16]) -> usize {
    counts.iter().map(|&count| usize::from(count)).sum()
}

unsafe fn jpeg_picture(
    width: u32,
    height: u32,
    p: *const VAEncPictureParameterBufferJPEG,
    s: *const VAEncSliceParameterBufferJPEG,
    buffers: &PictureBuffers,
    quant: &mut Quant,
    r: &mut cc_va_enc_request,
) -> VAStatus {
    use crate::va_abi::_VAEncPictureParameterBufferJPEG__bindgen_ty_1__bindgen_ty_1 as Bits;
    unsafe {
        let w = u32::from((*p).picture_width);
        let h = u32::from((*p).picture_height);
        let mut quality = u32::from((*p).quality);
        if (w != width && (w + 15) & !15 != width)
            || (h != height && (h + 15) & !15 != height)
            || (*s).num_components != (*p).num_components
            || !(1..=100).contains(&quality)
        {
            return INVALID_PARAMETER;
        }
        let f = addr_of!((*p).pic_flags.bits);
        if Bits::profile_raw(f) != 0
            || Bits::progressive_raw(f) != 0
            || Bits::interleaved_raw(f) != 0
            || Bits::differential_raw(f) != 0
            || Bits::huffman_raw(f) == 0
            || (*p).sample_bit_depth != 8
            || (*p).num_scan != 1
            || (*p).num_components != 3
            || (*s).restart_interval != 0
        {
            return UNSUPPORTED;
        }
        for i in 0..3 {
            let id = (i + 1) as u8;
            let table = u8::from(i != 0);
            let c = addr_of!((*s).components[i]);
            if (*p).component_id[i] != id
                || (*p).quantiser_table_selector[i] != table
                || (*c).component_selector != id
                || (*c).ac_table_selector != table
                || (*c).dc_table_selector != table
            {
                return UNSUPPORTED;
            }
        }
        if let Some(raw) = &buffers.huff {
            let huff = raw.as_ptr();
            for i in 0..2 {
                let t = addr_of!((*huff).huffman_table[i]);
                let dc = sum_counts(&(*t).num_dc_codes);
                let ac = sum_counts(&(*t).num_ac_codes);
                if (*huff).load_huffman_table[i] != 1
                    || !(1..=12).contains(&dc)
                    || !(1..=162).contains(&ac)
                {
                    return INVALID_PARAMETER;
                }
            }
        }
        if let Some(raw) = &buffers.quant {
            let q = raw.as_ptr();
            if (*q).load_lum_quantiser_matrix != 1 || (*q).load_chroma_quantiser_matrix != 1 {
                return INVALID_PARAMETER;
            }
            // FFmpeg uses quality 50 for pre-scaled tables; confirm the packet matches.
            if quality != 50 {
                return UNSUPPORTED;
            }
            *quant = [(*q).lum_quantiser_matrix, (*q).chroma_quantiser_matrix];
            quality = jpeg_quality(quant);
            if quality == 0 {
                return UNSUPPORTED;
            }
        }
        r.config.jpeg_quality = quality;
        r.config.width = w;
        r.input.width = w;
        r.config.height = h;
        r.input.height = h;
        r.input.force_key = true;
        r.reconstructed_surface = (*p).reconstructed_picture;
        r.coded_buf = (*p).coded_buf;
    }
    0
}

// Only called for a pending JPEG submission with previously bounded counts.
// VA clients need not initialize the unused tail of either values array.
unsafe fn project_huffman(p: *const VAHuffmanTableBufferJPEGBaseline) -> [Huffman; 2] {
    unsafe {
        std::array::from_fn(|i| {
            let t = addr_of!((*p).huffman_table[i]);
            let mut result = Huffman {
                dc_counts: (*t).num_dc_codes,
                dc_values: [0; 12],
                ac_counts: (*t).num_ac_codes,
                ac_values: [0; 162],
            };
            ptr::copy_nonoverlapping(
                addr_of!((*t).dc_values).cast::<u8>(),
                result.dc_values.as_mut_ptr(),
                sum_counts(&result.dc_counts),
            );
            ptr::copy_nonoverlapping(
                addr_of!((*t).ac_values).cast::<u8>(),
                result.ac_values.as_mut_ptr(),
                sum_counts(&result.ac_counts),
            );
            result
        })
    }
}
