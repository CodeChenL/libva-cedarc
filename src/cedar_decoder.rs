//! Serialized Cedar decoder. The SDK may synchronously call FBM hooks from
//! decode/reset/destroy; keep decoder, stream and slot accesses raw throughout
//! those calls. The SBM worker communicates only through the wake atomics.

use crate::cedar_decoder_abi::*;
use crate::cedar_stream::*;
use crate::ffi::calloc;
use core::ffi::{c_char, c_int, c_void, CStr};
use core::mem::{offset_of, size_of, zeroed, MaybeUninit};
use core::ptr::{addr_of, addr_of_mut, null, null_mut};
use std::sync::OnceLock;

#[path = "cedar_decoder_stream.rs"]
mod stream;
pub use stream::*;

#[cfg(feature = "sbm-wakeup")]
#[path = "cedar_decoder_wake.rs"]
mod wake;

const _: () = {
    assert!(VE_SUPPORT_DECODER_LBC_MODE == 0);
    assert!(size_of::<VideoPicture>() == 0x140);
    assert!(offset_of!(VideoPicture, pData0) == 0x50);
    assert!(offset_of!(VideoPicture, nBufFd) == 0xa8);
    assert!(offset_of!(VideoPicture, nCurFrameInfo) == 0xf8);
    assert!(size_of::<VConfig>() == 0xe0);
    assert!(offset_of!(VConfig, sVcuConfig) == 0xd0);
    assert!(offset_of!(VConfig, pVeOpsSelf) == 0xa0);
    assert!(size_of::<VideoStreamInfo>() == 0x48);
    assert!(offset_of!(VConfig, bConvertVp910bitTo8bit) == 0xa8);
    assert!(offset_of!(VideoPicture, phyYBufAddr) == 0x90);
    assert!(offset_of!(VideoPicture, phyCBufAddr) == 0x98);
    assert!(offset_of!(VideoPicture, nLower2BitBufSize) == 0xd8);
    assert!(offset_of!(VideoPicture, nLower2BitBufOffset) == 0xdc);
    assert!(offset_of!(VideoPicture, nLower2BitBufStride) == 0xe0);
    assert!(offset_of!(VideoPicture, b10BitPicFlag) == 0xe4);
    assert!(offset_of!(VideoPicture, bEnableAfbcFlag) == 0xe8);
    assert!(offset_of!(VideoPicture, nBufSize) == 0xec);
    assert!(offset_of!(VideoPicture, nAfbcSize) == 0xf0);
};

const VBV_SIZE: c_int = 2 * 1024 * 1024;
const MAX_AU: usize = 1024 * 1024;
const MAX_HELD: usize = 32;
const DECODE_STEPS: usize = 64;
const SBM_RETRIES: usize = 8;

pub struct Decoder {
    decoder: *mut VideoDecoder,
    memops: *mut ScMemOpsS,
    width: u32,
    height: u32,
    needs_reset: bool,
    failed: bool,
    held: [*mut VideoPicture; MAX_HELD],
    stream: *mut stream::Stream,
}

#[repr(C)]
pub struct Frame {
    picture: *mut c_void,
    fd: c_int,
    size: u32,
    pitch: u32,
    uv_offset: u32,
    width: u32,
    height: u32,
}

impl Frame {
    const EMPTY: Self = Self {
        picture: null_mut(),
        fd: -1,
        size: 0,
        pitch: 0,
        uv_offset: 0,
        width: 0,
        height: 0,
    };
}

static LEGACY_READY: OnceLock<bool> = OnceLock::new();

