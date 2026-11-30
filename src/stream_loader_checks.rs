//! Structural checks for the SDK and HEVC anchor.

use super::abi::*;
use core::ffi::{c_char, c_int, c_void, CStr};
use core::mem::{align_of, size_of, MaybeUninit};
use core::ptr::{self, null_mut, NonNull};
use core::slice;
use std::ffi::{CString, OsStr};
use std::fs;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub(super) const HEVC_LIB_COUNT: usize = 9;
pub(super) const HEVC_LIB_MASK: u32 = (1 << HEVC_LIB_COUNT) - 1;
include!(concat!(env!("OUT_DIR"), "/hevc_runtime.rs"));

pub(super) fn errno() -> c_int {
    unsafe { *__errno_location() }
}

pub(super) struct CAllocation(NonNull<c_char>);
impl CAllocation {
    pub(super) fn new(ptr: *mut c_char) -> Option<Self> {
        NonNull::new(ptr).map(Self)
    }
    pub(super) fn as_cstr(&self) -> &CStr {
        unsafe { CStr::from_ptr(self.0.as_ptr()) }
    }
}
impl Drop for CAllocation {
    fn drop(&mut self) {
        unsafe { free(self.0.as_ptr().cast()) };
    }
}

pub(super) fn canonical(path: &CStr) -> Result<CAllocation, c_int> {
    CAllocation::new(unsafe { realpath(path.as_ptr(), null_mut()) }).ok_or_else(|| -errno())
}

#[derive(Clone, Copy)]
pub(super) struct PathBuffer([c_char; PATH_MAX as usize]);
impl PathBuffer {
    pub(super) const fn new() -> Self {
        Self([0; PATH_MAX as usize])
    }
    pub(super) fn as_mut_ptr(&mut self) -> *mut c_char {
        self.0.as_mut_ptr()
    }
    pub(super) fn as_cstr(&self) -> &CStr {
        unsafe { CStr::from_ptr(self.0.as_ptr()) }
    }
}

pub(super) fn hevc_lib_index(name: &[u8]) -> Option<usize> {
    HEVC_RUNTIME
        .iter()
        .position(|lib| lib.to_bytes() == name)
}

pub(super) fn hevc_file_path(dir: &CStr, index: usize) -> Option<PathBuffer> {
    let mut path = PathBuffer::new();
    let name = HEVC_RUNTIME[index];
    let n = unsafe {
        snprintf(
            path.as_mut_ptr(),
            PATH_MAX as _,
            c"%s/%s".as_ptr(),
            dir.as_ptr(),
            name.as_ptr(),
        )
    };
    (0 < n && n < PATH_MAX as c_int).then_some(path)
}

pub(super) fn platform_library(name: &[u8]) -> bool {
    matches!(
        name,
        b"libc.so.6"
            | b"libm.so.6"
            | b"libdl.so.2"
            | b"libpthread.so.0"
            | b"librt.so.1"
            | b"ld-linux-aarch64.so.1"
    )
}

fn regular(st: &stat) -> bool {
    st.st_mode & S_IFMT == S_IFREG
}

struct Directory(NonNull<DIR>);
impl Drop for Directory {
    fn drop(&mut self) {
        unsafe { closedir(self.0.as_ptr()) };
    }
}

// A glibc hwcaps subdirectory can outrank the verified RPATH. Reject all
// non-regular entries, as well as overrides of platform libraries.
fn flat_directory(path: &CStr) -> bool {
    let Some(dir) = NonNull::new(unsafe { opendir(path.as_ptr()) }).map(Directory) else {
        return false;
    };
    loop {
        unsafe {
            *__errno_location() = 0;
            let entry = readdir(dir.0.as_ptr());
            if entry.is_null() {
                return errno() == 0;
            }
            let name = CStr::from_ptr(ptr::addr_of!((*entry).d_name).cast::<c_char>());
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            let mut st = MaybeUninit::uninit();
            if platform_library(name.to_bytes())
                || fstatat(
                    dirfd(dir.0.as_ptr()),
                    name.as_ptr(),
                    st.as_mut_ptr(),
                    AT_SYMLINK_NOFOLLOW as c_int,
                ) != 0
                || !regular(&st.assume_init())
            {
                return false;
            }
        }
    }
}

fn verify_hevc_files(dir: &CStr) -> bool {
    HEVC_RUNTIME.iter().enumerate().all(|(i, name)| {
        hevc_file_path(dir, i)
            .and_then(|path| map_regular_elf(path.as_cstr(), SDK_ELF_MAX))
            .is_some_and(|elf| hevc_sdk_elf(elf.bytes(), name).is_some())
    })
}

