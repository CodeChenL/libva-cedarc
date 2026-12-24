//! VA encode frontend decisions on frontend-owned state and coded bytes.
//! The C driver still owns VA contexts, buffers, surfaces and their lifetimes.

use crate::va_abi::{
    cc_encode_packet, cc_va_enc_coded as Coded, VACodedBufferSegment,
    VA_CODED_BUF_STATUS_SLICE_OVERFLOW_MASK,
};
use std::ffi::{c_int, c_void};
use std::{ptr, slice};

#[path = "va_encoder.rs"]
mod va_encoder;

const INVALID_SURFACE: c_int = 0x06;
const INVALID_BUFFER: c_int = 0x07;
const ATTR_NOT_SUPPORTED: c_int = 0x0a;
const SURFACE_BUSY: c_int = 0x10;
const INVALID_PARAMETER: c_int = 0x12;
const ENCODING_ERROR: c_int = 0x18;
const NOT_ENOUGH_BUFFER: c_int = 0x25;
const INVALID_ID: u32 = u32::MAX;

#[derive(PartialEq, Eq)]
struct VideoRef {
    id: u32,
    flags: u32,
    frame_idx: u32,
    poc: i32,
    bottom_poc: i32,
}

impl VideoRef {
    fn unused(&self) -> bool {
        self.id == INVALID_ID && self.flags == 1
    }
}

struct Video {
    width: u32,
    height: u32,
    seq_width: u32,
    seq_height: u32,
    chroma: u32,
    intra_period: u32,
    idr_period: u32,
    ip_period: u32,
    bitrate: u32,
    level: u32,
    pps_id: u32,
    slice_pps_id: u32,
    slice_address: u32,
    slice_count: u32,
    slice_type: u32,
    idr: u32,
    reference: u32,
    pic_qp: u32,
    coded_buf: u32,
    current: VideoRef,
}

impl Video {
    fn single_slice(&self, width_in_blocks: u32, height_in_blocks: u32) -> bool {
        self.slice_address == 0
            && width_in_blocks.checked_mul(height_in_blocks) == Some(self.slice_count)
            && self.pps_id == self.slice_pps_id
    }

    fn supports_gop(&self) -> bool {
        self.intra_period != 0 && self.idr_period == self.intra_period && self.ip_period == 1
    }

    fn apply(&self, out: &mut VideoResult) {
        out.key = self.idr;
        out.recon = self.current.id;
        out.coded_buf = self.coded_buf;
        out.gop = self.idr_period;
        out.bitrate = self.bitrate;
        out.level = self.level;
    }
}

struct H264Request {
    common: Video,
    profile: u32,
    fps: u32,
    sps_id: u32,
    pps_sps_id: u32,
    max_refs: u32,
    frame_mbs_only: u32,
    poc_type: u32,
    cropping: u32,
    crop_left: u32,
    crop_right: u32,
    crop_top: u32,
    crop_bottom: u32,
    vui: u32,
    aspect_present: u32,
    aspect_idc: u32,
    sar_width: u32,
    sar_height: u32,
    timing_present: u32,
    num_units_in_tick: u32,
    time_scale: u32,
    frame_num: u32,
    macroblock_info: u32,
    cabac: u32,
    transform_8x8: u32,
    seq_options: [u32; 4],
    pic_options: [u32; 11],
    slice_options: [u32; 11],
    refs: [VideoRef; 16],
    l0: [VideoRef; 32],
    l1: [VideoRef; 32],
}

struct HevcRequest {
    common: Video,
    profile_idc: u32,
    amp: u32,
    sao: u32,
    min_cb_log2_minus3: u32,
    cb_log2_delta: u32,
    min_tb_log2_minus2: u32,
    tb_log2_delta: u32,
    transform_depth_inter: u32,
    transform_depth_intra: u32,
    coding_type: u32,
    nal_type: u32,
    collocated_idx: u32,
    cu_qp_delta: u32,
    loop_filter_across_slices: u32,
    hierarchical_level_plus1: u32,
    merge_candidates: u32,
    last_slice: u32,
    sao_luma: u32,
    sao_chroma: u32,
    seq_options: [u32; 12],
    pic_options: [u32; 24],
    slice_options: [u32; 17],
    refs: [VideoRef; 15],
    l0: [VideoRef; 15],
    l1: [VideoRef; 15],
}

#[derive(Default)]
struct VideoResult {
    width: u32,
    height: u32,
    recon: u32,
    reference: u32,
    coded_buf: u32,
    gop: u32,
    bitrate: u32,
    level: u32,
    key: u32,
}