#[no_mangle]
pub unsafe extern "C" fn cc_open(out: *mut *mut Decoder, width: u32, height: u32) -> c_int {
    if out.is_null() {
        return -1;
    }
    out.write(null_mut());
    if width == 0 || height == 0 || (width | height) & 1 != 0 || width > 1920 || height > 1088 {
        return -1;
    }
    let ready = LEGACY_READY.get_or_init(|| {
        let ready = cc_legacy_decode_abi_ready() != 0;
        if ready {
            AddVDPlugin();
        }
        ready
    });
    if !ready {
        return -1;
    }
    let d = calloc(1, size_of::<Decoder>() as _).cast::<Decoder>();
    if d.is_null() {
        return -1;
    }
    (*d).width = width;
    (*d).height = height;
    (*d).decoder = CreateVideoDecoder();
    if (*d).decoder.is_null() {
        free(d.cast());
        return -1;
    }
    let mut info: VideoStreamInfo = zeroed();
    info.eCodecFormat = VIDEO_CODEC_FORMAT_H264 as _;
    info.nWidth = width as _;
    info.nHeight = height as _;
    // Annex B, not AVC length-prefixed NAL units. FBM allocates linear buffers.
    let mut cfg: VConfig = zeroed();
    cfg.eOutputPixelFormat = PIXEL_FORMAT_NV12 as _;
    cfg.nVbvBufferSize = VBV_SIZE;
    cfg.eCtlAfbcMode = DISABLE_AFBC_ALL_SIZE as _;
    cfg.nDisplayHoldingFrameBufferNum = 2;
    cfg.nDecodeSmoothFrameBufferNum = 2;
    // Initialize opens the singleton adapter; Destroy owns the matching close.
    (*d).memops = MemAdapterGetOpsS();
    cfg.memops = (*d).memops;
    if cfg.memops.is_null()
        || (*cfg.memops).get_fd_by_vir.is_none()
        || InitializeVideoDecoder((*d).decoder, &mut info, &mut cfg) != 0
    {
        cc_close(d);
        return -1;
    }
    out.write(d);
    0
}

type SbmRequest = unsafe extern "C" fn(
    *mut VideoDecoder,
    c_int,
    *mut *mut c_char,
    *mut c_int,
    *mut *mut c_char,
    *mut c_int,
    c_int,
) -> c_int;
type SbmSubmit = unsafe extern "C" fn(*mut VideoDecoder, *mut VideoStreamDataInfo, c_int) -> c_int;

struct SbmCalls {
    decoder: *mut VideoDecoder,
    request: SbmRequest,
    submit: SbmSubmit,
}

unsafe extern "C" fn sbm_request(
    opaque: *mut c_void,
    size: c_int,
    head: *mut SbmSpan,
    ring: *mut SbmSpan,
) -> c_int {
    let calls = opaque.cast::<SbmCalls>();
    let (mut head_data, mut ring_data) = (null_mut(), null_mut());
    let rc = ((*calls).request)(
        (*calls).decoder,
        size,
        &mut head_data,
        addr_of_mut!((*head).size),
        &mut ring_data,
        addr_of_mut!((*ring).size),
        0,
    );
    (*head).data = head_data.cast();
    (*ring).data = ring_data.cast();
    rc
}

unsafe extern "C" fn sbm_submit(
    opaque: *mut c_void,
    head: *mut u8,
    size: c_int,
    token: i64,
) -> c_int {
    let calls = opaque.cast::<SbmCalls>();
    let mut info: VideoStreamDataInfo = zeroed();
    info.pData = head.cast();
    info.nLength = size;
    info.nPts = token;
    info.nPcr = -1;
    info.bIsFirstPart = 1;
    info.bIsLastPart = 1;
    info.bValid = 1;
    ((*calls).submit)((*calls).decoder, &mut info, 0)
}

unsafe fn queue_au(
    calls: SbmCalls,
    prefix: *const u8,
    prefix_len: usize,
    data: *const u8,
    len: usize,
    hevc_boundary: bool,
    token: i64,
) -> c_int {
    // HEVC frame SBM needs the next NAL boundary even for a complete AU.
    const AUD: [u8; 7] = [0, 0, 0, 1, 0x46, 1, 0x50];
    let aud = if hevc_boundary { &AUD[..] } else { &[] };
    let mut calls = calls;
    cc_rust_queue_au(
        addr_of_mut!(calls).cast(),
        prefix,
        prefix_len,
        data,
        len,
        aud.as_ptr(),
        aud.len(),
        token,
        sbm_request,
        sbm_submit,
    )
}

// Project only fields available at each stage; never make a reference to the
// full SDK picture or read its padding/reserved fields.
unsafe fn picture_crop(p: *const VideoPicture) -> PictureCrop {
    PictureCrop {
        left: (*p).nLeftOffset,
        top: (*p).nTopOffset,
        right: (*p).nRightOffset,
        bottom: (*p).nBottomOffset,
        progressive: (*p).bIsProgressive,
        frame_error: c_int::from(
            (*p).bFrameErrorFlag != 0 || (*p).bTopFieldError != 0 || (*p).bBottomFieldError != 0,
        ),
    }
}

