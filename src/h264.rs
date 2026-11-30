//! H.264 VA -> Annex B, progressive 8-bit 4:2:0 Baseline/Main/High.

use crate::au_output::{AnnexB, START};

const ENOMEM: i32 = -12;
const EINVAL: i32 = -22;
const EOVERFLOW: i32 = -75;
const ENOTSUP: i32 = -95;
const LIMIT: usize = 64 * 1024 * 1024;
// At most 224 scaling coefficients at 17 bits each, plus bounded PPS fields.
const PS_BYTES: usize = 512;

struct Picture {
    width: u16,
    height: u16,
    frame_num: u16,
    depth_y: u8,
    depth_uv: u8,
    refs: u8,
    slice_groups: u8,
    init_qp: i8,
    init_qs: i8,
    chroma_qp: i8,
    second_chroma_qp: i8,
    invalid_curr: u32,
    chroma: u16,
    residual: u16,
    gaps: u16,
    frame_only: u16,
    mb_aff: u16,
    direct: u16,
    min_bipred: u16,
    log_frame: u16,
    poc: u16,
    log_poc: u16,
    cabac: u16,
    weighted: u16,
    weighted_b: u16,
    transform: u16,
    field: u16,
    constrained: u16,
    poc_present: u16,
    deblock: u16,
    redundant: u16,
    reference: u16,
}
struct Iq {
    m4: [[u8; 16]; 6],
    m8: [[u8; 64]; 2],
}
struct Slice {
    data: *const u8,
    size: usize,
    declared_size: u32,
    flag: u32,
    bit_offset: u16,
    first_mb: u16,
    qp_delta: i8,
    kind: u8,
    refs: [u8; 2],
}
#[derive(Copy, Clone, PartialEq)]
enum Profile {
    Baseline(bool),
    Main,
    High,
}
impl Profile {
    fn baseline(self) -> bool {
        matches!(self, Self::Baseline(_))
    }
}

struct Writer {
    bytes: [u8; PS_BYTES],
    n: usize,
}
impl Writer {
    fn new() -> Self {
        Self {
            bytes: [0; PS_BYTES],
            n: 0,
        }
    }
    fn put(&mut self, value: u32, width: u32) {
        for shift in (0..width).rev() {
            let p = self.n;
            self.n += 1;
            assert!(p < self.bytes.len() * 8);
            self.bytes[p / 8] |= (((value >> shift) & 1) as u8) << (7 - p % 8);
        }
    }
    fn ue(&mut self, value: u32) {
        let n = value + 1;
        let bits = 32 - n.leading_zeros();
        self.put(0, bits - 1);
        self.put(n, bits);
    }
    fn se(&mut self, value: i32) {
        self.ue(if value <= 0 {
            (-2 * value) as u32
        } else {
            (2 * value - 1) as u32
        });
    }
    fn scale(&mut self, list: &[u8], side: usize) {
        let mut last = 8i32;
        for d in 0..2 * side - 1 {
            let low = d.saturating_sub(side - 1);
            let high = d.min(side - 1);
            for i in low..=high {
                let y = if d & 1 == 1 { i } else { low + high - i };
                let next = list[y * side + d - y] as i32;
                self.se((next - last + 384).rem_euclid(256) - 128);
                last = next;
            }
        }
    }
    fn nal(mut self, au: &mut Vec<u8>, header: u8) {
        self.put(1, 1);
        au.extend_from_slice(&[0, 0, 0, 1, header]);
        let mut zeros = 0;
        for &byte in &self.bytes[..self.n.div_ceil(8)] {
            if zeros == 2 && byte <= 3 {
                au.push(3);
                zeros = 0;
            }
            au.push(byte);
            zeros = if byte == 0 { zeros + 1 } else { 0 };
        }
    }
}

