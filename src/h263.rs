//! Ordinary H.263 short-header I/P picture packer. Requires source PSC
//! side data, so this port alone does not justify advertising a VA profile.

#![cfg(feature = "va-abi")]

use crate::va_abi::{
    _VAPictureParameterBufferMPEG4__bindgen_ty_1__bindgen_ty_1 as VolBits,
    _VAPictureParameterBufferMPEG4__bindgen_ty_2__bindgen_ty_1 as VopBits,
    VAPictureParameterBufferMPEG4, VASliceParameterBufferMPEG4, VASurfaceID,
};

const EINVAL: i32 = 22;
const ENOMEM: i32 = 12;
const ENOTSUP: i32 = 95;
const EOVERFLOW: i32 = 75;
const INVALID_SURFACE: u32 = u32::MAX;
const HEADER_BYTES: usize = 6;
const MB_PHASE: u32 = 2;
const AU_LIMIT: usize = 4 * 1024 * 1024;
const TR_SHIFT: u32 = 20;

struct Picture {
    width: u16,
    height: u16,
    forward: u32,
    backward: u32,
    vol: u32,
    vop: u32,
    sprites: u8,
    precision: u8,
    fcode_forward: u8,
    fcode_backward: u8,
    gobs: u8,
    macroblocks_per_gob: u8,
}

struct Slice {
    data: *const u8,
    size: usize,
    declared_size: u32,
    phase: u32,
    flags: u32,
    number: u32,
    quant: i32,
}

#[repr(C)]
pub struct VaSlice {
    param: VASliceParameterBufferMPEG4,
    data: *const u8,
    size: usize,
}

fn header(format: u64, coding_type: u32, quant: i32) -> u64 {
    // 50-bit picture layer through the zero PEI bit.
    (0x20 << 28)
        | (1 << 19)
        | (format << 12)
        | (u64::from(coding_type) << 11)
        | ((quant as u64) << 2)
}

