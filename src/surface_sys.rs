//! Linux GNU LP64 syscall boundary for the surface store.

#[cfg(not(all(
    target_os = "linux",
    target_env = "gnu",
    target_pointer_width = "64",
    target_endian = "little",
    any(target_arch = "x86_64", target_arch = "aarch64"),
)))]
compile_error!("surface syscall ABI is verified only for Linux GNU x86_64 and AArch64 LP64");

#[cfg(feature = "driver")]
use super::UploadAccess;
use crate::ffi::{fstatfs64, StatFs64};
#[cfg(feature = "driver")]
use core::ffi::c_void;
use core::ffi::{c_char, c_int, c_long, c_short, c_ulong};
use core::mem::{align_of, offset_of, size_of, MaybeUninit};
use std::ffi::CStr;

const EINTR: c_int = 4;
const EBADF: c_int = 9;
#[cfg(feature = "driver")]
const EAGAIN: c_int = 11;
const SC_PAGESIZE: c_int = 30;
const SEEK_END: c_int = 2;
const O_ACCMODE: c_int = 0o3;
const O_RDWR: c_int = 0o2;
const O_CLOEXEC: c_int = 0o2000000;
const O_PATH: c_int = 0o10000000;
const F_GETFL: c_int = 3;
const F_DUPFD_CLOEXEC: c_int = 1030;
const POLLOUT: c_short = 0x004;
const POLLERR: c_short = 0x008;
const POLLHUP: c_short = 0x010;
const POLLNVAL: c_short = 0x020;
const DMA_BUF_MAGIC: c_long = 0x444d4142;
// linux/dma-heap.h and asm-generic/ioctl.h: _IOWR('H', 0, struct …).
const DMA_HEAP_IOCTL_ALLOC: c_ulong =
    (3 << 30) | ((size_of::<DmaHeapAllocationData>() as c_ulong) << 16) | ((b'H' as c_ulong) << 8);
#[cfg(feature = "driver")]
const PROT_READ: c_int = 1;
#[cfg(feature = "driver")]
const PROT_WRITE: c_int = 2;
#[cfg(feature = "driver")]
const MAP_SHARED: c_int = 1;
#[cfg(feature = "driver")]
const DMA_BUF_SYNC_READ: u64 = 1 << 0;
#[cfg(feature = "driver")]
const DMA_BUF_SYNC_WRITE: u64 = 2 << 0;
#[cfg(feature = "driver")]
const DMA_BUF_SYNC_START: u64 = 0 << 2;
#[cfg(feature = "driver")]
const DMA_BUF_SYNC_END: u64 = 1 << 2;
// linux/dma-buf.h and asm-generic/ioctl.h: _IOW('b', 0, struct dma_buf_sync).
#[cfg(feature = "driver")]
const DMA_BUF_IOCTL_SYNC: c_ulong =
    (1 << 30) | ((size_of::<DmaBufSync>() as c_ulong) << 16) | ((b'b' as c_ulong) << 8);

#[repr(C)]
struct DmaHeapAllocationData {
    len: u64,
    fd: u32,
    fd_flags: u32,
    heap_flags: u64,
}

#[cfg(feature = "driver")]
#[repr(C)]
struct DmaBufSync {
    flags: u64,
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}

const _: () = {
    assert!(size_of::<DmaHeapAllocationData>() == 24 && align_of::<DmaHeapAllocationData>() == 8);
    assert!(offset_of!(DmaHeapAllocationData, fd) == 8);
    assert!(offset_of!(DmaHeapAllocationData, fd_flags) == 12);
    assert!(offset_of!(DmaHeapAllocationData, heap_flags) == 16);
    assert!(size_of::<PollFd>() == 8 && align_of::<PollFd>() == 4);
    assert!(offset_of!(PollFd, events) == 4 && offset_of!(PollFd, revents) == 6);
};

#[cfg(feature = "driver")]
const _: () = {
    assert!(size_of::<DmaBufSync>() == 8 && align_of::<DmaBufSync>() == 8);
    assert!(offset_of!(DmaBufSync, flags) == 0);
    assert!(DMA_BUF_IOCTL_SYNC == 0x4008_6200);
};