unsafe fn picture_planes(p: *const VideoPicture) -> PicturePlanes {
    PicturePlanes {
        y: (*p).pData0 as usize,
        uv: (*p).pData1 as usize,
        pitch: (*p).nLineStride,
        rows: (*p).nHeight,
        linear_nv12: c_int::from(
            (*p).ePixelFormat == PIXEL_FORMAT_NV12 as _
                && (*p).bEnableAfbcFlag == 0
                && (*p).nAfbcSize == 0
                && (*p).b10BitPicFlag == 0
                && (*p).nLower2BitBufSize == 0
                && (*p).nLower2BitBufOffset == 0
                && (*p).nLower2BitBufStride == 0
                && (*p).pData2.is_null()
                && (*p).pData3.is_null(),
        ),
        progressive: (*p).bIsProgressive,
    }
}

unsafe fn picture_layout(d: *const Decoder, p: *mut VideoPicture, out: *mut Frame) -> bool {
    let crop = picture_crop(p);
    let planes = picture_planes(p);
    let mut extent = MaybeUninit::<PictureExtent>::uninit();
    if cc_rust_legacy_picture(
        &crop,
        &planes,
        (*d).width,
        (*d).height,
        (*p).nWidth,
        (*p).nBufSize,
        extent.as_mut_ptr(),
    ) != 0
    {
        return false;
    }
    let extent = extent.assume_init();

    // Same fd must cover all three points. The inline CdcGetBufferFd only
    // dispatches to this slot. A vendor fd > 0 must match it.
    let get_fd = (*(*d).memops).get_fd_by_vir.unwrap_unchecked();
    let fd = get_fd((*p).pData0.cast());
    if fd <= 0
        || ((*p).nBufFd > 0 && (*p).nBufFd != fd)
        || get_fd((*p).pData1.cast()) != fd
        || get_fd(extent.last_byte as *mut c_void) != fd
    {
        return false;
    }
    let size = lseek(fd, 0, SEEK_END as _);
    if cc_rust_legacy_fd_size(size, extent.plane_end, (*p).nBufSize) == 0 {
        return false;
    }
    out.write(Frame {
        picture: p.cast(),
        fd,
        size: size as u32,
        pitch: planes.pitch as u32,
        uv_offset: extent.uv_offset,
        width: (*d).width,
        height: (*d).height,
    });
    true
}

unsafe fn sleep_ms(ms: i64) {
    let delay = timespec {
        tv_sec: 0,
        tv_nsec: ms * 1_000_000,
    };
    nanosleep(&delay, null_mut());
}

unsafe fn held_at(d: *mut Decoder, index: usize) -> *mut *mut VideoPicture {
    addr_of_mut!((*d).held)
        .cast::<*mut VideoPicture>()
        .add(index)
}

