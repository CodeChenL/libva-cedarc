//! Borrowing VP8/VP9 VA-VLD bitstream validation and libva entry points.
//!
//! Callers must keep every VA object and payload alive for the whole call. The
//! returned `data` points into that payload; only the <=10-byte VP8 tag is new.
//! Successful syntax translation does not claim device or output-format support.

#![cfg(feature = "va-abi")]

use crate::va_abi::{
    _VADecPictureParameterBufferVP9__bindgen_ty_1__bindgen_ty_1 as Vp9Bits,
    _VAPictureParameterBufferVP8__bindgen_ty_1__bindgen_ty_1 as Vp8Fields,
    _VASegmentParameterVP9__bindgen_ty_1__bindgen_ty_1 as SegmentBits,
    VADecPictureParameterBufferVP9, VAPictureParameterBufferVP8, VAProfile,
    VAProfileVP9Profile0 as VP9_PROFILE_0, VAProfileVP9Profile2 as VP9_PROFILE_2,
    VASegmentParameterVP9, VASliceParameterBufferVP8, VASliceParameterBufferVP9,
    VA_INVALID_SURFACE as INVALID, VA_SLICE_DATA_FLAG_ALL,
};
use std::ptr::{addr_of, write_bytes};
use std::slice::from_raw_parts;

