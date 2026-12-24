//! Synchronous Debian/A733 Cedar encoder. The SDK never owns the input fd.
//! All public types and the SDK/libc calls come from local target headers.

use crate::ffi::{fstatfs64, malloc, StatFs64};
use crate::encode_config::{ENC_UHD, ENC_UHD_PITCH, ENC_UHD_SIZE, ENC_UHD_UV_OFFSET};
use core::ffi::{c_char, c_int};
use core::mem::{offset_of, size_of, zeroed, MaybeUninit};
use core::ptr::{addr_of, copy_nonoverlapping, null_mut};
use std::ffi::CStr;
use std::sync::{Mutex, MutexGuard, OnceLock};

#[allow(unknown_lints)]
#[allow(
    dead_code,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    unnecessary_transmutes
)]
mod abi {
    include!(env!("CC_CEDAR_ENCODER_BINDINGS"));
}
use abi::*;

const _: () = {
    assert!(size_of::<VencBaseConfig>() == 80);
    assert!(offset_of!(VencInputBuffer, pAddrPhyY) == 24);
    assert!(offset_of!(VencInputBuffer, nShareBufFd) == 360);
    assert!(size_of::<user_iommu_param>() == 8);
    assert!(size_of::<cc_encode_profile>() == size_of::<c_int>());
    assert!(CC_ENCODE_H264_BASELINE == 0 && CC_ENCODE_H264_MAIN == 1);
    assert!(CC_ENCODE_H264_HIGH == 2 && CC_ENCODE_HEVC_MAIN == 3);
    assert!(CC_ENCODE_JPEG_BASELINE == 4 && CC_ENCODE_H264_CONSTRAINED_BASELINE == 5);
    assert!(VENC_H264Level4 == 40 && VENC_H265Level4 == 120);
};

const INPUT_ALIGNMENT: u32 = 32;
const MAX_HEADER: usize = 64 * 1024;
const MAX_BITSTREAM: u64 = 16 * 1024 * 1024;
const DMA_BUF_MAGIC: i64 = 0x444d4142;
const VE2: &CStr = c"/dev/cedar_dev_ve2";
pub(crate) const CMA: [(&CStr, &[u8]); 3] = [
    (c"/dev/dma_heap/reserved", b"reserved"),
    (c"/dev/dma_heap/linux,cma", b"linux,cma"),
    (c"/dev/dma_heap/default_cma_region", b"default_cma_region"),
];

// Access this allocation through raw pointers: no exclusive Rust borrow
// survives SDK calls or the caller-supplied H.264 verifier callback.
struct Encoder {
    vendor: *mut VideoEncoder,
    config: cc_encode_config,
    header: *mut u8,
    header_length: usize,
    pps_id: u32,
    have_pps: bool,
    first_frame: bool,
    input_maps: [Option<CachedInput>; 3],
}

fn err(code: u32) -> c_int {
    -(code as c_int)
}

fn experimental(profile: cc_encode_profile) -> bool {
    matches!(
        profile,
        CC_ENCODE_H264_BASELINE | CC_ENCODE_H264_CONSTRAINED_BASELINE | CC_ENCODE_H264_MAIN
    )
}

unsafe fn stat_device(path: &CStr) -> Result<bool, c_int> {
    let mut st = MaybeUninit::<stat64>::uninit();
    if stat64(path.as_ptr(), st.as_mut_ptr()) < 0 {
        return Err(*__errno_location());
    }
    // The host mock initializes st_mode only.
    Ok(addr_of!((*st.as_ptr()).st_mode).read() & S_IFMT == S_IFCHR)
}

unsafe fn device_accessible(path: &CStr) -> bool {
    matches!(stat_device(path), Ok(true))
        && faccessat(
            AT_FDCWD,
            path.as_ptr(),
            (R_OK | W_OK) as c_int,
            AT_EACCESS as c_int,
        ) == 0
}

#[no_mangle]
pub extern "C" fn cc_encode_available(profile: cc_encode_profile) -> c_int {
    if !matches!(
        profile,
        CC_ENCODE_H264_BASELINE
            | CC_ENCODE_H264_CONSTRAINED_BASELINE
            | CC_ENCODE_H264_MAIN
            | CC_ENCODE_H264_HIGH
            | CC_ENCODE_HEVC_MAIN
            | CC_ENCODE_JPEG_BASELINE
    ) || !unsafe { device_accessible(VE2) }
    {
        return 0;
    }
    c_int::from(upload_heap_available(system_upload_enabled(), |path| unsafe {
        device_accessible(path)
    }))
}

fn upload_heap_available(system: bool, accessible: impl Fn(&CStr) -> bool) -> bool {
    (system && accessible(c"/dev/dma_heap/system"))
        || CMA.iter().any(|(path, _)| accessible(path))
}

#[test]
fn encoder_discovery_follows_the_upload_heap_policy() {
    let system_only = |path: &CStr| path == c"/dev/dma_heap/system";
    assert!(upload_heap_available(true, system_only));
    assert!(!upload_heap_available(false, system_only));
    assert!(upload_heap_available(false, |path| path == c"/dev/dma_heap/linux,cma"));
    assert!(!upload_heap_available(true, |_| false));
}

