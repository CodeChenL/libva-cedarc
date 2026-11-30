//! Private, process-local FBM interposition for CedarC anchors.
//!
//! The caller resolves the unmodified vendor functions from an explicit
//! libfbm handle and registers them here. This module never uses
//! RTLD_DEFAULT and never falls back to the default allocator.
//! `cc_fbm_scope` remains valid only for the caller's serialized decode call.

#![cfg(feature = "anchor")]
use core::cell::{Cell, UnsafeCell};
use core::ffi::{c_int, c_void};
use core::hint::spin_loop;
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};

// The real SDK types are opaque here; do not copy or redefine their layouts.
type Fbm = c_void;
type VideoPicture = c_void;

type Request = unsafe extern "C" fn(*mut Fbm) -> *mut VideoPicture;
type Returned = unsafe extern "C" fn(*mut Fbm, *mut VideoPicture, c_int);
type Destroy = unsafe extern "C" fn(*mut Fbm);
type RequestCallback = unsafe extern "C" fn(*mut c_void, *mut Fbm, *mut VideoPicture) -> c_int;
type PictureCallback = unsafe extern "C" fn(*mut c_void, *mut Fbm, *mut VideoPicture);
type DestroyCallback = unsafe extern "C" fn(*mut c_void, *mut Fbm);
type Vp8Callback = unsafe extern "C" fn(*mut c_void, c_int);

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct CcFbmOriginal {
    request: Option<Request>,
    returned: Option<Returned>,
    destroy: Option<Destroy>,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct CcFbmScope {
    opaque: *mut c_void,
    request: Option<RequestCallback>,
    returned: Option<PictureCallback>,
    destroy: Option<DestroyCallback>,
    vp8_result: Option<Vp8Callback>,
}

#[cfg(feature = "vp8-isr")]
type Vp8Isr = unsafe extern "C" fn(*mut c_void) -> c_int;

std::thread_local! {
    // One borrowed pointer per thread in each private anchor. Const
    // initialization and a drop-free value allow native TLS without a destructor.
    static CURRENT_SCOPE: Cell<*const CcFbmScope> = const { Cell::new(ptr::null()) };
}

// One static per private anchor. The loader passes a temporary C table;
// copy it by value. This lock only protects copying function pointers:
// no user/vendor callbacks, no allocation, no panicking or blocking libc
// functions while locked. Do not add Rust/std runtime dependencies here;
// the matched HEVC anchor must link only its pinned vendor closure.
struct Binding<T> {
    locked: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: accessing the cell is serialized by the atomic lock; no reference
// to its contents leaves the critical section.
unsafe impl<T: Copy + Send> Sync for Binding<T> {}

impl<T: Copy + Send> Binding<T> {
    const fn new(value: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    fn lock(&self) {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spin_loop();
        }
    }

    fn get(&self) -> T {
        self.lock();
        // SAFETY: these methods are the only readers/writers and hold the lock.
        let value = unsafe { *self.value.get() };
        self.locked.store(false, Ordering::Release);
        value
    }

    fn set(&self, value: T) {
        self.lock();
        // SAFETY: same lock as get().
        unsafe { *self.value.get() = value };
        self.locked.store(false, Ordering::Release);
    }
}

static ORIGINAL: Binding<CcFbmOriginal> = Binding::new(CcFbmOriginal {
    request: None,
    returned: None,
    destroy: None,
});
#[cfg(feature = "vp8-isr")]
static VP8_ISR: Binding<Option<Vp8Isr>> = Binding::new(None);

#[inline]
unsafe fn current() -> Option<CcFbmScope> {
    let scope = CURRENT_SCOPE.with(Cell::get);
    // SAFETY: cc_fbm_scope borrows the caller's table on this thread only.
    scope.as_ref().copied()
}

/// # Safety
/// A nonnull `original` must point to an initialized table. Its function
/// pointers must remain callable for the lifetime of the binding.
#[no_mangle]
pub unsafe extern "C" fn cc_fbm_bind(original: *const CcFbmOriginal) {
    let original = original.as_ref().copied().unwrap_or_default();
    ORIGINAL.set(original);
}

/// # Safety
/// The table and its opaque user data must stay valid on this thread until
/// the synchronous caller clears or replaces it; no asynchronous borrowing.
#[no_mangle]
pub unsafe extern "C" fn cc_fbm_scope(scope: *const CcFbmScope) {
    CURRENT_SCOPE.with(|current| current.set(scope));
}

/// # Safety
/// The vendor FBM must be valid for this request.
#[no_mangle]
pub unsafe extern "C" fn FbmRequestBuffer(fbm: *mut Fbm) -> *mut VideoPicture {
    let Some(scope) = current() else {
        return ptr::null_mut();
    };
    let Some(callback) = scope.request else {
        return ptr::null_mut();
    };
    let original = ORIGINAL.get();
    // Do not allocate if there is no way to roll back a rejected picture.
    let (Some(request), Some(returned)) = (original.request, original.returned) else {
        return ptr::null_mut();
    };
    let picture = request(fbm);
    if !picture.is_null() && callback(scope.opaque, fbm, picture) != 0 {
        returned(fbm, picture, 0);
        return ptr::null_mut();
    }
    picture
}

/// # Safety
/// `picture` must be a picture owned by the given vendor FBM.
#[no_mangle]
pub unsafe extern "C" fn FbmReturnBuffer(fbm: *mut Fbm, picture: *mut VideoPicture, valid: c_int) {
    let returned = ORIGINAL.get().returned;
    if let Some(returned) = returned {
        returned(fbm, picture, valid);
    }
    if let Some(scope) = current() {
        if let Some(callback) = scope.returned {
            callback(scope.opaque, fbm, picture);
        }
    }
}

/// # Safety
/// The vendor FBM must be valid for destruction.
#[no_mangle]
pub unsafe extern "C" fn FbmDestroy(fbm: *mut Fbm) {
    if let Some(scope) = current() {
        if let Some(callback) = scope.destroy {
            callback(scope.opaque, fbm);
        }
    }
    let destroy = ORIGINAL.get().destroy;
    if let Some(destroy) = destroy {
        destroy(fbm);
    }
}

/// # Safety
/// A registered ISR must remain callable for the lifetime of the binding.
#[cfg(feature = "vp8-isr")]
#[no_mangle]
pub unsafe extern "C" fn cc_fbm_bind_vp8_v1(isr: Option<Vp8Isr>) {
    VP8_ISR.set(isr);
}

/// # Safety
/// `context` must be valid for the original vendor ISR.
#[cfg(feature = "vp8-isr")]
#[no_mangle]
pub unsafe extern "C" fn vp8_ve_isr(context: *mut c_void) -> c_int {
    let isr = VP8_ISR.get();
    let result = match isr {
        Some(isr) => isr(context),
        None => -1,
    };
    if let Some(scope) = current() {
        if let Some(callback) = scope.vp8_result {
            // Relay every result, including missing binding and errors.
            // The per-AU decoder callback decides whether to publish.
            callback(scope.opaque, result);
        }
    }
    result
}