// The package owns exactly these relative links, while the SDK owns the
// regular files two levels above. Check raw link bytes before resolving them.
fn packaged_hevc_sdk(dir: &Path) -> Option<&Path> {
    let sdk = dir.parent()?.parent()?;
    let mut seen = 0;
    for entry in fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let bit = 1 << hevc_lib_index(name.as_bytes())?;
        let link = entry.path();
        let dest = fs::read_link(&link).ok()?;
        let target = sdk.join(&name);
        if seen & bit != 0
            || dest.as_os_str().as_bytes().strip_prefix(b"../../") != Some(name.as_bytes())
            || !fs::symlink_metadata(&target).ok()?.is_file()
            || fs::canonicalize(link).ok()?.as_os_str() != target.as_os_str()
        {
            return None;
        }
        seen |= bit;
    }
    (seen == HEVC_LIB_MASK).then_some(sdk)
}

pub(super) fn verify_hevc_runtime_files(dir: &CStr) -> bool {
    if dir != HEVC_PACKAGED_RUNTIME_DIR {
        return flat_directory(dir) && verify_hevc_files(dir);
    }
    let dir = Path::new(OsStr::from_bytes(dir.to_bytes()));
    let Some(sdk) = packaged_hevc_sdk(dir) else {
        return false;
    };
    CString::new(sdk.as_os_str().as_bytes()).is_ok_and(|sdk| verify_hevc_files(&sdk))
}

fn region(data: &[u8], offset: u64, len: u64) -> Option<&[u8]> {
    let start = usize::try_from(offset).ok()?;
    let end = usize::try_from(offset.checked_add(len)?).ok()?;
    data.get(start..end)
}

// All three generated ELF records contain only C integer scalars/arrays/
// unions of those scalars, so every bit pattern is valid. Keep this function
// private and use it only for those records.
unsafe fn elf_record<T: Copy>(data: &[u8]) -> Option<T> {
    (data.len() >= size_of::<T>()).then(|| unsafe { data.as_ptr().cast::<T>().read_unaligned() })
}

fn elf_dynamic<'a>(
    data: &'a [u8],
    mut visit: impl FnMut(u32, Option<&'a CStr>) -> Option<()>,
) -> Option<()> {
    let eh = unsafe { elf_record::<Elf64_Ehdr>(data) }?;
    let ph_size = size_of::<Elf64_Phdr>();
    if !eh.e_ident.starts_with(b"\x7fELF")
        || eh.e_ident[EI_CLASS as usize] != ELFCLASS64 as u8
        || eh.e_ident[EI_DATA as usize] != ELFDATA2LSB as u8
        || eh.e_type != ET_DYN as u16
        || eh.e_phentsize as usize != ph_size
        || eh.e_phoff % align_of::<Elf64_Phdr>() as u64 != 0
    {
        return None;
    }
    let ph = region(data, eh.e_phoff, u64::from(eh.e_phnum) * ph_size as u64)?;
    let headers = || {
        ph.chunks_exact(ph_size)
            .map(|p| unsafe { elf_record::<Elf64_Phdr>(p).unwrap() })
    };
    let mut segments = headers().filter(|p| p.p_type == PT_DYNAMIC);
    let segment = segments.next()?;
    if segments.next().is_some() || segment.p_offset % align_of::<Elf64_Dyn>() as u64 != 0 {
        return None;
    }
    let dynamic = region(data, segment.p_offset, segment.p_filesz)?;
    let entries = || {
        dynamic
            .chunks_exact(size_of::<Elf64_Dyn>())
            .map(|p| unsafe { elf_record::<Elf64_Dyn>(p).unwrap() })
    };
    let (mut straddr, mut strsize) = (0, 0);
    for ent in entries() {
        if ent.d_tag == DT_NULL as i64 {
            break;
        }
        if ent.d_tag == DT_STRTAB as i64 {
            straddr = unsafe { ent.d_un.d_ptr };
        }
        if ent.d_tag == DT_STRSZ as i64 {
            strsize = unsafe { ent.d_un.d_val };
        }
    }
    if strsize == 0 {
        return None;
    }
    let strings = headers().filter(|p| p.p_type == PT_LOAD).find_map(|p| {
        let start = straddr.checked_sub(p.p_vaddr)?;
        region(region(data, p.p_offset, p.p_filesz)?, start, strsize)
    })?;
    for ent in entries() {
        let Ok(tag) = u32::try_from(ent.d_tag) else {
            continue;
        };
        let value = match tag {
            DT_NULL => return Some(()),
            DT_NEEDED | DT_RPATH | DT_RUNPATH | DT_SONAME => {
                let offset = usize::try_from(unsafe { ent.d_un.d_val }).ok()?;
                Some(CStr::from_bytes_until_nul(strings.get(offset..)?).ok()?)
            }
            _ => None,
        };
        visit(tag, value)?;
    }
    None // No terminating DT_NULL in the bounded PT_DYNAMIC segment.
}

fn aarch64(data: &[u8]) -> bool {
    unsafe { elf_record::<Elf64_Ehdr>(data) }.is_some_and(|eh| eh.e_machine == EM_AARCH64 as u16)
}

