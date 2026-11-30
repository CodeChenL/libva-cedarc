//! Private SBM hook for the matched HEVC wakeup anchor.

use core::arch::asm;
use core::cell::UnsafeCell;
use core::ffi::{c_int, c_void};
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering};

const _: () = assert!(size_of::<c_int>() == 4 && size_of::<*mut c_void>() == 8);

type Add = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int;
type Snapshot = unsafe extern "C" fn() -> u32;
type Complete = unsafe extern "C" fn(u32, c_int);

struct Callbacks {
    real: Add,
    snapshot: Snapshot,
    complete: Complete,
}

struct Binding {
    callbacks: UnsafeCell<MaybeUninit<Callbacks>>,
    bound: AtomicBool,
}

// SAFETY: the loader serializes all bind attempts. Only the first successful
// bind writes the table, before publishing it with Release; readers use Acquire.
unsafe impl Sync for Binding {}

static BINDING: Binding = Binding {
    callbacks: UnsafeCell::new(MaybeUninit::uninit()),
    bound: AtomicBool::new(false),
};

/// # Safety
/// The caller holds the loader lock and binds before plugin registration.
/// Non-null callbacks must stay callable for the anchor's lifetime.
#[no_mangle]
pub unsafe extern "C" fn cc_sbm_wakeup_bind(
    real: Option<Add>,
    snapshot: Option<Snapshot>,
    complete: Option<Complete>,
) -> c_int {
    let (Some(real), Some(snapshot), Some(complete)) = (real, snapshot, complete) else {
        return -1;
    };
    if BINDING.bound.load(Ordering::Acquire) {
        return -1;
    }
    // SAFETY: this is the first valid bind under the loader lock.
    unsafe {
        (*BINDING.callbacks.get()).write(Callbacks {
            real,
            snapshot,
            complete,
        });
    }
    BINDING.bound.store(true, Ordering::Release);
    0
}

#[inline]
fn unbound() -> ! {
    // Preserve the non-returning C trap without importing abort or a runtime.
    #[cfg(target_arch = "aarch64")]
    unsafe {
        asm!("brk #0x3e8", options(noreturn, nostack));
    }
    #[cfg(target_arch = "x86_64")]
    unsafe {
        asm!("ud2", options(noreturn, nostack));
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    compile_error!("the matched wakeup anchor requires AArch64 or x86-64");
}

/// # Safety
/// The arguments must satisfy the vendor `addFramePic` contract.
#[no_mangle]
pub unsafe extern "C" fn addFramePic(sbm: *mut c_void, picture: *mut c_void) -> c_int {
    if !BINDING.bound.load(Ordering::Acquire) {
        unbound();
    }
    // SAFETY: Acquire observed the published, permanently initialized table.
    let callbacks = unsafe { (*BINDING.callbacks.get()).assume_init_ref() };
    let generation = unsafe { (callbacks.snapshot)() };
    let rc = unsafe { (callbacks.real)(sbm, picture) };
    if generation != 0 {
        unsafe { (callbacks.complete)(generation, rc) };
    }
    rc
}
