//! H.265 syntax/VA translation, independent std-only implementation.
//! No decode, file access, or hardware fallback: opaque EBSP VCL NALs are
//! validated against VA parameters before publication, with a borrowed
//! single-P VCL span for synchronous length4 submission.

use crate::au_output::{AnnexB, START};
use std::os::raw::{c_int, c_void};

unsafe extern "C" {
    fn memchr(buf: *const c_void, byte: c_int, len: usize) -> *mut c_void;
}

const AU_LIMIT: usize = 64 * 1024 * 1024;
const PS_BYTES: usize = 2304;
const MAX_REFS: usize = 15;
const UHD: (u16, u16) = (3840, 2160);
#[cfg(feature = "va-abi")]
const MAIN10_REORDER_DPB_MINUS1: u8 = 4;
const MAIN10_REORDER_DEPTH: u8 = 2;

pub(crate) fn main10_reordered_poc_valid(poc: i32, log2_poc_minus4: u8) -> bool {
    // The IDR epoch starts at zero. Keeping every POC in this half-range
    // makes the full POC equal to the validated VCL LSB without wrap.
    log2_poc_minus4 <= 12 && (0..(1 << (log2_poc_minus4 + 3))).contains(&poc)
}

struct Ref {
    picture_id: u32,
    poc: i32,
    flags: u32,
}
impl Ref {
    fn flagged_invalid(flags: u32) -> bool {
        flags & 1 != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Iq {
    m4: [[u8; 16]; 6],
    m8: [[u8; 64]; 6],
    m16: [[u8; 64]; 6],
    m32: [[u8; 64]; 2],
    dc16: [u8; 6],
    dc32: [u8; 2],
}

struct Pic {
    current: Ref,
    refs: [Ref; MAX_REFS],
    width: u16,
    height: u16,
    flags: u32,
    hdr: u32,
    dpb: u8,
    depth_luma: u8,
    depth_chroma: u8,
    min_cb: u8,
    diff_cb: u8,
    min_tb: u8,
    diff_tb: u8,
    max_intra: u8,
    max_inter: u8,
    init_qp: i8,
    cb_qp: i8,
    cr_qp: i8,
    diff_qp: u8,
    merge: u8,
    log2_poc: u8,
    nrps: u8,
    nlt: u8,
    l0: u8,
    l1: u8,
    beta: i8,
    tc: i8,
    extra: u8,
    st_rps_bits: u32,
    iq: Iq,
}

struct Slice {
    data_size: u32,
    data_flag: u32,
    byte_offset: u32,
    address: u32,
    refs: [[u8; 15]; 2],
    flags: u32,
    collocated: u8,
    l0: u8,
    l1: u8,
    qp: i8,
    cb: i8,
    cr: i8,
    beta: i8,
    tc: i8,
    merge: u8,
    entries: u16,
    emu: u16,
    data: *const u8,
    size: usize,
}
impl Slice {
    fn flag(&self, shift: u32) -> u32 {
        (self.flags >> shift) & 1
    }
    fn ty(&self) -> u32 {
        (self.flags >> 2) & 3
    }
}
impl Pic {
    fn flag(&self, shift: u32) -> u32 {
        (self.flags >> shift) & 1
    }
    fn hdr(&self, shift: u32) -> u32 {
        (self.hdr >> shift) & 1
    }
}

fn pack_geometry(p: &Pic, depth: u32) -> Result<Geometry, i32> {
    let g = check_picture(p, depth)?;
    if p.flag(4) != 0 && (p.iq.dc16.contains(&0) || p.iq.dc32.contains(&0)) {
        return Err(-22);
    }
    Ok(g)
}

// The slice must refer to immutable bytes borrowed for 'a.
unsafe fn validate_slice_span<'a>(
    p: &Pic,
    g: &Geometry,
    s: &Slice,
    size: usize,
    first: bool,
    last: bool,
    reorder: bool,
) -> Result<(&'a [u8], SliceHeader), i32> {
    if size > AU_LIMIT - START.len() || s.size > AU_LIMIT - size - START.len() {
        return Err(-7);
    }
    if s.flag(0) != u32::from(last)
        || s.data.is_null()
        || s.size < 4
        || s.size != s.data_size as usize
        || s.byte_offset < 3
        || s.byte_offset as usize >= s.size
    {
        return Err(-22);
    }
    let data = unsafe { std::slice::from_raw_parts(s.data, s.size) };
    let h = check_slice(p, g, s, data, first, reorder)?;
    Ok((data, h))
}

// `slice_at` must return immutable spans valid and borrowed for 'a.
unsafe fn pack<'a>(
    p: &'a Pic,
    count: usize,
    depth: u32,
    reorder: bool,
    length4: bool,
    prefix_only: bool,
    slice_at: impl Fn(usize) -> Slice,
) -> Result<AnnexB<'a>, i32> {
    let g = pack_geometry(p, depth)?;
    if count == 0 || count > g.ctbs {
        return Err(-22);
    }
    let mut first: Option<SliceHeader> = None;
    let mut prev_addr = 0;
    let mut size = 0usize;
    let mut nals = Vec::new();
    nals.try_reserve_exact(count).map_err(|_| -12)?;
    for i in 0..count {
        let s = slice_at(i);
        let (data, h) =
            unsafe { validate_slice_span(p, &g, &s, size, i == 0, i + 1 == count, reorder)? };
        let address = h.address;
        if let Some(first) = &first {
            if h.address <= prev_addr
                || h.pps_id != first.pps_id
                || h.ty != first.ty
                || h.nal_type != first.nal_type
                || h.rps.members != first.rps.members
                || h.rps.before != first.rps.before
                || h.rps.after != first.rps.after
            {
                return Err(-22);
            }
        } else {
            first = Some(h);
        }
        prev_addr = address;
        size += START.len() + s.size; // bounded by AU_LIMIT above
        nals.push(data);
    }
    let first = first.ok_or(-22)?;
    if prefix_only && first.ty != 1 {
        return Err(-95);
    }
    // The reordered Main10 stream accepts an independent IDR_N_LP and
    // ordinary trailing P/B pictures. The inter RPS and both active lists
    // have already been checked against the original VCL.
    if reorder && depth == 2 && !reordered_slice_supported(p, &first) {
        return Err(-95);
    }
    let inputs = ParameterSetInputs::from_picture(p, first.pps_id);
    let reorder_depth = match (reorder, depth) {
        (true, 2) => MAIN10_REORDER_DEPTH,
        (true, _) => p.dpb,
        _ => 0,
    };
    let headers = parameter_sets(&inputs, if depth == 2 { 2 } else { 1 }, reorder_depth, length4)?;
    AnnexB::new(headers, nals, AU_LIMIT, -7)
}

