//! Annex-B syntax validation for Cedar's native H.264 / HEVC output.
//! No codec libraries, pixel access, stream rewriting, or vendor APIs.

use std::ffi::{c_int, c_void};
use std::mem::{align_of, size_of};
use std::panic::catch_unwind;
use std::slice;

extern "C" {
    fn memchr(buf: *const c_void, byte: c_int, len: usize) -> *mut c_void;
}

const EINVAL: c_int = -22;
const EPROTO: c_int = -71;
const MAX_PACKET: usize = 16 * 1024 * 1024 + 64 * 1024;
const MAX_HEADER: usize = 64 * 1024;

// C's enum is projected as a raw c_int, never a Rust enum. This is only
// the accessed prefix of struct cc_encode_config in cedar_encode.h.
#[repr(C)]
#[derive(Clone, Copy)]
struct ConfigPrefix {
    profile: c_int,
    width: u32,
    height: u32,
    _pitch: u32,
    _fps: u32,
    _gop: u32,
    _bitrate: u32,
    _fps_den: u32,
    level: u32,
    _qp_min: u32,
    _qp_max: u32,
    qp_init: u32,
    hevc_loop_filter_across_slices: u32,
}

#[repr(C)]
struct PacketFields {
    data: *const u8,
    size: usize,
    _pts: i64,
    key_frame: u8, // C _Bool's storage; reject noncanonical bytes.
}

#[derive(Clone, Copy)]
struct EncodeFields {
    profile: Profile,
    width: u32,
    height: u32,
    level: u32,
    qp_init: u32,
    hevc_loop_filter_across_slices: u32,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Profile {
    Baseline,
    Main,
    High,
    Hevc,
    ConstrainedBaseline,
}

impl Profile {
    fn from_c(value: c_int) -> Option<Self> {
        Some(match value {
            0 => Self::Baseline,
            1 => Self::Main,
            2 => Self::High,
            3 => Self::Hevc,
            5 => Self::ConstrainedBaseline,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy)]
struct Rbsp<'a> {
    bytes: &'a [u8],
    pos: usize,
    byte: u8,
    left: u8,
    zeros: u8,
    bad: bool,
}

impl<'a> Rbsp<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            byte: 0,
            left: 0,
            zeros: 0,
            bad: false,
        }
    }

    fn bits(&mut self, count: u8) -> u32 {
        let mut v = 0u32;
        for _ in 0..count {
            if self.bad {
                break;
            }
            if self.left == 0 {
                if self.pos < self.bytes.len() && self.zeros == 2 {
                    match self.bytes[self.pos] {
                        3 => {
                            self.pos += 1;
                            if self.pos == self.bytes.len() || self.bytes[self.pos] > 3 {
                                self.bad = true;
                                break;
                            }
                            self.zeros = 0;
                        }
                        b if b < 3 => {
                            self.bad = true;
                            break;
                        }
                        _ => {}
                    }
                }
                let Some(&byte) = self.bytes.get(self.pos) else {
                    self.bad = true;
                    break;
                };
                self.pos += 1;
                self.byte = byte;
                self.zeros = if byte == 0 { self.zeros + 1 } else { 0 };
                self.left = 8;
            }
            self.left -= 1;
            v = (v << 1) | ((self.byte >> self.left) & 1) as u32;
        }
        v
    }

    fn ue(&mut self) -> u32 {
        let mut zeros = 0u32;
        while self.bits(1) == 0 && !self.bad {
            zeros += 1;
            if zeros == 32 {
                self.bad = true;
            }
        }
        if self.bad {
            0
        } else {
            (1u32 << zeros) - 1 + self.bits(zeros as u8)
        }
    }

    fn se(&mut self) -> i32 {
        let code = self.ue();
        if code & 1 != 0 {
            ((code + 1) / 2) as i32
        } else {
            -((code / 2) as i32)
        }
    }

    // This is a lookahead. In particular a failed check must not consume
    // the opening bits of the H.264 PPS extension.
    fn at_trailing(mut self) -> bool {
        if self.bits(1) == 0 {
            return false;
        }
        self.bits(self.left) == 0 && !self.bad && self.pos == self.bytes.len()
    }
}

