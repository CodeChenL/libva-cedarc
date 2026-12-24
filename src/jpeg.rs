#![cfg(feature = "va-abi")]

use crate::va_abi::{
    _VAHuffmanTableBufferJPEGBaseline__bindgen_ty_1 as VaHuffmanTable,
    _VAPictureParameterBufferJPEGBaseline__bindgen_ty_1 as VaComponent,
    _VASliceParameterBufferJPEGBaseline__bindgen_ty_1 as VaScanComponent,
    VAHuffmanTableBufferJPEGBaseline, VAIQMatrixBufferJPEGBaseline,
    VAPictureParameterBufferJPEGBaseline, VASliceParameterBufferJPEGBaseline,
};
use core::ptr::addr_of;
use std::ffi::c_void;
use std::os::raw::c_int;
use std::slice;

extern "C" {
    fn memchr(buf: *const c_void, byte: c_int, len: usize) -> *mut c_void;
}

const EINVAL: c_int = 22;
const ENOTSUP: c_int = 95;
const E2BIG: c_int = 7;
const ENOMEM: c_int = 12;

struct Picture {
    pub width: u16,
    pub height: u16,
    pub color_space: u8,
    pub num_components: u8,
    pub rotation: u32,
    pub crop_x: i16,
    pub crop_y: i16,
    pub crop_width: u16,
    pub crop_height: u16,
    pub components: [Component; 3],
}
#[derive(Clone, Copy, Default)]
struct Component {
    pub id: u8,
    pub h: u8,
    pub v: u8,
    pub quant: u8,
}
#[derive(Clone, Copy, Default)]
struct ScanComponent {
    pub selector: u8,
    pub dc: u8,
    pub ac: u8,
}
struct Slice {
    pub num_components: u8,
    pub restart_interval: u16,
    pub components: [ScanComponent; 4],
    pub data: *const u8,
    pub size: usize,
}

impl Default for Slice {
    fn default() -> Self {
        Self {
            num_components: 0,
            restart_interval: 0,
            components: [ScanComponent::default(); 4],
            data: core::ptr::null(),
            size: 0,
        }
    }
}

#[repr(C)]
pub struct VaSlice {
    param: VASliceParameterBufferJPEGBaseline,
    data: *const u8,
    size: usize,
}

fn marker(v: &mut Vec<u8>, code: u8, length: u16) {
    v.extend_from_slice(&[0xff, code]);
    if length != 0 {
        v.extend_from_slice(&length.to_be_bytes());
    }
}

// Only the prefix described by the code counts needs to be initialized.
unsafe fn huffman_values<const N: usize>(
    lengths: &[u8; 16],
    values: *const [u8; N],
    ac: bool,
) -> Result<&[u8], i32> {
    let mut count = 0usize;
    let mut slots = 1u32;
    for &n in lengths {
        slots *= 2;
        if u32::from(n) >= slots {
            return Err(EINVAL);
        }
        slots -= u32::from(n);
        count += usize::from(n);
    }
    if count == 0 || count > N {
        return Err(EINVAL);
    }
    let values = slice::from_raw_parts(values.cast::<u8>(), count);
    let mut used = [false; 256];
    for &x in values {
        let v = usize::from(x);
        if std::mem::replace(&mut used[v], true) {
            return Err(EINVAL);
        }
        if !ac && x > 11 {
            return Err(EINVAL);
        }
        if ac && x != 0 && x != 0xf0 && ((x & 15) == 0 || (x & 15) > 10) {
            return Err(EINVAL);
        }
    }
    Ok(values)
}

fn dht(v: &mut Vec<u8>, selector: u8, lengths: &[u8; 16], values: &[u8]) {
    marker(v, 0xc4, (19 + values.len()) as u16);
    v.push(selector);
    v.extend_from_slice(lengths);
    v.extend_from_slice(values);
}

