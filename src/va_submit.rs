//! Decode submission invariants. The driver lock covers all calls and their
//! callbacks. C owns VA object layouts and payload lifetimes; Rust does not
//! read or retain the compressed data.

use std::ffi::c_void;
use std::mem::MaybeUninit;

#[repr(C)]
pub struct Group {
    first: usize,
    count: usize,
    data: *const u8,
    bytes: usize,
}

#[repr(C)]
pub struct Slice {
    offset: usize,
    bytes: usize,
    complete: bool,
    data_out: *mut *const u8,
    size_out: *mut usize,
}

type GetGroup = unsafe extern "C" fn(*mut c_void, usize, *mut Group);
type GetSlice = unsafe extern "C" fn(*mut c_void, usize, *mut Slice) -> bool;

/// C has checked the picture and holds `ctx` and the payloads live. The group
/// and slice callbacks project in-range entries and writable output fields.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_submit_slices(
    ctx: *mut c_void,
    nslices: usize,
    ngroups: usize,
    group_at: GetGroup,
    slice_at: GetSlice,
) -> bool {
    if nslices == 0 || ngroups == 0 || ngroups > nslices {
        return false;
    }
    // Match parameters to data in submission order, regardless of the
    // RenderPicture call boundaries. Offsets are relative to each data group.
    for i in 0..ngroups {
        let mut group = MaybeUninit::uninit();
        group_at(ctx, i, group.as_mut_ptr());
        let group = group.assume_init();
        let Some(end) = group.first.checked_add(group.count) else {
            return false;
        };
        if group.count == 0 || end > nslices || group.data.is_null() {
            return false;
        }
        for j in group.first..end {
            let mut slice = MaybeUninit::uninit();
            if !slice_at(ctx, j, slice.as_mut_ptr()) {
                return false;
            }
            let slice = slice.assume_init();
            if !slice.complete
                || slice.bytes == 0
                || slice.offset >= group.bytes
                || slice.bytes > group.bytes - slice.offset
            {
                return false;
            }
            slice.data_out.write(group.data.add(slice.offset));
            slice.size_out.write(slice.bytes);
        }
    }
    true
}

#[repr(C)]
pub struct VpxLayout {
    nslices: usize,
    nparams: usize,
    ndata: usize,
    width: u32,
    height: u32,
    expected_width: u32,
    expected_height: u32,
    picture: bool,
    iq: bool,
    probability: bool,
    no_out_of_loop: bool,
}

#[no_mangle]
pub extern "C" fn cc_rs_submit_vpx_layout(layout: &VpxLayout, vp8: bool) -> bool {
    layout.picture
        && layout.nslices == 1
        && layout.nparams == 1
        && layout.ndata == 1
        && layout.width == layout.expected_width
        && layout.height == layout.expected_height
        && (!vp8 || (layout.iq && layout.probability && layout.no_out_of_loop))
}

#[repr(C)]
pub struct Reference {
    generation: i64,
    is_target: bool,
    bound: bool,
    decoded: bool,
    has_backing: bool,
}

type Lookup = unsafe extern "C" fn(*const c_void, u32, *mut Reference) -> bool;

unsafe fn valid_ref(
    ctx: *const c_void,
    id: u32,
    generation: i64,
    require_backing: bool,
    lookup: Lookup,
) -> bool {
    let mut reference = MaybeUninit::uninit();
    if !lookup(ctx, id, reference.as_mut_ptr()) {
        return false;
    }
    let reference = reference.assume_init();
    !reference.is_target
        && reference.bound
        && reference.decoded
        && reference.generation == generation
        && (!require_backing || reference.has_backing)
}

#[repr(C)]
pub struct Vp8Slots {
    generation: i64,
    last: u32,
    golden: u32,
    alt: u32,
}

#[no_mangle]
pub unsafe extern "C" fn cc_rs_submit_vp8_refs(
    ctx: *const c_void,
    key: bool,
    slots: &Vp8Slots,
    last: u32,
    golden: u32,
    alt: u32,
    lookup: Lookup,
) -> bool {
    if key {
        return true;
    }
    slots.generation != 0
        && last == slots.last
        && golden == slots.golden
        && alt == slots.alt
        && [last, golden, alt]
            .into_iter()
            .all(|id| valid_ref(ctx, id, slots.generation, true, lookup))
}

#[repr(C)]
pub struct Vp8Update {
    refresh_last: u8,
    refresh_golden: u8,
    refresh_alt: u8,
    copy_to_golden: u8,
    copy_to_alt: u8,
}

#[no_mangle]
pub extern "C" fn cc_rs_submit_vp8_commit(
    slots: &mut Vp8Slots,
    update: &Vp8Update,
    key: bool,
    target: u32,
    token: i64,
) {
    if key {
        slots.generation = token;
    }
    // RFC 6386 §§9.7–9.8 and §20.4: copy ALT then GOLDEN, then refresh.
    // GOLDEN may see the copied ALT, but never the later refreshed target.
    if update.copy_to_alt != 0 {
        slots.alt = if update.copy_to_alt == 1 {
            slots.last
        } else {
            slots.golden
        };
    }
    if update.copy_to_golden != 0 {
        slots.golden = if update.copy_to_golden == 1 {
            slots.last
        } else {
            slots.alt
        };
    }
    if update.refresh_golden != 0 {
        slots.golden = target;
    }
    if update.refresh_alt != 0 {
        slots.alt = target;
    }
    if update.refresh_last != 0 {
        slots.last = target;
    }
}

/// `ids` is a live C array of `count` u32 surface IDs.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_submit_vp9_refs(
    ctx: *const c_void,
    key: bool,
    prefix_size: u8,
    generation: i64,
    ids: *const u32,
    count: usize,
    invalid: u32,
    lookup: Lookup,
) -> bool {
    if prefix_size != 0 {
        return false;
    }
    if key {
        return true; // A keyframe uses none of the VA reference entries.
    }
    generation != 0
        && (0..count).all(|i| {
            let id = ids.add(i).read();
            id == invalid || valid_ref(ctx, id, generation, false, lookup)
        })
}