fn scale_list(iq: &Iq, i: usize) -> &[u8] {
    if i < 6 {
        &iq.m4[i]
    } else {
        &iq.m8[i - 6]
    }
}
fn vui(sps: &mut Writer, dpb: u32) {
    sps.put(1, 1);
    sps.put(0, 8);
    sps.put(1, 1);
    sps.put(1, 1);
    sps.ue(0);
    sps.ue(0);
    sps.ue(16);
    sps.ue(16);
    sps.ue(dpb);
    sps.ue(dpb);
}
fn parameters(
    au: &mut Vec<u8>,
    p: &Picture,
    profile: Profile,
    level: u32,
    dpb: u32,
    pps_id: u32,
    defaults: [i32; 2],
    iq: Option<&Iq>,
    scaling: bool,
    legacy: bool,
) {
    let high = profile == Profile::High;
    let constrained = profile == Profile::Baseline(true);
    let mut sps = Writer::new();
    sps.put(
        if high {
            100
        } else if profile == Profile::Main {
            77
        } else {
            66
        },
        8,
    );
    sps.put(
        if high {
            0
        } else if profile.baseline() {
            0x80 | if constrained { 0x40 } else { 0 }
        } else {
            0x40
        },
        8,
    );
    sps.put(level, 8);
    sps.ue(0);
    if high {
        sps.ue(1);
        sps.ue(0);
        sps.ue(0);
        sps.put(0, 2);
    }
    sps.ue(p.log_frame as u32);
    sps.ue(p.poc as u32);
    if p.poc == 0 {
        sps.ue(p.log_poc as u32);
    }
    sps.ue(p.refs as u32);
    sps.put(p.gaps as u32, 1);
    sps.ue(p.width as u32);
    sps.ue(p.height as u32);
    sps.put(1, 1);
    sps.put(p.direct as u32, 1);
    sps.put(0, 1);
    if legacy {
        sps.put(0, 1);
    } else {
        vui(&mut sps, dpb);
    }
    sps.nal(au, 0x67);

    let mut pps = Writer::new();
    pps.ue(pps_id);
    pps.ue(0);
    pps.put(p.cabac as u32, 1);
    pps.put(p.poc_present as u32, 1);
    pps.ue(0);
    pps.ue(defaults[0].max(0) as u32);
    pps.ue(defaults[1].max(0) as u32);
    pps.put(p.weighted as u32, 1);
    pps.put(p.weighted_b as u32, 2);
    pps.se(p.init_qp as i32);
    pps.se(p.init_qs as i32);
    pps.se(p.chroma_qp as i32);
    pps.put(p.deblock as u32, 1);
    pps.put(p.constrained as u32, 1);
    pps.put(0, 1);
    if high {
        pps.put(p.transform as u32, 1);
        pps.put(scaling as u32, 1);
        if scaling {
            for i in 0..6 + 2 * p.transform as usize {
                pps.put(1, 1);
                pps.scale(scale_list(iq.unwrap(), i), if i < 6 { 4 } else { 8 });
            }
        }
        pps.se(p.second_chroma_qp as i32);
    }
    pps.nal(au, 0x68);
}