const EINVAL: i32 = -22;
const ENOTSUP: i32 = -95;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Refs {
    refresh_last: u8,
    refresh_golden: u8,
    refresh_alt: u8,
    copy_to_golden: u8,
    copy_to_alt: u8,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Tag {
    show: u8,
    hscale: u8,
    vscale: u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Frame {
    data: *const u8,
    size: usize,
    prefix: [u8; 10],
    prefix_size: u8,
    key: u8,
    show: u8,
    refs: Refs,
}
struct Vp8Pic {
    width: u32,
    height: u32,
    refs: [u32; 3],
    key: u8,
    version: u8,
    seg_enabled: u8,
    update_seg_map: u8,
    update_seg_data: u8,
    filter_type: u8,
    sharpness: u8,
    lf_enabled: u8,
    lf_update: u8,
    sign_golden: u8,
    sign_alt: u8,
    lf_disabled: u8,
    seg_probs: [u8; 3],
    lf_level: [u8; 4],
    ref_delta: [i8; 4],
    mode_delta: [i8; 4],
    range: u8,
    value: u8,
    count: u8,
}
struct Vp8Slice {
    mb_offset: u32,
    partitions: u8,
    partition_size: [u32; 9],
}
struct Vp9Pic {
    width: u16,
    height: u16,
    refs: [u32; 8],
    kind: u8,
    show: u8,
    resilient: u8,
    intra: u8,
    high_precision: u8,
    filter: u8,
    parallel: u8,
    reset: u8,
    refresh_ctx: u8,
    ctx: u8,
    seg_enabled: u8,
    seg_temporal: u8,
    seg_update_map: u8,
    ref_index: [u8; 3],
    ref_sign: [u8; 3],
    lossless: u8,
    filter_level: u8,
    sharpness: u8,
    tile_rows: u8,
    tile_cols: u8,
    header_size: u8,
    partition_size: u16,
    seg_probs: [u8; 7],
    pred_probs: [u8; 3],
    profile: u8,
    depth: u8,
}
#[derive(Clone, Copy, Default)]
struct Segment {
    ref_enabled: u8,
    reference: u8,
    skip: u8,
    filter_level: [[u8; 2]; 4],
    quant: [i16; 4],
}
struct Vp9Slice {
    segments: [Segment; 8],
}

// Borrow individual VA fields through raw pointers. In particular, unused
// array tails and reserved fields need not contain initialized Rust values.
unsafe fn vp8_picture(p: *const VAPictureParameterBufferVP8) -> Vp8Pic {
    let bits = addr_of!((*p).pic_fields.bits);
    let key = Vp8Fields::key_frame_raw(bits) as u8;
    let seg_enabled = Vp8Fields::segmentation_enabled_raw(bits) as u8;
    let update_seg_map = Vp8Fields::update_mb_segmentation_map_raw(bits) as u8;
    let lf_enabled = Vp8Fields::loop_filter_adj_enable_raw(bits) as u8;
    let lf_update = Vp8Fields::mode_ref_lf_delta_update_raw(bits) as u8;
    let have_deltas = lf_enabled != 0 && lf_update != 0;
    Vp8Pic {
        width: addr_of!((*p).frame_width).read(),
        height: addr_of!((*p).frame_height).read(),
        refs: if key != 0 {
            [
                addr_of!((*p).last_ref_frame).read(),
                addr_of!((*p).golden_ref_frame).read(),
                addr_of!((*p).alt_ref_frame).read(),
            ]
        } else {
            [INVALID; 3]
        },
        key,
        version: Vp8Fields::version_raw(bits) as u8,
        seg_enabled,
        update_seg_map,
        update_seg_data: Vp8Fields::update_segment_feature_data_raw(bits) as u8,
        filter_type: Vp8Fields::filter_type_raw(bits) as u8,
        sharpness: Vp8Fields::sharpness_level_raw(bits) as u8,
        lf_enabled,
        lf_update,
        sign_golden: Vp8Fields::sign_bias_golden_raw(bits) as u8,
        sign_alt: Vp8Fields::sign_bias_alternate_raw(bits) as u8,
        lf_disabled: Vp8Fields::loop_filter_disable_raw(bits) as u8,
        seg_probs: if seg_enabled != 0 && update_seg_map != 0 {
            addr_of!((*p).mb_segment_tree_probs).read()
        } else {
            [0; 3]
        },
        lf_level: addr_of!((*p).loop_filter_level).read(),
        ref_delta: if have_deltas {
            addr_of!((*p).loop_filter_deltas_ref_frame).read()
        } else {
            [0; 4]
        },
        mode_delta: if have_deltas {
            addr_of!((*p).loop_filter_deltas_mode).read()
        } else {
            [0; 4]
        },
        range: addr_of!((*p).bool_coder_ctx.range).read(),
        value: addr_of!((*p).bool_coder_ctx.value).read(),
        count: addr_of!((*p).bool_coder_ctx.count).read(),
    }
}

unsafe fn vp8_slice(s: *const VASliceParameterBufferVP8) -> Vp8Slice {
    let partitions = addr_of!((*s).num_of_partitions).read();
    let mut partition_size = [0; 9];
    if matches!(partitions, 2 | 3 | 5 | 9) {
        let sizes = addr_of!((*s).partition_size).cast::<u32>();
        for (i, size) in partition_size[..usize::from(partitions)]
            .iter_mut()
            .enumerate()
        {
            *size = sizes.add(i).read();
        }
    }
    Vp8Slice {
        mb_offset: addr_of!((*s).macroblock_offset).read(),
        partitions,
        partition_size,
    }
}

unsafe fn vp9_picture(
    p: *const VADecPictureParameterBufferVP9,
    bits: *const Vp9Bits,
    profile: u8,
    depth: u8,
) -> Vp9Pic {
    let kind = Vp9Bits::frame_type_raw(bits) as u8;
    let intra = Vp9Bits::intra_only_raw(bits) as u8;
    let seg_enabled = Vp9Bits::segmentation_enabled_raw(bits) as u8;
    let seg_update_map = Vp9Bits::segmentation_update_map_raw(bits) as u8;
    let seg_temporal = Vp9Bits::segmentation_temporal_update_raw(bits) as u8;
    let have_seg_probs = seg_enabled != 0 && seg_update_map != 0;
    let mut refs = [INVALID; 8];
    let mut ref_index = [0; 3];
    let mut ref_sign = [0; 3];
    if kind != 0 && intra == 0 {
        ref_index = [
            Vp9Bits::last_ref_frame_raw(bits) as u8,
            Vp9Bits::golden_ref_frame_raw(bits) as u8,
            Vp9Bits::alt_ref_frame_raw(bits) as u8,
        ];
        ref_sign = [
            Vp9Bits::last_ref_frame_sign_bias_raw(bits) as u8,
            Vp9Bits::golden_ref_frame_sign_bias_raw(bits) as u8,
            Vp9Bits::alt_ref_frame_sign_bias_raw(bits) as u8,
        ];
        let frames = addr_of!((*p).reference_frames).cast::<u32>();
        for index in ref_index.map(usize::from) {
            refs[index] = frames.add(index).read();
        }
    }
    Vp9Pic {
        width: addr_of!((*p).frame_width).read(),
        height: addr_of!((*p).frame_height).read(),
        refs,
        kind,
        show: Vp9Bits::show_frame_raw(bits) as u8,
        resilient: Vp9Bits::error_resilient_mode_raw(bits) as u8,
        intra,
        high_precision: Vp9Bits::allow_high_precision_mv_raw(bits) as u8,
        filter: Vp9Bits::mcomp_filter_type_raw(bits) as u8,
        parallel: Vp9Bits::frame_parallel_decoding_mode_raw(bits) as u8,
        reset: Vp9Bits::reset_frame_context_raw(bits) as u8,
        refresh_ctx: Vp9Bits::refresh_frame_context_raw(bits) as u8,
        ctx: Vp9Bits::frame_context_idx_raw(bits) as u8,
        seg_enabled,
        seg_temporal,
        seg_update_map,
        ref_index,
        ref_sign,
        lossless: Vp9Bits::lossless_flag_raw(bits) as u8,
        filter_level: addr_of!((*p).filter_level).read(),
        sharpness: addr_of!((*p).sharpness_level).read(),
        tile_rows: addr_of!((*p).log2_tile_rows).read(),
        tile_cols: addr_of!((*p).log2_tile_columns).read(),
        header_size: addr_of!((*p).frame_header_length_in_bytes).read(),
        partition_size: addr_of!((*p).first_partition_size).read(),
        seg_probs: if have_seg_probs {
            addr_of!((*p).mb_segment_tree_probs).read()
        } else {
            [0; 7]
        },
        pred_probs: if have_seg_probs && seg_temporal != 0 {
            addr_of!((*p).segment_pred_probs).read()
        } else {
            [0; 3]
        },
        profile,
        depth,
    }
}

unsafe fn vp9_slice(s: *const VASliceParameterBufferVP9, segmented: bool) -> Vp9Slice {
    let mut segments = [Segment::default(); 8];
    let params = addr_of!((*s).seg_param).cast::<VASegmentParameterVP9>();
    for (i, seg) in segments[..if segmented { 8 } else { 1 }]
        .iter_mut()
        .enumerate()
    {
        let src = params.add(i);
        if segmented {
            let bits = addr_of!((*src).segment_flags.fields);
            seg.ref_enabled = SegmentBits::segment_reference_enabled_raw(bits) as u8;
            seg.reference = SegmentBits::segment_reference_raw(bits) as u8;
            seg.skip = SegmentBits::segment_reference_skipped_raw(bits) as u8;
        }
        seg.filter_level = addr_of!((*src).filter_level).read();
        seg.quant = [
            addr_of!((*src).luma_ac_quant_scale).read(),
            addr_of!((*src).luma_dc_quant_scale).read(),
            addr_of!((*src).chroma_ac_quant_scale).read(),
            addr_of!((*src).chroma_dc_quant_scale).read(),
        ];
    }
    Vp9Slice { segments }
}

// The caller owns the allocation and bounds the returned slice's lifetime.
unsafe fn payload<'a>(
    p: *const u8,
    len: usize,
    offset: u32,
    size: u32,
    flag: u32,
) -> Result<&'a [u8], i32> {
    if flag != VA_SLICE_DATA_FLAG_ALL {
        return Err(ENOTSUP);
    }
    let (offset, size) = (offset as usize, size as usize);
    if p.is_null() || offset > len || size == 0 || size > len - offset || size > isize::MAX as usize
    {
        return Err(EINVAL);
    }
    Ok(from_raw_parts(p.add(offset), size))
}