fn scan_size(data: &[u8], mcus: u32, restart_interval: u16, last: bool) -> Result<usize, i32> {
    let restarts = if restart_interval == 0 {
        0
    } else {
        (mcus - 1) / u32::from(restart_interval)
    };
    let mut restarts_seen = 0u32;
    let mut have_data = false;
    let mut size = data.len();
    let mut pos = 0usize;
    while pos < data.len() {
        let tail = &data[pos..];
        // SAFETY: tail is readable for exactly tail.len() bytes.
        let hit = unsafe { memchr(tail.as_ptr().cast(), 0xff, tail.len()) };
        if hit.is_null() {
            have_data = true;
            break;
        }
        // SAFETY: a nonnull result points into the same tail slice.
        let start = pos + unsafe { hit.cast::<u8>().offset_from(tail.as_ptr()) } as usize;
        if start != pos {
            have_data = true;
        }
        let mut i = start + 1;
        while i < data.len() && data[i] == 0xff {
            i += 1;
        }
        if i == data.len() {
            return Err(EINVAL);
        }
        let code = data[i];
        i += 1;
        if code == 0 && i - start == 2 {
            have_data = true;
        } else if (0xd0..=0xd7).contains(&code) {
            if !have_data || restarts_seen >= restarts || code != 0xd0 + (restarts_seen & 7) as u8 {
                return Err(EINVAL);
            }
            restarts_seen += 1;
            have_data = false;
        } else if code == 0xd9 && last {
            size = start;
            if data[i..].iter().any(|&b| b != 0) {
                return Err(ENOTSUP);
            }
            break;
        } else {
            return Err(ENOTSUP);
        }
        pos = i;
    }
    if have_data && restarts_seen == restarts {
        Ok(size)
    } else {
        Err(EINVAL)
    }
}

#[cfg(test)]
fn scan_size_bytewise(
    data: &[u8],
    mcus: u32,
    restart_interval: u16,
    last: bool,
) -> Result<usize, i32> {
    let restarts = if restart_interval == 0 {
        0
    } else {
        (mcus - 1) / u32::from(restart_interval)
    };
    let mut restarts_seen = 0u32;
    let mut have_data = false;
    let mut size = data.len();
    let mut i = 0usize;
    while i < data.len() {
        let start = i;
        i += 1;
        if data[start] != 0xff {
            have_data = true;
            continue;
        }
        while i < data.len() && data[i] == 0xff {
            i += 1;
        }
        if i == data.len() {
            return Err(EINVAL);
        }
        let code = data[i];
        i += 1;
        if code == 0 && i - start == 2 {
            have_data = true;
        } else if (0xd0..=0xd7).contains(&code) {
            if !have_data || restarts_seen >= restarts || code != 0xd0 + (restarts_seen & 7) as u8 {
                return Err(EINVAL);
            }
            restarts_seen += 1;
            have_data = false;
        } else if code == 0xd9 && last {
            size = start;
            if data[i..].iter().any(|&b| b != 0) {
                return Err(ENOTSUP);
            }
            break;
        } else {
            return Err(ENOTSUP);
        }
    }
    if have_data && restarts_seen == restarts {
        Ok(size)
    } else {
        Err(EINVAL)
    }
}

#[cfg(test)]
#[test]
fn memchr_scan_matches_bytewise_validation() {
    let alphabet = [0, 1, 0xff, 0xd0, 0xd1, 0xd9];
    for len in 0..=5 {
        let combinations = alphabet.len().pow(len as u32);
        for mut code in 0..combinations {
            let mut data = [0; 5];
            for byte in &mut data[..len] {
                *byte = alphabet[code % alphabet.len()];
                code /= alphabet.len();
            }
            for (mcus, interval) in [(1, 0), (8, 3)] {
                for last in [false, true] {
                    assert_eq!(
                        scan_size(&data[..len], mcus, interval, last),
                        scan_size_bytewise(&data[..len], mcus, interval, last),
                        "{data:02x?} mcus={mcus} interval={interval} last={last}"
                    );
                }
            }
        }
    }
}