fn any_option(options: &[u32]) -> bool {
    options.iter().any(|&value| value != 0)
}

// project_hevc() option slots this encoder fixes at one.
const SEQ_STRONG_INTRA_SMOOTHING: usize = 6;
const SEQ_SPS_TEMPORAL_MVP: usize = 11;
const PIC_DIFF_CU_QP_DELTA_DEPTH: usize = 4;
const SLICE_TEMPORAL_MVP: usize = 9;

fn hevc_seq_options_supported(options: &[u32]) -> bool {
    options.iter().enumerate().all(|(index, &value)| {
        if index == SEQ_STRONG_INTRA_SMOOTHING {
            value <= 1
        } else if index == SEQ_SPS_TEMPORAL_MVP {
            value == 1
        } else {
            value == 0
        }
    })
}

fn hevc_pic_options_supported(options: &[u32]) -> bool {
    options.iter().enumerate().all(|(index, &value)| {
        if index == PIC_DIFF_CU_QP_DELTA_DEPTH {
            matches!(value, 1 | 2)
        } else {
            value == 0
        }
    })
}

fn hevc_slice_options_supported(options: &[u32]) -> bool {
    options.iter().enumerate().all(|(index, &value)| {
        if index == SLICE_TEMPORAL_MVP {
            value <= 1
        } else {
            value == 0
        }
    })
}

fn video_ref_lists(
    idr: bool,
    ref_flag: u32,
    refs: &[VideoRef],
    l0: &[VideoRef],
    l1: &[VideoRef],
    out: &mut VideoResult,
) -> bool {
    if !idr {
        if refs[0].flags != ref_flag || refs[0] != l0[0] {
            return false;
        }
        out.reference = refs[0].id;
    }
    let start = usize::from(!idr);
    refs[start..].iter().all(VideoRef::unused)
        && l0[start..].iter().all(VideoRef::unused)
        && l1.iter().all(VideoRef::unused)
}

fn validate_h264(r: &H264Request, out: &mut VideoResult) -> c_int {
    let v = &r.common;
    let idr = v.idr != 0;
    let sw = v.width.div_ceil(16);
    let sh = v.height.div_ceil(16);
    if v.seq_width != sw
        || v.seq_height != sh
        || !v.single_slice(sw, sh)
        || r.sps_id != r.pps_sps_id
    {
        return INVALID_PARAMETER;
    }
    if v.slice_type > 9
        || v.slice_type % 5 != if idr { 2 } else { 0 }
        || v.chroma != 1
        || r.frame_mbs_only == 0
        || any_option(&r.seq_options)
        || matches!(r.poc_type, 1 | 3)
        || r.sps_id != 0
        || v.pps_id != 0
        || r.max_refs > 1
        || !v.supports_gop()
    {
        return ATTR_NOT_SUPPORTED;
    }

    let w = sw.wrapping_mul(16);
    let h = sh.wrapping_mul(16);
    if r.cropping != 0 {
        if r.crop_left != 0 || r.crop_top != 0 || r.crop_right >= 8 || r.crop_bottom >= 8 {
            return ATTR_NOT_SUPPORTED;
        }
        let cropped_width = w.wrapping_sub(r.crop_right * 2);
        let cropped_height = h.wrapping_sub(r.crop_bottom * 2);
        if (v.width != w && v.width != cropped_width)
            || (v.height != h && v.height != cropped_height)
        {
            return ATTR_NOT_SUPPORTED;
        }
        out.width = cropped_width;
        out.height = cropped_height;
    } else if v.width != w || v.height != h {
        return ATTR_NOT_SUPPORTED;
    }
    if r.vui != 0 {
        if r.aspect_present != 0
            && r.aspect_idc != 1
            && !(r.aspect_idc == 255 && r.sar_width != 0 && r.sar_width == r.sar_height)
        {
            return ATTR_NOT_SUPPORTED;
        }
        if r.timing_present != 0 {
            let ticks = 2 * u64::from(r.num_units_in_tick);
            let scale = u64::from(r.time_scale);
            if ticks == 0 || scale % ticks != 0 || scale / ticks != u64::from(r.fps) {
                return ATTR_NOT_SUPPORTED;
            }
        }
    }

    let (cabac, transform8) = match r.profile {
        2 => (1, 1),    // High
        1 => (1, 0),    // Main
        0 | 5 => (0, 0), // Baseline / Constrained Baseline
        _ => return ATTR_NOT_SUPPORTED,
    };
    if v.current.flags != 0
        || v.current.frame_idx != r.frame_num
        || r.macroblock_info != INVALID_ID
        || v.current.poc != v.current.bottom_poc
        || v.reference != 1
        || any_option(&r.pic_options)
        || any_option(&r.slice_options)
        || r.cabac != cabac
        || r.transform_8x8 != transform8
        || v.pic_qp != 26
        || !video_ref_lists(idr, 8, &r.refs, &r.l0, &r.l1, out)
    {
        return ATTR_NOT_SUPPORTED;
    }
    v.apply(out);
    0
}