fn le24(p: &[u8]) -> u32 {
    p[0] as u32 | (p[1] as u32) << 8 | (p[2] as u32) << 16
}
fn dimension(p: &[u8]) -> u32 {
    p[0] as u32 | ((p[1] & 63) as u32) << 8
}

struct Vp8Bits<'a> {
    p: &'a [u8],
    pos: usize,
    range: u32,
    value: u32,
    failed: bool,
}
impl<'a> Vp8Bits<'a> {
    fn bit(&mut self) -> u32 {
        let half = (self.range + 1) / 2;
        let bit = (self.value >= half * 256) as u32;
        if bit != 0 {
            self.value -= half * 256;
            self.range -= half;
        } else {
            self.range = half;
        }
        while self.range < 128 {
            self.range *= 2;
            // Keep the C decoder's unsigned arithmetic for malformed input too.
            self.value = self.value.wrapping_mul(2);
            if self.pos / 8 < self.p.len() {
                self.value |= ((self.p[self.pos / 8] >> (7 - self.pos % 8)) & 1) as u32;
                self.pos += 1;
            } else {
                self.failed = true;
            }
        }
        bit
    }
    fn uint(&mut self, n: usize) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            v = v * 2 + self.bit();
        }
        v
    }
    fn signed(&mut self, n: usize) -> i32 {
        let magnitude = self.uint(n) as i32;
        if self.bit() != 0 {
            -magnitude
        } else {
            magnitude
        }
    }
}