fn h264_sps(cfg: EncodeFields, r: &mut Rbsp<'_>, id: &mut u32) -> bool {
    let high = cfg.profile == Profile::High;
    let main = cfg.profile == Profile::Main;
    let expected_flags = if main {
        0x40
    } else if cfg.profile == Profile::ConstrainedBaseline {
        0xc0
    } else {
        0x80
    };
    let actual_profile = r.bits(8);
    let flags = r.bits(8);
    let level = r.bits(8);
    if actual_profile
        != if high {
            100
        } else if main {
            77
        } else {
            66
        }
        || flags & 3 != 0
        || (!high && flags != expected_flags)
        || level != if cfg.level != 0 { cfg.level } else { 40 }
    {
        return false;
    }
    *id = r.ue();
    if *id > 31 || (high && (r.ue() != 1 || r.ue() != 0 || r.ue() != 0 || r.bits(2) != 0)) {
        return false;
    }
    if r.ue() > 12 {
        return false;
    }
    let poc = r.ue();
    if poc > 2 || (poc == 0 && r.ue() > 12) {
        return false;
    }
    if poc == 1 {
        r.bits(1);
        r.ue();
        r.ue();
        let n = r.ue();
        if n > 255 {
            return false;
        }
        for _ in 0..n {
            r.ue();
        }
    }
    if r.ue() > 1 {
        return false;
    }
    r.bits(1);
    let w = 16 * (1 + u64::from(r.ue()));
    let h = 16 * (1 + u64::from(r.ue()));
    if r.bits(1) == 0 {
        return false;
    }
    r.bits(1);
    let mut right = 0;
    let mut bottom = 0;
    if r.bits(1) != 0 {
        let left = r.ue();
        right = 2 * u64::from(r.ue());
        let top = r.ue();
        bottom = 2 * u64::from(r.ue());
        if left != 0 || top != 0 {
            return false;
        }
    }
    let vui = r.bits(1) != 0;
    !r.bad
        && (vui || r.at_trailing())
        && w == u64::from(cfg.width.wrapping_add(15) & !15)
        && h == u64::from(cfg.height.wrapping_add(15) & !15)
        && w == u64::from(cfg.width) + right
        && h == u64::from(cfg.height) + bottom
}

fn h264_pps(cfg: EncodeFields, r: &mut Rbsp<'_>, sps: u32, pps: &mut u32) -> bool {
    let high = cfg.profile == Profile::High;
    let cabac = high || cfg.profile == Profile::Main;
    *pps = r.ue();
    if *pps > 255
        || r.ue() != sps
        || (r.bits(1) != 0) != cabac
        || r.bits(1) != 0
        || r.ue() != 0
        || r.ue() != 0
        || r.ue() != 0
        || r.bits(3) != 0
    {
        return false;
    }
    if r.ue() > 52 || r.ue() > 52 || r.ue() != 0 {
        return false;
    }
    r.bits(1);
    if r.bits(2) != 0 {
        return false;
    }
    if r.at_trailing() {
        return !r.bad && !high;
    }
    (r.bits(1) != 0) == high && r.bits(1) == 0 && r.ue() == 0 && !r.bad && r.at_trailing()
}

fn hevc_ptl(cfg: EncodeFields, r: &mut Rbsp<'_>) -> bool {
    let profile = r.bits(8);
    r.bits(32);
    let source = r.bits(4);
    r.bits(32);
    r.bits(12);
    let level = r.bits(8);
    !r.bad
        && profile == 1
        && source & 4 == 0
        && level == if cfg.level != 0 { cfg.level } else { 120 }
}

fn hevc_vps(cfg: EncodeFields, r: &mut Rbsp<'_>, id: &mut u32) -> bool {
    *id = r.bits(4);
    r.bits(2);
    r.bits(9) == 0 && r.bits(1) != 0 && r.bits(16) == 0xffff && hevc_ptl(cfg, r)
}

fn hevc_sps(cfg: EncodeFields, r: &mut Rbsp<'_>, vps: u32, sps: &mut u32) -> bool {
    if r.bits(4) != vps || r.bits(3) != 0 || r.bits(1) == 0 || !hevc_ptl(cfg, r) {
        return false;
    }
    *sps = r.ue();
    if *sps > 15 || r.ue() != 1 {
        return false;
    }
    let w = u64::from(r.ue());
    let h = u64::from(r.ue());
    let mut right = 0;
    let mut bottom = 0;
    if r.bits(1) != 0 {
        let left = r.ue();
        right = 2 * u64::from(r.ue());
        let top = r.ue();
        bottom = 2 * u64::from(r.ue());
        if left != 0 || top != 0 {
            return false;
        }
    }
    if w != u64::from(cfg.width) + right
        || h != u64::from(cfg.height) + bottom
        || r.ue() != 0
        || r.ue() != 0
    {
        return false;
    }
    if r.ue() > 12 {
        return false;
    }
    r.bits(1);
    if r.ue() > 15 || r.ue() != 0 {
        return false;
    }
    r.ue();
    // validate_hevc() only accepts the coding tools this encoder actually
    // emits, so the SPS must carry exactly that subset.
    if r.ue() != 0
        || r.ue() != 2
        || r.ue() != 0
        || r.ue() != 3
        || r.ue() != 1
        || r.ue() != 1
        || r.bits(1) != 0
        || r.bits(1) != 0
        || r.bits(1) != 1
        || r.bits(1) != 0
    {
        return false;
    }
    hevc_short_term_ref_pic_sets(r)
        && r.bits(1) == 1
        && r.bits(1) == 1
        && !r.bad
}