fn pack(
    tr: u8,
    previous: u32,
    src: &[u8; HEADER_BYTES + 1],
    p: &Picture,
    s: &Slice,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> i32 {
    let format = match (p.width, p.height) {
        (176, 144) => 2,
        (352, 288) => 3,
        _ => return -ENOTSUP,
    };
    let coding_type = p.vop & 3;
    const VOL_MASK: u32 = 0x1e7f; // Exclude rounding accuracy and resync flag.
    const VOL_REQUIRED: u32 = (1 << 4) | (1 << 1) | 1;
    if coding_type > 1
        || p.vol & VOL_MASK != VOL_REQUIRED
        || p.vop & 0x310 != 0 // Rounding, top field, alternate scan.
        || p.sprites != 0
        || !matches!(p.precision, 0 | 5)
        || p.fcode_forward > 1
        || p.fcode_backward > 1
    {
        return -ENOTSUP;
    }
    if u16::from(p.macroblocks_per_gob) != p.width / 16
        || u16::from(p.gobs) != p.height / 16
        || p.backward != INVALID_SURFACE
        || if coding_type == 1 {
            previous == INVALID_SURFACE || p.forward != previous
        } else {
            p.forward != INVALID_SURFACE
        }
    {
        return -EINVAL;
    }
    if s.phase != MB_PHASE || s.flags != 0 || s.number != 0 {
        return -ENOTSUP;
    }
    if s.data.is_null()
        || s.size == 0
        || s.size != s.declared_size as usize
        || !(1..=31).contains(&s.quant)
    {
        return -EINVAL;
    }
    if s.size > AU_LIMIT - HEADER_BYTES {
        return -EOVERFLOW;
    }

    let original = src.iter().fold(0u64, |bits, &b| (bits << 8) | u64::from(b)) >> (8 - MB_PHASE);
    let new_header = header(format, coding_type, s.quant);
    if original & !(0xff << TR_SHIFT) != new_header {
        return -ENOTSUP;
    }
    // SAFETY: caller supplies the complete span; a single nonempty span
    // within the allocation limit was checked above.
    let data = unsafe { std::slice::from_raw_parts(s.data, s.size) };
    let mb_mask = 0xff >> MB_PHASE;
    if (src[HEADER_BYTES] ^ data[0]) & mb_mask != 0 {
        return -EINVAL;
    }
    let mut bytes = Vec::new();
    if bytes.try_reserve_exact(HEADER_BYTES + s.size).is_err() {
        return -ENOMEM;
    }
    let encoded = ((new_header | (u64::from(tr) << TR_SHIFT)) >> MB_PHASE).to_be_bytes();
    bytes.extend_from_slice(&encoded[encoded.len() - HEADER_BYTES..]);
    bytes.push(data[0] & mb_mask); // Zero CPM and PEI; leave MB/GOB data alone.
    bytes.extend_from_slice(&data[1..]);
    unsafe { crate::ffi::publish(&bytes, out, out_size) }
}

/// # Safety
/// Pointers must satisfy the access requirements of `h263_decode.h`.
/// Success transfers a malloc-owned AU to the C caller.
#[no_mangle]
pub unsafe extern "C" fn cc_h263_au(
    tr: u8,
    previous: VASurfaceID,
    source: *const u8,
    source_size: usize,
    picture: *const VAPictureParameterBufferMPEG4,
    slice: *const VaSlice,
    slice_count: usize,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> i32 {
    if out.is_null() || out_size.is_null() {
        return -EINVAL;
    }
    unsafe {
        out.write(std::ptr::null_mut());
        out_size.write(0);
    }
    if picture.is_null() || slice.is_null() || slice_count == 0 {
        return -EINVAL;
    }
    if source.is_null() {
        return -ENOTSUP;
    }
    if source_size <= HEADER_BYTES {
        return -EINVAL;
    }
    if slice_count != 1 {
        return -ENOTSUP;
    }
    unsafe {
        let vol = core::ptr::addr_of!((*picture).vol_fields.bits);
        let vop = core::ptr::addr_of!((*picture).vop_fields.bits);
        let p = Picture {
            width: (*picture).vop_width,
            height: (*picture).vop_height,
            forward: (*picture).forward_reference_picture,
            backward: (*picture).backward_reference_picture,
            // These shifts describe the packer's normalized syntax.
            vol: VolBits::short_video_header_raw(vol)
                | VolBits::chroma_format_raw(vol) << 1
                | VolBits::interlaced_raw(vol) << 3
                | VolBits::obmc_disable_raw(vol) << 4
                | VolBits::sprite_enable_raw(vol) << 5
                | VolBits::quant_type_raw(vol) << 9
                | VolBits::quarter_sample_raw(vol) << 10
                | VolBits::data_partitioned_raw(vol) << 11
                | VolBits::reversible_vlc_raw(vol) << 12,
            vop: VopBits::vop_coding_type_raw(vop)
                | VopBits::vop_rounding_type_raw(vop) << 4
                | VopBits::top_field_first_raw(vop) << 8
                | VopBits::alternate_vertical_scan_flag_raw(vop) << 9,
            sprites: (*picture).no_of_sprite_warping_points,
            precision: (*picture).quant_precision,
            fcode_forward: (*picture).vop_fcode_forward,
            fcode_backward: (*picture).vop_fcode_backward,
            gobs: (*picture).num_gobs_in_vop,
            macroblocks_per_gob: (*picture).num_macroblocks_in_gob,
        };
        let s = Slice {
            data: (*slice).data,
            size: (*slice).size,
            declared_size: (*slice).param.slice_data_size,
            phase: (*slice).param.macroblock_offset,
            flags: (*slice).param.slice_data_flag,
            number: (*slice).param.macroblock_number,
            quant: (*slice).param.quant_scale,
        };
        let prefix = &*source.cast::<[u8; HEADER_BYTES + 1]>();
        pack(tr, previous, prefix, &p, &s, out, out_size)
    }
}