fn vp8_control(pic: &Vp8Pic, p: &[u8], parts: u32, mb_offset: u32) -> Result<Refs, i32> {
    let key = pic.key == 0;
    let mut b = Vp8Bits {
        p,
        pos: 16,
        range: 255,
        value: (p[0] as u32) * 256 + p[1] as u32,
        failed: false,
    };
    let mut refs = Refs::default();
    let mut seg_lf = [0i32; 4];
    let mut abs_lf = false;
    let mut know_seg_lf = key;
    if key {
        b.uint(2);
    }
    if b.bit() as u8 != pic.seg_enabled {
        return Err(EINVAL);
    }
    if pic.seg_enabled != 0 {
        if b.bit() as u8 != pic.update_seg_map || b.bit() as u8 != pic.update_seg_data {
            return Err(EINVAL);
        }
        if pic.update_seg_data != 0 {
            know_seg_lf = true;
            abs_lf = b.bit() != 0;
            for _ in 0..4 {
                if b.bit() != 0 {
                    b.signed(7);
                }
            }
            for item in &mut seg_lf {
                if b.bit() != 0 {
                    *item = b.signed(6);
                }
            }
        }
        if pic.update_seg_map != 0 {
            for &expected in &pic.seg_probs {
                if (if b.bit() != 0 { b.uint(8) } else { 255 }) as u8 != expected {
                    return Err(EINVAL);
                }
            }
        }
    }
    let simple = b.bit();
    let level = b.uint(6);
    if simple as u8 != pic.filter_type
        || b.uint(3) as u8 != pic.sharpness
        || (level == 0) as u8 != pic.lf_disabled
    {
        return Err(EINVAL);
    }
    for i in 0..4 {
        let effective = (seg_lf[i] + if abs_lf { 0 } else { level as i32 }).clamp(0, 63);
        if pic.lf_level[i] > 63
            || ((pic.seg_enabled == 0 || know_seg_lf) && pic.lf_level[i] as i32 != effective)
        {
            return Err(EINVAL);
        }
    }
    if b.bit() as u8 != pic.lf_enabled {
        return Err(EINVAL);
    }
    if pic.lf_enabled != 0 {
        if b.bit() as u8 != pic.lf_update {
            return Err(EINVAL);
        }
        if pic.lf_update != 0 {
            for i in 0..8 {
                let delta = if i < 4 {
                    pic.ref_delta[i]
                } else {
                    pic.mode_delta[i - 4]
                };
                if b.bit() != 0 {
                    if b.signed(6) != delta as i32 {
                        return Err(EINVAL);
                    }
                } else if key && delta != 0 {
                    return Err(EINVAL);
                }
            }
        }
    }
    if 1u32 << b.uint(2) != parts {
        return Err(EINVAL);
    }
    b.uint(7);
    for _ in 0..5 {
        if b.bit() != 0 {
            b.signed(4);
        }
    }
    if key {
        refs.refresh_last = 1;
        refs.refresh_golden = 1;
        refs.refresh_alt = 1;
    } else {
        refs.refresh_golden = b.bit() as u8;
        refs.refresh_alt = b.bit() as u8;
        refs.copy_to_golden = if refs.refresh_golden != 0 {
            0
        } else {
            b.uint(2) as u8
        };
        refs.copy_to_alt = if refs.refresh_alt != 0 {
            0
        } else {
            b.uint(2) as u8
        };
        if refs.copy_to_golden == 3
            || refs.copy_to_alt == 3
            || b.bit() as u8 != pic.sign_golden
            || b.bit() as u8 != pic.sign_alt
        {
            return Err(EINVAL);
        }
    }
    b.bit(); /* refresh entropy probabilities */
    if !key {
        refs.refresh_last = b.bit() as u8;
    }
    if b.failed || b.pos - 16 > mb_offset as usize {
        Err(EINVAL)
    } else {
        Ok(refs)
    }
}