fn anchor_elf(data: &[u8], dir: &CStr, name: &[u8]) -> Option<()> {
    if !aarch64(data) {
        return None;
    }
    let (mut libs, mut rpath, mut soname) = (0, false, false);
    elf_dynamic(data, |tag, value| {
        match tag {
            DT_RUNPATH | DT_FILTER | DT_AUXILIARY | DT_DEPAUDIT | DT_AUDIT => return None,
            DT_NEEDED => {
                let flag = 1 << hevc_lib_index(value?.to_bytes())?;
                if libs & flag != 0 {
                    return None;
                }
                libs |= flag;
            }
            DT_RPATH if !rpath && value? == dir => rpath = true,
            DT_SONAME if !soname && value?.to_bytes() == name => soname = true,
            DT_RPATH | DT_SONAME => return None,
            _ => (),
        }
        Some(())
    })?;
    (libs == HEVC_LIB_MASK && rpath && soname).then_some(())
}

fn hevc_sdk_elf(data: &[u8], name: &CStr) -> Option<()> {
    if !aarch64(data) {
        return None;
    }
    let mut soname = false;
    elf_dynamic(data, |tag, value| {
        match tag {
            DT_FILTER | DT_AUXILIARY | DT_DEPAUDIT | DT_AUDIT => return None,
            DT_SONAME if !soname && value? == name => soname = true,
            DT_SONAME => return None,
            DT_NEEDED => {
                let needed = value?.to_bytes();
                if hevc_lib_index(needed).is_none() && !platform_library(needed) {
                    return None;
                }
            }
            _ => (),
        }
        Some(())
    })?;
    soname.then_some(())
}

struct Mapped(*mut c_void, usize);
impl Mapped {
    fn bytes(&self) -> &[u8] {
        // The private map remains live for the borrow.
        unsafe { slice::from_raw_parts(self.0.cast(), self.1) }
    }
}
impl Drop for Mapped {
    fn drop(&mut self) {
        unsafe { munmap(self.0, self.1) };
    }
}

const SDK_ELF_MAX: u64 = 16 * 1024 * 1024;

fn map_regular_elf(path: &CStr, max_size: u64) -> Option<Mapped> {
    let fd = unsafe {
        open(
            path.as_ptr(),
            (O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK) as c_int,
        )
    };
    if fd < 0 {
        return None;
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut st = MaybeUninit::<stat>::uninit();
    if unsafe { fstat(fd.as_raw_fd(), st.as_mut_ptr()) } != 0 {
        return None;
    }
    let st = unsafe { st.assume_init() };
    if !regular(&st) || st.st_size <= 0 || st.st_size as u64 > max_size {
        return None;
    }
    let len = st.st_size as usize;
    let image = unsafe {
        mmap(
            null_mut(),
            len,
            PROT_READ as c_int,
            MAP_PRIVATE as c_int,
            fd.as_raw_fd(),
            0,
        )
    };
    // glibc MAP_FAILED is (void *)-1.
    if image.addr() == usize::MAX {
        return None;
    }
    (!image.is_null()).then(|| Mapped(image, len))
}

// The path must identify a regular file; callers resolve loaded mapping paths.
pub(super) fn with_soname<T>(path: &CStr, f: impl FnOnce(Option<&CStr>) -> T) -> Option<T> {
    let image = map_regular_elf(path, SDK_ELF_MAX)?;
    let mut soname = None;
    elf_dynamic(image.bytes(), |tag, value| {
        if tag == DT_SONAME && soname.replace(value?).is_some() {
            return None;
        }
        Some(())
    })?;
    Some(f(soname))
}

pub(super) fn verify_anchor(path: &CStr, dir: &CStr) -> bool {
    let name = path
        .to_bytes()
        .rsplit(|&b| b == b'/')
        .next()
        .unwrap_or_default();
    // The matched-runtime contract requires an unchanged trusted SDK/anchor
    // directory for the duration of the process.
    map_regular_elf(path, 1024 * 1024)
        .is_some_and(|elf| anchor_elf(elf.bytes(), dir, name).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn packaged_hevc_rejects_extra_entries_and_nonexact_links() {
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let temp = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!(
                "cedarc-hevc-{}-{}",
                std::process::id(),
                stamp.as_nanos()
            ));
        fs::create_dir(&temp).unwrap();
        let sdk = Cleanup(temp);
        let dir = sdk.0.join("libva-cedarc/hevc-matched");
        fs::create_dir_all(&dir).unwrap();
        for name in HEVC_RUNTIME {
            let name = OsStr::from_bytes(name.to_bytes());
            fs::write(sdk.0.join(name), b"fixture").unwrap();
            symlink(Path::new("../..").join(name), dir.join(name)).unwrap();
        }
        assert_eq!(packaged_hevc_sdk(&dir), Some(sdk.0.as_path()));

        let extra = dir.join("glibc-hwcaps");
        fs::create_dir(&extra).unwrap();
        assert!(packaged_hevc_sdk(&dir).is_none());
        fs::remove_dir(extra).unwrap();

        let name = OsStr::from_bytes(HEVC_RUNTIME[0].to_bytes());
        fs::remove_file(dir.join(name)).unwrap();
        assert!(packaged_hevc_sdk(&dir).is_none());
        symlink(sdk.0.join(name), dir.join(name)).unwrap();
        assert!(packaged_hevc_sdk(&dir).is_none());
    }
}
