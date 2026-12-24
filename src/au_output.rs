//! Commit validated Annex B spans to a single C-owned allocation.

use std::{ffi::c_void, ptr::copy_nonoverlapping};

pub(crate) const START: &[u8] = &[0, 0, 0, 1];

extern "C" {
    fn malloc(size: usize) -> *mut c_void;
}

pub(crate) struct AnnexB<'a> {
    headers: Vec<u8>,
    nals: Vec<&'a [u8]>,
    len: usize,
}

impl<'a> AnnexB<'a> {
    pub(crate) fn new(
        headers: Vec<u8>,
        nals: Vec<&'a [u8]>,
        limit: usize,
        too_big: i32,
    ) -> Result<Self, i32> {
        let len = nals
            .iter()
            .try_fold(headers.len(), |len, nal| {
                len.checked_add(START.len())?.checked_add(nal.len())
            })
            .filter(|&len| len <= limit && len <= isize::MAX as usize)
            .ok_or(too_big)?;
        if len == 0 {
            return Err(-22); // EINVAL
        }
        Ok(Self { headers, nals, len })
    }

    /// # Safety
    /// The outputs must be distinct writable slots, already cleared, and
    /// must not alias the source spans. The caller frees the result with free().
    pub(crate) unsafe fn publish(self, out: *mut *mut u8, out_size: *mut usize) -> i32 {
        unsafe { self.publish_inner(out, out_size, false) }
    }

    /// Length-prefixed experiment: headers are already framed; write the VCL
    /// lengths into the final allocation instead of first constructing Annex B.
    #[cfg(any(feature = "hevc", feature = "h264"))]
    pub(crate) unsafe fn publish_length4(self, out: *mut *mut u8, out_size: *mut usize) -> i32 {
        if self.nals.iter().any(|nal| nal.is_empty() || nal.len() > u32::MAX as usize) {
            return -22;
        }
        unsafe { self.publish_inner(out, out_size, true) }
    }

    /// Same checked AU size as `publish_length4`, but leave the single
    /// validated VCL borrowed by the synchronous caller.
    #[cfg(feature = "hevc")]
    pub(crate) unsafe fn publish_length4_prefix(self, out: *mut *mut u8, out_size: *mut usize) -> i32 {
        let [nal] = self.nals.as_slice() else { return -22 };
        if out.is_null() || out_size.is_null() || nal.is_empty() || nal.len() > u32::MAX as usize {
            return -22;
        }
        let size = self.len - nal.len();
        let data = unsafe { malloc(size) }.cast::<u8>();
        if data.is_null() {
            return -12;
        }
        let len_be = (nal.len() as u32).to_be_bytes();
        // SAFETY: `new` counted the headers and length; the fresh allocation
        // is disjoint and the output slots follow the `publish` contract.
        unsafe {
            copy_nonoverlapping(self.headers.as_ptr(), data, self.headers.len());
            copy_nonoverlapping(len_be.as_ptr(), data.add(self.headers.len()), len_be.len());
            out.write(data);
            out_size.write(size);
        }
        0
    }

    unsafe fn publish_inner(self, out: *mut *mut u8, out_size: *mut usize, length4: bool) -> i32 {
        if out.is_null() || out_size.is_null() {
            return -22; // EINVAL
        }
        let data = unsafe { malloc(self.len) }.cast::<u8>();
        if data.is_null() {
            return -12; // ENOMEM
        }
        let mut dest = data;
        // SAFETY: every part was counted in `new`; malloc provides a fresh
        // non-overlapping allocation. No Rust reference to unwritten bytes.
        unsafe {
            copy_nonoverlapping(self.headers.as_ptr(), dest, self.headers.len());
            dest = dest.add(self.headers.len());
            for nal in self.nals {
                let len_be = (nal.len() as u32).to_be_bytes();
                let prefix = if length4 { &len_be[..] } else { START };
                copy_nonoverlapping(prefix.as_ptr(), dest, START.len());
                dest = dest.add(START.len());
                copy_nonoverlapping(nal.as_ptr(), dest, nal.len());
                dest = dest.add(nal.len());
            }
            out.write(data);
            out_size.write(self.len);
        }
        0
    }
}
