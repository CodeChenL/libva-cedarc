#![cfg(feature = "va-abi")]

use crate::va_abi::{
    _VAPictureParameterBufferMPEG2__bindgen_ty_1__bindgen_ty_1 as Extension, VAIQMatrixBufferMPEG2,
    VAPictureParameterBufferMPEG2, VAProfile, VAProfileMPEG2Main, VAProfileMPEG2Simple,
    VASliceParameterBufferMPEG2, VASurfaceID,
};
use std::os::raw::c_int;

const EINVAL: c_int = 22;
const ENOTSUP: c_int = 95;
const E2BIG: c_int = 7;
const ENOMEM: c_int = 12;
const I: i32 = 1;
const P: i32 = 2;
const B: i32 = 3;

struct Picture {
    pub width: u16,
    pub height: u16,
    pub forward: u32,
    pub backward: u32,
    pub f_code: u32,
    pub kind: i32,
    pub extension: u32,
}
struct Iq {
    pub intra: [u8; 64],
    pub non_intra: [u8; 64],
    pub chroma_intra: [u8; 64],
    pub chroma_non_intra: [u8; 64],
}
#[repr(C)]
pub struct VaSlice {
    param: VASliceParameterBufferMPEG2,
    data: *const u8,
    size: usize,
}
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct Gop {
    pub width: u32,
    pub height: u32,
    pub past: u32,
    pub future: u32,
    pub future_display: u32,
    pub next_display: u32,
}
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    used: u8,
}
impl Writer {
    fn put(&mut self, mut n: u32, value: u32) {
        while n != 0 {
            n -= 1;
            if self.used == 0 {
                self.bytes.push(0);
            }
            *self.bytes.last_mut().unwrap() |= (((value >> n) & 1) << (7 - self.used)) as u8;
            self.used = (self.used + 1) & 7;
        }
    }
    fn align(&mut self) {
        if self.used != 0 {
            self.put(u32::from(8 - self.used), 0);
        }
    }
    fn start(&mut self, code: u8) {
        self.align();
        self.bytes.extend_from_slice(&[0, 0, 1, code]);
    }
    fn matrix(&mut self, iq: &Iq) {
        self.put(1, 1);
        for &x in &iq.intra {
            self.put(8, u32::from(x));
        }
        self.put(1, 1);
        for &x in &iq.non_intra {
            self.put(8, u32::from(x));
        }
    }
    fn sequence(&mut self, profile: VAProfile, w: u32, h: u32, iq: &Iq, closed_gop: bool) {
        let high = w > 720 || h > 576;
        self.start(0xb3);
        self.put(12, w);
        self.put(12, h);
        self.put(4, 1);
        self.put(4, 3);
        self.put(18, if high { 200000 } else { 37500 });
        self.put(1, 1);
        self.put(10, if high { 597 } else { 112 });
        self.put(1, 0);
        self.matrix(iq);
        self.start(0xb5);
        self.put(4, 1);
        self.put(
            8,
            if profile == VAProfileMPEG2Simple {
                0x58
            } else if high {
                0x44
            } else {
                0x48
            },
        );
        self.put(1, 1);
        self.put(2, 1);
        self.put(2, 0);
        self.put(2, 0);
        self.put(12, 0);
        self.put(1, 1);
        self.put(8, 0);
        self.put(1, 0);
        self.put(2, 0);
        self.put(5, 0);
        self.start(0xb8);
        self.put(25, 1 << 12);
        self.put(1, u32::from(closed_gop));
        self.put(1, 0);
    }
    fn picture(&mut self, pic: &Picture, tr: u32, fcode: u32) {
        self.start(0);
        self.put(10, tr);
        self.put(3, pic.kind as u32);
        self.put(16, 0xffff);
        if pic.kind != I {
            self.put(1, 0);
            self.put(3, 7);
        }
        if pic.kind == B {
            self.put(1, 0);
            self.put(3, 7);
        }
        self.put(1, 0);
        self.start(0xb5);
        self.put(4, 8);
        self.put(16, fcode);
        self.put(2, pic.extension & 3);
        self.put(2, pic.extension >> 2 & 3);
        self.put(1, pic.extension >> 4 & 1);
        self.put(1, pic.extension >> 5 & 1);
        self.put(1, pic.extension >> 6 & 1);
        self.put(1, pic.extension >> 7 & 1);
        self.put(1, pic.extension >> 8 & 1);
        self.put(1, pic.extension >> 9 & 1);
        self.put(1, pic.extension >> 10 & 1);
        self.put(1, 1);
        self.put(1, pic.extension >> 11 & 1);
        self.put(1, 0);
    }
}