#[derive(Default, PartialEq)]
struct PictureId {
    pps: u32,
    idr_id: u32,
    poc_lsb: u32,
    marking: u32,
    delta: i32,
    idr: bool,
}
struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
    zeros: u32,
    byte: u8,
    left: u32,
    count: u32,
    err: bool,
    terminal: bool,
}
impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self {
            b,
            pos: 1,
            zeros: 0,
            byte: 0,
            left: 0,
            count: 8,
            err: false,
            terminal: false,
        }
    }
    fn byte(&mut self) -> u8 {
        if self.pos == self.b.len() {
            self.err = true;
            return 0;
        }
        let mut v = self.b[self.pos];
        self.pos += 1;
        if self.zeros == 2 && v <= 3 {
            if v == 3 && self.pos == self.b.len() && self.terminal {
                return 0;
            }
            if v != 3 || self.pos == self.b.len() || self.b[self.pos] > 3 {
                self.err = true;
                return 0;
            }
            v = self.b[self.pos];
            self.pos += 1;
            self.zeros = 0;
        }
        self.zeros = if v == 0 { self.zeros + 1 } else { 0 };
        v
    }
    fn get(&mut self, width: u32) -> u32 {
        let mut value = 0;
        for _ in 0..width {
            if self.left == 0 {
                self.byte = self.byte();
                self.left = 8;
            }
            self.left -= 1;
            self.count += 1;
            value = (value << 1) | ((self.byte >> self.left) & 1) as u32;
        }
        value
    }
    fn ue(&mut self) -> u32 {
        let mut zeros = 0;
        while self.get(1) == 0 {
            zeros += 1;
            if self.err || zeros > 31 {
                self.err = true;
                return 0;
            }
        }
        ((1u32 << zeros) - 1) + self.get(zeros)
    }
    fn se(&mut self) -> i32 {
        let n = self.ue();
        let half = (n / 2) as i32;
        if n & 1 == 1 {
            half + 1
        } else {
            -half
        }
    }
    fn modifications(&mut self, count: u32, max: u32) -> bool {
        if self.get(1) == 0 {
            return !self.err;
        }
        for i in 0..=count {
            if self.err {
                return false;
            }
            let op = self.ue();
            if op == 3 {
                return !self.err;
            }
            if i == count || op > 2 || self.ue() >= max {
                return false;
            }
        }
        false
    }
    fn weights(&mut self, counts: [u32; 2], lists: usize) -> bool {
        let luma = self.ue();
        let chroma = self.ue();
        if luma > 7 || chroma > 7 {
            return false;
        }
        for i in 0..lists {
            for _ in 0..counts[i] {
                if self.err {
                    return false;
                }
                for components in 1..=2 {
                    if self.get(1) != 0 {
                        for _ in 0..2 * components {
                            if !(-128..=127).contains(&self.se()) {
                                return false;
                            }
                        }
                    }
                }
            }
        }
        !self.err
    }
    fn marking(&mut self) -> bool {
        if self.get(1) == 0 {
            return !self.err;
        }
        for i in 0..=64 {
            let op = self.ue();
            if op == 0 {
                return !self.err;
            }
            if i == 64 || op > 6 {
                return false;
            }
            if matches!(op, 1 | 2 | 3 | 4 | 6) {
                self.ue();
            }
            if op == 3 {
                self.ue();
            }
        }
        false
    }
    fn header(
        &mut self,
        p: &Picture,
        s: &Slice,
        profile: Profile,
        legacy: bool,
        id: &mut PictureId,
        defaults: &mut [i32; 2],
    ) -> bool {
        let nal = self.b[0];
        let ref_flag = nal & 0x60 != 0;
        id.idr = nal & 0x1f == 5;
        if nal & 0x80 != 0
            || (!id.idr && (nal & 0x1f != 1 || legacy))
            || (id.idr && !ref_flag)
            || ref_flag != (p.reference != 0)
        {
            return false;
        }
        if self.ue() != s.first_mb as u32 {
            return false;
        }
        let mut ty = self.ue();
        id.pps = self.ue();
        if ty > 9 || s.kind > 9 || ty % 5 != s.kind as u32 % 5 || ty % 5 > 2 || id.pps > 255 {
            return false;
        }
        ty %= 5;
        if profile.baseline() && ty == 1 {
            return false;
        }
        let fb = p.log_frame as u32 + 4;
        if self.get(fb) != p.frame_num as u32 || (id.idr && (ty != 2 || p.frame_num != 0)) {
            return false;
        }
        id.idr_id = if id.idr { self.ue() } else { 0 };
        if id.idr_id > 65535 {
            return false;
        }
        if p.poc == 0 {
            id.poc_lsb = self.get(p.log_poc as u32 + 4);
            if p.poc_present != 0 {
                id.delta = self.se();
            }
        }
        if ty == 1 {
            self.get(1);
        }
        if ty != 2 {
            let lists = if ty == 1 { 2 } else { 1 };
            let override_refs = self.get(1) != 0;
            let mut counts = [0; 2];
            for i in 0..lists {
                let n = s.refs[i] as u32;
                if n > 31 {
                    return false;
                }
                if override_refs {
                    if self.ue() != n {
                        return false;
                    }
                } else if defaults[i] >= 0 && defaults[i] != n as i32 {
                    return false;
                } else {
                    defaults[i] = n as i32;
                }
                counts[i] = n + 1;
            }
            for i in 0..lists {
                if !self.modifications(counts[i], 1 << fb) {
                    return false;
                }
            }
            if ((ty == 0 && p.weighted != 0) || (ty == 1 && p.weighted_b == 1))
                && !self.weights(counts, lists)
            {
                return false;
            }
        }
        if id.idr {
            id.marking = self.get(2);
        } else if ref_flag && !self.marking() {
            return false;
        }
        let cabac = p.cabac != 0;
        if cabac && ty != 2 && self.ue() > 2 {
            return false;
        }
        let qp = self.se();
        if qp != s.qp_delta as i32
            || qp < -(p.init_qp as i32 + 26)
            || qp > 51 - (p.init_qp as i32 + 26)
        {
            return false;
        }
        if p.deblock != 0 {
            let disable = self.ue();
            if disable > 2 {
                return false;
            }
            if disable != 1 && !(-6..=6).contains(&self.se()) {
                return false;
            }
            if disable != 1 && !(-6..=6).contains(&self.se()) {
                return false;
            }
        }
        if self.err || self.count != s.bit_offset as u32 {
            return false;
        }
        if cabac {
            while self.left != 0 {
                if self.get(1) == 0 {
                    return false;
                }
            }
            if self.pos == self.b.len() {
                return false;
            }
            self.terminal = true;
        }
        let mut remaining = self.left as usize;
        while !self.err && self.pos < self.b.len() {
            self.byte = self.byte();
            remaining += 8;
        }
        let mut trailing = 1;
        while self.byte != 0 && self.byte & 1 == 0 {
            self.byte >>= 1;
            trailing += 1;
        }
        !self.err && (cabac || remaining > trailing)
    }
}

