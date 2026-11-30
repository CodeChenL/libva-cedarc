//! Buffer backing and ownership transitions for the VA driver.
//!
//! Calls run under the driver mutex. Field pointers refer to stable object
//! slots and submission entries; the client mapping is not borrowed as a
//! slice, and the two raw links are cleared before slot reuse.

use crate::ffi::{calloc, malloc};
use std::ffi::{c_int, c_uint, c_void};
use std::ptr;

// The C header checks these against the libva headers used to build the driver.
const SUCCESS: c_int = 0;
const OPERATION_FAILED: c_int = 1;
const ALLOCATION_FAILED: c_int = 2;
const INVALID_BUFFER: c_int = 7;
const MAX_NUM_EXCEEDED: c_int = 11;
const SURFACE_BUSY: c_int = 16;
const INVALID_PARAMETER: c_int = 18;

#[repr(C)]
pub struct DataGroup {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct Buffer {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct CodedBuffer {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct BufferView {
    pub(crate) capacity_bytes: usize,
    pub(crate) data: *mut *mut c_void,
    pub(crate) mapped: *mut bool,
    pub(crate) pin: *mut *mut DataGroup,
    pub(crate) pin_owner: *mut *mut Buffer,
}

type CodedMap = unsafe extern "C" fn(*mut CodedBuffer, *mut *mut c_void) -> c_int;
type CodedUnmap = unsafe extern "C" fn(*mut CodedBuffer) -> c_int;

extern "C" {
    fn free(data: *mut c_void);
}

// The caller supplies a readable input of `bytes` bytes, or NULL for zero-fill.
unsafe fn allocate(bytes: usize, source: *const c_void) -> *mut c_void {
    if source.is_null() {
        return calloc(1, bytes);
    }
    let data = malloc(bytes);
    if !data.is_null() {
        ptr::copy_nonoverlapping(source.cast::<u8>(), data.cast::<u8>(), bytes);
    }
    data
}

/// `used` and `out` are valid non-aliasing outputs. Neither changes on error.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_buffer_alloc(
    size: c_uint,
    count: c_uint,
    source: *const c_void,
    used: *mut usize,
    limit: usize,
    out: *mut *mut c_void,
) -> c_int {
    if size == 0 || count == 0 {
        return INVALID_PARAMETER;
    }
    let Some(bytes) = (size as usize).checked_mul(count as usize) else {
        return MAX_NUM_EXCEEDED;
    };
    let Some(total) = (*used).checked_add(bytes) else {
        return MAX_NUM_EXCEEDED;
    };
    if total > limit || bytes > isize::MAX as usize {
        return MAX_NUM_EXCEEDED;
    }
    let data = allocate(bytes, source);
    if data.is_null() {
        return ALLOCATION_FAILED;
    }
    *out = data;
    *used = total;
    SUCCESS
}

// Transfer backing ownership to the submission (it already has the pointer).
unsafe fn detach(view: &BufferView) {
    *view.pin_owner = ptr::null_mut();
    *view.pin = ptr::null_mut();
}

/// `view` is a live slot projection. C supplies `coded` only for coded buffers.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_buffer_map(
    view: &BufferView,
    immutable_pin: bool,
    coded: *mut CodedBuffer,
    coded_map: CodedMap,
    out: *mut *mut c_void,
) -> c_int {
    if out.is_null() {
        return INVALID_PARAMETER;
    }
    if *view.mapped {
        return SURFACE_BUSY;
    }
    if !coded.is_null() {
        let status = coded_map(coded, out);
        if status == SUCCESS {
            *view.mapped = true;
        }
        return status;
    }
    if !view.pin_owner.is_null() {
        if immutable_pin {
            return SURFACE_BUSY; // VP8: immutable borrow through EndPicture.
        }
        // VP9: copy the full capacity before detaching. On allocation failure
        // the buffer stays pinned and the submission still borrows it.
        let copy = allocate(view.capacity_bytes, *view.data);
        if copy.is_null() {
            return ALLOCATION_FAILED;
        }
        detach(view);
        *view.data = copy;
    }
    *view.mapped = true;
    *out = *view.data;
    SUCCESS
}

/// `view` is a live slot projection. C supplies `coded` only for coded buffers.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_buffer_unmap(
    view: &BufferView,
    coded: *mut CodedBuffer,
    coded_unmap: CodedUnmap,
) -> c_int {
    if !*view.mapped {
        return INVALID_BUFFER;
    }
    let status = if coded.is_null() {
        SUCCESS
    } else {
        coded_unmap(coded)
    };
    if status == SUCCESS {
        *view.mapped = false;
    }
    status
}

/// Clear the backing; the caller resets the rest of the C slot on success.
/// `force` is used only for driver teardown, where existing maps are invalid.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_buffer_drop(
    view: &BufferView,
    used: *mut usize,
    force: bool,
) -> c_int {
    if !force && *view.mapped {
        return SURFACE_BUSY;
    }
    let Some(remaining) = (*used).checked_sub(view.capacity_bytes) else {
        return OPERATION_FAILED;
    };
    if view.pin_owner.is_null() {
        free(*view.data);
    } else {
        detach(view);
    }
    *view.data = ptr::null_mut();
    *used = remaining;
    SUCCESS
}

/// Attach a free submission entry to an unmapped buffer.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_buffer_pin(
    pin: *mut *mut DataGroup,
    group: *mut DataGroup,
    owner: *mut Buffer,
    group_owner: *mut *mut Buffer,
) -> c_int {
    if !(*pin).is_null() {
        return INVALID_PARAMETER;
    }
    *pin = group;
    *group_owner = owner;
    SUCCESS
}

/// Either unpin a still-live owner or free detached/copied backing.
#[no_mangle]
pub unsafe extern "C" fn cc_rs_data_group_release(data: *mut u8, owner_pin: *mut *mut DataGroup) {
    if owner_pin.is_null() {
        free(data.cast());
    } else {
        *owner_pin = ptr::null_mut();
    }
}