// Use the glibc large-file entry points (as with _FILE_OFFSET_BITS=64).
unsafe extern "C" {
    fn __errno_location() -> *mut c_int;
    fn sysconf(name: c_int) -> c_long;
    fn fcntl64(fd: c_int, command: c_int, ...) -> c_int;
    fn open64(path: *const c_char, flags: c_int, ...) -> c_int;
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn lseek64(fd: c_int, offset: c_long, whence: c_int) -> c_long;
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
    #[cfg(feature = "driver")]
    fn mmap64(
        addr: *mut c_void,
        length: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    #[cfg(feature = "driver")]
    fn munmap(addr: *mut c_void, length: usize) -> c_int;
}

fn errno() -> c_int {
    // glibc returns a pointer to the calling thread's errno.
    unsafe { *__errno_location() }
}

fn retry_eintr(mut call: impl FnMut() -> c_int) -> c_int {
    loop {
        let result = call();
        if result >= 0 || errno() != EINTR {
            return result;
        }
    }
}

pub(super) fn page_size() -> c_long {
    unsafe { sysconf(SC_PAGESIZE) }
}

/// Borrow the fd and return a fresh CLOEXEC fd, -2 for EBADF, or -1.
pub(super) fn dup(fd: c_int) -> c_int {
    let copy = retry_eintr(|| unsafe { fcntl64(fd, F_DUPFD_CLOEXEC, 0 as c_int) });
    if copy >= 0 {
        copy
    } else if errno() == EBADF {
        -2
    } else {
        -1
    }
}

pub(super) fn alloc(size: u32) -> c_int {
    alloc_heap(size, c"/dev/dma_heap/system")
}

#[cfg(feature = "driver")]
pub(super) fn alloc_cma(size: u32, path: &CStr) -> c_int {
    alloc_heap(size, path)
}

fn alloc_heap(size: u32, path: &CStr) -> c_int {
    let heap = retry_eintr(|| unsafe { open64(path.as_ptr(), O_RDWR | O_CLOEXEC) });
    if heap < 0 {
        return -1;
    }

    let mut request = DmaHeapAllocationData {
        len: u64::from(size),
        fd: 0,
        fd_flags: (O_RDWR | O_CLOEXEC) as u32,
        heap_flags: 0,
    };
    let result = retry_eintr(|| unsafe {
        ioctl(
            heap,
            DMA_HEAP_IOCTL_ALLOC,
            &mut request as *mut DmaHeapAllocationData,
        )
    });
    // Linux releases the descriptor even on EINTR; never retry close.
    unsafe { close(heap) };
    if result < 0 {
        -1
    } else {
        request.fd as c_int
    }
}

/// Actual byte length, -1 for an unsupported fd, -2 if size lookup fails.
pub(super) fn dma_buf_size(fd: c_int) -> i64 {
    let flags = unsafe { fcntl64(fd, F_GETFL) };
    let mut fs = MaybeUninit::<StatFs64>::uninit();
    if flags < 0
        || (flags & O_ACCMODE) != O_RDWR
        || (flags & O_PATH) != 0
        || unsafe { fstatfs64(fd, fs.as_mut_ptr()) } < 0
        || unsafe { core::ptr::addr_of!((*fs.as_ptr()).f_type).read() } != DMA_BUF_MAGIC
    {
        return -1;
    }
    let size = unsafe { lseek64(fd, 0, SEEK_END) };
    if size < 0 {
        -2
    } else {
        size
    }
}

/// Check queued implicit reservation users, not Cedar decode completion.
pub(super) fn poll_write(fd: c_int) -> c_int {
    let mut pfd = PollFd {
        fd,
        events: POLLOUT,
        revents: 0,
    };
    let result = retry_eintr(|| unsafe { poll(&mut pfd, 1, 0) });
    if result < 0 || (pfd.revents & (POLLERR | POLLHUP | POLLNVAL)) != 0 {
        -1
    } else {
        c_int::from((pfd.revents & POLLOUT) != 0)
    }
}

#[cfg(feature = "driver")]
fn upload_access_flags(access: UploadAccess) -> (c_int, u64) {
    match access {
        UploadAccess::ReadWrite => (
            PROT_READ | PROT_WRITE,
            DMA_BUF_SYNC_READ | DMA_BUF_SYNC_WRITE,
        ),
        UploadAccess::Read => (PROT_READ, DMA_BUF_SYNC_READ),
        UploadAccess::Write => (PROT_WRITE, DMA_BUF_SYNC_WRITE),
    }
}

#[cfg(feature = "driver")]
pub(super) fn map_upload(fd: c_int, size: u32, access: UploadAccess) -> *mut c_void {
    let (prot, _) = upload_access_flags(access);
    unsafe {
        mmap64(
            core::ptr::null_mut(),
            size as usize,
            prot,
            MAP_SHARED,
            fd,
            0,
        )
    }
}

#[cfg(feature = "driver")]
fn sync_upload(fd: c_int, phase: u64, access: UploadAccess) -> c_int {
    let (_, direction) = upload_access_flags(access);
    let request = DmaBufSync {
        flags: phase | direction,
    };
    // DMA_BUF_IOCTL_SYNC requires restarting on either transient error.
    loop {
        let result = unsafe { ioctl(fd, DMA_BUF_IOCTL_SYNC, &request as *const DmaBufSync) };
        if result >= 0 || !matches!(errno(), EINTR | EAGAIN) {
            return result;
        }
    }
}

#[cfg(feature = "driver")]
pub(super) fn sync_upload_start(fd: c_int, access: UploadAccess) -> c_int {
    sync_upload(fd, DMA_BUF_SYNC_START, access)
}

#[cfg(feature = "driver")]
pub(super) fn sync_upload_end(fd: c_int, access: UploadAccess) -> c_int {
    sync_upload(fd, DMA_BUF_SYNC_END, access)
}

#[cfg(feature = "driver")]
pub(super) unsafe fn unmap_upload(ptr: *mut c_void, size: u32) -> c_int {
    unsafe { munmap(ptr, size as usize) }
}