fn level(p: &Picture, w: u32, h: u32) -> Option<(u32, u32)> {
    let table = [
        (30, 1620, 8100),
        (31, 3600, 18000),
        (32, 5120, 20480),
        (40, 8192, 32768),
        (42, 8704, 34816),
        (50, 22080, 110400),
        (51, 36864, 184320),
    ];
    table
        .iter()
        .skip(if p.min_bipred != 0 { 1 } else { 0 })
        .find_map(|&(idc, fs, max)| {
            let (w, h, refs) = (w as u64, h as u64, p.refs as u64);
            (w * h <= fs && w * w <= 8 * fs && h * h <= 8 * fs && w * h * refs <= max)
                .then_some((idc, (max / (w * h)).min(16) as u32))
        })
}
fn valid(p: &Picture, profile: Profile) -> bool {
    if p.depth_y != 0
        || p.depth_uv != 0
        || p.chroma != 1
        || p.residual != 0
        || p.frame_only == 0
        || p.mb_aff != 0
        || p.log_frame > 12
        || p.poc > 2
        || p.poc == 1
        || (p.poc == 0 && p.log_poc > 12)
        || p.refs > 16
        || p.invalid_curr != 0
        || p.slice_groups != 0
        || p.field != 0
        || p.redundant != 0
        || p.weighted_b > 2
        || !(-26..=25).contains(&p.init_qp)
        || !(-26..=25).contains(&p.init_qs)
        || !(-12..=12).contains(&p.chroma_qp)
        || !(-12..=12).contains(&p.second_chroma_qp)
    {
        return false;
    }
    (profile == Profile::High || (p.transform == 0 && p.chroma_qp == p.second_chroma_qp))
        && (!profile.baseline() || (p.cabac == 0 && p.weighted == 0 && p.weighted_b == 0))
}
fn nal_span(mut b: &[u8]) -> &[u8] {
    let mut n = b.iter().take_while(|&&v| v == 0).count();
    if n >= 2 && n < b.len() && b[n] == 1 {
        n += 1;
    } else {
        n = 0;
    }
    b = &b[n..];
    while b.last() == Some(&0) {
        b = &b[..b.len() - 1];
    }
    b
}
// `slice_at` must return immutable spans valid and borrowed for 'a.
unsafe fn make_au<'a>(
    p: &'a Picture,
    iq: Option<&Iq>,
    n: usize,
    profile: Profile,
    legacy: bool,
    slice_at: impl Fn(usize) -> Slice,
) -> Result<AnnexB<'a>, i32> {
    if !valid(p, profile) {
        return Err(EINVAL);
    }
    let high = profile == Profile::High;
    if high && iq.is_none() {
        return Err(EINVAL);
    }
    let mut scaling = false;
    if let Some(iq) = iq {
        for i in 0..6 + 2 * p.transform as usize {
            for &v in scale_list(iq, i) {
                if v == 0 || (!high && v != 16) {
                    return Err(EINVAL);
                }
                scaling |= v != 16;
            }
        }
    }
    let w = p.width as u32 + 1;
    let h = p.height as u32 + 1;
    let (lev, dpb) = level(p, w, h).ok_or(EINVAL)?;
    if n == 0
        || n as u64 > w as u64 * h as u64
        || (!profile.baseline() && lev >= 31 && p.min_bipred == 0)
    {
        return Err(EINVAL);
    }
    let mut spans = Vec::new();
    spans.try_reserve_exact(n).map_err(|_| ENOMEM)?;
    let mut total = 0;
    let mut defaults = [-1, -1];
    let mut first = PictureId::default();
    let mut previous = 0;
    for i in 0..n {
        let s = slice_at(i);
        if s.data.is_null()
            || s.flag != 0
            || s.size != s.declared_size as usize
            || (i > 0 && s.first_mb <= previous)
            || (i == 0 && s.first_mb != 0)
            || s.first_mb as u32 >= w * h
        {
            return Err(EINVAL);
        }
        if s.size > LIMIT - total {
            return Err(EOVERFLOW);
        }
        // SAFETY: the caller supplies a readable, immutable span per entry.
        let nal = nal_span(unsafe { std::slice::from_raw_parts(s.data, s.size) });
        let mut id = PictureId::default();
        if nal.len() < 2 || !Reader::new(nal).header(p, &s, profile, legacy, &mut id, &mut defaults)
        {
            return Err(EINVAL);
        }
        if i == 0 {
            first = id;
        } else if id != first {
            return Err(EINVAL);
        }
        if nal.len() + START.len() > LIMIT - total {
            return Err(EOVERFLOW);
        }
        total += nal.len() + START.len();
        spans.push(nal);
        previous = s.first_mb;
    }
    let mut ps = Vec::new();
    ps.try_reserve_exact(2 * (5 + 2 * PS_BYTES))
        .map_err(|_| ENOMEM)?;
    parameters(
        &mut ps, p, profile, lev, dpb, first.pps, defaults, iq, scaling, legacy,
    );
    AnnexB::new(ps, spans, LIMIT, EOVERFLOW)
}
#[cfg(feature = "va-abi")]
mod va {
    use super::{make_au, Iq, Picture, Profile, Slice, EINVAL, ENOTSUP};
    use crate::va_abi::{
        _VAPictureParameterBufferH264__bindgen_ty_1__bindgen_ty_1 as SeqBits,
        _VAPictureParameterBufferH264__bindgen_ty_2__bindgen_ty_1 as PicBits,
        VAIQMatrixBufferH264, VAPictureParameterBufferH264, VAProfile,
        VAProfileH264Baseline as BASELINE, VAProfileH264ConstrainedBaseline as CONSTRAINED_BASELINE,
        VAProfileH264High as HIGH, VAProfileH264Main as MAIN,
        VASliceParameterBufferH264, VA_PICTURE_H264_BOTTOM_FIELD, VA_PICTURE_H264_INVALID,
        VA_PICTURE_H264_TOP_FIELD,
    };
    use core::ptr::{addr_of, null_mut};