fn vp8_frame(pic: &Vp8Pic, slice: &Vp8Slice, bytes: &[u8], tag: Option<Tag>) -> Result<Frame, i32> {
    let mut out = Frame {
        data: bytes.as_ptr(),
        size: bytes.len(),
        prefix: [0; 10],
        prefix_size: 0,
        key: 0,
        show: 0,
        refs: Refs::default(),
    };
    if pic.version > 3 {
        return Err(ENOTSUP);
    }
    let inter = pic.key != 0;
    if pic.width == 0
        || pic.height == 0
        || pic.width > 0x3fff
        || pic.height > 0x3fff
        || (inter && pic.refs.contains(&INVALID))
    {
        return Err(EINVAL);
    }
    let mb_byte = (slice.mb_offset / 8 + (slice.mb_offset % 8 != 0) as u32) as usize;
    if mb_byte > 0x7ffff
        || slice.partition_size[0] as usize > 0x7ffff - mb_byte
        || pic.range < 128
        || pic.count > 7
        || pic.value >= pic.range
        || (slice.mb_offset % 8 + pic.count as u32) % 8 != 0
    {
        return Err(EINVAL);
    }
    let control_size = mb_byte + slice.partition_size[0] as usize;
    let tag_size = if inter { 3 } else { 10 };
    let mut control = bytes;
    let show;
    if let Some(t) = tag {
        show = t.show;
        if show > 1 || t.hscale > 3 || t.vscale > 3 || (inter && (t.hscale != 0 || t.vscale != 0)) {
            return Err(EINVAL);
        }
    } else {
        if bytes.len() < tag_size {
            return Err(EINVAL);
        }
        let bits = le24(bytes);
        if (bits & 15) != (inter as u32 | (pic.version as u32) << 1)
            || bits >> 5 != control_size as u32
        {
            return Err(EINVAL);
        }
        if !inter
            && (le24(&bytes[3..]) != 0x2a019d
                || dimension(&bytes[6..]) != pic.width
                || dimension(&bytes[8..]) != pic.height)
        {
            return Err(EINVAL);
        }
        show = ((bits >> 4) & 1) as u8;
        control = &bytes[tag_size..];
    }
    let parts = match slice.partitions {
        2 | 3 | 5 | 9 => slice.partitions as usize - 1,
        _ => return Err(EINVAL),
    };
    let table_size = 3 * (parts - 1);
    if control_size < 2 || control_size > control.len() || table_size > control.len() - control_size
    {
        return Err(EINVAL);
    }
    let (control_bytes, table) = control.split_at(control_size);
    let mut remain = table.len() - table_size;
    for i in 0..parts {
        let part_size = slice.partition_size[i + 1] as usize;
        if part_size > remain || (i + 1 < parts && part_size != le24(&table[3 * i..]) as usize) {
            return Err(EINVAL);
        }
        remain -= part_size;
    }
    if remain != 0 {
        return Err(EINVAL);
    }
    out.refs = vp8_control(pic, control_bytes, parts as u32, slice.mb_offset)?;
    if let Some(t) = tag {
        let bits = inter as u32
            | (pic.version as u32) << 1
            | (show as u32) << 4
            | (control_size as u32) << 5;
        for i in 0..3 {
            out.prefix[i] = (bits >> (8 * i)) as u8;
        }
        if !inter {
            out.prefix[3..6].copy_from_slice(&[0x9d, 1, 0x2a]);
            out.prefix[6] = pic.width as u8;
            out.prefix[7] = (pic.width >> 8) as u8 | t.hscale << 6;
            out.prefix[8] = pic.height as u8;
            out.prefix[9] = (pic.height >> 8) as u8 | t.vscale << 6;
        }
        out.prefix_size = tag_size as u8;
    }
    out.key = (!inter) as u8;
    out.show = show;
    Ok(out)
}

/// # Safety
/// Non-null pointers follow `vpx_decode.h`; the used VA fields must be
/// initialized. The payload must remain readable for `payload_size` bytes
/// and `out` must not alias any input.
#[no_mangle]
pub unsafe extern "C" fn cc_vp8_frame(
    pic: *const VAPictureParameterBufferVP8,
    slice: *const VASliceParameterBufferVP8,
    p: *const u8,
    payload_size: usize,
    tag: *const Tag,
    out: *mut Frame,
) -> i32 {
    vp8_frame_from_va(pic, slice, p, payload_size, tag, out, false)
}