unsafe fn check_slice(s: *const VaSlice, cols: u32, rows: u32, last: bool) -> Result<usize, c_int> {
    // The client need not initialize unused fields such as va_reserved.
    let p = core::ptr::addr_of!((*s).param);
    if (*p).slice_data_flag != 0 {
        return Err(-ENOTSUP);
    }
    let data = (*s).data;
    let size = (*s).size;
    if data.is_null()
        || size < 5
        || (*p).slice_data_size as usize != size
        || (*p).slice_horizontal_position >= cols
        || (*p).slice_vertical_position >= rows
    {
        return Err(-EINVAL);
    }
    if size > isize::MAX as usize || (data as usize).checked_add(size).is_none() {
        return Err(-E2BIG);
    }
    let d = std::slice::from_raw_parts(data, size);
    if d[0] != 0 || d[1] != 0 || d[2] != 1 {
        return Err(-ENOTSUP);
    }
    let quantiser = (*p).quantiser_scale_code;
    let intra_slice = (*p).intra_slice_flag;
    if d[3] != ((*p).slice_vertical_position + 1) as u8
        || quantiser < 1
        || i32::from(d[4] >> 3) != quantiser
        || (intra_slice != 0 && intra_slice != 1)
    {
        return Err(-EINVAL);
    }
    let mut bit = 37usize;
    let offset = (*p).macroblock_offset as usize;
    if offset <= bit || offset / 8 >= d.len() {
        return Err(-EINVAL);
    }
    let peek = |bit| (d[bit / 8] >> (7 - bit % 8)) & 1;
    if peek(bit) != intra_slice as u8 {
        return Err(-EINVAL);
    }
    if intra_slice != 0 {
        if bit + 9 >= offset {
            return Err(-EINVAL);
        }
        bit += 9;
        while bit < offset && peek(bit) != 0 {
            if offset - bit <= 9 {
                return Err(-EINVAL);
            }
            bit += 9;
        }
    }
    if bit + 1 != offset {
        return Err(-EINVAL);
    }
    for i in 4..=d.len() - 3 {
        if d[i] != 0 || d[i + 1] != 0 || d[i + 2] != 1 {
            continue;
        }
        if !last || i <= offset / 8 || d.len() - i < 4 || d[i + 3] != 0xb7 {
            return Err(-EINVAL);
        }
        if d[i + 4..].iter().any(|&x| x != 0) {
            return Err(-EINVAL);
        }
        return Ok(i);
    }
    Ok(d.len())
}
fn valid_fcodes(v: u32) -> bool {
    (1..=9).contains(&(v >> 4)) && (1..=9).contains(&(v & 15))
}