/// `cfg` is null or points to a readable C config.
#[no_mangle]
pub unsafe extern "C" fn cc_encode_validate_config(cfg: *const cc_encode_config) -> c_int {
    if cfg.is_null() {
        return err(EINVAL);
    }
    let view = cc_rs_encode_config_view {
        profile: (*cfg).profile,
        width: (*cfg).width,
        height: (*cfg).height,
        pitch: (*cfg).pitch,
        fps: (*cfg).fps,
        fps_den: (*cfg).fps_den,
        gop: (*cfg).gop,
        bitrate: (*cfg).bitrate,
        level: (*cfg).level,
        qp_min: (*cfg).qp_min,
        qp_max: (*cfg).qp_max,
        qp_init: (*cfg).qp_init,
        hevc_loop_filter_across_slices: (*cfg).hevc_loop_filter_across_slices,
        jpeg_quality: (*cfg).jpeg_quality,
        has_verifier_state: u32::from(
            (*cfg).verify_experimental_h264.is_some() || !(*cfg).verify_opaque.is_null(),
        ),
    };
    cc_rs_encode_validate_config(&view)
}

fn vendor_error(code: c_int) -> c_int {
    match code {
        VENC_RESULT_OK => 0,
        VENC_RESULT_NO_MEMORY => err(ENOMEM),
        VENC_RESULT_NOT_SUPPORT => err(ENOTSUP),
        VENC_RESULT_ILLEGAL_PARAM => err(EINVAL),
        VENC_RESULT_BITSTREAM_IS_FULL => err(ENOSPC),
        _ => err(EIO),
    }
}

unsafe fn set<T>(vendor: *mut VideoEncoder, index: VENC_INDEXTYPE, value: *mut T) -> c_int {
    vendor_error(VideoEncSetParameter(vendor, index, value.cast()))
}

unsafe fn set_config(vendor: *mut VideoEncoder, cfg: cc_encode_config) -> c_int {
    if cfg.profile == CC_ENCODE_JPEG_BASELINE {
        let mut mode: c_int = 0;
        let mut quality = cfg.jpeg_quality as c_int;
        let result = set(vendor, VENC_IndexParamJpegEncMode, &raw mut mode);
        return if result == 0 {
            set(vendor, VENC_IndexParamJpegQuality, &raw mut quality)
        } else {
            result
        };
    }

    let fps = (cfg.fps / cfg.fps_den.max(1)) as c_int;
    let (min, max, init) = if cfg.qp_max == 0 {
        (10, 48, 30)
    } else {
        (
            cfg.qp_min as c_int,
            cfg.qp_max as c_int,
            cfg.qp_init as c_int,
        )
    };
    let qp = VencQPRange {
        nMinqp: min,
        nMaxqp: max,
        nMinPqp: min,
        nMaxPqp: max,
        nQpInit: init,
        bEnMbQpLimit: 1,
    };
    // Inactive fields and unused pointers follow the SDK's C {0} defaults.
    let rc = VencRcParam {
        eRcMode: AW_CBR,
        uStatTime: 1,
        ..zeroed()
    };
    let gop = VencGopParam {
        bUseGopCtrlEn: 1,
        eGopMode: AW_NORMALP,
        ..zeroed()
    };
    if cfg.profile == CC_ENCODE_HEVC_MAIN {
        let mut param = VencH265Param {
            idr_period: cfg.gop as c_int,
            sProfileLevel: VencH265ProfileLevel {
                nProfile: VENC_H265ProfileMain,
                nLevel: if cfg.level == 0 {
                    VENC_H265Level4
                } else {
                    cfg.level
                },
            },
            sQPRange: qp,
            nFramerate: fps,
            nSrcFramerate: fps,
            nBitrate: cfg.bitrate as c_int,
            nIntraPeriod: cfg.gop as c_int,
            nGopSize: 1,
            nQPInit: init,
            sRcParam: rc,
            sGopParam: gop,
        };
        let result = set(vendor, VENC_IndexParamH265Param, &raw mut param);
        if result != 0 {
            return result;
        }
        // validate_hevc() only accepts pps_cb/cr_qp_offset == 0,
        // transform_skip_enabled_flag == 0 and sample_adaptive_offset_enabled_flag
        // == 1. The SDK default writes -4 into both PPS chroma QP offsets, and
        // disabling SAO makes it emit a slice header without the required
        // alignment bit, so ask for the accepted subset explicitly.
        let mut trans = VencH265TranS {
            transform_skip_enabled_flag: 0,
            chroma_qp_offset: 0,
        };
        let result = set(vendor, VENC_IndexParamH265Trans, &raw mut trans);
        if result != 0 {
            return result;
        }
        let mut sao = VencH265SaoS {
            slice_sao_luma_flag: 1,
            slice_sao_chroma_flag: 1,
        };
        return set(vendor, VENC_IndexParamH265Sao, &raw mut sao);
    }

    let experimental = experimental(cfg.profile);
    let baseline = experimental && cfg.profile != CC_ENCODE_H264_MAIN;
    let mut param = VencH264Param {
        sProfileLevel: VencH264ProfileLevel {
            nProfile: if !experimental {
                VENC_H264ProfileHigh
            } else if baseline {
                VENC_H264ProfileBaseline
            } else {
                VENC_H264ProfileMain
            },
            nLevel: if cfg.level == 0 {
                VENC_H264Level4
            } else {
                cfg.level
            },
        },
        bEntropyCodingCABAC: c_int::from(!baseline),
        sQPRange: qp,
        nFramerate: fps,
        nSrcFramerate: fps,
        nBitrate: cfg.bitrate as c_int,
        nMaxKeyInterval: cfg.gop as c_int,
        nCodingMode: VENC_FRAME_CODING,
        sGopParam: gop,
        sRcParam: rc,
    };
    let result = set(vendor, VENC_IndexParamH264Param, &raw mut param);
    if result != 0 || !experimental {
        return result;
    }
    // There is no public 8x8 transform control; valid headers alone do not
    // prove the SDK encoded the native entropy syntax of Main or Baseline.
    let mut constraint: VencH264ConstraintFlag = zeroed();
    constraint.set_constraint_0(u8::from(baseline));
    constraint.set_constraint_1(u8::from(cfg.profile != CC_ENCODE_H264_BASELINE));
    set(
        vendor,
        VENC_IndexParamH264ConstraintFlag,
        &raw mut constraint,
    )
}