    #[repr(C)]
    pub struct VaSlice {
        param: VASliceParameterBufferH264,
        data: *const u8,
        size: usize,
    }

    unsafe fn project_picture(p: *const VAPictureParameterBufferH264) -> Picture {
        // Do not borrow/copy the entire VA record: unused fields may be unwritten.
        unsafe {
            let seq = addr_of!((*p).seq_fields.bits);
            let pic = addr_of!((*p).pic_fields.bits);
            Picture {
                width: (*p).picture_width_in_mbs_minus1,
                height: (*p).picture_height_in_mbs_minus1,
                frame_num: (*p).frame_num,
                depth_y: (*p).bit_depth_luma_minus8,
                depth_uv: (*p).bit_depth_chroma_minus8,
                refs: (*p).num_ref_frames,
                slice_groups: (*p).num_slice_groups_minus1,
                init_qp: (*p).pic_init_qp_minus26,
                init_qs: (*p).pic_init_qs_minus26,
                chroma_qp: (*p).chroma_qp_index_offset,
                second_chroma_qp: (*p).second_chroma_qp_index_offset,
                invalid_curr: u32::from(
                    (*p).CurrPic.flags
                        & (VA_PICTURE_H264_INVALID | VA_PICTURE_H264_TOP_FIELD | VA_PICTURE_H264_BOTTOM_FIELD)
                        != 0,
                ),
                chroma: SeqBits::chroma_format_idc_raw(seq) as u16,
                residual: SeqBits::residual_colour_transform_flag_raw(seq) as u16,
                gaps: SeqBits::gaps_in_frame_num_value_allowed_flag_raw(seq) as u16,
                frame_only: SeqBits::frame_mbs_only_flag_raw(seq) as u16,
                mb_aff: SeqBits::mb_adaptive_frame_field_flag_raw(seq) as u16,
                direct: SeqBits::direct_8x8_inference_flag_raw(seq) as u16,
                min_bipred: SeqBits::MinLumaBiPredSize8x8_raw(seq) as u16,
                log_frame: SeqBits::log2_max_frame_num_minus4_raw(seq) as u16,
                poc: SeqBits::pic_order_cnt_type_raw(seq) as u16,
                log_poc: SeqBits::log2_max_pic_order_cnt_lsb_minus4_raw(seq) as u16,
                cabac: PicBits::entropy_coding_mode_flag_raw(pic) as u16,
                weighted: PicBits::weighted_pred_flag_raw(pic) as u16,
                weighted_b: PicBits::weighted_bipred_idc_raw(pic) as u16,
                transform: PicBits::transform_8x8_mode_flag_raw(pic) as u16,
                field: PicBits::field_pic_flag_raw(pic) as u16,
                constrained: PicBits::constrained_intra_pred_flag_raw(pic) as u16,
                poc_present: PicBits::pic_order_present_flag_raw(pic) as u16,
                deblock: PicBits::deblocking_filter_control_present_flag_raw(pic) as u16,
                redundant: PicBits::redundant_pic_cnt_present_flag_raw(pic) as u16,
                reference: PicBits::reference_pic_flag_raw(pic) as u16,
            }
        }
    }