fn reordered_slice_supported(p: &Pic, first: &SliceHeader) -> bool {
    match (first.nal_type, first.ty) {
        (20, 2) if p.refs.iter().all(|r| Ref::flagged_invalid(r.flags)) => true,
        (0 | 1, 1) => true,
        (0 | 1, 0) => p.flag(18) == 0,
        _ => false,
    }
}

struct Writer {
    bytes: [u8; PS_BYTES],
    bits: usize,
}
impl Default for Writer {
    fn default() -> Self {
        Self {
            bytes: [0; PS_BYTES],
            bits: 0,
        }
    }
}
impl Writer {
    fn put(&mut self, value: u32, len: u32) {
        for n in (0..len).rev() {
            let bit = self.bits;
            self.bits += 1;
            self.bytes[bit / 8] |= (((value >> n) & 1) as u8) << (7 - bit % 8);
        }
    }
    fn ue(&mut self, value: u32) {
        let n = value + 1;
        let len = bit_width(n);
        self.put(0, len - 1);
        self.put(n, len);
    }
    fn se(&mut self, value: i32) {
        self.ue(if value > 0 {
            (2 * value - 1) as u32
        } else {
            (-2 * value) as u32
        });
    }
}
fn bit_width(n: u32) -> u32 {
    32 - n.leading_zeros()
}