unsafe fn vp8_frame_from_va(
    pic: *const VAPictureParameterBufferVP8,
    slice: *const VASliceParameterBufferVP8,
    p: *const u8,
    payload_size: usize,
    tag: *const Tag,
    out: *mut Frame,
    normalize: bool,
) -> i32 {
    if out.is_null() {
        return EINVAL;
    }
    write_bytes(out, 0, 1);
    if pic.is_null() || slice.is_null() {
        return EINVAL;
    }
    match (|| {
        let offset = addr_of!((*slice).slice_data_offset).read();
        let size = addr_of!((*slice).slice_data_size).read();
        // A complete AU counts bytes from the buffer start while its offset
        // locates the control partition. A stripped span counts from offset.
        let complete = normalize && offset != 0 && size as usize == payload_size;
        let bytes = payload(
            p,
            payload_size,
            if complete { 0 } else { offset },
            size,
            addr_of!((*slice).slice_data_flag).read(),
        )?;
        let pic = vp8_picture(pic);
        let tag = match (complete, normalize) {
            (true, _) => {
                if offset != if pic.key == 0 { 10 } else { 3 } {
                    return Err(EINVAL);
                }
                None
            }
            (_, true) => Some(Tag {
                show: 1,
                ..Tag::default()
            }),
            _ if tag.is_null() => None,
            _ => Some(tag.read()),
        };
        let slice = vp8_slice(slice);
        let result = vp8_frame(&pic, &slice, bytes, tag)?;
        *out = result;
        Ok(())
    })() {
        Ok(()) => 0,
        Err(e) => e,
    }
}

/// # Safety
/// Same as `cc_vp8_frame`. A complete AU retains its original frame tag.
/// Stripped VA VP8 data receives a visible, unscaled frame tag.
#[no_mangle]
pub unsafe extern "C" fn cc_vp8_frame_normalize(
    pic: *const VAPictureParameterBufferVP8,
    slice: *const VASliceParameterBufferVP8,
    p: *const u8,
    payload_size: usize,
    out: *mut Frame,
) -> i32 {
    vp8_frame_from_va(pic, slice, p, payload_size, std::ptr::null(), out, true)
}

struct Bits<'a> {
    p: &'a [u8],
    byte: usize,
    bit: u32,
    failed: bool,
}
impl<'a> Bits<'a> {
    fn read(&mut self, n: u32) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            if self.byte == self.p.len() {
                self.failed = true;
                return 0;
            }
            v = v * 2 + ((self.p[self.byte] >> (7 - self.bit)) & 1) as u32;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.byte += 1;
            }
        }
        v
    }
    fn signed(&mut self, n: u32) -> i32 {
        let v = self.read(n) as i32;
        if self.read(1) != 0 {
            -v
        } else {
            v
        }
    }
    fn probability(&mut self) -> u32 {
        if self.read(1) != 0 {
            self.read(8)
        } else {
            255
        }
    }
}

fn vp9_superframe(p: &[u8]) -> bool {
    let marker = p[p.len() - 1] as usize;
    if marker & 0xe0 != 0xc0 {
        return false;
    }
    let frames = (marker & 7) + 1;
    let mag = ((marker >> 3) & 3) + 1;
    let index = frames * mag + 2;
    if index >= p.len() || p[p.len() - index] as usize != marker {
        return false;
    }
    let sizes = &p[p.len() - index + 1..];
    let mut remaining = p.len() - index;
    for i in 0..frames {
        let mut len = 0usize;
        for j in 0..mag {
            len |= (sizes[i * mag + j] as usize) << (8 * j);
        }
        if len == 0 || len > remaining {
            return false;
        }
        remaining -= len;
    }
    remaining == 0
}