/// Skip the short-term reference picture sets and require no long-term sets.
/// The sets have to be parsed because `sps_temporal_mvp_enabled_flag` follows
/// them, and the encoder emits one predicted set.
fn hevc_short_term_ref_pic_sets(r: &mut Rbsp<'_>) -> bool {
    let count = r.ue();
    if r.bad || count > 64 {
        return false;
    }
    let mut delta_pocs = 0;
    for i in 0..count as usize {
        let predicted = i != 0 && r.bits(1) != 0;
        if predicted {
            // delta_idx_minus1 is absent in the SPS, so the reference set is i - 1.
            r.bits(1);
            r.ue();
            let mut used = 0;
            for _ in 0..=delta_pocs {
                if r.bits(1) != 0 || r.bits(1) != 0 {
                    used += 1;
                }
            }
            if r.bad || used > 32 {
                return false;
            }
            delta_pocs = used;
        } else {
            let negative = r.ue();
            let positive = r.ue();
            if r.bad || negative > 32 || positive > 32 - negative {
                return false;
            }
            delta_pocs = negative + positive;
            for _ in 0..delta_pocs {
                r.ue();
                r.bits(1);
            }
        }
    }
    // long_term_ref_pics_present_flag
    r.bits(1) == 0 && !r.bad
}

fn hevc_pps(cfg: EncodeFields, r: &mut Rbsp<'_>, sps: u32, pps: &mut u32) -> bool {
    let expected_init_qp = |cfg_qp: u32| {
        if cfg_qp == 0 || cfg_qp == 30 {
            26
        } else {
            cfg_qp
        }
    };
    *pps = r.ue();
    if *pps > 63 || r.ue() != sps {
        return false;
    }
    // PPS prefix: dependent_slice_segments_enabled_flag, output_flag_present_flag,
    // num_extra_slice_header_bits(3), sign_data_hiding_enabled_flag and
    // cabac_init_present_flag.
    //
    // Only the flags the client can request through VA-API stay strict:
    // validate_hevc() pins dependent_slice_segments_enabled_flag and
    // sign_data_hiding_enabled_flag to 0. cabac_init_present_flag has no VA-API
    // field and no SDK knob; this encoder emits 1 and the resulting stream is
    // legal HEVC, so it is accepted instead of rejecting the whole packet.
    // output_flag_present_flag and num_extra_slice_header_bits are not
    // client-requestable either, but they stay pinned to 0 because the slice
    // prefix check in check_nals() does not skip slice_reserved_flag[] or
    // pic_output_flag.
    let dependent_slice_segments = r.bits(1);
    let output_flag_present = r.bits(1);
    let num_extra_slice_header_bits = r.bits(3);
    let sign_data_hiding = r.bits(1);
    r.bits(1); // cabac_init_present_flag
    if r.bad
        || dependent_slice_segments != 0
        || output_flag_present != 0
        || num_extra_slice_header_bits != 0
        || sign_data_hiding != 0
    {
        return false;
    }
    let l0_default = r.ue();
    let l1_default = r.ue();
    let init_qp_minus26 = r.se();
    if l0_default != 0 || l1_default != 0 || r.bits(2) != 0 {
        return false;
    }
    // validate_hevc() requires cu_qp_delta_enabled_flag, and this encoder then
    // fixes diff_cu_qp_delta_depth at 1.
    if r.bits(1) == 0 || r.ue() != 1 {
        return false;
    }
    if r.ue() != 0 || r.ue() != 0 {
        return false;
    }
    r.bits(1);
    !r.bad
        && i64::from(init_qp_minus26) + 26 == i64::from(expected_init_qp(cfg.qp_init))
        && r.bits(5) == 0
        && r.bits(1) == cfg.hevc_loop_filter_across_slices
        && !r.bad
}

fn start_code(data: &[u8], p: &mut usize) -> bool {
    let start = *p;
    while *p < data.len() && data[*p] == 0 {
        *p += 1;
    }
    if *p - start < 2 || *p == data.len() || data[*p] != 1 {
        return false;
    }
    *p += 1;
    true
}