/// # Safety
/// The caller supplies VA parameters and borrowed spans as specified in
/// `jpeg_decode.h` and releases successful output with C `free`.
#[no_mangle]
pub unsafe extern "C" fn cc_jpeg_au(
    pic: *const VAPictureParameterBufferJPEGBaseline,
    iq: *const VAIQMatrixBufferJPEGBaseline,
    huff: *const VAHuffmanTableBufferJPEGBaseline,
    slices: *const VaSlice,
    count: usize,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> c_int {
    if !out.is_null() {
        *out = std::ptr::null_mut();
    }
    if !out_size.is_null() {
        *out_size = 0;
    }
    if out.is_null()
        || out_size.is_null()
        || pic.is_null()
        || iq.is_null()
        || huff.is_null()
        || slices.is_null()
        || count == 0
    {
        return -EINVAL;
    }
    let (width, height, num_components) = (
        (*pic).picture_width,
        (*pic).picture_height,
        (*pic).num_components,
    );
    if width == 0 || height == 0 || num_components == 0 {
        return -EINVAL;
    }
    let n = usize::from(num_components);
    if (n != 1 && n != 3) || count > n {
        return -ENOTSUP;
    }
    let mut view = Picture {
        width,
        height,
        color_space: (*pic).color_space,
        num_components,
        rotation: (*pic).rotation,
        crop_x: (*pic).crop_rectangle.x,
        crop_y: (*pic).crop_rectangle.y,
        crop_width: (*pic).crop_rectangle.width,
        crop_height: (*pic).crop_rectangle.height,
        components: [Component::default(); 3],
    };
    for (i, c) in view.components[..n].iter_mut().enumerate() {
        let p = addr_of!((*pic).components).cast::<VaComponent>().add(i);
        *c = Component {
            id: (*p).component_id,
            h: (*p).h_sampling_factor,
            v: (*p).v_sampling_factor,
            quant: (*p).quantiser_table_selector,
        };
    }
    pack(&view, iq, huff, slices, count, out, out_size)
}

unsafe fn pack(
    pic: &Picture,
    iq: *const VAIQMatrixBufferJPEGBaseline,
    huff: *const VAHuffmanTableBufferJPEGBaseline,
    va_slices: *const VaSlice,
    count: usize,
    out: *mut *mut u8,
    out_size: *mut usize,
) -> c_int {
    let n = usize::from(pic.num_components);
    if pic.color_space != 0
        || pic.rotation != 0
        || pic.crop_x != 0
        || pic.crop_y != 0
        || ((pic.crop_width != 0 || pic.crop_height != 0)
            && (pic.crop_width != pic.width || pic.crop_height != pic.height))
    {
        return -ENOTSUP;
    }
    let mut max_h = 0u32;
    let mut max_v = 0u32;
    let mut qmask = 0u8;
    let components = &pic.components[..n];
    for (i, c) in components.iter().enumerate() {
        if c.h == 0 || c.h > 4 || c.v == 0 || c.v > 4 || c.quant > 3 {
            return -EINVAL;
        }
        if components[..i].iter().any(|x| x.id == c.id) {
            return -EINVAL;
        }
        max_h = max_h.max(u32::from(c.h));
        max_v = max_v.max(u32::from(c.v));
        qmask |= 1 << c.quant;
    }

    let mut seen = 0u8;
    let mut dcmask = 0u8;
    let mut acmask = 0u8;
    let mut sizes = [0; 3];
    let mut capacity = 1024usize; // upper bound on generated header bytes
    let mut slices: [Slice; 3] = std::array::from_fn(|_| Slice::default());
    for (i, s) in slices[..count].iter_mut().enumerate() {
        let span = va_slices.add(i);
        let p = addr_of!((*span).param);
        if (*p).slice_data_flag != 0
            || (*p).slice_horizontal_position != 0
            || (*p).slice_vertical_position != 0
        {
            return -ENOTSUP;
        }
        s.data = (*span).data;
        s.size = (*span).size;
        s.num_components = (*p).num_components;
        if s.data.is_null()
            || s.size == 0
            || (*p).slice_data_size as usize != s.size
            || s.num_components == 0
            || s.num_components > pic.num_components
        {
            return -EINVAL;
        }
        if s.size > isize::MAX as usize || (s.data as usize).checked_add(s.size).is_none() {
            return -E2BIG;
        }
        let mut blocks = 0u32;
        let mut scaled_w = u32::from(pic.width);
        let mut scaled_h = u32::from(pic.height);
        for (j, scan_c) in s.components[..usize::from(s.num_components)]
            .iter_mut()
            .enumerate()
        {
            let sc = addr_of!((*p).components).cast::<VaScanComponent>().add(j);
            *scan_c = ScanComponent {
                selector: (*sc).component_selector,
                dc: (*sc).dc_table_selector,
                ac: (*sc).ac_table_selector,
            };
            let c = match components.iter().position(|c| c.id == scan_c.selector) {
                Some(c) if seen & (1 << c) == 0 => c,
                _ => return -EINVAL,
            };
            let dc = scan_c.dc;
            let ac = scan_c.ac;
            if dc > 1 || ac > 1 {
                return -ENOTSUP;
            }
            dcmask |= 1 << dc;
            acmask |= 1 << ac;
            seen |= 1 << c;
            let component = &components[c];
            if s.num_components == 1 {
                scaled_w *= u32::from(component.h);
                scaled_h *= u32::from(component.v);
            } else {
                blocks += u32::from(component.h) * u32::from(component.v);
            }
        }
        if blocks > 10 {
            return -EINVAL;
        }
        let cols = (scaled_w + 8 * max_h - 1) / (8 * max_h);
        let rows = (scaled_h + 8 * max_v - 1) / (8 * max_v);
        let mcus = cols * rows;
        if (*p).num_mcus != mcus {
            return -EINVAL;
        }
        s.restart_interval = (*p).restart_interval;
        match scan_size(
            slice::from_raw_parts(s.data, s.size),
            mcus,
            s.restart_interval,
            i + 1 == count,
        ) {
            Ok(n) => sizes[i] = n,
            Err(e) => return -e,
        }
        capacity = match capacity.checked_add(sizes[i]) {
            Some(n) if n <= isize::MAX as usize => n,
            _ => return -E2BIG,
        };
    }
    if seen != (1u8 << n) - 1 {
        return -ENOTSUP;
    }
    let mut quantisers = [None; 4];
    for (i, table) in quantisers.iter_mut().enumerate() {
        if qmask & (1 << i) != 0 {
            if *addr_of!((*iq).load_quantiser_table).cast::<u8>().add(i) == 0 {
                return -ENOTSUP;
            }
            let values = &*addr_of!((*iq).quantiser_table).cast::<[u8; 64]>().add(i);
            if values.contains(&0) {
                return -EINVAL;
            }
            *table = Some(values);
        }
    }
    let mut dc = [None; 2];
    let mut ac = [None; 2];
    for i in 0..2 {
        let mask = 1 << i;
        if (dcmask | acmask) & mask == 0 {
            continue;
        }
        if *addr_of!((*huff).load_huffman_table).cast::<u8>().add(i) == 0 {
            return -ENOTSUP;
        }
        let table = addr_of!((*huff).huffman_table)
            .cast::<VaHuffmanTable>()
            .add(i);
        if dcmask & mask != 0 {
            let lengths = &*addr_of!((*table).num_dc_codes);
            match huffman_values(lengths, addr_of!((*table).dc_values), false) {
                Ok(values) => dc[i] = Some((lengths, values)),
                Err(e) => return -e,
            }
        }
        if acmask & mask != 0 {
            let lengths = &*addr_of!((*table).num_ac_codes);
            match huffman_values(lengths, addr_of!((*table).ac_values), true) {
                Ok(values) => ac[i] = Some((lengths, values)),
                Err(e) => return -e,
            }
        }
    }

    let mut v = Vec::new();
    if v.try_reserve_exact(capacity).is_err() {
        return -ENOMEM;
    }
    marker(&mut v, 0xd8, 0);
    for (i, table) in quantisers.iter().enumerate() {
        if let Some(table) = table {
            marker(&mut v, 0xdb, 67);
            v.push(i as u8);
            v.extend_from_slice(*table);
        }
    }
    marker(&mut v, 0xc0, (8 + 3 * n) as u16);
    v.push(8);
    v.extend_from_slice(&pic.height.to_be_bytes());
    v.extend_from_slice(&pic.width.to_be_bytes());
    v.push(n as u8);
    for c in components {
        v.extend_from_slice(&[c.id, c.h << 4 | c.v, c.quant]);
    }
    for i in 0..2 {
        if let Some((lengths, values)) = dc[i] {
            dht(&mut v, i as u8, lengths, values);
        }
        if let Some((lengths, values)) = ac[i] {
            dht(&mut v, 0x10 | i as u8, lengths, values);
        }
    }
    let mut interval = 0u16;
    for (s, size) in slices[..count].iter().zip(sizes) {
        if interval != s.restart_interval {
            interval = s.restart_interval;
            marker(&mut v, 0xdd, 4);
            v.extend_from_slice(&interval.to_be_bytes());
        }
        marker(&mut v, 0xda, 6 + 2 * u16::from(s.num_components));
        v.push(s.num_components);
        for c in &s.components[..usize::from(s.num_components)] {
            v.extend_from_slice(&[c.selector, c.dc << 4 | c.ac]);
        }
        v.extend_from_slice(&[0, 63, 0]);
        v.extend_from_slice(slice::from_raw_parts(s.data, size));
    }
    marker(&mut v, 0xd9, 0);
    crate::ffi::publish(&v, out, out_size)
}