fn put_header(dest: &mut Vec<u8>, nal_type: u32, mut w: Writer, length4: bool) {
    let prefix = dest.len();
    dest.extend_from_slice(START);
    dest.push((nal_type << 1) as u8);
    dest.push(1);
    w.put(1, 1);
    let mut zeros = 0;
    for &byte in w.bytes.iter().take((w.bits + 7) / 8) {
        if zeros == 2 && byte <= 3 {
            dest.push(3);
            zeros = 0;
        }
        dest.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    if length4 {
        let len = (dest.len() - prefix - START.len()) as u32; // PS_BYTES-bounded EBSP
        dest[prefix..prefix + START.len()].copy_from_slice(&len.to_be_bytes());
    }
}
fn profile_tier_level(w: &mut Writer, idc: u32, uhd_main10: bool) {
    w.put(u32::from(uhd_main10), 3);
    w.put(idc, 5);
    w.put(1 << (31 - idc), 32);
    w.put(0xb, 4);
    w.put(0, 32);
    w.put(0, 12);
    w.put(if uhd_main10 { 156 } else { 153 }, 8);
}
fn ordering(w: &mut Writer, dpb: u8, reorder_depth: u8) {
    w.put(0, 1);
    w.ue(dpb as u32);
    w.ue(reorder_depth as u32);
    w.ue(0);
}
fn scaling_matrix(w: &mut Writer, raster: &[u8], n: usize, dc: i32) {
    let mut previous = if dc < 0 { 8 } else { dc };
    w.put(1, 1);
    if dc >= 0 {
        w.se(dc - 8);
    }
    for diag in 0..2 * n - 1 {
        let start = if diag < n { 0 } else { diag - (n - 1) };
        for x in start..=diag.min(n - 1) {
            let coeff = raster[(diag - x) * n + x] as i32;
            let delta = coeff - previous;
            w.se(if delta > 127 {
                delta - 256
            } else if delta < -128 {
                delta + 256
            } else {
                delta
            });
            previous = coeff;
        }
    }
}
fn scaling_lists(w: &mut Writer, iq: &Iq) {
    for m in &iq.m4 {
        scaling_matrix(w, m, 4, -1);
    }
    for m in &iq.m8 {
        scaling_matrix(w, m, 8, -1);
    }
    for (i, m) in iq.m16.iter().enumerate() {
        scaling_matrix(w, m, 8, iq.dc16[i] as i32);
    }
    for (i, m) in iq.m32.iter().enumerate() {
        scaling_matrix(w, m, 8, iq.dc32[i] as i32);
    }
}
#[derive(PartialEq, Eq)]
struct ParameterSetInputs {
    width: u16,
    height: u16,
    pps_id: u32,
    flags: u32,
    hdr: u32,
    dpb: u8,
    depth_luma: u8,
    depth_chroma: u8,
    log2_poc: u8,
    min_cb: u8,
    diff_cb: u8,
    min_tb: u8,
    diff_tb: u8,
    max_inter: u8,
    max_intra: u8,
    nrps: u8,
    extra: u8,
    l0: u8,
    l1: u8,
    init_qp: i8,
    diff_qp: u8,
    cb_qp: i8,
    cr_qp: i8,
    beta: i8,
    tc: i8,
    merge: u8,
    iq: Option<Iq>,
}

impl ParameterSetInputs {
    fn from_picture(p: &Pic, pps_id: u32) -> Self {
        Self {
            width: p.width,
            height: p.height,
            pps_id,
            // Pic's normalized bit positions consumed by parameter_sets.
            // Scaling lists use iq.is_some() instead of the scaling flag.
            flags: p.flags & ((0x3f << 5) | (1 << 13) | (3 << 15)),
            hdr: p.hdr & (1 | (7 << 2) | (0xf << 6)),
            dpb: p.dpb,
            depth_luma: p.depth_luma,
            depth_chroma: p.depth_chroma,
            log2_poc: p.log2_poc,
            min_cb: p.min_cb,
            diff_cb: p.diff_cb,
            min_tb: p.min_tb,
            diff_tb: p.diff_tb,
            max_inter: p.max_inter,
            max_intra: p.max_intra,
            nrps: p.nrps,
            extra: p.extra,
            l0: p.l0,
            l1: p.l1,
            init_qp: p.init_qp,
            diff_qp: if p.flag(10) != 0 { p.diff_qp } else { 0 },
            cb_qp: p.cb_qp,
            cr_qp: p.cr_qp,
            beta: if p.hdr(9) == 0 { p.beta } else { 0 },
            tc: if p.hdr(9) == 0 { p.tc } else { 0 },
            merge: p.merge,
            iq: (p.flag(4) != 0).then(|| p.iq),
        }
    }

    fn flag(&self, shift: u32) -> u32 {
        (self.flags >> shift) & 1
    }

    fn hdr(&self, shift: u32) -> u32 {
        (self.hdr >> shift) & 1
    }
}

fn parameter_sets(p: &ParameterSetInputs, idc: u32, reorder_depth: u8, length4: bool) -> Result<Vec<u8>, i32> {
    // Use the validated UHD Main10 PTL for both low-delay and reordered streams.
    let uhd_main10 = idc == 2 && (p.width, p.height) == UHD;
    let mut dest = Vec::new();
    dest.try_reserve_exact(PS_BYTES * 3 / 2 + 256)
        .map_err(|_| -12)?;
    let mut v = Writer::default();
    v.put(0, 4);
    v.put(3, 2);
    v.put(0, 9);
    v.put(1, 1);
    v.put(0xffff, 16);
    profile_tier_level(&mut v, idc, uhd_main10);
    ordering(&mut v, p.dpb, reorder_depth);
    v.put(0, 6);
    v.ue(0);
    v.put(0, 2);
    put_header(&mut dest, 32, v, length4);

    let mut s = Writer::default();
    s.put(1, 8);
    profile_tier_level(&mut s, idc, uhd_main10);
    s.ue(0);
    s.ue(1);
    s.ue(p.width as u32);
    s.ue(p.height as u32);
    s.put(0, 1);
    s.ue(p.depth_luma as u32);
    s.ue(p.depth_chroma as u32);
    s.ue(p.log2_poc as u32);
    ordering(&mut s, p.dpb, reorder_depth);
    s.ue(p.min_cb as u32);
    s.ue(p.diff_cb as u32);
    s.ue(p.min_tb as u32);
    s.ue(p.diff_tb as u32);
    s.ue(p.max_inter as u32);
    s.ue(p.max_intra as u32);
    s.put(u32::from(p.iq.is_some()), 1);
    if let Some(iq) = &p.iq {
        s.put(1, 1);
        scaling_lists(&mut s, iq);
    }
    s.put(p.flag(6), 1);
    s.put(p.hdr(7), 1);
    s.put(0, 1);
    s.ue(p.nrps as u32);
    for i in 0..p.nrps {
        if i != 0 {
            s.put(0, 1);
        }
        s.ue(0);
        s.ue(0);
    }
    s.put(0, 1);
    s.put(p.hdr(2), 1);
    s.put(p.flag(7), 1);
    s.put(0, 2);
    put_header(&mut dest, 33, s, length4);

    let mut q = Writer::default();
    q.ue(p.pps_id);
    q.ue(0);
    q.put(0, 1);
    q.put(p.hdr(4), 1);
    q.put(p.extra as u32, 3);
    q.put(p.flag(8), 1);
    q.put(p.hdr(3), 1);
    q.ue(p.l0 as u32);
    q.ue(p.l1 as u32);
    q.se(p.init_qp as i32);
    q.put(p.flag(9), 1);
    q.put(p.flag(5), 1);
    q.put(p.flag(10), 1);
    if p.flag(10) != 0 {
        q.ue(p.diff_qp as u32);
    }
    q.se(p.cb_qp as i32);
    q.se(p.cr_qp as i32);
    q.put(p.hdr(6), 1);
    q.put(0, 2);
    q.put(p.flag(13), 1);
    q.put(0, 1);
    q.put(p.flag(15), 1);
    q.put(p.flag(16), 1);
    q.put(1, 1);
    q.put(p.hdr(8), 1);
    q.put(p.hdr(9), 1);
    if p.hdr(9) == 0 {
        q.se(p.beta as i32);
        q.se(p.tc as i32);
    }
    q.put(0, 1);
    q.put(p.hdr(0), 1);
    q.ue(p.merge as u32);
    q.put(0, 2);
    put_header(&mut dest, 34, q, length4);
    Ok(dest)
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    bit: usize,
    limit: usize,
    byte: u8,
    zeros: u32,
    escapes: u32,
    bad: bool,
}
impl<'a> Reader<'a> {
    fn new(data: &'a [u8], offset: u32) -> Self {
        Self {
            data,
            pos: 2,
            bit: 0,
            limit: (offset as usize - 2) * 8,
            byte: 0,
            zeros: 0,
            escapes: 0,
            bad: false,
        }
    }
    fn get(&mut self, len: u32) -> u32 {
        let mut value = 0;
        for _ in 0..len {
            if self.bad {
                break;
            }
            if self.bit == self.limit {
                self.bad = true;
                break;
            }
            if self.bit % 8 == 0 {
                if self.pos == self.data.len() {
                    self.bad = true;
                    break;
                }
                self.byte = self.data[self.pos];
                self.pos += 1;
                if self.zeros == 2 && self.byte <= 3 {
                    if self.byte != 3 || self.pos == self.data.len() || self.data[self.pos] > 3 {
                        self.bad = true;
                        break;
                    }
                    self.escapes += 1;
                    self.zeros = 0;
                    self.byte = self.data[self.pos];
                    self.pos += 1;
                }
                self.zeros = if self.byte == 0 { self.zeros + 1 } else { 0 };
            }
            value = (value << 1) | ((self.byte >> (7 - self.bit % 8)) & 1) as u32;
            self.bit += 1;
        }
        value
    }
    fn ue(&mut self, max: u32) -> u32 {
        let mut count = 0;
        while self.get(1) == 0 && !self.bad {
            count += 1;
            if count > bit_width(max + 1) - 1 {
                self.bad = true;
                return 0;
            }
        }
        let value = (1 << count) - 1 + self.get(count);
        if value > max {
            self.bad = true;
        }
        if self.bad {
            0
        } else {
            value
        }
    }
    fn se(&mut self, max: u32) -> i32 {
        let code = self.ue(2 * max);
        if code & 1 != 0 {
            ((code + 1) / 2) as i32
        } else {
            -((code / 2) as i32)
        }
    }
}
fn range(value: i32, lo: i32, hi: i32) -> bool {
    value >= lo && value <= hi
}
struct Geometry {
    ctbs: usize,
    rows: usize,
}
fn check_picture(p: &Pic, depth: u32) -> Result<Geometry, i32> {
    let (w, h) = (p.width as u32, p.height as u32);
    let min_cb = 3 + p.min_cb as u32;
    let ctb = min_cb + p.diff_cb as u32;
    let min_tb = 2 + p.min_tb as u32;
    let max_tb = min_tb + p.diff_tb as u32;
    if p.depth_luma as u32 != depth
        || p.depth_chroma as u32 != depth
        || p.flags & 3 != 1
        || p.flag(2) != 0
        || p.flag(3) != 0
        || p.flag(14) != 0
        || p.flag(11) != 0
        || p.flag(12) != 0
        || p.hdr(5) != 0
        || p.hdr(10) != 0
        || p.hdr(1) != 0
        || p.nlt != 0
        || p.current.flags & 6 != 0
        || w > 4096
        || h > 2160
    {
        return Err(-95);
    }
    if w == 0
        || h == 0
        || min_cb > 6
        || !(4..=6).contains(&ctb)
        || (w | h) % (1 << min_cb) != 0
        || min_tb >= min_cb
        || max_tb > 5
        || max_tb > ctb
        || p.max_intra as u32 > ctb - min_tb
        || p.max_inter as u32 > ctb - min_tb
        || (p.flag(10) != 0 && p.diff_qp as u32 > ctb - min_cb)
        || p.merge as u32 > ctb - 2
        || p.log2_poc > 12
        || p.nrps > 64
        || p.extra > 7
        || p.l0 >= 15
        || p.l1 >= 15
        || !range(p.init_qp as i32, -26 - 6 * p.depth_luma as i32, 25)
        || !range(p.cb_qp as i32, -12, 12)
        || !range(p.cr_qp as i32, -12, 12)
        || !range(p.beta as i32, -6, 6)
        || !range(p.tc as i32, -6, 6)
        || p.current.picture_id == u32::MAX
        || Ref::flagged_invalid(p.current.flags)
    {
        return Err(-22);
    }
    let (area, max) = (w * h, 8912896);
    let dpb = if area <= max / 4 {
        16
    } else if area <= max / 2 {
        12
    } else if area <= 3 * (max / 4) {
        8
    } else {
        6
    };
    if p.dpb >= dpb {
        return Err(-95);
    }
    let block = 1 << ctb;
    let rows = (h as usize + block - 1) / block;
    Ok(Geometry {
        rows,
        ctbs: rows * ((w as usize + block - 1) / block),
    })
}

#[derive(Default)]
struct Rps {
    active: usize,
    before_count: usize,
    refs: [u8; MAX_REFS],
    members: u32,
    before: u32,
    after: u32,
}
fn parse_rps(r: &mut Reader<'_>, p: &Pic, reorder: bool) -> Result<Rps, i32> {
    if r.get(1) != 0 {
        return Err(-95);
    }
    let first = r.bit;
    if p.nrps != 0 && r.get(1) != 0 {
        return Err(-95);
    }
    let neg = r.ue(15) as usize;
    let pos = r.ue(15) as usize;
    if r.bad || neg + pos > p.dpb as usize {
        return Err(-22);
    }
    if pos != 0 && !reorder {
        return Err(-95);
    }
    let mut set = Rps::default();
    for side in 0..2 {
        let n = if side == 0 { neg } else { pos };
        let mut poc = p.current.poc as i64;
        for _ in 0..n {
            let delta = r.ue(32767) as i64 + 1;
            poc += if side == 0 { -delta } else { delta };
            let used = r.get(1);
            if r.bad {
                return Err(-22);
            }
            let j = p
                .refs
                .iter()
                .position(|x| x.flags & 1 == 0 && x.picture_id != u32::MAX && x.poc as i64 == poc)
                .ok_or(-22)?;
            set.members |= 1 << j;
            if used != 0 {
                if side == 0 {
                    set.before |= 1 << j;
                } else {
                    set.after |= 1 << j;
                }
                set.refs[set.active] = j as u8;
                set.active += 1;
            }
        }
        if side == 0 {
            set.before_count = set.active;
        }
    }
    if r.bad || r.bit - first != p.st_rps_bits as usize {
        return Err(-22);
    }
    Ok(set)
}
fn check_references(p: &Pic, set: &Rps) -> Result<(), i32> {
    for (i, r) in p.refs.iter().enumerate() {
        if r.flags & 0x4e != 0 {
            return Err(-95);
        }
        if (r.flags >> 4) & 1 != ((set.before >> i) & 1)
            || (r.flags >> 5) & 1 != ((set.after >> i) & 1)
        {
            return Err(-22);
        }
        if Ref::flagged_invalid(r.flags) || r.picture_id == u32::MAX {
            continue;
        }
        if r.picture_id == p.current.picture_id
            || r.poc == p.current.poc
            || set.members & (1 << i) == 0
        {
            return Err(-22);
        }
        if p.refs[..i].iter().any(|x| {
            !Ref::flagged_invalid(x.flags)
                && x.picture_id != u32::MAX
                && (x.picture_id == r.picture_id || x.poc == r.poc)
        }) {
            return Err(-22);
        }
    }
    Ok(())
}
fn inter_tail(
    r: &mut Reader<'_>,
    p: &Pic,
    s: &Slice,
    set: &Rps,
    temporal_mvp: u32,
    b: bool,
) -> Result<(), i32> {
    if set.active == 0 || set.active > 8 {
        return Err(-22);
    }
    let (mut l0, mut l1) = (p.l0 as u32, p.l1 as u32);
    if r.get(1) != 0 {
        l0 = r.ue(14);
        if b {
            l1 = r.ue(14);
        }
    }
    if l0 != s.l0 as u32 || (b && l1 != s.l1 as u32) {
        return Err(-22);
    }
    for list in 0..if b { 2 } else { 1 } {
        let modify = p.hdr(0) != 0 && set.active > 1 && r.get(1) != 0;
        for i in 0..(if list == 0 { l0 } else { l1 }) + 1 {
            let mut index = if modify {
                r.get(bit_width(set.active as u32 - 1))
            } else {
                i % set.active as u32
            };
            if index >= set.active as u32 {
                return Err(-22);
            }
            if list == 1 {
                index = (index + set.before_count as u32) % set.active as u32;
            }
            if s.refs[list][i as usize] != set.refs[index as usize] {
                return Err(-22);
            }
        }
    }
    if b && r.get(1) != s.flag(8) {
        return Err(-22);
    }
    if (if p.hdr(3) != 0 { r.get(1) } else { 0 }) != s.flag(9) {
        return Err(-22);
    }
    if temporal_mvp != 0 {
        let from_l0 = if b { r.get(1) } else { 1 };
        let limit = if from_l0 != 0 { l0 } else { l1 };
        let collocated = if limit != 0 { r.ue(limit) } else { 0 };
        if from_l0 != s.flag(12) || collocated != s.collocated as u32 {
            return Err(-22);
        }
    }
    if r.ue(4) != s.merge as u32 {
        Err(-22)
    } else {
        Ok(())
    }
}
struct SliceHeader {
    nal_type: u32,
    ty: u32,
    pps_id: u32,
    address: u32,
    rps: Rps,
}
fn has_start_prefix(data: &[u8]) -> bool {
    #[cfg(target_arch = "aarch64")]
    let data = {
        use core::arch::aarch64::{
            vdupq_n_u8, veorq_u8, vextq_u8, vld1q_u8_x4, vminq_u8, vminvq_u8, vorrq_u8,
        };

        let chunks = data.chunks_exact(64);
        // SAFETY: Advanced SIMD is baseline on the AArch64 Linux target.
        // Each load reads only its complete 64-byte chunk, at any alignment.
        unsafe {
            let ones = vdupq_n_u8(1);
            // Nonzero predecessors rule out a match before the slice starts.
            let mut prev = ones;
            let mask = |prev, curr| {
                let before = vorrq_u8(vextq_u8::<15>(prev, curr), vextq_u8::<14>(prev, curr));
                vorrq_u8(before, veorq_u8(curr, ones))
            };
            for chunk in chunks.clone() {
                let vectors = vld1q_u8_x4(chunk.as_ptr());
                // A lane is zero exactly when the current byte ends 00 00 01.
                let first = vminq_u8(mask(prev, vectors.0), mask(vectors.0, vectors.1));
                let last = vminq_u8(mask(vectors.1, vectors.2), mask(vectors.2, vectors.3));
                if vminvq_u8(vminq_u8(first, last)) == 0 {
                    return true;
                }
                prev = vectors.3;
            }
        }
        // Keep two predecessors for candidates ending in the scalar tail.
        let processed = data.len() - chunks.remainder().len();
        &data[processed.saturating_sub(2)..]
    };

    let mut next = 2;
    while next < data.len() {
        let tail = &data[next..];
        // SAFETY: tail is readable for tail.len() bytes.
        let hit = unsafe { memchr(tail.as_ptr().cast(), 1, tail.len()) };
        if hit.is_null() {
            return false;
        }
        // SAFETY: a nonnull result points into the same tail slice.
        let i = next + unsafe { hit.cast::<u8>().offset_from(tail.as_ptr()) } as usize;
        if data[i - 2..i] == [0, 0] {
            return true;
        }
        next = i + 1;
    }
    false
}

#[cfg(test)]
#[test]
fn start_prefix_scan_matches_windows() {
    let check = |data: &[u8]| {
        assert_eq!(
            has_start_prefix(data),
            data.windows(3).any(|w| w == [0, 0, 1]),
            "{data:02x?}"
        );
    };
    let mut bytes = [0; 7];
    for len in 0..=bytes.len() {
        for mut code in 0..3_usize.pow(len as u32) {
            for byte in &mut bytes[..len] {
                *byte = [0, 1, 3][code % 3];
                code /= 3;
            }
            check(&bytes[..len]);
        }
    }

    let mut storage = [0; 197];
    for offset in [0, 1, 3] {
        for len in 15..=194 {
            let data = &mut storage[offset..offset + len];
            data.fill(0);
            data[0] = 1;
            check(data);
            data[0] = 0;
            data[1] = 1;
            check(data);

            // Isolate each possible hit, including at vector and tail joins.
            data.fill(1);
            check(data);
            for start in 0..=len - 3 {
                data[start..start + 2].fill(0);
                check(data);
                data[start..start + 2].fill(1);
            }
        }
    }
}

fn check_slice(
    p: &Pic,
    g: &Geometry,
    s: &Slice,
    data: &[u8],
    first: bool,
    reorder: bool,
) -> Result<SliceHeader, i32> {
    if s.data_flag != 0 || s.flag(1) != 0 || data[0] & 0x81 != 0 || data[1] != 1 {
        return Err(-95);
    }
    let nal_type = (data[0] >> 1) as u32;
    let idr = nal_type == 19 || nal_type == 20;
    if nal_type > 1 && !idr {
        return Err(-95);
    }
    if (p.hdr(11) != 0) != idr
        || (p.hdr(12) != 0) != idr
        || (idr && (p.current.poc != 0 || p.st_rps_bits != 0))
    {
        return Err(-22);
    }
    let mut r = Reader::new(data, s.byte_offset);
    if r.get(1) != first as u32 {
        return Err(-22);
    }
    let main10_reordered = reorder && p.depth_luma == 2;
    if main10_reordered && !main10_reordered_poc_valid(p.current.poc, p.log2_poc) {
        return Err(-95);
    }
    if idr && r.get(1) != 0 && main10_reordered {
        return Err(-95);
    }
    let pps_id = r.ue(63);
    let address = if first {
        0
    } else {
        r.get(bit_width(g.ctbs as u32 - 1))
    };
    if address != s.address || address >= g.ctbs as u32 {
        return Err(-22);
    }
    r.get(p.extra as u32);
    let ty = r.ue(2);
    if ty == 0 && !reorder {
        return Err(if r.bad { -22 } else { -95 });
    }
    if ty != s.ty() || (idr && ty != 2) || (s.flags >> 4) & 3 != 0 {
        return Err(-22);
    }
    if p.hdr(4) != 0 && r.get(1) == 0 {
        return Err(-95);
    }
    let mut temporal_mvp = 0;
    let mut rps = Rps::default();
    if !idr {
        let poc_bits = p.log2_poc as u32 + 4;
        if r.get(poc_bits) != (p.current.poc as u32) & ((1 << poc_bits) - 1) {
            return Err(-22);
        }
        rps = parse_rps(&mut r, p, reorder)?;
        if p.hdr(2) != 0 {
            temporal_mvp = r.get(1);
        }
    }
    if temporal_mvp != s.flag(10) {
        return Err(-22);
    }
    let (mut sao_luma, mut sao_chroma) = (0, 0);
    if p.hdr(7) != 0 {
        sao_luma = r.get(1);
        sao_chroma = r.get(1);
    }
    if sao_luma != s.flag(6) || sao_chroma != s.flag(7) {
        return Err(-22);
    }
    if ty < 2 {
        inter_tail(&mut r, p, s, &rps, temporal_mvp, ty == 0)?;
    }
    let qp_delta = r.se(63);
    if qp_delta != s.qp as i32
        || !range(
            26 + p.init_qp as i32 + qp_delta,
            -6 * p.depth_luma as i32,
            51,
        )
    {
        return Err(-22);
    }
    if p.hdr(6) != 0 {
        let (cb, cr) = (r.se(12), r.se(12));
        if cb != s.cb as i32
            || cr != s.cr as i32
            || !range(cb + p.cb_qp as i32, -12, 12)
            || !range(cr + p.cr_qp as i32, -12, 12)
        {
            return Err(-22);
        }
    }
    let (mut disabled, mut beta, mut tc) = (p.hdr(9), p.beta as i32, p.tc as i32);
    if p.hdr(8) != 0 && r.get(1) != 0 {
        disabled = r.get(1);
        if disabled == 0 {
            beta = r.se(6);
            tc = r.se(6);
        }
    }
    if disabled != s.flag(11) || (disabled == 0 && (beta != s.beta as i32 || tc != s.tc as i32)) {
        return Err(-22);
    }
    let mut loop_filter = p.flag(16);
    if loop_filter != 0 && (sao_luma != 0 || sao_chroma != 0 || disabled == 0) {
        loop_filter = r.get(1);
    }
    if loop_filter != s.flag(13) {
        return Err(-22);
    }
    let mut entry_bytes = 0u64;
    if p.flag(15) != 0 {
        let entries = r.ue(g.rows as u32 - 1);
        if s.entries != 0 && s.entries as u32 != entries {
            return Err(-22);
        }
        if entries != 0 {
            let len = r.ue(31) + 1;
            for _ in 0..entries {
                if !r.bad {
                    entry_bytes += r.get(len) as u64 + 1;
                }
            }
        }
    }
    if r.get(1) != 1
        || r.get(((8 - r.bit % 8) % 8) as u32) != 0
        || r.bad
        || r.bit != r.limit
        || entry_bytes >= (data.len() - r.pos) as u64
        || (s.emu != 0 && s.emu as u32 != r.escapes)
    {
        return Err(-22);
    }
    // Include the final two header bytes, as a prefix may cross the boundary.
    if has_start_prefix(&data[r.pos - 2..]) {
        return Err(-22);
    }
    check_references(p, &rps)?;
    Ok(SliceHeader {
        nal_type,
        ty,
        pps_id,
        address,
        rps,
    })
}

#[cfg(feature = "va-abi")]
mod va {
    use super::{pack, Iq, Pic, Ref, Slice, MAIN10_REORDER_DPB_MINUS1, MAX_REFS, UHD};
    #[cfg(feature = "driver")]
    use super::{
        pack_geometry, parameter_sets, reordered_slice_supported, validate_slice_span,
        ParameterSetInputs, AU_LIMIT, MAIN10_REORDER_DEPTH, START,
    };
    use crate::va_abi::{
        cc_hevc_slice as VaSlice,
        _VAPictureParameterBufferHEVC__bindgen_ty_1__bindgen_ty_1 as PicBits,
        _VAPictureParameterBufferHEVC__bindgen_ty_2__bindgen_ty_1 as HdrBits,
        _VASliceParameterBufferHEVC__bindgen_ty_1__bindgen_ty_1 as SliceBits,
        VAIQMatrixBufferHEVC, VAPictureHEVC, VAPictureParameterBufferHEVC, VAProfile,
        VAProfileHEVCMain as MAIN, VAProfileHEVCMain10 as MAIN10,
    };
    use core::ptr::{addr_of, null_mut};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        AnnexB,
        Reordered,
        Length4,
        Prefix,
    }

    /// Identify the Main10 UHD length4 subset from the VA picture parameters,
    /// including on the first IDR. The full slice is checked during packing.
    ///
    /// # Safety
    /// A nonnull `pic` must point to initialized VA picture fields.
    pub(crate) unsafe fn hevc_main10_reorder_candidate(
        profile: VAProfile,
        pic: *const VAPictureParameterBufferHEVC,
        count: usize,
    ) -> bool {
        if profile != MAIN10 || pic.is_null() || count != 1 {
            return false;
        }
        unsafe {
            let bits = addr_of!((*pic).pic_fields.bits);
            ((*pic).pic_width_in_luma_samples, (*pic).pic_height_in_luma_samples) == UHD
                && (*pic).bit_depth_luma_minus8 == 2
                && (*pic).bit_depth_chroma_minus8 == 2
                && (*pic).sps_max_dec_pic_buffering_minus1 == MAIN10_REORDER_DPB_MINUS1
                && PicBits::entropy_coding_sync_enabled_flag_raw(bits) != 0
                && PicBits::NoPicReorderingFlag_raw(bits) == 0
        }
    }

    unsafe fn project_ref(p: *const VAPictureHEVC) -> Ref {
        unsafe {
            let flags = (*p).flags;
            let picture_id = if Ref::flagged_invalid(flags) {
                u32::MAX
            } else {
                (*p).picture_id
            };
            Ref {
                picture_id,
                // An invalid or absent reference's POC is not consumed.
                poc: if picture_id == u32::MAX { 0 } else { (*p).pic_order_cnt },
                flags,
            }
        }
    }

    unsafe fn project_picture(
        p: *const VAPictureParameterBufferHEVC,
        iq: *const VAIQMatrixBufferHEVC,
    ) -> Pic {
        // Only project used fields, never copy a whole VA union or record.
        // These shifts are the packer's own normalized bit positions.
        unsafe {
            let f = addr_of!((*p).pic_fields.bits);
            let h = addr_of!((*p).slice_parsing_fields.bits);
            let scaling = PicBits::scaling_list_enabled_flag_raw(f);
            let flags = PicBits::chroma_format_idc_raw(f)
                | PicBits::separate_colour_plane_flag_raw(f) << 2
                | PicBits::pcm_enabled_flag_raw(f) << 3
                | scaling << 4
                | PicBits::transform_skip_enabled_flag_raw(f) << 5
                | PicBits::amp_enabled_flag_raw(f) << 6
                | PicBits::strong_intra_smoothing_enabled_flag_raw(f) << 7
                | PicBits::sign_data_hiding_enabled_flag_raw(f) << 8
                | PicBits::constrained_intra_pred_flag_raw(f) << 9
                | PicBits::cu_qp_delta_enabled_flag_raw(f) << 10
                | PicBits::weighted_pred_flag_raw(f) << 11
                | PicBits::weighted_bipred_flag_raw(f) << 12
                | PicBits::transquant_bypass_enabled_flag_raw(f) << 13
                | PicBits::tiles_enabled_flag_raw(f) << 14
                | PicBits::entropy_coding_sync_enabled_flag_raw(f) << 15
                | PicBits::pps_loop_filter_across_slices_enabled_flag_raw(f) << 16
                | PicBits::loop_filter_across_tiles_enabled_flag_raw(f) << 17
                | PicBits::NoBiPredFlag_raw(f) << 18;
            let hdr = HdrBits::lists_modification_present_flag_raw(h)
                | HdrBits::long_term_ref_pics_present_flag_raw(h) << 1
                | HdrBits::sps_temporal_mvp_enabled_flag_raw(h) << 2
                | HdrBits::cabac_init_present_flag_raw(h) << 3
                | HdrBits::output_flag_present_flag_raw(h) << 4
                | HdrBits::dependent_slice_segments_enabled_flag_raw(h) << 5
                | HdrBits::pps_slice_chroma_qp_offsets_present_flag_raw(h) << 6
                | HdrBits::sample_adaptive_offset_enabled_flag_raw(h) << 7
                | HdrBits::deblocking_filter_override_enabled_flag_raw(h) << 8
                | HdrBits::pps_disable_deblocking_filter_flag_raw(h) << 9
                | HdrBits::slice_segment_header_extension_present_flag_raw(h) << 10
                | HdrBits::RapPicFlag_raw(h) << 11
                | HdrBits::IdrPicFlag_raw(h) << 12
                | HdrBits::IntraPicFlag_raw(h) << 13;
            let iq = if scaling != 0 && !iq.is_null() {
                Iq {
                    m4: (*iq).ScalingList4x4,
                    m8: (*iq).ScalingList8x8,
                    m16: (*iq).ScalingList16x16,
                    m32: (*iq).ScalingList32x32,
                    dc16: (*iq).ScalingListDC16x16,
                    dc32: (*iq).ScalingListDC32x32,
                }
            } else {
                Iq {
                    m4: [[0; 16]; 6],
                    m8: [[0; 64]; 6],
                    m16: [[0; 64]; 6],
                    m32: [[0; 64]; 2],
                    dc16: [0; 6],
                    dc32: [0; 2],
                }
            };
            Pic {
                current: project_ref(addr_of!((*p).CurrPic)),
                refs: core::array::from_fn(|i| project_ref(addr_of!((*p).ReferenceFrames[i]))),
                width: (*p).pic_width_in_luma_samples,
                height: (*p).pic_height_in_luma_samples,
                flags,
                hdr,
                dpb: (*p).sps_max_dec_pic_buffering_minus1,
                depth_luma: (*p).bit_depth_luma_minus8,
                depth_chroma: (*p).bit_depth_chroma_minus8,
                min_cb: (*p).log2_min_luma_coding_block_size_minus3,
                diff_cb: (*p).log2_diff_max_min_luma_coding_block_size,
                min_tb: (*p).log2_min_transform_block_size_minus2,
                diff_tb: (*p).log2_diff_max_min_transform_block_size,
                max_intra: (*p).max_transform_hierarchy_depth_intra,
                max_inter: (*p).max_transform_hierarchy_depth_inter,
                init_qp: (*p).init_qp_minus26,
                cb_qp: (*p).pps_cb_qp_offset,
                cr_qp: (*p).pps_cr_qp_offset,
                diff_qp: (*p).diff_cu_qp_delta_depth,
                merge: (*p).log2_parallel_merge_level_minus2,
                log2_poc: (*p).log2_max_pic_order_cnt_lsb_minus4,
                nrps: (*p).num_short_term_ref_pic_sets,
                nlt: (*p).num_long_term_ref_pic_sps,
                l0: (*p).num_ref_idx_l0_default_active_minus1,
                l1: (*p).num_ref_idx_l1_default_active_minus1,
                beta: (*p).pps_beta_offset_div2,
                tc: (*p).pps_tc_offset_div2,
                extra: (*p).num_extra_slice_header_bits,
                st_rps_bits: (*p).st_rps_bits,
                iq,
            }
        }
    }

    unsafe fn project_slice(s: *const VaSlice, p: &Pic) -> Slice {
        unsafe {
            let q = addr_of!((*s).param);
            let f = addr_of!((*q).LongSliceFlags.fields);
            let ty = SliceBits::slice_type_raw(f);
            let mvp = SliceBits::slice_temporal_mvp_enabled_flag_raw(f);
            let deblock_disabled = SliceBits::slice_deblocking_filter_disabled_flag_raw(f);
            let flags = SliceBits::LastSliceOfPic_raw(f)
                | SliceBits::dependent_slice_segment_flag_raw(f) << 1
                | ty << 2
                | SliceBits::color_plane_id_raw(f) << 4
                | SliceBits::slice_sao_luma_flag_raw(f) << 6
                | SliceBits::slice_sao_chroma_flag_raw(f) << 7
                | SliceBits::mvd_l1_zero_flag_raw(f) << 8
                | SliceBits::cabac_init_flag_raw(f) << 9
                | mvp << 10
                | deblock_disabled << 11
                | SliceBits::collocated_from_l0_flag_raw(f) << 12
                | SliceBits::slice_loop_filter_across_slices_enabled_flag_raw(f) << 13;
            let l0 = if ty < 2 { (*q).num_ref_idx_l0_active_minus1 } else { 0 };
            let l1 = if ty == 0 { (*q).num_ref_idx_l1_active_minus1 } else { 0 };
            // Only the active prefixes of the VA lists are used. Clamp to the
            // array bound here; pack still checks the counts against syntax.
            let mut refs = [[0; MAX_REFS]; 2];
            for (list, count) in [l0, l1].into_iter().enumerate().take(match ty {
                0 => 2,
                1 => 1,
                _ => 0,
            }) {
                for i in 0..(usize::from(count) + 1).min(MAX_REFS) {
                    refs[list][i] = (*q).RefPicList[list][i];
                }
            }
            Slice {
                data_size: (*q).slice_data_size,
                data_flag: (*q).slice_data_flag,
                byte_offset: (*q).slice_data_byte_offset,
                address: (*q).slice_segment_address,
                refs,
                flags,
                collocated: if ty < 2 && mvp != 0 { (*q).collocated_ref_idx } else { 0 },
                l0,
                l1,
                qp: (*q).slice_qp_delta,
                cb: if p.hdr(6) != 0 { (*q).slice_cb_qp_offset } else { 0 },
                cr: if p.hdr(6) != 0 { (*q).slice_cr_qp_offset } else { 0 },
                beta: if deblock_disabled == 0 { (*q).slice_beta_offset_div2 } else { 0 },
                tc: if deblock_disabled == 0 { (*q).slice_tc_offset_div2 } else { 0 },
                merge: if ty < 2 { (*q).five_minus_max_num_merge_cand } else { 0 },
                entries: if p.flag(15) != 0 { (*q).num_entry_point_offsets } else { 0 },
                emu: (*q).slice_data_num_emu_prevn_bytes,
                data: (*s).data,
                size: (*s).size,
            }
        }
    }

    #[cfg(feature = "driver")]
    #[derive(Default)]
    pub(crate) struct Main8PsCache {
        // The last four bytes are scratch for the current VCL length.
        entry: Option<(ParameterSetInputs, Vec<u8>)>,
    }

    #[cfg(feature = "driver")]
    impl Main8PsCache {
        /// Validate one UHD Main8 length4 P AU and submit its borrowed spans.
        /// The callback receives whether the parameter sets were reused.
        ///
        /// # Safety
        /// The VA records and immutable VCL span must remain valid through `queue`.
        pub(crate) unsafe fn submit(
            &mut self,
            pic: *const VAPictureParameterBufferHEVC,
            iq: *const VAIQMatrixBufferHEVC,
            slice: *const VaSlice,
            queue: impl FnOnce(&[u8], &[u8], bool) -> Result<(), i32>,
        ) -> Result<(), i32> {
            if pic.is_null() || slice.is_null() {
                return Err(-22);
            }
            let p = unsafe { project_picture(pic, iq) };
            if (p.width, p.height) != UHD {
                return Err(-95);
            }
            let g = pack_geometry(&p, 0)?;
            let s = unsafe { project_slice(slice, &p) };
            let (vcl, h) = unsafe { validate_slice_span(&p, &g, &s, 0, true, true, false)? };
            if h.ty != 1 {
                return Err(-95);
            }
            let key = ParameterSetInputs::from_picture(&p, h.pps_id);
            let queue_prefix = |prefix: &mut [u8], hit| {
                if prefix.len() > AU_LIMIT - vcl.len() {
                    return Err(-7);
                }
                let length = prefix.len() - START.len();
                prefix[length..].copy_from_slice(&(vcl.len() as u32).to_be_bytes());
                queue(prefix, vcl, hit)
            };
            if let Some((_, prefix)) = self.entry.as_mut().filter(|(stored, _)| *stored == key) {
                return queue_prefix(prefix, true);
            }

            let mut prefix = parameter_sets(&key, 1, 0, true)?;
            prefix.try_reserve(START.len()).map_err(|_| -12)?;
            prefix.extend_from_slice(&[0; START.len()]);
            queue_prefix(&mut prefix, false)?;
            self.entry = Some((key, prefix));
            Ok(())
        }
    }

    #[cfg(feature = "driver")]
    #[derive(Default)]
    pub(crate) struct Main10ReorderedPsCache {
        // The last four bytes are scratch for the current VCL length.
        entry: Option<(ParameterSetInputs, Vec<u8>)>,
        hits: u64,
        misses: u64,
    }

    #[cfg(feature = "driver")]
    impl Main10ReorderedPsCache {
        /// Validate one A1 reordered Main10 AU and submit its parameter sets
        /// followed by the borrowed VCL span.
        ///
        /// # Safety
        /// The VA records and immutable VCL span must remain valid through
        /// `queue`.
        pub(crate) unsafe fn submit(
            &mut self,
            pic: *const VAPictureParameterBufferHEVC,
            iq: *const VAIQMatrixBufferHEVC,
            slice: *const VaSlice,
            queue: impl FnOnce(&[u8], &[u8], bool) -> Result<(), i32>,
        ) -> Result<(), i32> {
            if pic.is_null() || slice.is_null() {
                return Err(-22);
            }
            let p = unsafe { project_picture(pic, iq) };
            let g = pack_geometry(&p, 2)?;
            let s = unsafe { project_slice(slice, &p) };
            let (vcl, h) = unsafe { validate_slice_span(&p, &g, &s, 0, true, true, true)? };
            if !reordered_slice_supported(&p, &h) {
                return Err(-95);
            }
            let key = ParameterSetInputs::from_picture(&p, h.pps_id);
            if let Some((_, prefix)) = self.entry.as_mut().filter(|(stored, _)| *stored == key) {
                if prefix.len() > AU_LIMIT - vcl.len() {
                    return Err(-7);
                }
                let length = prefix.len() - START.len();
                prefix[length..].copy_from_slice(&(vcl.len() as u32).to_be_bytes());
                let result = queue(prefix, vcl, true);
                if result.is_ok() {
                    self.hits += 1;
                }
                return result;
            }

            let mut prefix = parameter_sets(&key, 2, MAIN10_REORDER_DEPTH, true)?;
            prefix.try_reserve(START.len()).map_err(|_| -12)?;
            prefix.extend_from_slice(&[0; START.len()]);
            if prefix.len() > AU_LIMIT - vcl.len() {
                return Err(-7);
            }
            let length = prefix.len() - START.len();
            prefix[length..].copy_from_slice(&(vcl.len() as u32).to_be_bytes());
            queue(&prefix, vcl, false)?;
            self.entry = Some((key, prefix));
            self.misses += 1;
            Ok(())
        }

        pub(crate) fn stats(&self) -> (u64, u64) {
            (self.hits, self.misses)
        }
    }

    unsafe fn dispatch(
        profile: VAProfile,
        pic: *const VAPictureParameterBufferHEVC,
        iq: *const VAIQMatrixBufferHEVC,
        slices: *const VaSlice,
        count: usize,
        out: *mut *mut u8,
        size: *mut usize,
        mode: Mode,
    ) -> i32 {
        if out.is_null() || size.is_null() {
            return -22;
        }
        unsafe {
            out.write(null_mut());
            size.write(0);
        }
        if pic.is_null() || slices.is_null() || count == 0 {
            return -22;
        }
        let depth = match profile {
            MAIN => 0,
            MAIN10 => 2,
            _ => return -95,
        };
        if mode == Mode::Reordered && (depth != 0 || count != 1) {
            return -95;
        }
        let reorder = mode == Mode::Reordered
            || (mode == Mode::Length4
                && unsafe { hevc_main10_reorder_candidate(profile, pic, count) });
        let prefix_only = mode == Mode::Prefix;
        let length4 = mode == Mode::Length4 || prefix_only;
        unsafe {
            let p = project_picture(pic, iq);
            if length4
                && ((p.width, p.height) != UHD
                    || (depth == 0 && count != 1))
            {
                return -95;
            }
            // `pack` checks the count before requesting any slice.
            let slice_at = |i| project_slice(slices.add(i), &p);
            match pack(&p, count, depth, reorder, length4, prefix_only, slice_at) {
                Ok(au) if prefix_only => au.publish_length4_prefix(out, size),
                Ok(au) if length4 => au.publish_length4(out, size),
                Ok(au) => au.publish(out, size),
                Err(err) => err,
            }
        }
    }

    /// # Safety
    /// VA records, slice spans and nonnull output slots must follow `hevc.h`.
    #[no_mangle]
    pub unsafe extern "C" fn cc_hevc_au(
        profile: VAProfile,
        pic: *const VAPictureParameterBufferHEVC,
        iq: *const VAIQMatrixBufferHEVC,
        slices: *const VaSlice,
        count: usize,
        out: *mut *mut u8,
        size: *mut usize,
    ) -> i32 {
        unsafe { dispatch(profile, pic, iq, slices, count, out, size, Mode::AnnexB) }
    }

    /// # Safety
    /// VA records, slice spans and nonnull output slots must follow `hevc.h`.
    #[no_mangle]
    pub unsafe extern "C" fn cc_hevc_au_reordered(
        profile: VAProfile,
        pic: *const VAPictureParameterBufferHEVC,
        iq: *const VAIQMatrixBufferHEVC,
        slices: *const VaSlice,
        count: usize,
        out: *mut *mut u8,
        size: *mut usize,
    ) -> i32 {
        unsafe { dispatch(profile, pic, iq, slices, count, out, size, Mode::Reordered) }
    }

    /// # Safety
    /// VA records, slice spans and nonnull output slots must follow `hevc.h`.
    #[no_mangle]
    pub unsafe extern "C" fn cc_hevc_au_length4(
        profile: VAProfile,
        pic: *const VAPictureParameterBufferHEVC,
        iq: *const VAIQMatrixBufferHEVC,
        slices: *const VaSlice,
        count: usize,
        out: *mut *mut u8,
        size: *mut usize,
    ) -> i32 {
        unsafe { dispatch(profile, pic, iq, slices, count, out, size, Mode::Length4) }
    }

    /// # Safety
    /// VA records, the borrowed slice span and nonnull output slots must follow `hevc.h`.
    #[no_mangle]
    pub unsafe extern "C" fn cc_hevc_au_length4_p_prefix(
        profile: VAProfile,
        pic: *const VAPictureParameterBufferHEVC,
        iq: *const VAIQMatrixBufferHEVC,
        slice: *const VaSlice,
        out: *mut *mut u8,
        size: *mut usize,
    ) -> i32 {
        unsafe { dispatch(profile, pic, iq, slice, 1, out, size, Mode::Prefix) }
    }
}

#[cfg(all(feature = "va-abi", feature = "driver"))]
pub(crate) use va::{
    hevc_main10_reorder_candidate, Main10ReorderedPsCache, Main8PsCache,
};