unsafe fn annex_b(data: *const u8, len: usize) -> bool {
    len >= 4
        && *data == 0
        && *data.add(1) == 0
        && (*data.add(2) == 1 || (*data.add(2) == 0 && *data.add(3) == 1 && len >= 5))
}

unsafe fn read_headers(enc: *mut Encoder) -> c_int {
    let profile = (*enc).config.profile;
    let index = if profile == CC_ENCODE_HEVC_MAIN {
        VENC_IndexParamH265Header
    } else {
        VENC_IndexParamH264SPSPPS
    };
    let mut header: VencHeaderData = zeroed();
    let result = vendor_error(VideoEncGetParameter(
        (*enc).vendor,
        index,
        (&raw mut header).cast(),
    ));
    if result != 0 {
        return result;
    }
    let len = header.nLength as usize;
    if header.pBuffer.is_null() || len > MAX_HEADER || !annex_b(header.pBuffer, len) {
        return err(EPROTO);
    }
    if experimental(profile) {
        let mut pps = 0;
        let result = cc_encode_validate_video_headers(
            addr_of!((*enc).config),
            header.pBuffer,
            len,
            &mut pps,
        );
        if result != 0 {
            return result;
        }
        // First full AU still has to pass syntax and strict decoding.
    }
    let copy = malloc(len).cast::<u8>();
    if copy.is_null() {
        return err(ENOMEM);
    }
    copy_nonoverlapping(header.pBuffer, copy, len);
    (*enc).header = copy;
    (*enc).header_length = len;
    0
}

unsafe fn destroy_vendor(enc: *mut Encoder) {
    let vendor = (*enc).vendor;
    if !vendor.is_null() {
        release_cached_inputs(enc, vendor);
        VideoEncDestroy(vendor);
        (*enc).vendor = null_mut();
    }
}

/// `handle` must be null or an owned open handle, with calls serialized.
#[no_mangle]
pub unsafe extern "C" fn cc_encode_close(handle: *mut cc_encoder) {
    let enc = handle.cast::<Encoder>();
    if !enc.is_null() {
        destroy_vendor(enc);
        free((*enc).header.cast());
        free(enc.cast());
    }
}

unsafe fn init(enc: *mut Encoder, ops: *mut ScMemOpsS) -> c_int {
    let cfg = (*enc).config;
    let codec = match cfg.profile {
        CC_ENCODE_HEVC_MAIN => VENC_CODEC_H265,
        CC_ENCODE_JPEG_BASELINE => VENC_CODEC_JPEG,
        _ => VENC_CODEC_H264, // public H264 selector routes by VE version
    };
    let vendor = VideoEncCreate(codec);
    (*enc).vendor = vendor;
    if vendor.is_null() {
        return err(ENODEV);
    }
    let result = set_config(vendor, cfg);
    if result != 0 {
        return result;
    }
    if cfg.profile == CC_ENCODE_H264_HIGH && (cfg.width, cfg.height) == ENC_UHD {
        let mut vbv_bytes: c_int = 2 * 1024 * 1024;
        let result = set(vendor, VENC_IndexParamSetVbvSize, &raw mut vbv_bytes);
        if result != 0 {
            return result;
        }
    }
    let mut base = VencBaseConfig {
        nInputWidth: cfg.width,
        nInputHeight: cfg.height,
        nDstWidth: cfg.width,
        nDstHeight: cfg.height,
        nStride: cfg.pitch,
        eInputFormat: VENC_PIXEL_YUV420SP,
        memops: ops,
        ..zeroed()
    };
    let result = vendor_error(VideoEncInit(vendor, &raw mut base));
    if result != 0 {
        return result;
    }
    // The SDK subtracts this address base from the already mapped IOVA.
    if !matches!((*ops).get_ve_addr_offset, Some(offset) if offset() == 0) {
        return err(ENOTSUP);
    }
    if codec == VENC_CODEC_JPEG {
        0
    } else {
        read_headers(enc)
    }
}

