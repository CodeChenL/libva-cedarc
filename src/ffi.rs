//! C allocation boundary for compressed bitstream results. Pixel buffers do
//! not use this helper. The C caller releases successfully published data with free().

use std::ffi::c_void;
#[cfg(any(feature = "surface", feature = "cedar-encoder"))]
use std::ffi::{c_int, c_long, c_ulong};
use std::ptr;

extern "C" {
    pub(crate) fn malloc(size: usize) -> *mut c_void;
    #[cfg(any(feature = "va-objects", feature = "cedar-decoder"))]
    pub(crate) fn calloc(count: usize, size: usize) -> *mut c_void;
    #[cfg(any(feature = "surface", feature = "cedar-encoder"))]
    pub(crate) fn fstatfs64(fd: c_int, stat: *mut StatFs64) -> c_int;
}

// glibc <sys/vfs.h> on the verified Linux GNU LP64 targets.
#[cfg(any(feature = "surface", feature = "cedar-encoder"))]
#[repr(C)]
pub(crate) struct StatFs64 {
    pub(crate) f_type: c_long,
    f_bsize: c_long,
    f_blocks: c_ulong,
    f_bfree: c_ulong,
    f_bavail: c_ulong,
    f_files: c_ulong,
    f_ffree: c_ulong,
    f_fsid: [c_int; 2],
    f_namelen: c_long,
    f_frsize: c_long,
    f_flags: c_long,
    f_spare: [c_long; 4],
}

#[cfg(any(feature = "surface", feature = "cedar-encoder"))]
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<StatFs64>() == 120 && align_of::<StatFs64>() == 8);
    assert!(offset_of!(StatFs64, f_type) == 0 && offset_of!(StatFs64, f_spare) == 88);
};

/// # Safety
/// `out` and `size` must be separate writable C output slots or null.
pub unsafe fn publish(bytes: &[u8], out: *mut *mut u8, size: *mut usize) -> i32 {
    if !out.is_null() {
        unsafe { out.write(ptr::null_mut()) };
    }
    if !size.is_null() {
        unsafe { size.write(0) };
    }
    if out.is_null() || size.is_null() || bytes.is_empty() {
        return -22; // EINVAL
    }
    let p = unsafe { malloc(bytes.len()) }.cast::<u8>();
    if p.is_null() {
        return -12; // ENOMEM
    }
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        out.write(p);
        size.write(bytes.len());
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    extern "C" {
        fn free(p: *mut c_void);
    }
    #[test]
    fn malloc_result_survives_source() {
        let mut data = ptr::null_mut();
        let mut size = 0;
        assert_eq!(unsafe { publish(&[1, 3, 5], &mut data, &mut size) }, 0);
        assert_eq!(
            unsafe { std::slice::from_raw_parts(data, size) },
            &[1, 3, 5]
        );
        unsafe { free(data.cast()) };
        assert_eq!(unsafe { publish(&[], &mut data, &mut size) }, -22);
        assert!(data.is_null());
        assert_eq!(size, 0);
    }
}
