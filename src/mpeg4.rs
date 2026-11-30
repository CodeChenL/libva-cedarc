//! MPEG-4 Part 2 single-reference I/P access-unit packer and its libva ABI entry.
//! The publisher owns allocation; the C caller frees the returned buffer.
use crate::mpeg4_geometry::HD;
use crate::va_abi::{
    _VAPictureParameterBufferMPEG4__bindgen_ty_1__bindgen_ty_1 as VolBits,
    _VAPictureParameterBufferMPEG4__bindgen_ty_2__bindgen_ty_1 as VopBits,
    VAPictureParameterBufferMPEG4, VAProfile, VAProfileMPEG4AdvancedSimple as VA_MPEG4_ASP,
    VAProfileMPEG4Simple as VA_MPEG4_SIMPLE, VASliceParameterBufferMPEG4, VASurfaceID,
};
use core::ffi::{c_int, c_void};
use std::panic::{catch_unwind, AssertUnwindSafe};

extern "C" {
    fn memchr(buf: *const c_void, byte: c_int, len: usize) -> *mut c_void;
}

const EINVAL: i32 = 22;
const ENOTSUP: i32 = 95;
const ENOMEM: i32 = 12;
const E2BIG: i32 = 7;
const EFAULT: i32 = 14;
const CLOCK: u32 = 25;
const CLOCK_BITS: u32 = 5;
const INVALID_SURFACE: u32 = u32::MAX;
const SUPPORTED_VOL: u32 = (1 << 1) | (1 << 4) | (1 << 13);
const VOL_SYNTAX_MASK: u32 = 0x3e7f; // Exclude sprite_warping_accuracy.

#[repr(C)]
pub struct Stream {
    pub width: u32,
    pub height: u32,
    pub tick: u32,
    pub reference: u32,
}

struct Picture {
    pub width: u16,
    pub height: u16,
    pub forward: u32,
    pub backward: u32,
    pub vol: u32,
    pub sprites: u8,
    pub precision: u8,
    pub vop: u32,
    pub fcode: u8,
    pub rounding: u8,
    pub dc_threshold: u8,
}

struct Slice {
    pub data: *const u8,
    pub size: usize,
    pub declared_size: u32,
    pub offset: u32,
    pub flags: u32,
    pub number: u32,
    pub quant: i32,
}

#[repr(C)]
pub struct VaSlice {
    param: VASliceParameterBufferMPEG4,
    data: *const u8,
    size: usize,
}

fn bit(value: u32, position: u32) -> bool {
    value & (1 << position) != 0
}

fn has_start_code(data: &[u8], phase: usize) -> bool {
    // Only complete bytes: the first partial byte is excluded even if zero.
    let mut next = usize::from(phase != 0) + 2;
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
            return true;
        }
        next = i + 1;
    }
    false
}

fn emit(out: &mut Vec<u8>, used: &mut u32, count: u32, value: u32) {
    let mut left = count;
    let mut bits = *used;
    while left != 0 {
        if bits == 0 {
            out.push(0);
        }
        left -= 1;
        let mask = ((value >> left) & 1) << (7 - bits);
        *out.last_mut().unwrap() |= mask as u8;
        bits += 1;
        if bits == 8 {
            bits = 0;
        }
    }
    *used = bits;
}

fn stuffing(out: &mut Vec<u8>, used: &mut u32) {
    let tail = 7 - *used;
    emit(out, used, 1, 0);
    emit(out, used, tail, (1 << tail) - 1);
}

fn start(out: &mut Vec<u8>, code: u8) {
    out.extend_from_slice(&[0, 0, 1, code]);
}