/// `out` is a writable handle slot or null; `cfg` follows the C config contract.
#[no_mangle]
pub unsafe extern "C" fn cc_encode_open(
    out: *mut *mut cc_encoder,
    cfg: *const cc_encode_config,
) -> c_int {
    if out.is_null() {
        return err(EINVAL);
    }
    out.write(null_mut());
    let result = cc_encode_validate_config(cfg);
    if result != 0 {
        return result;
    }
    // No V4L2 handover, bind, or fallback to another VE.
    match stat_device(VE2) {
        Ok(true) => (),
        Ok(false) => return err(ENODEV),
        Err(e) if e == ENOENT as c_int => return err(ENODEV),
        Err(e) => return -e,
    }
    let ops = MemAdapterGetOpsS();
    if ops.is_null() || (*ops).get_ve_addr_offset.is_none() {
        return err(ENOTSUP);
    }
    let enc = malloc(size_of::<Encoder>()).cast::<Encoder>();
    if enc.is_null() {
        return err(ENOMEM);
    }
    enc.write(Encoder {
        config: cfg.read(),
        vendor: null_mut(),
        header: null_mut(),
        header_length: 0,
        pps_id: 0,
        have_pps: false,
        first_frame: true,
        input_maps: [const { None }; 3],
    });
    let result = init(enc, ops);
    if result != 0 {
        cc_encode_close(enc.cast());
    } else {
        out.write(enc.cast());
    }
    result
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InputExporter {
    Contiguous,
    System,
    Other,
}

unsafe fn input_exporter(fd: c_int) -> InputExporter {
    // The vendor ioctl exposes only the first sg_dma_address, not the
    // segment length/count. fdinfo identifies the CMA exporters and the
    // system heap; unlisted exporters require the VE2 IOMMU path.
    let mut path = [0 as c_char; 64];
    snprintf(
        path.as_mut_ptr(),
        path.len() as _,
        c"/proc/self/fdinfo/%d".as_ptr(),
        fd,
    );
    let fp = fopen64(path.as_ptr(), c"re".as_ptr());
    if fp.is_null() {
        return InputExporter::Other;
    }
    let mut line = [0 as c_char; 128];
    let mut exporter = InputExporter::Other;
    while !fgets(line.as_mut_ptr(), line.len() as c_int, fp).is_null() {
        let bytes = CStr::from_ptr(line.as_ptr()).to_bytes();
        if let Some(value) = bytes.strip_prefix(b"exp_name:\t") {
            if let Some(end) = value.iter().position(|&b| b == b'\n') {
                let name = &value[..end];
                exporter = if name == b"system" {
                    InputExporter::System
                } else if CMA.iter().any(|(_, known)| *known == name) {
                    InputExporter::Contiguous
                } else {
                    InputExporter::Other
                };
            }
            break;
        }
    }
    fclose(fp);
    exporter
}

fn iommu_dma_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        std::path::Path::new("/sys/bus/platform/devices/1c10000.ve2/iommu_group")
            .symlink_metadata()
            .is_ok()
    })
}

pub(crate) fn iommu_dmabuf_import_enabled() -> bool {
    !std::env::var_os("LIBVA_CEDARC_ENC_SYSTEM_DMABUF")
        .is_some_and(|value| value == "0")
        && iommu_dma_available()
}

pub(crate) unsafe fn input_exporter_supported(fd: c_int) -> bool {
    match unsafe { input_exporter(fd) } {
        InputExporter::Contiguous => return true,
        InputExporter::System => return iommu_dmabuf_import_enabled(),
        InputExporter::Other => {}
    }
    if iommu_dmabuf_import_enabled() {
        static WARNING: OnceLock<()> = OnceLock::new();
        WARNING.get_or_init(|| {
            log!(
                "cedarc: importing an unlisted DMA-BUF exporter through the VE2 IOMMU path"
            );
        });
        return true;
    }
    false
}

pub(crate) fn system_upload_enabled() -> bool {
    !std::env::var_os("LIBVA_CEDARC_ENC_CMA").is_some_and(|value| value == "1")
        && iommu_dmabuf_import_enabled()
}

struct InputFd(c_int);