fn warn_hevc_substitutions(r: &HevcRequest) {
    let smoothing = r.seq_options[SEQ_STRONG_INTRA_SMOOTHING];
    let qp = r.common.pic_qp;
    let depth = r.pic_options[PIC_DIFF_CU_QP_DELTA_DEPTH];
    if (smoothing, qp, depth) == (1, 26, 1) {
        return;
    }
    static WARNING: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    WARNING.get_or_init(|| {
        log!(
            "cedarc: HEVC SDK substitutions: strong_intra_smoothing {smoothing}->1, \
             pic_init_qp {qp}->26, diff_cu_qp_delta_depth {depth}->1"
        );
    });
}

fn trace_hevc_rejection(r: &HevcRequest) {
    if std::env::var_os("LIBVA_CEDARC_HEVC_VALIDATE_TRACE").as_deref()
        != Some(std::ffi::OsStr::new("1"))
    {
        return;
    }
    let v = &r.common;
    log!(
        "cedarc: HEVC request rejected: size={}x{} seq={}x{} idr={} nal={} \
         slice={} reference={} current_flags={} collocated={} qp={} \
         amp={} sao={} min_cb={} cb_delta={} min_tb={} tb_delta={} \
         td={}/{} cu_qp={} loop={} hier={} merge={} last={} \
         seq_opts={:?} pic_opts={:?} slice_opts={:?}",
        v.width,
        v.height,
        v.seq_width,
        v.seq_height,
        v.idr,
        r.nal_type,
        v.slice_type,
        v.reference,
        v.current.flags,
        r.collocated_idx,
        v.pic_qp,
        r.amp,
        r.sao,
        r.min_cb_log2_minus3,
        r.cb_log2_delta,
        r.min_tb_log2_minus2,
        r.tb_log2_delta,
        r.transform_depth_inter,
        r.transform_depth_intra,
        r.cu_qp_delta,
        r.loop_filter_across_slices,
        r.hierarchical_level_plus1,
        r.merge_candidates,
        r.last_slice,
        r.seq_options,
        r.pic_options,
        r.slice_options,
    );
}

fn validate_hevc(r: &HevcRequest, out: &mut VideoResult) -> c_int {
    let v = &r.common;
    let idr = v.idr != 0;
    let log2_ctu = 3 + u64::from(r.min_cb_log2_minus3) + u64::from(r.cb_log2_delta);
    if !(4..=6).contains(&log2_ctu) {
        return INVALID_PARAMETER;
    }
    let ctu = 1u32 << log2_ctu;
    if !v.single_slice(v.seq_width.div_ceil(ctu), v.seq_height.div_ceil(ctu)) || r.last_slice == 0 {
        return INVALID_PARAMETER;
    }
    if v.seq_width != v.width
        || v.seq_height != v.height
        || r.profile_idc != 1
        || v.chroma != 1
        || !hevc_seq_options_supported(&r.seq_options)
        || r.amp != 0
        || r.sao != 1
        || r.min_cb_log2_minus3 != 0
        || r.cb_log2_delta != 2
        || r.min_tb_log2_minus2 != 0
        || r.tb_log2_delta != 3
        || r.transform_depth_inter != 1
        || r.transform_depth_intra != 1
        || !v.supports_gop()
    {
        trace_hevc_rejection(r);
        return ATTR_NOT_SUPPORTED;
    }
    if r.coding_type != if idr { 1 } else { 2 }
        || v.slice_type != if idr { 2 } else { 1 }
        || if idr {
            !matches!(r.nal_type, 19 | 20)
        } else {
            r.nal_type != 1
        }
        || v.current.flags != 0
        || v.reference == 0
        || !matches!(r.collocated_idx, 0 | 0xff)
        || r.cu_qp_delta == 0
        || r.hierarchical_level_plus1 > 1
        || v.pps_id != 0
        || !matches!(v.pic_qp, 26 | 30)
        || r.merge_candidates != 5
        || !hevc_pic_options_supported(&r.pic_options)
        || !hevc_slice_options_supported(&r.slice_options)
        || r.sao_luma != r.sao
        || r.sao_chroma != r.sao
        || !video_ref_lists(idr, 16, &r.refs, &r.l0, &r.l1, out)
    {
        trace_hevc_rejection(r);
        return ATTR_NOT_SUPPORTED;
    }
    warn_hevc_substitutions(r);
    v.apply(out);
    0
}