fn next_start_code(data: &[u8], p: usize) -> usize {
    // Search the terminating byte, starting at p+2 so neither zero
    // can precede p. Return the first zero of the matching triple.
    let mut next = p.saturating_add(2);
    while next < data.len() {
        let tail = &data[next..];
        // SAFETY: tail is readable for exactly tail.len() bytes.
        let hit = unsafe { memchr(tail.as_ptr().cast(), 1, tail.len()) };
        if hit.is_null() {
            break;
        }
        // SAFETY: a nonnull memchr result points into that same tail slice.
        let i = next + unsafe { hit.cast::<u8>().offset_from(tail.as_ptr()) } as usize;
        if data[i - 2..i] == [0, 0] {
            return i - 2;
        }
        next = i + 1;
    }
    data.len()
}

#[cfg(test)]
#[test]
fn annexb_scan_matches_previous_range() {
    let check = |data: &[u8]| {
        for p in 0..=data.len() {
            let want = (p..data.len().saturating_sub(2))
                .find(|&i| data[i..i + 3] == [0, 0, 1])
                .unwrap_or(data.len());
            assert_eq!(next_start_code(data, p), want, "data={data:?}, p={p}");
        }
    };
    // Exhaust short buffers including false hits, emulation-prevention
    // bytes, competing prefixes, and prefixes excluded by p.
    for len in 0..=7 {
        for mut word in 0..4usize.pow(len) {
            let mut bytes = [0; 7];
            for b in &mut bytes[..len as usize] {
                *b = (word & 3) as u8;
                word >>= 2;
            }
            check(&bytes[..len as usize]);
        }
    }
    let mut zeros = vec![0; 4096];
    check(&zeros); // trailing zeros without a terminating byte
    zeros.extend_from_slice(&[1, 0, 0]);
    check(&zeros); // long prefix plus a partial suffix
}

fn check_nals(
    cfg: EncodeFields,
    data: &[u8],
    headers: bool,
    key: bool,
    old_pps: u32,
) -> Option<u32> {
    if data.len() > MAX_PACKET {
        return None;
    }
    let hevc = cfg.profile == Profile::Hevc;
    let mut p = 0;
    let mut have_vps = false;
    let mut have_sps = false;
    let mut have_pps = false;
    let mut have_slice = false;
    let (mut vps, mut sps, mut pps) = (0, 0, old_pps);
    while p < data.len() {
        if !start_code(data, &mut p) {
            return None;
        }
        let next = next_start_code(data, p);
        let mut limit = next;
        while limit > p && data[limit - 1] == 0 {
            limit -= 1;
        }
        if limit - p < if hevc { 3 } else { 2 } || data[p] & 0x80 != 0 {
            return None;
        }
        let nal_type = if hevc {
            (data[p] >> 1) & 63
        } else {
            data[p] & 31
        };
        let reference = data[p] & 0x60;
        if hevc && (data[p] & 1 != 0 || data[p + 1] != 1) {
            return None;
        }
        let rbsp = &data[p + if hevc { 2 } else { 1 }..limit];
        p = next;
        if hevc && nal_type == 32 {
            if !key || have_vps || !hevc_vps(cfg, &mut Rbsp::new(rbsp), &mut vps) {
                return None;
            }
            have_vps = true;
        } else if nal_type == if hevc { 33 } else { 7 } {
            let valid = if hevc {
                hevc_sps(cfg, &mut Rbsp::new(rbsp), vps, &mut sps)
            } else {
                reference != 0 && h264_sps(cfg, &mut Rbsp::new(rbsp), &mut sps)
            };
            if !key || have_sps || (hevc && !have_vps) || !valid {
                return None;
            }
            have_sps = true;
        } else if nal_type == if hevc { 34 } else { 8 } {
            let valid = if hevc {
                hevc_pps(cfg, &mut Rbsp::new(rbsp), sps, &mut pps)
            } else {
                reference != 0 && h264_pps(cfg, &mut Rbsp::new(rbsp), sps, &mut pps)
            };
            if !key || have_pps || !have_sps || !valid {
                return None;
            }
            have_pps = true;
        } else if if hevc {
            nal_type <= 31
        } else {
            nal_type == 1 || nal_type == 5
        } {
            if headers || have_slice || (key && !have_pps) {
                return None;
            }
            let mut r = Rbsp::new(rbsp);
            if hevc {
                if (key && nal_type != 19 && nal_type != 20 || !key && nal_type != 1)
                    || r.bits(1) == 0
                    || key && r.bits(1) != 0
                {
                    return None;
                }
                if r.ue() != pps || r.ue() != if key { 2 } else { 1 } {
                    return None;
                }
            } else {
                if reference == 0 || nal_type != if key { 5 } else { 1 } || r.ue() != 0 {
                    return None;
                }
                let slice_type = r.ue();
                if slice_type > 9 || slice_type % 5 != if key { 2 } else { 0 } || r.ue() != pps {
                    return None;
                }
            }
            if r.bad || r.at_trailing() {
                return None;
            }
            have_slice = true;
        } else if if hevc {
            nal_type != 35 && nal_type != 38 && nal_type != 39 && nal_type != 40
        } else {
            nal_type != 6 && nal_type != 9 && nal_type != 12
        } {
            return None;
        }
    }
    if if headers { !have_pps } else { !have_slice } {
        None
    } else {
        Some(pps)
    }
}