fn vp9_header(pic: &Vp9Pic, slice: &Vp9Slice, p: &[u8]) -> Result<(), i32> {
    let mut b = Bits {
        p: &p[..pic.header_size as usize],
        byte: 0,
        bit: 0,
        failed: false,
    };
    if b.read(2) != 2 {
        return Err(EINVAL);
    }
    let profile = b.read(1) | b.read(1) << 1;
    if profile as u8 != pic.profile {
        return Err(EINVAL);
    }
    if b.read(1) != 0 {
        return Err(ENOTSUP);
    }
    let inter = b.read(1);
    let show = b.read(1);
    let resilient = b.read(1);
    let intra = if inter != 0 && show == 0 {
        b.read(1)
    } else {
        0
    };
    let reset = if inter != 0 && resilient == 0 {
        b.read(2)
    } else {
        0
    };
    if inter as u8 != pic.kind
        || show as u8 != pic.show
        || resilient as u8 != pic.resilient
        || intra as u8 != pic.intra
        || (inter != 0 && reset as u8 != pic.reset)
    {
        return Err(EINVAL);
    }
    let mut explicit_size = true;
    if inter == 0 || intra != 0 {
        if b.read(24) != 0x498342 {
            return Err(EINVAL);
        }
        if intra == 0 || profile != 0 {
            let depth = if profile != 0 {
                if b.read(1) != 0 {
                    12
                } else {
                    10
                }
            } else {
                8
            };
            if depth as u8 != pic.depth || b.read(3) >= 6 {
                return Err(EINVAL);
            }
            b.read(1);
        }
        if inter != 0 {
            b.read(8);
        }
    } else {
        b.read(8);
        for i in 0..3 {
            let r = b.read(3) as usize;
            let sign = b.read(1) as u8;
            if r as u8 != pic.ref_index[i]
                || (resilient == 0 && sign != pic.ref_sign[i])
                || (resilient != 0 && pic.ref_sign[i] != 0 && pic.ref_sign[i] != sign)
                || pic.refs[r] == INVALID
            {
                return Err(EINVAL);
            }
        }
        for _ in 0..3 {
            if b.read(1) != 0 {
                explicit_size = false;
                break;
            }
        }
    }
    if explicit_size && (b.read(16) + 1 != pic.width as u32 || b.read(16) + 1 != pic.height as u32)
    {
        return Err(EINVAL);
    }
    if b.read(1) != 0 {
        b.read(16);
        b.read(16);
    }
    if inter != 0 && intra == 0 {
        let mv = b.read(1) as u8;
        let mut filter = if b.read(1) != 0 { 4 } else { b.read(2) as u8 };
        if filter < 2 {
            filter ^= 1;
        }
        if mv != pic.high_precision || filter != pic.filter {
            return Err(EINVAL);
        }
    }
    let refresh = if resilient != 0 { 0 } else { b.read(1) as u8 };
    let parallel = if resilient != 0 { 1 } else { b.read(1) as u8 };
    let ctx = b.read(2) as u8;
    if refresh != pic.refresh_ctx
        || parallel != pic.parallel
        || (if inter != 0 && intra == 0 {
            ctx != pic.ctx
        } else {
            pic.ctx != 0 && ctx != pic.ctx
        })
    {
        return Err(EINVAL);
    }
    if b.read(6) as u8 != pic.filter_level || b.read(3) as u8 != pic.sharpness {
        return Err(EINVAL);
    }
    if b.read(1) != 0 && b.read(1) != 0 {
        for _ in 0..6 {
            if b.read(1) != 0 {
                b.signed(6);
            }
        }
    }
    let mut lossless = b.read(8) == 0;
    for _ in 0..3 {
        if b.read(1) != 0 && b.signed(4) != 0 {
            lossless = false;
        }
    }
    if lossless as u8 != pic.lossless || b.read(1) as u8 != pic.seg_enabled {
        return Err(EINVAL);
    }
    if pic.seg_enabled != 0 {
        if b.read(1) as u8 != pic.seg_update_map {
            return Err(EINVAL);
        }
        if pic.seg_update_map != 0 {
            for &v in &pic.seg_probs {
                if b.probability() as u8 != v {
                    return Err(EINVAL);
                }
            }
            if b.read(1) as u8 != pic.seg_temporal {
                return Err(EINVAL);
            }
            if pic.seg_temporal != 0 {
                for &v in &pic.pred_probs {
                    if b.probability() as u8 != v {
                        return Err(EINVAL);
                    }
                }
            }
        }
        if b.read(1) != 0 {
            b.read(1);
            for seg in &slice.segments {
                if b.read(1) != 0 {
                    b.signed(8);
                }
                if b.read(1) != 0 {
                    b.signed(6);
                }
                let enabled = b.read(1) as u8;
                let reference = if enabled != 0 { b.read(2) as u8 } else { 0 };
                let skip = b.read(1) as u8;
                if enabled != seg.ref_enabled
                    || (enabled != 0 && reference != seg.reference)
                    || skip != seg.skip
                {
                    return Err(EINVAL);
                }
            }
        }
    }
    for seg in &slice.segments[..if pic.seg_enabled != 0 { 8 } else { 1 }] {
        if seg.quant.iter().any(|&v| v < 0) || seg.filter_level.iter().flatten().any(|&v| v > 63) {
            return Err(EINVAL);
        }
    }
    let sb = (pic.width as u32 + 63) / 64;
    let mut cols = 0u32;
    let mut max = 0;
    while 64u32 << cols < sb {
        cols += 1;
    }
    while sb >> max >= 8 {
        max += 1;
    }
    while cols < max && b.read(1) != 0 {
        cols += 1;
    }
    let mut rows = b.read(1);
    if rows != 0 {
        rows += b.read(1);
    }
    if cols as u8 != pic.tile_cols
        || rows as u8 != pic.tile_rows
        || b.read(16) != pic.partition_size as u32
        || b.failed
        || b.byte + (b.bit != 0) as usize != pic.header_size as usize
    {
        return Err(EINVAL);
    }
    let mut remaining = &p[pic.header_size as usize + pic.partition_size as usize..];
    for _ in 1..(1u32 << (cols + rows)) {
        if remaining.len() <= 4 {
            return Err(EINVAL);
        }
        let size =
            u32::from_be_bytes([remaining[0], remaining[1], remaining[2], remaining[3]]) as usize;
        if size == 0 || size >= remaining.len() - 4 {
            return Err(EINVAL);
        }
        remaining = &remaining[size + 4..];
    }
    Ok(())
}