fn video_objects(input: u32, recon: u32, coded_buf: u32) -> c_int {
    if coded_buf == INVALID_ID {
        INVALID_BUFFER
    } else if recon == INVALID_ID || recon == input {
        INVALID_SURFACE
    } else {
        0
    }
}

fn video_references(
    key: bool,
    input: u32,
    recon: u32,
    reference: u32,
    previous: u32,
    frame_index: u32,
    gop: u32,
) -> c_int {
    if key {
        return 0;
    }
    if previous == INVALID_ID || reference != previous || reference == recon || reference == input {
        return INVALID_SURFACE;
    }
    if frame_index.wrapping_add(1) >= gop {
        return ATTR_NOT_SUPPORTED;
    }
    0
}

impl Coded {
    const EMPTY: Self = Self {
        segment: VACodedBufferSegment {
            size: 0,
            bit_offset: 0,
            status: 0,
            reserved: 0,
            buf: ptr::null_mut(),
            next: ptr::null_mut(),
            va_reserved: [0; 4],
        },
        ready: false,
        mapped: false,
    };
}

// Non-null pointers to driver-owned objects and buffers must be live and
// serialized for the call. Do not form an exclusive borrow of a coded slot
// while the client still holds its mapped segment.
#[no_mangle]
unsafe extern "C" fn cc_va_enc_coded_reset(coded: *mut Coded) -> c_int {
    if coded.is_null() {
        return INVALID_BUFFER;
    }
    if unsafe { (*coded).mapped } {
        return SURFACE_BUSY;
    }
    unsafe { coded.write(Coded::EMPTY) };
    0
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_coded_publish(
    coded: *mut Coded,
    out: *mut c_void,
    capacity: usize,
    packet: *const cc_encode_packet,
) -> c_int {
    let (data, size) = if packet.is_null() {
        (ptr::null_mut(), 0)
    } else {
        unsafe { ((*packet).data, (*packet).size) }
    };
    let status = unsafe { cc_va_enc_coded_reset(coded) };
    if status != 0 {
        return status;
    }
    if out.is_null() || capacity == 0 || data.is_null() || size == 0 {
        return INVALID_PARAMETER;
    }
    let coded = unsafe { &mut *coded }; // reset succeeded; no live map
    coded.segment.buf = out;
    coded.ready = true;
    if size > capacity || size > u32::MAX as usize {
        // Do not expose a truncated bitstream. Clients may still map the
        // zero-sized segment to read the slice-overflow status.
        coded.segment.status = VA_CODED_BUF_STATUS_SLICE_OVERFLOW_MASK;
        return NOT_ENOUGH_BUFFER;
    }
    if size > isize::MAX as usize {
        *coded = Coded::EMPTY;
        return INVALID_PARAMETER;
    }
    // Caller owns a separate coded destination and Cedar packet allocation.
    unsafe { ptr::copy_nonoverlapping(data, out.cast::<u8>(), size) };
    coded.segment.size = size as u32;
    0
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_coded_map(coded: *mut Coded, out: *mut *mut c_void) -> c_int {
    if out.is_null() {
        return INVALID_PARAMETER;
    }
    unsafe { out.write(ptr::null_mut()) };
    if coded.is_null() || !unsafe { (*coded).ready } {
        return INVALID_BUFFER;
    }
    if unsafe { (*coded).mapped } {
        return SURFACE_BUSY;
    }
    unsafe {
        (*coded).mapped = true;
        out.write((&raw mut (*coded).segment).cast());
    }
    0
}

#[no_mangle]
unsafe extern "C" fn cc_va_enc_coded_unmap(coded: *mut Coded) -> c_int {
    if coded.is_null() || !unsafe { (*coded).mapped } {
        return INVALID_BUFFER;
    }
    unsafe { (*coded).mapped = false };
    0
}

type Quant = [[u8; 64]; 2];

// ITU-T T.81 Annex K sample quantization tables in transmitted zigzag order.
const JPEG_BASE: Quant = [
    [
        16, 11, 12, 14, 12, 10, 16, 14, 13, 14, 18, 17, 16, 19, 24, 40, 26, 24, 22, 22, 24, 49, 35,
        37, 29, 40, 58, 51, 61, 60, 57, 51, 56, 55, 64, 72, 92, 78, 64, 68, 87, 69, 55, 56, 80,
        109, 81, 87, 95, 98, 103, 104, 103, 62, 77, 113, 121, 112, 100, 120, 92, 101, 103, 99,
    ],
    [
        17, 18, 18, 24, 21, 24, 47, 26, 26, 47, 99, 66, 56, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
        99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    ],
];

fn jpeg_quality(quant: &Quant) -> u32 {
    // FFmpeg supplies pre-scaled tables with VA quality=50. Cedar owns the
    // output tables; the byte-exact choice is checked in the produced packet.
    (1u32..=100)
        .find(|&q| {
            let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
            let matches = |round: u32| {
                JPEG_BASE
                    .iter()
                    .flatten()
                    .zip(quant.iter().flatten())
                    .all(|(&base, &wanted)| {
                        ((u32::from(base) * scale + round) / 100).clamp(1, 255) == u32::from(wanted)
                    })
            };
            matches(0) || matches(50)
        })
        .unwrap_or(0)
}

struct Huffman {
    dc_counts: [u8; 16],
    dc_values: [u8; 12],
    ac_counts: [u8; 16],
    ac_values: [u8; 162],
}

/// Index of the next 0xff at or after `from`, or None. Word-at-a-time scan:
/// XOR with 0xff.. turns 0xff bytes into zero bytes, and the lowest set bit of
/// the has-zero-byte mask is the first match in address order.
#[inline]
fn find_stuffed_marker(buf: &[u8], from: usize) -> Option<usize> {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    let mut i = from;
    while i + 8 <= buf.len() {
        let mut word = [0u8; 8];
        word.copy_from_slice(&buf[i..i + 8]);
        let x = u64::from_le_bytes(word) ^ (LO * 0xff);
        let mask = x.wrapping_sub(LO) & !x & HI;
        if mask != 0 {
            return Some(i + (mask.trailing_zeros() / 8) as usize);
        }
        i += 8;
    }
    while i < buf.len() {
        if buf[i] == 0xff {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn jpeg_packet(
    data: &[u8],
    width: u32,
    height: u32,
    quant: Option<&Quant>,
    huffman: Option<&[Huffman; 2]>,
) -> c_int {
    if data.len() < 4 || !data.starts_with(&[0xff, 0xd8]) || !data.ends_with(&[0xff, 0xd9]) {
        return ENCODING_ERROR;
    }
    let mut body = &data[2..data.len() - 2];
    let mut dqt = 0;
    let mut dht = 0;
    let mut sof = false;
    while body.len() >= 4 {
        if body[0] != 0xff {
            break;
        }
        body = &body[1..];
        while body.first() == Some(&0xff) {
            body = &body[1..];
        }
        let [marker, hi, lo, ..] = *body else { break };
        body = &body[1..];
        let len = usize::from(u16::from_be_bytes([hi, lo]));
        if len < 2 || len > body.len() {
            break;
        }
        let mut table = &body[2..len];
        match marker {
            0xdb => {
                for values in table.chunks_exact(65) {
                    let idx = usize::from(values[0]);
                    if idx > 1
                        || dqt & (1 << idx) != 0
                        || quant.is_some_and(|q| q[idx] != values[1..])
                    {
                        return ATTR_NOT_SUPPORTED;
                    }
                    dqt |= 1 << idx;
                }
                if table.len() % 65 != 0 {
                    break;
                }
            }
            0xc4 => {
                while table.len() >= 17 {
                    let idx = usize::from(table[0] & 0xf);
                    let ac = table[0] >> 4;
                    let counts = &table[1..17];
                    let count: usize = counts.iter().map(|&n| usize::from(n)).sum();
                    if idx > 1
                        || ac > 1
                        || count == 0
                        || count > (if ac != 0 { 162 } else { 12 })
                        || count > table.len() - 17
                    {
                        return ENCODING_ERROR;
                    }
                    let bit = 1 << (idx * 2 + usize::from(ac));
                    if dht & bit != 0 {
                        return ATTR_NOT_SUPPORTED;
                    }
                    let values = &table[17..17 + count];
                    if let Some(h) = huffman {
                        let h = &h[idx];
                        let (wanted_counts, wanted_values) = if ac != 0 {
                            (&h.ac_counts, &h.ac_values[..count])
                        } else {
                            (&h.dc_counts, &h.dc_values[..count])
                        };
                        if counts != wanted_counts || values != wanted_values {
                            return ATTR_NOT_SUPPORTED;
                        }
                    }
                    dht |= bit;
                    table = &table[17 + count..];
                }
                if !table.is_empty() {
                    break;
                }
            }
            0xc0 => {
                let [8, hh, hl, wh, wl, 3, tail @ ..] = table else {
                    return ATTR_NOT_SUPPORTED;
                };
                if sof
                    || u32::from(u16::from_be_bytes([*hh, *hl])) != height
                    || u32::from(u16::from_be_bytes([*wh, *wl])) != width
                    || tail != [1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]
                {
                    return ATTR_NOT_SUPPORTED;
                }
                sof = true;
            }
            0xda => {
                if !sof || dqt != 3 || dht != 15 || table != [3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0] {
                    return ATTR_NOT_SUPPORTED;
                }
                // Every 0xff in the entropy data must be followed by a stuffed
                // 0x00; the stuffed byte is consumed either way. Scanning for
                // the next 0xff a word at a time keeps the check off the
                // per-byte path for these multi-megabyte payloads.
                let entropy = &body[len..];
                if entropy.is_empty() {
                    break;
                }
                let mut from = 0;
                while let Some(at) = find_stuffed_marker(entropy, from) {
                    match entropy.get(at + 1) {
                        Some(0) => from = at + 2,
                        _ => return ENCODING_ERROR,
                    }
                }
                return 0;
            }
            0xe0..=0xef | 0xfe => {}
            _ => return ATTR_NOT_SUPPORTED,
        }
        body = &body[len..];
    }
    ENCODING_ERROR
}

unsafe fn jpeg_packet_span(
    data: *const u8,
    size: usize,
    width: u32,
    height: u32,
    quant: Option<&Quant>,
    huffman: Option<&[Huffman; 2]>,
) -> c_int {
    if data.is_null()
        || size < 4
        || size > isize::MAX as usize
        || (data as usize).checked_add(size).is_none()
    {
        return ENCODING_ERROR;
    }
    // Borrow one Cedar packet and plain table snapshots for this call.
    unsafe {
        jpeg_packet(
            slice::from_raw_parts(data, size),
            width,
            height,
            quant,
            huffman,
        )
    }
}

struct Rate {
    bitrate: u32,
    min_qp: u32,
    max_qp: u32,
    initial_qp: u32,
    flags: u32,
    mb_rate_control: u32,
    target_frame_size: u32,
    basic_unit_size: u32,
    window_size: u32,
}

struct Hrd {
    fullness: u32,
    size: u32,
}

struct RateState {
    bitrate: u32,
    min_qp: u32,
    max_qp: u32,
    initial_qp: u32,
}

fn rate_control(
    rc: Option<&Rate>,
    hrd: Option<&Hrd>,
    previous_bitrate: u32,
    state: &mut RateState,
) -> c_int {
    if let Some(rc) = rc {
        let min = rc.min_qp;
        let max = if rc.max_qp == 0 { 51 } else { rc.max_qp };
        if max > 51 || min >= max || (rc.initial_qp != 0 && !(min..=max).contains(&rc.initial_qp)) {
            return INVALID_PARAMETER;
        }
        if rc.flags != 0
            || !matches!(rc.mb_rate_control, 0 | 2)
            || rc.target_frame_size != 0
            || rc.basic_unit_size != 0
            || !matches!(rc.window_size, 0 | 1000)
        {
            return ATTR_NOT_SUPPORTED;
        }
        if rc.bitrate != 0 {
            if state.bitrate != 0 && state.bitrate != rc.bitrate {
                return INVALID_PARAMETER;
            }
            state.bitrate = rc.bitrate;
        }
        let init = if rc.initial_qp == 0 {
            30
        } else {
            rc.initial_qp
        };
        state.initial_qp = init.clamp(min, max);
        state.min_qp = min;
        state.max_qp = max;
    } else if state.bitrate == 0 {
        state.bitrate = previous_bitrate;
    }
    if let Some(hrd) = hrd {
        if hrd.fullness > hrd.size {
            return INVALID_PARAMETER;
        }
        // Without application-provided HRD syntax Cedar owns CPB timing.
        if hrd.size != 0
            && (hrd.size != state.bitrate || u64::from(hrd.fullness) != u64::from(hrd.size) * 3 / 4)
        {
            return ATTR_NOT_SUPPORTED;
        }
    }
    0
}