fn valid_ptr<T>(ptr: *const T) -> bool {
    !ptr.is_null()
        && (ptr as usize) % align_of::<T>() == 0
        && (ptr as usize).checked_add(size_of::<T>()).is_some()
}

unsafe fn read_config(raw: *const ConfigPrefix) -> Option<EncodeFields> {
    if !valid_ptr(raw) {
        return None;
    }
    // SAFETY: caller provides a live C config. Read only initialized fields,
    // not the unrelated config members or C function pointer.
    Some(EncodeFields {
        profile: Profile::from_c(unsafe { (&raw const (*raw).profile).read() })?,
        width: unsafe { (&raw const (*raw).width).read() },
        height: unsafe { (&raw const (*raw).height).read() },
        level: unsafe { (&raw const (*raw).level).read() },
        qp_init: unsafe { (&raw const (*raw).qp_init).read() },
        hevc_loop_filter_across_slices: unsafe {
            (&raw const (*raw).hevc_loop_filter_across_slices).read()
        },
    })
}

fn valid_byte_span(data: *const u8, size: usize, max_size: usize) -> bool {
    !data.is_null()
        && size != 0
        && size <= max_size
        && size <= isize::MAX as usize
        && (data as usize).checked_add(size).is_some()
}

/// # Safety
/// Non-null pointers must name valid C objects. The byte buffer is borrowed
/// for the call and `pps` is written only on successful validation.
#[unsafe(no_mangle)]
unsafe extern "C" fn cc_encode_validate_video_headers(
    cfg: *const ConfigPrefix,
    data: *const u8,
    size: usize,
    pps: *mut u32,
) -> c_int {
    catch_unwind(|| {
        let Some(cfg) = (unsafe { read_config(cfg) }) else {
            return EINVAL;
        };
        if !valid_ptr(pps) || !valid_byte_span(data, size, MAX_HEADER) {
            return EINVAL;
        }
        // SAFETY: length and address are checked; C owns the live buffer.
        let result = check_nals(
            cfg,
            unsafe { slice::from_raw_parts(data, size) },
            true,
            true,
            0,
        );
        match result {
            Some(id) => {
                unsafe { pps.write(id) };
                0
            }
            None => EPROTO,
        }
    })
    .unwrap_or(EPROTO)
}

/// # Safety
/// Non-null pointers must name valid C objects. Packet bytes are borrowed
/// for the call and `pps` is written only on successful validation.
#[unsafe(no_mangle)]
unsafe extern "C" fn cc_encode_validate_video_packet(
    cfg: *const ConfigPrefix,
    packet: *const PacketFields,
    expected_key: bool,
    have_pps: bool,
    previous_pps: u32,
    pps: *mut u32,
) -> c_int {
    catch_unwind(|| {
        let Some(cfg) = (unsafe { read_config(cfg) }) else {
            return EINVAL;
        };
        if !valid_ptr(packet) || !valid_ptr(pps) {
            return EINVAL;
        }
        // SAFETY: caller supplies an aligned C packet. PTS is irrelevant.
        let data = unsafe { (&raw const (*packet).data).read() };
        let size = unsafe { (&raw const (*packet).size).read() };
        if data.is_null() || size == 0 {
            return EINVAL;
        }
        let key_frame = unsafe { (&raw const (*packet).key_frame).read() };
        if key_frame > 1 {
            return EINVAL;
        }
        if (key_frame != 0) != expected_key
            || (!expected_key && !have_pps)
            || !valid_byte_span(data, size, MAX_PACKET)
        {
            return EPROTO;
        }
        // SAFETY: length and address are checked; C owns the live buffer.
        let result = check_nals(
            cfg,
            unsafe { slice::from_raw_parts(data, size) },
            false,
            expected_key,
            previous_pps,
        );
        match result {
            Some(id) => {
                unsafe { pps.write(id) };
                0
            }
            None => EPROTO,
        }
    })
    .unwrap_or(EPROTO)
}