#[no_mangle]
pub unsafe extern "C" fn cc_decode(
    d: *mut Decoder,
    au: *const u8,
    size: usize,
    token: i64,
    out: *mut Frame,
) -> c_int {
    if out.is_null() {
        return -1;
    }
    out.write(Frame::EMPTY);
    if d.is_null()
        || !(*d).stream.is_null()
        || (*d).failed
        || au.is_null()
        || !(5..=MAX_AU).contains(&size)
        || token < 0
    {
        return -1;
    }
    let Some(slot) = (0..MAX_HELD)
        .map(|i| held_at(d, i))
        .find(|&slot| (*slot).is_null())
    else {
        return -1;
    };
    let decoder = (*d).decoder;
    if (*d).needs_reset {
        ResetVideoDecoder(decoder);
    }
    (*d).needs_reset = true;
    let calls = SbmCalls {
        decoder,
        request: RequestVideoStreamBuffer,
        submit: SubmitVideoStreamData,
    };
    if queue_au(calls, null(), 0, au, size, false, token) == 0 {
        let (mut eos, mut idle) = (0, 0);
        for _ in 0..DECODE_STEPS {
            let r = DecodeVideoStream(decoder, eos, 0, 0, 0);
            if !matches!(
                r,
                VDECODE_RESULT_OK
                    | VDECODE_RESULT_CONTINUE
                    | VDECODE_RESULT_KEYFRAME_DECODED
                    | VDECODE_RESULT_FRAME_DECODED
                    | VDECODE_RESULT_NO_BITSTREAM
                    | VDECODE_RESULT_NO_FRAME_BUFFER
            ) {
                // Never reopen/rescale an FBM with live frames.
                (*d).failed = true;
                break;
            }
            let p = RequestPicture(decoder, 0);
            if !p.is_null() {
                if (*p).nPts == token && picture_layout(d, p, out) {
                    slot.write(p);
                    return 0;
                }
                ReturnPicture(decoder, p);
                break;
            }
            if r == VDECODE_RESULT_NO_FRAME_BUFFER {
                break;
            }
            if matches!(
                r,
                VDECODE_RESULT_FRAME_DECODED | VDECODE_RESULT_KEYFRAME_DECODED
            ) {
                // Frame decoded does not mean the display reorder queue is empty.
                eos = 1;
                idle = 0;
            } else if r == VDECODE_RESULT_NO_BITSTREAM {
                idle += 1;
                if idle == SBM_RETRIES {
                    if eos != 0 {
                        break;
                    }
                    eos = 1;
                    idle = 0;
                }
                sleep_ms(5);
            }
        }
    }
    ResetVideoDecoder(decoder);
    (*d).needs_reset = false;
    -1
}

#[no_mangle]
pub unsafe extern "C" fn cc_release(d: *mut Decoder, frame: *mut Frame) {
    if d.is_null() || frame.is_null() || (*frame).picture.is_null() {
        return;
    }
    for i in 0..MAX_HELD {
        let slot = held_at(d, i);
        if (*slot).cast() == (*frame).picture {
            if ReturnPicture((*d).decoder, *slot) != 0 {
                (*d).failed = true;
            }
            slot.write(null_mut());
            frame.write(Frame::EMPTY);
            return;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cc_close(d: *mut Decoder) {
    if d.is_null() {
        return;
    }
    if !(*d).stream.is_null() {
        cc_stream_close(d);
        return;
    }
    for i in 0..MAX_HELD {
        let p = *held_at(d, i);
        if !p.is_null() {
            ReturnPicture((*d).decoder, p);
        }
    }
    DestroyVideoDecoder((*d).decoder);
    free(d.cast());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_planes_at_protected_abi_boundary() {
        unsafe {
            let page = usize::try_from(sysconf(_SC_PAGESIZE as _)).unwrap();
            assert!(page >= size_of::<VideoPicture>());
            let mem = mmap(
                null_mut(),
                2 * page,
                (PROT_READ | PROT_WRITE) as _,
                (MAP_ANONYMOUS | MAP_PRIVATE) as _,
                -1,
                0,
            );
            assert_ne!(mem as usize, usize::MAX);
            let guard = mem.cast::<u8>().add(page);
            assert_eq!(mprotect(guard.cast(), page, PROT_NONE as _), 0);
            let p = guard.sub(size_of::<VideoPicture>()).cast::<VideoPicture>();
            p.write(zeroed());
            (*p).ePixelFormat = PIXEL_FORMAT_NV12 as _;
            (*p).nHeight = 1088;
            (*p).nLineStride = 1920;
            (*p).bIsProgressive = 1;
            let project = std::hint::black_box(picture_planes);
            assert_ne!(project(p).linear_nv12, 0);
            macro_rules! reject {
                ($field:ident, $value:expr) => {{
                    let old = (*p).$field;
                    (*p).$field = $value;
                    assert_eq!(project(p).linear_nv12, 0);
                    (*p).$field = old;
                }};
            }
            reject!(b10BitPicFlag, 1);
            reject!(nLower2BitBufSize, 1);
            reject!(nLower2BitBufOffset, 1);
            reject!(nLower2BitBufStride, 1);
            reject!(bEnableAfbcFlag, 1);
            reject!(nAfbcSize, 1);
            reject!(pData2, mem.cast());
            reject!(pData3, mem.cast());
            assert_ne!(project(p).linear_nv12, 0);
            assert_eq!(munmap(mem, 2 * page), 0);
        }
    }
}