    unsafe fn project_slice(s: *const VaSlice) -> Slice {
        unsafe {
            let kind = (*s).param.slice_type;
            let refs = match kind {
                0 | 5 => [(*s).param.num_ref_idx_l0_active_minus1, 0],
                1 | 6 => [
                    (*s).param.num_ref_idx_l0_active_minus1,
                    (*s).param.num_ref_idx_l1_active_minus1,
                ],
                _ => [0; 2],
            };
            Slice {
                data: (*s).data,
                size: (*s).size,
                declared_size: (*s).param.slice_data_size,
                flag: (*s).param.slice_data_flag,
                bit_offset: (*s).param.slice_data_bit_offset,
                first_mb: (*s).param.first_mb_in_slice,
                qp_delta: (*s).param.slice_qp_delta,
                kind,
                refs,
            }
        }
    }

    unsafe fn dispatch(
        profile: Option<Profile>,
        legacy: bool,
        pic: *const VAPictureParameterBufferH264,
        iq: *const VAIQMatrixBufferH264,
        slices: *const VaSlice,
        n: usize,
        out: *mut *mut u8,
        size: *mut usize,
    ) -> i32 {
        if out.is_null() || size.is_null() {
            return EINVAL;
        }
        unsafe {
            out.write(null_mut());
            size.write(0);
        }
        let Some(profile) = profile else {
            return ENOTSUP;
        };
        if pic.is_null() || slices.is_null() || n == 0 {
            return EINVAL;
        }
        unsafe {
            let p = project_picture(pic);
            let iq = if iq.is_null() {
                None
            } else {
                Some(Iq {
                    m4: (*iq).ScalingList4x4,
                    m8: if p.transform != 0 {
                        (*iq).ScalingList8x8
                    } else {
                        [[0; 64]; 2]
                    },
                })
            };
            // `make_au` validates the count before requesting any slice.
            match make_au(&p, iq.as_ref(), n, profile, legacy, |i| project_slice(slices.add(i))) {
                Ok(au) => au.publish(out, size),
                Err(e) => e,
            }
        }
    }

    /// # Safety
    /// VA records, slice spans and nonnull output slots must follow `h264_ext.h`.
    #[no_mangle]
    pub unsafe extern "C" fn cc_h264_au_profile(
        profile: VAProfile,
        pic: *const VAPictureParameterBufferH264,
        iq: *const VAIQMatrixBufferH264,
        slices: *const VaSlice,
        n: usize,
        out: *mut *mut u8,
        size: *mut usize,
    ) -> i32 {
        let profile = match profile {
            BASELINE => Some(Profile::Baseline(false)),
            CONSTRAINED_BASELINE => Some(Profile::Baseline(true)),
            MAIN => Some(Profile::Main),
            HIGH => Some(Profile::High),
            _ => None,
        };
        unsafe { dispatch(profile, false, pic, iq, slices, n, out, size) }
    }

    /// # Safety
    /// VA records, slice spans and nonnull output slots must follow `bridge.h`.
    #[no_mangle]
    pub unsafe extern "C" fn cc_h264_au(
        pic: *const VAPictureParameterBufferH264,
        iq: *const VAIQMatrixBufferH264,
        slices: *const VaSlice,
        n: usize,
        out: *mut *mut u8,
        size: *mut usize,
    ) -> i32 {
        unsafe { dispatch(Some(Profile::Baseline(true)), true, pic, iq, slices, n, out, size) }
    }
}