unsafe fn pack(
    profile: VAProfile,
    tr: u32,
    allow_b: bool,
    pic: &Picture,
    iq: *const VAIQMatrixBufferMPEG2,
    slices: *const VaSlice,
    count: usize,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> c_int {
    if out.is_null()
        || out_size.is_null()
        || slices.is_null()
        || count == 0
        || pic.width == 0
        || pic.height == 0
    {
        return -EINVAL;
    }
    if profile != VAProfileMPEG2Simple && profile != VAProfileMPEG2Main {
        return -ENOTSUP;
    }
    let (w, h) = (u32::from(pic.width), u32::from(pic.height));
    if w > 1920 || h > 1152 || (profile == VAProfileMPEG2Simple && (w > 720 || h > 576)) {
        return -ENOTSUP;
    }
    let (intra, bidi) = (pic.kind == I, pic.kind == B);
    if !intra && pic.kind != P && !(allow_b && bidi) {
        return -ENOTSUP;
    }
    if tr > 1023
        || (!allow_b && ((tr == 0) != intra))
        || ((pic.backward != u32::MAX) != bidi)
        || ((pic.forward == u32::MAX) != intra)
    {
        return -EINVAL;
    }
    if pic.extension >> 2 & 3 != 3
        || pic.extension >> 11 & 1 != 1
        || pic.extension >> 5 & 1 != 1
        || pic.extension >> 4 & 1 != 0
        || pic.extension >> 10 & 1 != 0
    {
        return -ENOTSUP;
    }
    let Some(iq) = read_iq(iq) else {
        return -ENOTSUP;
    };
    if iq.intra != iq.chroma_intra || iq.non_intra != iq.chroma_non_intra {
        return -ENOTSUP;
    }
    if iq.intra.contains(&0) || iq.non_intra.contains(&0) {
        return -EINVAL;
    }
    let mut fcode = 0xffff;
    if !intra || pic.extension >> 6 & 1 != 0 {
        if !valid_fcodes(pic.f_code >> 8) || (bidi && !valid_fcodes(pic.f_code & 0xff)) {
            return -EINVAL;
        }
        fcode = if bidi { pic.f_code } else { pic.f_code | 0xff };
    }
    let (cols, rows) = ((w + 15) / 16, (h + 15) / 16);
    if count > (cols * rows) as usize {
        return -EINVAL;
    }
    let mut capacity = 192usize; // upper bound on generated header bytes
    let mut last_size = 0;
    let mut previous = 0u32;
    for i in 0..count {
        let s = slices.add(i);
        let size = match check_slice(s, cols, rows, i + 1 == count) {
            Ok(n) => n,
            Err(e) => return e,
        };
        let position =
            (*s).param.slice_vertical_position * cols + (*s).param.slice_horizontal_position;
        if (i == 0 && position != 0) || (i != 0 && position <= previous) {
            return -EINVAL;
        }
        previous = position;
        last_size = size;
        capacity = match capacity.checked_add(size) {
            Some(n) if n <= isize::MAX as usize => n,
            _ => return -E2BIG,
        };
    }
    let mut wtr = Writer::default();
    if wtr.bytes.try_reserve_exact(capacity).is_err() {
        return -ENOMEM;
    }
    if intra {
        wtr.sequence(profile, w, h, &iq, tr == 0);
    }
    wtr.picture(pic, tr, fcode);
    if !intra {
        wtr.start(0xb5);
        wtr.put(4, 3);
        wtr.matrix(&iq);
        wtr.put(2, 0);
    }
    wtr.align();
    for i in 0..count {
        let s = slices.add(i);
        let size = if i + 1 == count { last_size } else { (*s).size };
        wtr.bytes
            .extend_from_slice(std::slice::from_raw_parts((*s).data, size));
    }
    crate::ffi::publish(&wtr.bytes, out, out_size)
}

unsafe fn read_picture(pic: *const VAPictureParameterBufferMPEG2) -> Picture {
    let ext = core::ptr::addr_of!((*pic).picture_coding_extension.bits);
    Picture {
        width: (*pic).horizontal_size,
        height: (*pic).vertical_size,
        forward: (*pic).forward_reference_picture,
        backward: (*pic).backward_reference_picture,
        f_code: (*pic).f_code as u32,
        kind: (*pic).picture_coding_type,
        extension: Extension::intra_dc_precision_raw(ext)
            | Extension::picture_structure_raw(ext) << 2
            | Extension::top_field_first_raw(ext) << 4
            | Extension::frame_pred_frame_dct_raw(ext) << 5
            | Extension::concealment_motion_vectors_raw(ext) << 6
            | Extension::q_scale_type_raw(ext) << 7
            | Extension::intra_vlc_format_raw(ext) << 8
            | Extension::alternate_scan_raw(ext) << 9
            | Extension::repeat_first_field_raw(ext) << 10
            | Extension::progressive_frame_raw(ext) << 11,
    }
}

unsafe fn read_iq(iq: *const VAIQMatrixBufferMPEG2) -> Option<Iq> {
    if iq.is_null()
        || (*iq).load_intra_quantiser_matrix == 0
        || (*iq).load_non_intra_quantiser_matrix == 0
        || (*iq).load_chroma_intra_quantiser_matrix == 0
        || (*iq).load_chroma_non_intra_quantiser_matrix == 0
    {
        return None;
    }
    Some(Iq {
        intra: (*iq).intra_quantiser_matrix,
        non_intra: (*iq).non_intra_quantiser_matrix,
        chroma_intra: (*iq).chroma_intra_quantiser_matrix,
        chroma_non_intra: (*iq).chroma_non_intra_quantiser_matrix,
    })
}

unsafe fn clear_outputs(out: *mut *mut u8, out_size: *mut usize) {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    if !out_size.is_null() {
        *out_size = 0;
    }
}

/// # Safety
/// The C caller must follow the pointer and ownership contract in `mpeg_decode.h`.
#[no_mangle]
pub unsafe extern "C" fn cc_mpeg2_au(
    profile: VAProfile,
    tr: u32,
    pic: *const VAPictureParameterBufferMPEG2,
    iq: *const VAIQMatrixBufferMPEG2,
    slices: *const VaSlice,
    count: usize,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> c_int {
    clear_outputs(out, out_size);
    if out.is_null() || out_size.is_null() || pic.is_null() || slices.is_null() || count == 0 {
        return -EINVAL;
    }
    pack(
        profile,
        tr,
        false,
        &read_picture(pic),
        iq,
        slices,
        count,
        out,
        out_size,
    )
}

/// # Safety
/// A non-null GOP must point to an initialized, readable state.
#[no_mangle]
pub unsafe extern "C" fn cc_mpeg2_gop_finish(gop: *const Gop) -> c_int {
    if gop.is_null() {
        -EINVAL
    } else if (*gop).next_display == (*gop).future_display {
        0
    } else {
        -EINVAL
    }
}

unsafe fn gop_au(
    gop: *mut Gop,
    target: u32,
    tr: u32,
    allow_open: bool,
    pic: *const VAPictureParameterBufferMPEG2,
    iq: *const VAIQMatrixBufferMPEG2,
    slices: *const VaSlice,
    count: usize,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> c_int {
    clear_outputs(out, out_size);
    if out.is_null()
        || out_size.is_null()
        || gop.is_null()
        || pic.is_null()
        || slices.is_null()
        || count == 0
        || target == u32::MAX
        || tr > 1023
    {
        return -EINVAL;
    }
    let pic = &read_picture(pic);
    if pic.kind != I && pic.kind != P && pic.kind != B {
        return -ENOTSUP;
    }
    let gop = &mut *gop;
    if pic.kind != I
        && (gop.width == 0
            || gop.width != u32::from(pic.width)
            || gop.height != u32::from(pic.height))
    {
        return -EINVAL;
    }
    let mut next = *gop;
    match pic.kind {
        I => {
            if cc_mpeg2_gop_finish(gop) != 0 {
                return -EINVAL;
            }
            // In an open GOP the I anchor is decoded before the leading Bs
            // (TR 0..tr-1), which still reference the last anchor of the
            // preceding GOP. Never synthesize that anchor at a stream start.
            let past = if tr != 0 {
                if !allow_open
                    || gop.width != u32::from(pic.width)
                    || gop.height != u32::from(pic.height)
                    || gop.width == 0
                    || target == gop.future
                {
                    return -EINVAL;
                }
                gop.future
            } else {
                u32::MAX
            };
            next = Gop {
                width: u32::from(pic.width),
                height: u32::from(pic.height),
                past,
                future: target,
                future_display: tr,
                next_display: 0,
            };
        }
        P => {
            if cc_mpeg2_gop_finish(gop) != 0
                || tr <= gop.future_display
                || pic.forward != gop.future
                || target == gop.future
            {
                return -EINVAL;
            }
            next.past = gop.future;
            next.future = target;
            next.next_display = gop.future_display + 1;
            next.future_display = tr;
        }
        _ => {
            if gop.next_display >= gop.future_display
                || tr != gop.next_display
                || pic.forward != gop.past
                || pic.backward != gop.future
                || target == gop.past
                || target == gop.future
            {
                return -EINVAL;
            }
            next.next_display += 1;
        }
    }
    let rc = pack(
        VAProfileMPEG2Main,
        tr,
        true,
        pic,
        iq,
        slices,
        count,
        out,
        out_size,
    );
    if rc == 0 {
        *gop = next;
    }
    rc
}

/// # Safety
/// The C caller must follow the pointer and ownership contract in `mpeg_decode.h`.
#[no_mangle]
pub unsafe extern "C" fn cc_mpeg2_gop_au(
    gop: *mut Gop,
    target: VASurfaceID,
    tr: u32,
    pic: *const VAPictureParameterBufferMPEG2,
    iq: *const VAIQMatrixBufferMPEG2,
    slices: *const VaSlice,
    count: usize,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> c_int {
    gop_au(
        gop, target, tr, false, pic, iq, slices, count, out, out_size,
    )
}

/// Private stream variant: a nonzero I TR starts an open GOP with the preceding
/// anchor retained for leading B pictures. The stream must start in a closed GOP.
///
/// # Safety
/// Same pointer and ownership requirements as `cc_mpeg2_gop_au`.
#[no_mangle]
pub unsafe extern "C" fn cc_mpeg2_main_stream_au(
    gop: *mut Gop,
    target: VASurfaceID,
    tr: u32,
    pic: *const VAPictureParameterBufferMPEG2,
    iq: *const VAIQMatrixBufferMPEG2,
    slices: *const VaSlice,
    count: usize,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> c_int {
    gop_au(gop, target, tr, true, pic, iq, slices, count, out, out_size)
}