fn sequence(
    out: &mut Vec<u8>,
    used: &mut u32,
    width: u16,
    height: u16,
    vos_profile: u8,
    video_object_type: u8,
) {
    start(out, 0xb0);
    emit(out, used, 8, vos_profile.into());
    start(out, 0xb5);
    emit(out, used, 1, 0);
    emit(out, used, 4, 1);
    emit(out, used, 1, 0);
    stuffing(out, used);
    start(out, 0);
    start(out, 0x20);
    emit(out, used, 1, 0);
    emit(out, used, 8, video_object_type.into());
    emit(out, used, 1, 0); // No object-layer identifier: version 1.
    emit(out, used, 4, 1);
    emit(out, used, 1, 1);
    emit(out, used, 2, 1);
    emit(out, used, 1, 1);
    emit(out, used, 1, 0);
    emit(out, used, 2, 0);
    emit(out, used, 1, 1);
    emit(out, used, 16, CLOCK);
    emit(out, used, 1, 1);
    emit(out, used, 1, 0);
    emit(out, used, 1, 1);
    emit(out, used, 13, width as u32);
    emit(out, used, 1, 1);
    emit(out, used, 13, height as u32);
    emit(out, used, 1, 1);
    emit(out, used, 1, 0);
    emit(out, used, 1, 1);
    emit(out, used, 1, 0);
    emit(out, used, 1, 0);
    emit(out, used, 1, 0);
    emit(out, used, 1, 1);
    emit(out, used, 1, 1);
    emit(out, used, 1, 0);
    emit(out, used, 1, 0);
    stuffing(out, used);
}