/// # Safety
/// Public VA VP9 ABI as described for `cc_vp8_frame`; profile is `VAProfile`.
#[no_mangle]
pub unsafe extern "C" fn cc_vp9_frame(
    profile: VAProfile,
    pic: *const VADecPictureParameterBufferVP9,
    slice: *const VASliceParameterBufferVP9,
    p: *const u8,
    payload_size: usize,
    out: *mut Frame,
) -> i32 {
    if out.is_null() {
        return EINVAL;
    }
    write_bytes(out, 0, 1);
    if pic.is_null() || slice.is_null() {
        return EINVAL;
    }
    match (|| {
        let (coded_profile, coded_depth) = match profile {
            VP9_PROFILE_0 => (0, 8),
            VP9_PROFILE_2 => (2, 10),
            _ => return Err(ENOTSUP),
        };
        let profile = addr_of!((*pic).profile).read();
        if profile != coded_profile {
            return Err(EINVAL);
        }
        let depth = addr_of!((*pic).bit_depth).read();
        let bits = addr_of!((*pic).pic_fields.bits);
        if depth != coded_depth
            || Vp9Bits::subsampling_x_raw(bits) == 0
            || Vp9Bits::subsampling_y_raw(bits) == 0
        {
            return Err(ENOTSUP);
        }
        let bytes = payload(
            p,
            payload_size,
            addr_of!((*slice).slice_data_offset).read(),
            addr_of!((*slice).slice_data_size).read(),
            addr_of!((*slice).slice_data_flag).read(),
        )?;
        if vp9_superframe(bytes) {
            return Err(ENOTSUP);
        }
        let pic = vp9_picture(pic, bits, profile, depth);
        if pic.width == 0 || pic.height == 0 {
            return Err(EINVAL);
        }
        if bytes[0] >> 6 == 2 && bytes[0] & 8 != 0 {
            return Err(ENOTSUP);
        }
        if pic.header_size == 0
            || pic.partition_size == 0
            || pic.header_size as usize + pic.partition_size as usize >= bytes.len()
        {
            return Err(EINVAL);
        }
        let slice = vp9_slice(slice, pic.seg_enabled != 0);
        vp9_header(&pic, &slice, bytes)?;
        *out = Frame {
            data: bytes.as_ptr(),
            size: bytes.len(),
            prefix: [0; 10],
            prefix_size: 0,
            key: (pic.kind == 0) as u8,
            show: pic.show,
            refs: Refs::default(),
        };
        Ok(())
    })() {
        Ok(()) => 0,
        Err(e) => e,
    }
}