impl Drop for InputFd {
    fn drop(&mut self) {
        unsafe { close(self.0) };
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct InputIdentity {
    dev: u64,
    ino: u64,
    size: u64,
}

unsafe fn input_identity(fd: c_int) -> Option<InputIdentity> {
    let mut st = MaybeUninit::<stat64>::uninit();
    if fstat64(fd, st.as_mut_ptr()) != 0 {
        return None;
    }
    let st = st.as_ptr();
    let size = addr_of!((*st).st_size).read();
    let ino = addr_of!((*st).st_ino).read() as u64;
    (size > 0 && ino != 0).then(|| InputIdentity {
        dev: addr_of!((*st).st_dev).read() as u64,
        ino,
        size: size as u64,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct InputKey {
    identity: InputIdentity,
    width: u32,
    height: u32,
    pitch: u32,
    y_offset: u32,
    uv_offset: u32,
}

struct InputMapping {
    // FREE uses the fd number and the IOVA returned by the original GET.
    _fd: InputFd,
    param: user_iommu_param,
}

struct CachedInput {
    key: InputKey,
    source_fd: c_int,
    mapping: InputMapping,
}

static UPLOAD_IO: Mutex<()> = Mutex::new(());

pub(crate) fn lock_upload_iova_io() -> MutexGuard<'static, ()> {
    UPLOAD_IO.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(crate) fn upload_iova_io_available() -> bool {
    UPLOAD_IO.try_lock().is_ok()
}

unsafe fn release_mapping(vendor: *mut VideoEncoder, mut mapping: InputMapping) {
    let _io = lock_upload_iova_io();
    VideoEncoderFreeVeIommuAddr(vendor, &raw mut mapping.param);
}

unsafe fn release_cached_inputs(enc: *mut Encoder, vendor: *mut VideoEncoder) {
    for i in 0..3 {
        if let Some(entry) = (*enc).input_maps[i].take() {
            release_mapping(vendor, entry.mapping);
        }
    }
}

#[cfg(any(feature = "driver", feature = "encode-test-hooks"))]
pub(crate) unsafe fn retire_surface_input(handle: *mut cc_encoder, source_fd: c_int) {
    let enc = handle.cast::<Encoder>();
    if enc.is_null() || source_fd < 0 || (*enc).vendor.is_null()
        || (&(*enc).input_maps).iter().all(Option::is_none)
    {
        return;
    }
    let identity = input_identity(source_fd);
    for i in 0..3 {
        if (*enc).input_maps[i].as_ref().is_some_and(|entry|
            entry.source_fd == source_fd || identity == Some(entry.key.identity))
        {
            let entry = (*enc).input_maps[i].take().unwrap();
            release_mapping((*enc).vendor, entry.mapping);
        }
    }
}

unsafe fn hold_input(
    cfg: *const cc_encode_config,
    input: *const cc_encode_input,
) -> Result<(InputFd, u64), c_int> {
    if input.is_null() || (*input).fd < 0 {
        return Err(err(EINVAL));
    }
    let view = cc_rs_encode_layout_view {
        width: (*cfg).width,
        height: (*cfg).height,
        pitch: (*cfg).pitch,
        input_width: (*input).width,
        input_height: (*input).height,
        input_pitch: (*input).pitch,
        size: (*input).size,
        y_offset: (*input).y_offset,
        uv_offset: (*input).uv_offset,
    };
    let mut end = 0;
    let result = cc_rs_encode_input_layout(&view, &mut end);
    if result != 0 {
        return Err(result);
    }
    let fd = loop {
        let fd = fcntl64((*input).fd, F_DUPFD_CLOEXEC as c_int, 0 as c_int);
        if fd >= 0 {
            break InputFd(fd);
        }
        let errno = *__errno_location();
        if errno != EINTR as c_int {
            return Err(-errno);
        }
    };
    let mut fs = MaybeUninit::<StatFs64>::uninit();
    if fstatfs64(fd.0, fs.as_mut_ptr()) < 0
        || addr_of!((*fs.as_ptr()).f_type).read() != DMA_BUF_MAGIC
        || !input_exporter_supported(fd.0)
        || cc_rs_encode_input_size(lseek64(fd.0, 0, SEEK_END as c_int), (*input).size) != 0
    {
        return Err(err(ENOTSUP));
    }
    Ok((fd, end))
}

/// The input and config borrow valid C records for this call; no input is mapped.
#[no_mangle]
pub unsafe extern "C" fn cc_encode_validate_input(
    cfg: *const cc_encode_config,
    input: *const cc_encode_input,
) -> c_int {
    let result = cc_encode_validate_config(cfg);
    if result != 0 {
        return result;
    }
    match hold_input(cfg, input) {
        Ok(_) => 0,
        Err(e) => e,
    }
}

unsafe fn check_input_ready(fd: c_int) -> c_int {
    // Check submitted implicit writers; the SDK does not add a fence.
    let mut pfd = pollfd {
        fd,
        events: POLLIN as i16,
        revents: 0,
    };
    let ready = loop {
        let n = poll(&mut pfd, 1, 0);
        if n >= 0 || *__errno_location() != EINTR as c_int {
            break n;
        }
    };
    let events = pfd.revents as u16 as u32;
    if ready == 1 && events & POLLIN != 0 && events & (POLLERR | POLLHUP | POLLNVAL) == 0 {
        0
    } else if ready == 0 {
        err(EAGAIN)
    } else {
        err(EIO)
    }
}

/// A nonnull `packet` must be writable with null or malloc-owned `data`.
#[no_mangle]
pub unsafe extern "C" fn cc_encode_packet_free(packet: *mut cc_encode_packet) {
    if !packet.is_null() {
        free((*packet).data.cast());
        packet.write(cc_encode_packet {
            data: null_mut(),
            size: 0,
            pts: 0,
            key_frame: false,
        });
    }
}

unsafe fn copy_packet(
    enc: *mut Encoder,
    out: *const VencOutputBuffer,
    input: *const cc_encode_input,
    packet: *mut cc_encode_packet,
) -> c_int {
    let spans = [(*out).pData0, (*out).pData1, (*out).pData2];
    let sizes = [(*out).nSize0, (*out).nSize1, (*out).nSize2];
    let payload = sizes.into_iter().map(u64::from).sum::<u64>();
    let jpeg = (*enc).config.profile == CC_ENCODE_JPEG_BASELINE;
    let key = jpeg || (*out).nFlag & VENC_BUFFERFLAG_KEYFRAME != 0;
    let prefix = if !jpeg && key {
        (*enc).header_length
    } else {
        0
    };
    if payload == 0
        || payload > MAX_BITSTREAM
        || (*out).nExSize0 != 0
        || (*out).nExSize1 != 0
        || (!jpeg && (*out).nPts != (*input).pts)
        || (((*enc).first_frame || (*input).force_key || (*enc).config.gop == 1) && !key)
        || spans
            .iter()
            .zip(sizes)
            .any(|(p, size)| size != 0 && p.is_null())
    {
        return err(EPROTO);
    }
    let payload = payload as usize;
    let data = malloc(prefix + payload).cast::<u8>();
    if data.is_null() {
        return err(ENOMEM);
    }
    let mut p = data.add(prefix);
    for (span, size) in spans.into_iter().zip(sizes) {
        if size != 0 {
            copy_nonoverlapping(span, p, size as usize);
            p = p.add(size as usize);
        }
    }
    let valid = if jpeg {
        payload >= 4
            && *data == 0xff
            && *data.add(1) == 0xd8
            && *p.sub(2) == 0xff
            && *p.sub(1) == 0xd9
    } else {
        annex_b(data.add(prefix), payload)
    };
    if !valid {
        free(data.cast());
        return err(EPROTO);
    }
    if prefix != 0 {
        copy_nonoverlapping((*enc).header, data, prefix);
    }
    let candidate = cc_encode_packet {
        data,
        size: prefix + payload,
        pts: (*input).pts,
        key_frame: key,
    };
    if experimental((*enc).config.profile) {
        let mut pps_id = 0;
        let result = cc_encode_validate_video_packet(
            addr_of!((*enc).config),
            &candidate,
            key,
            (*enc).have_pps,
            (*enc).pps_id,
            &mut pps_id,
        );
        if result != 0 {
            free(data.cast());
            return result;
        }
        // A verifier is optional for internal diagnostics. Standard clients
        // use the structural packet checks above without registering a hook.
        let result = match (*enc).config.verify_experimental_h264 {
            Some(verify) => verify((*enc).config.verify_opaque, data, candidate.size, key),
            None => 0,
        };
        if result != 0 {
            free(data.cast());
            return if result < 0 { result } else { err(EPROTO) };
        }
        (*enc).pps_id = pps_id;
        (*enc).have_pps = true;
    }
    packet.write(candidate);
    0
}

unsafe fn stop_pending(enc: *mut Encoder, vendor: *mut VideoEncoder, mapping: InputMapping) {
    // No matching return: stop the queue with both the mapping and fd alive.
    // UnInit leaves the VE interface alive for the explicit unmap.
    VideoEncUnInit(vendor);
    release_mapping(vendor, mapping);
    destroy_vendor(enc);
}

/// The caller serializes use of the handle, supplies a valid input and empty
/// packet, and meets the DMA ownership/fence contract of `cedar_encode.h`.
#[no_mangle]
pub unsafe extern "C" fn cc_encode_submit(
    handle: *mut cc_encoder,
    input: *const cc_encode_input,
    packet: *mut cc_encode_packet,
) -> c_int {
    let enc = handle.cast::<Encoder>();
    if enc.is_null() || input.is_null() || packet.is_null() || !(*packet).data.is_null() {
        return err(EINVAL);
    }
    let vendor = (*enc).vendor;
    if vendor.is_null() {
        return err(EIO);
    }
    let (fd, end) = match hold_input(addr_of!((*enc).config), input) {
        Ok(held) => held,
        Err(e) => return e,
    };
    submit_held(enc, vendor, input, packet, fd, end, false)
}

#[cfg(any(feature = "driver", feature = "encode-test-hooks"))]
pub(crate) struct PreparedInput {
    input: cc_encode_input,
    fd: InputFd,
    end: u64,
    geometry: (u32, u32, u32),
}

#[cfg(any(feature = "driver", feature = "encode-test-hooks"))]
pub(crate) unsafe fn prepare_owned_uhd(
    cfg: *const cc_encode_config,
    input: *const cc_encode_input,
) -> Result<PreparedInput, c_int> {
    let result = cc_encode_validate_config(cfg);
    if result != 0 {
        return Err(result);
    }
    let geometry = ((*cfg).width, (*cfg).height, (*cfg).pitch);
    if input.is_null() || (*cfg).profile != CC_ENCODE_H264_HIGH
        || geometry != (ENC_UHD.0, ENC_UHD.1, ENC_UHD_PITCH)
    {
        return Err(err(EINVAL));
    }
    let input = input.read();
    let (fd, end) = hold_input(cfg, &input)?;
    Ok(PreparedInput { input, fd, end, geometry })
}

#[cfg(any(feature = "driver", feature = "encode-test-hooks"))]
pub(crate) unsafe fn submit_owned_uhd(
    handle: *mut cc_encoder,
    prepared: PreparedInput,
    packet: *mut cc_encode_packet,
) -> c_int {
    let enc = handle.cast::<Encoder>();
    if enc.is_null() || packet.is_null() || !(*packet).data.is_null() {
        return err(EINVAL);
    }
    let vendor = (*enc).vendor;
    if vendor.is_null() {
        return err(EIO);
    }
    let cfg = addr_of!((*enc).config);
    if (*cfg).profile != CC_ENCODE_H264_HIGH
        || ((*cfg).width, (*cfg).height, (*cfg).pitch) != prepared.geometry
    {
        return err(EINVAL);
    }
    let PreparedInput { input, fd, end, .. } = prepared;
    submit_held(enc, vendor, &input, packet, fd, end, true)
}

#[cfg(any(feature = "driver", feature = "encode-test-hooks"))]
pub(crate) unsafe fn prepare_input(
    cfg: *const cc_encode_config,
    input: *const cc_encode_input,
) -> Result<PreparedInput, c_int> {
    let result = cc_encode_validate_config(cfg);
    if result != 0 {
        return Err(result);
    }
    if input.is_null() {
        return Err(err(EINVAL));
    }
    let input = input.read();
    let (fd, end) = hold_input(cfg, &input)?;
    Ok(PreparedInput { input, fd, end, geometry: ((*cfg).width, (*cfg).height, (*cfg).pitch) })
}

#[cfg(any(feature = "driver", feature = "encode-test-hooks"))]
pub(crate) unsafe fn submit_prepared_input(
    handle: *mut cc_encoder,
    prepared: PreparedInput,
    packet: *mut cc_encode_packet,
    cache_input: bool,
) -> c_int {
    let enc = handle.cast::<Encoder>();
    if enc.is_null() || packet.is_null() || !(*packet).data.is_null() {
        return err(EINVAL);
    }
    if ((*enc).config.width, (*enc).config.height, (*enc).config.pitch) != prepared.geometry {
        return err(EINVAL);
    }
    let vendor = (*enc).vendor;
    if vendor.is_null() {
        return err(EIO);
    }
    let PreparedInput { input, fd, end, .. } = prepared;
    submit_held(enc, vendor, &input, packet, fd, end, cache_input)
}

#[cfg(feature = "encode-test-hooks")]
#[no_mangle]
pub unsafe extern "C" fn cc_test_prepare_submit_owned(
    handle: *mut cc_encoder,
    cfg: *const cc_encode_config,
    input: *const cc_encode_input,
    packet: *mut cc_encode_packet,
) -> c_int {
    match prepare_input(cfg, input) {
        Ok(prepared) => submit_prepared_input(handle, prepared, packet, true),
        Err(e) => e,
    }
}

#[cfg(feature = "encode-test-hooks")]
#[no_mangle]
pub unsafe extern "C" fn cc_test_prepare_submit_input(
    handle: *mut cc_encoder,
    cfg: *const cc_encode_config,
    input: *const cc_encode_input,
    packet: *mut cc_encode_packet,
    cache_input: bool,
) -> c_int {
    match prepare_input(cfg, input) {
        Ok(prepared) => submit_prepared_input(handle, prepared, packet, cache_input),
        Err(e) => e,
    }
}

#[cfg(feature = "encode-test-hooks")]
#[no_mangle]
pub unsafe extern "C" fn cc_test_submit_owned_uhd(
    handle: *mut cc_encoder,
    input: *const cc_encode_input,
    packet: *mut cc_encode_packet,
) -> c_int {
    if handle.is_null() {
        return err(EINVAL);
    }
    let enc = handle.cast::<Encoder>();
    match prepare_owned_uhd(addr_of!((*enc).config), input) {
        Ok(prepared) => submit_owned_uhd(handle, prepared, packet),
        Err(e) => e,
    }
}

#[cfg(feature = "encode-test-hooks")]
#[no_mangle]
pub unsafe extern "C" fn cc_test_submit_owned(
    handle: *mut cc_encoder,
    input: *const cc_encode_input,
    packet: *mut cc_encode_packet,
) -> c_int {
    if handle.is_null() {
        return err(EINVAL);
    }
    let enc = handle.cast::<Encoder>();
    match prepare_input(addr_of!((*enc).config), input) {
        Ok(prepared) => submit_prepared_input(handle, prepared, packet, true),
        Err(e) => e,
    }
}

#[cfg(feature = "encode-test-hooks")]
#[no_mangle]
pub unsafe extern "C" fn cc_test_retire_surface_input(handle: *mut cc_encoder, fd: c_int) {
    retire_surface_input(handle, fd);
}

// The caller supplies the fd and range checked by hold_input for this description.
unsafe fn submit_held(
    enc: *mut Encoder,
    vendor: *mut VideoEncoder,
    input: *const cc_encode_input,
    packet: *mut cc_encode_packet,
    fd: InputFd,
    end: u64,
    cache_input: bool,
) -> c_int {
    let result = check_input_ready(fd.0);
    if result != 0 {
        return result;
    }
    // Only stable VA inputs retire their mappings on surface destruction.
    let geometry = ((*input).width, (*input).height);
    let cache_profile = match (*enc).config.profile {
        CC_ENCODE_H264_HIGH => true,
        CC_ENCODE_HEVC_MAIN => geometry == (1920, 1080),
        CC_ENCODE_JPEG_BASELINE => geometry == ENC_UHD
            && ((*input).pitch, (*input).size, (*input).y_offset, (*input).uv_offset)
                == (ENC_UHD_PITCH, ENC_UHD_SIZE, 0, ENC_UHD_UV_OFFSET),
        _ => false,
    };
    let key = if cache_input && cache_profile {
        input_identity(fd.0).filter(|id| id.size == u64::from((*input).size)).map(|identity| InputKey {
            identity,
            width: (*input).width,
            height: (*input).height,
            pitch: (*input).pitch,
            y_offset: (*input).y_offset,
            uv_offset: (*input).uv_offset,
        })
    } else {
        None
    };
    let mut destination = None;
    let mut cached = None;
    if let Some(key) = key {
        let hit = (&(*enc).input_maps).iter().position(|entry|
            entry.as_ref().is_some_and(|entry| entry.key == key));
        if let Some(i) = hit {
            // Keep the original GET fd. This call's duplicate has already
            // proved identity, layout, exporter and the implicit fence.
            cached = (*enc).input_maps[i].take().map(|entry| entry.mapping);
            destination = Some((i, key));
        } else {
            let i = (&(*enc).input_maps).iter().position(Option::is_none).unwrap_or(0);
            if let Some(old) = (*enc).input_maps[i].take() {
                release_mapping(vendor, old.mapping);
            }
            destination = Some((i, key));
        }
    } else {
        release_cached_inputs(enc, vendor);
    }
    let mapping = match cached {
        Some(mapping) => {
            drop(fd);
            mapping
        }
        None => {
            let mut param = user_iommu_param { fd: fd.0, iommu_addr: 0 };
            VideoEncoderGetVeIommuAddr(vendor, &raw mut param);
            InputMapping { _fd: fd, param }
        }
    };
    // The wrapper discards the ioctl status. Zero is not a valid IOVA.
    let addr = mapping.param.iommu_addr;
    if addr == 0 || addr % INPUT_ALIGNMENT != 0 || u64::from(addr) + end - 1 > u64::from(u32::MAX) {
        release_mapping(vendor, mapping);
        return err(ENOTSUP);
    }
    if (*input).force_key && (*enc).config.profile != CC_ENCODE_JPEG_BASELINE {
        let mut force: c_int = 1;
        let result = set(vendor, VENC_IndexParamForceKeyFrame, &raw mut force);
        if result != 0 {
            release_mapping(vendor, mapping);
            return result;
        }
    }
    let mut frame = VencInputBuffer {
        nID: 1,
        nPts: (*input).pts,
        pAddrPhyY: (addr + (*input).y_offset) as usize as *mut u8,
        pAddrPhyC: (addr + (*input).uv_offset) as usize as *mut u8,
        nWidth: (*input).width as c_int,
        nHeight: (*input).height as c_int,
        // The SDK must not map or unmap this input on its own.
        nShareBufFd: -1,
        ..zeroed()
    };
    let expected = (frame.nID, frame.nPts, frame.pAddrPhyY, frame.pAddrPhyC);
    let result = vendor_error(AddOneInputBuffer(vendor, &raw mut frame));
    if result != 0 {
        stop_pending(enc, vendor, mapping);
        return result;
    }
    let encoded = VideoEncodeOneFrame(vendor);
    let mut used = VencInputBuffer {
        nShareBufFd: -1,
        ..zeroed()
    };
    if AlreadyUsedInputBuffer(vendor, &raw mut used) != 0
        || if destination.is_some() {
            (used.nID, used.nPts, used.pAddrPhyY, used.pAddrPhyC) != expected || used.nShareBufFd != -1
        } else {
            used.nID != frame.nID || used.nPts != frame.nPts
        }
    {
        stop_pending(enc, vendor, mapping);
        return err(EIO);
    }
    // Input ownership ends at the matching acknowledgement, not bitstream retrieval.
    if let Some((i, key)) = destination {
        (*enc).input_maps[i] = Some(CachedInput { key, source_fd: (*input).fd, mapping });
    } else {
        release_mapping(vendor, mapping);
    }

    let mut result = vendor_error(encoded);
    if result == 0 {
        if ValidBitstreamFrameNum(vendor) == 1 {
            let mut out: VencOutputBuffer = zeroed();
            result = vendor_error(GetOneBitstreamFrame(vendor, &raw mut out));
            if result == 0 {
                result = copy_packet(enc, &raw const out, input, packet);
                if FreeOneBitStreamFrame(vendor, &raw mut out) != 0 {
                    result = err(EIO);
                }
            }
        } else {
            result = err(EPROTO);
        }
    }
    if result != 0 {
        cc_encode_packet_free(packet);
        destroy_vendor(enc);
        return result;
    }
    (*enc).first_frame = false;
    0
}