fn pack(
    stream: &mut Stream,
    profile: VAProfile,
    target: u32,
    p: &Picture,
    s: &Slice,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> i32 {
    if target == INVALID_SURFACE {
        return -EINVAL;
    }
    if !matches!(profile, VA_MPEG4_SIMPLE | VA_MPEG4_ASP) {
        return -ENOTSUP;
    }
    if p.width == 0 || p.height == 0 {
        return -EINVAL;
    }
    let (vos_profile, video_object_type) = match (profile, (p.width.into(), p.height.into())) {
        (VA_MPEG4_SIMPLE, HD) => (0x05, 1), // Match the validated vendor input.
        (VA_MPEG4_SIMPLE, (1..=352, 1..=288)) => (0x03, 1), // Packer-only envelope.
        // ASP uses the same narrow version-1 VOL syntax, not general ASP or a level proof.
        (VA_MPEG4_ASP, HD) => (0xf5, 17),
        _ => return -ENOTSUP,
    };
    if p.vop & 3 > 1
        || p.vol & VOL_SYNTAX_MASK != SUPPORTED_VOL
        || p.sprites != 0
        || p.precision != 5
        || bit(p.vop, 8)
        || bit(p.vop, 9)
    {
        return -ENOTSUP;
    }
    let inter = p.vop & 3 != 0;
    let started = stream.width != 0;
    if (started && (p.width as u32 != stream.width || p.height as u32 != stream.height))
        || p.backward != INVALID_SURFACE
        || (inter
            && (!started
                || p.forward != stream.reference
                || target == stream.reference
                || !(1..=7).contains(&p.fcode)))
        || (!inter && p.forward != INVALID_SURFACE)
    {
        return -EINVAL;
    }
    if s.number != 0 || s.offset > 7 || s.flags != 0 {
        return -ENOTSUP;
    }
    if s.data.is_null()
        || s.size == 0
        || s.size != s.declared_size as usize
        || !(1..=31).contains(&s.quant)
    {
        return -EINVAL;
    }
    if s.size > isize::MAX as usize - 64 {
        return -E2BIG;
    }
    let data = unsafe { core::slice::from_raw_parts(s.data, s.size) };
    let phase = s.offset as usize;
    let last = data[s.size - 1];
    if last == 0xff {
        return -EINVAL;
    }
    if s.size == 1 {
        let ones = last.trailing_ones() as usize;
        if phase + ones + 1 >= 8 {
            return -EINVAL;
        }
    }
    if has_start_code(data, phase) {
        return -ENOTSUP;
    }

    // Choose a clock phase that preserves all macroblock bits byte-for-byte.
    let fixed = 14 + CLOCK_BITS + 4 * u32::from(inter);
    let mut seconds = (s.offset + 8 - (fixed & 7)) & 7;
    let mut tick = if started && seconds == 0 {
        stream.tick.wrapping_add(1)
    } else {
        0
    };
    if tick >= CLOCK {
        tick = 0;
        seconds += 8;
    }
    let mut bytes = Vec::new();
    if bytes.try_reserve_exact(s.size + 64).is_err() {
        return -ENOMEM;
    }
    let mut used = 0;
    if !started {
        sequence(
            &mut bytes,
            &mut used,
            p.width,
            p.height,
            vos_profile,
            video_object_type,
        );
    }
    start(&mut bytes, 0xb6);
    emit(&mut bytes, &mut used, 2, p.vop & 3);
    emit(&mut bytes, &mut used, seconds, (1 << seconds) - 1);
    emit(&mut bytes, &mut used, 1, 0);
    emit(&mut bytes, &mut used, 1, 1);
    emit(&mut bytes, &mut used, CLOCK_BITS, tick);
    emit(&mut bytes, &mut used, 1, 1);
    emit(&mut bytes, &mut used, 1, 1);
    if inter {
        emit(&mut bytes, &mut used, 1, p.rounding as u32);
    }
    emit(&mut bytes, &mut used, 3, p.dc_threshold as u32);
    emit(&mut bytes, &mut used, 5, s.quant as u32);
    if inter {
        emit(&mut bytes, &mut used, 3, p.fcode as u32);
    }
    let first = data[0] & (0xff >> phase);
    if phase != 0 {
        *bytes.last_mut().unwrap() |= first;
    } else {
        bytes.push(first);
    }
    bytes.extend_from_slice(&data[1..]);

    match unsafe { crate::ffi::publish(&bytes, out, out_size) } {
        0 => {
            *stream = Stream {
                width: p.width as u32,
                height: p.height as u32,
                tick,
                reference: target,
            };
            0
        }
        error => error,
    }
}

/// Package one VA MPEG-4 Simple or restricted Advanced Simple I/P VOP.
/// On success the caller owns `*out` and releases it with C `free`; on
/// failure the outputs are cleared.
///
/// # Safety
/// Non-null pointers must satisfy the layout and access requirements in
/// `mpeg4_decode.h`, including readability of the slice payload.
#[no_mangle]
pub unsafe extern "C" fn cc_mpeg4_au(
    stream: *mut Stream,
    profile: VAProfile,
    target: VASurfaceID,
    picture: *const VAPictureParameterBufferMPEG4,
    slice: *const VaSlice,
    out: *mut *mut u8,
    size: *mut usize,
) -> i32 {
    if !out.is_null() {
        unsafe { out.write(core::ptr::null_mut()) };
    }
    if !size.is_null() {
        unsafe { size.write(0) };
    }
    if stream.is_null() || picture.is_null() || slice.is_null() || out.is_null() || size.is_null() {
        return -EINVAL;
    }
    catch_unwind(AssertUnwindSafe(|| {
        unsafe {
            // Read only the used VA fields. The shifts encode our packer's
            // normalized bits, not the layout of libva's bitfield unions.
            let vol = core::ptr::addr_of!((*picture).vol_fields.bits);
            let vop = core::ptr::addr_of!((*picture).vop_fields.bits);
            let p = Picture {
                width: (*picture).vop_width,
                height: (*picture).vop_height,
                forward: (*picture).forward_reference_picture,
                backward: (*picture).backward_reference_picture,
                vol: VolBits::short_video_header_raw(vol)
                    | VolBits::chroma_format_raw(vol) << 1
                    | VolBits::interlaced_raw(vol) << 3
                    | VolBits::obmc_disable_raw(vol) << 4
                    | VolBits::sprite_enable_raw(vol) << 5
                    | VolBits::quant_type_raw(vol) << 9
                    | VolBits::quarter_sample_raw(vol) << 10
                    | VolBits::data_partitioned_raw(vol) << 11
                    | VolBits::reversible_vlc_raw(vol) << 12
                    | VolBits::resync_marker_disable_raw(vol) << 13,
                sprites: (*picture).no_of_sprite_warping_points,
                precision: (*picture).quant_precision,
                vop: VopBits::vop_coding_type_raw(vop)
                    | VopBits::top_field_first_raw(vop) << 8
                    | VopBits::alternate_vertical_scan_flag_raw(vop) << 9,
                fcode: (*picture).vop_fcode_forward,
                rounding: VopBits::vop_rounding_type_raw(vop) as u8,
                dc_threshold: VopBits::intra_dc_vlc_thr_raw(vop) as u8,
            };
            let s = Slice {
                data: (*slice).data,
                size: (*slice).size,
                declared_size: (*slice).param.slice_data_size,
                offset: (*slice).param.macroblock_offset,
                flags: (*slice).param.slice_data_flag,
                number: (*slice).param.macroblock_number,
                quant: (*slice).param.quant_scale,
            };
            // `pack` only writes stream state after successful publication.
            pack(&mut *stream, profile, target, &p, &s, out, size)
        }
    }))
    .unwrap_or(-EFAULT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpeg4_asp_header_keeps_the_same_vop() {
        extern "C" {
            fn free(ptr: *mut c_void);
        }
        let p = Picture {
            width: 1920,
            height: 1080,
            forward: INVALID_SURFACE,
            backward: INVALID_SURFACE,
            vol: SUPPORTED_VOL,
            sprites: 0,
            precision: 5,
            vop: 0,
            fcode: 0,
            rounding: 0,
            dc_threshold: 0,
        };
        let data = [0x40, 0x7f];
        let s = Slice {
            data: data.as_ptr(),
            size: data.len(),
            declared_size: data.len() as u32,
            offset: 0,
            flags: 0,
            number: 0,
            quant: 4,
        };
        let first_au = |profile| {
            let mut stream = Stream {
                width: 0,
                height: 0,
                tick: 0,
                reference: 0,
            };
            let (mut out, mut size) = (core::ptr::null_mut(), 0);
            assert_eq!(
                pack(&mut stream, profile, 1, &p, &s, &mut out, &mut size),
                0
            );
            let bytes = unsafe { core::slice::from_raw_parts(out, size) }.to_vec();
            unsafe { free(out.cast()) };
            bytes
        };
        let simple = first_au(VA_MPEG4_SIMPLE);
        let mut asp = first_au(VA_MPEG4_ASP);
        let vol = asp.windows(4).position(|b| b == [0, 0, 1, 0x20]).unwrap() + 4;
        assert_eq!((simple[4], asp[4]), (0x05, 0xf5));
        assert_eq!(u16::from_be_bytes([asp[vol], asp[vol + 1]]) >> 6, 17 << 1);
        asp[4] = 0x05;
        asp[vol] ^= 0x08; // Revert only the changed VOL type bit (17 -> 1).
        assert_eq!(asp, simple);
    }

    #[test]
    fn mpeg4_start_code_scan_boundaries() {
        for (data, phase, found) in [
            (&[][..], 0, false),
            (&[1][..], 0, false),
            (&[0, 1][..], 0, false),
            (&[0, 0, 1][..], 0, true),
            (&[0, 0, 1][..], 1, false),
            (&[0, 0, 0, 1][..], 7, true),
            (&[3, 1, 1, 0, 0, 1][..], 0, true),
            (&[3, 1, 1, 0, 0][..], 0, false),
        ] {
            assert_eq!(
                has_start_code(data, phase),
                found,
                "{data:?}, phase={phase}"
            );
        }
    }
}
