//! A single synchronous HEVC context owns the generations. The SBM worker
//! sees only the process-lifetime futex word, not decoder or FBM storage.

use super::*;
use core::ffi::{c_long, c_uint};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};

const IDLE: u32 = 0;
const DISABLED: u32 = u32::MAX;
const OLD_DELAY: timespec = timespec {
    tv_sec: 0,
    tv_nsec: 2_000_000,
};
static WORD: AtomicU32 = AtomicU32::new(IDLE);
static GENERATION: AtomicU32 = AtomicU32::new(0);
static CONTEXT_SEEN: AtomicBool = AtomicBool::new(false);

const _: () = {
    assert!(size_of::<AtomicU32>() == 4);
    assert!(core::mem::align_of::<AtomicU32>() == 4);
};

pub(super) fn disable() {
    WORD.store(DISABLED, Release);
}

pub(super) fn open(eligible: bool) -> bool {
    let owner = !CONTEXT_SEEN.swap(true, Relaxed) && eligible;
    if !owner {
        disable();
    }
    owner
}

pub(super) fn revoke() {
    let mut state = WORD.load(Acquire);
    while state != IDLE && state != DISABLED {
        match WORD.compare_exchange(state, IDLE, AcqRel, Acquire) {
            Ok(_) => break,
            Err(current) => state = current,
        }
    }
}

pub(super) fn arm() -> u32 {
    // Even = armed, odd = fired. Never wrap or reuse a generation.
    let Ok(previous) = GENERATION.fetch_update(Relaxed, Relaxed, |gen| {
        (gen < u32::MAX - 3).then(|| gen + 2)
    }) else {
        disable();
        return 0;
    };
    let gen = previous + 2;
    if WORD.compare_exchange(IDLE, gen, Release, Relaxed).is_ok() {
        gen
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn cc_sbm_wakeup_snapshot() -> u32 {
    let state = WORD.load(Acquire);
    if state & 1 == 0 {
        state
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn cc_sbm_wakeup_complete(gen: u32, rc: c_int) {
    if gen == 0 || gen & 1 != 0 {
        return;
    }
    if rc != 0 {
        let _ = WORD.compare_exchange(gen, IDLE, AcqRel, Relaxed);
    } else if WORD
        .compare_exchange(gen, gen | 1, Release, Relaxed)
        .is_ok()
    {
        // Late and duplicate completions cannot affect another generation.
        unsafe {
            let errno = __errno_location();
            let saved = errno.read();
            if syscall(
                SYS_futex as c_long,
                WORD.as_ptr(),
                (FUTEX_WAKE | FUTEX_PRIVATE_FLAG) as c_int,
                1 as c_int,
                null::<timespec>(),
                null::<u32>(),
                0 as c_uint,
            ) < 0
            {
                disable();
            }
            errno.write(saved);
        }
    }
}

fn now() -> Option<timespec> {
    let mut t = MaybeUninit::<timespec>::uninit();
    unsafe { (clock_gettime(CLOCK_MONOTONIC as _, t.as_mut_ptr()) == 0).then(|| t.assume_init()) }
}

pub(super) fn before(deadline: &timespec) -> bool {
    now().is_some_and(|t| (t.tv_sec, t.tv_nsec) < (deadline.tv_sec, deadline.tv_nsec))
}

pub(super) fn wait_deadline(deadline: &timespec) {
    loop {
        let rc = unsafe {
            clock_nanosleep(
                CLOCK_MONOTONIC as _,
                TIMER_ABSTIME as _,
                deadline,
                null_mut(),
            )
        };
        if rc == EINTR as _ {
            continue;
        }
        if rc != 0 {
            // Unsupported absolute sleep must not cut the old budget.
            unsafe {
                nanosleep(&OLD_DELAY, null_mut());
            }
        }
        break;
    }
}

pub(super) fn first_empty(gen: u32) -> Option<timespec> {
    let Some(mut deadline) = now() else {
        revoke();
        unsafe {
            nanosleep(&OLD_DELAY, null_mut());
        }
        return None;
    };
    deadline.tv_nsec += OLD_DELAY.tv_nsec;
    if deadline.tv_nsec >= 1_000_000_000 {
        deadline.tv_nsec -= 1_000_000_000;
        deadline.tv_sec += 1;
    }
    let waited = if WORD.load(Acquire) == gen {
        unsafe {
            syscall(
                SYS_futex as c_long,
                WORD.as_ptr(),
                (FUTEX_WAIT_BITSET | FUTEX_PRIVATE_FLAG) as c_int,
                gen,
                &deadline as *const timespec,
                null::<u32>(),
                FUTEX_BITSET_MATCH_ANY as c_uint,
            )
        }
    } else {
        0
    };
    if (waited == 0 || unsafe { *__errno_location() } == EAGAIN as _)
        && before(&deadline)
        && WORD
            .compare_exchange(gen | 1, IDLE, AcqRel, Relaxed)
            .is_ok()
        && before(&deadline)
    {
        return Some(deadline);
    }
    // Spurious wakes do not get a retry. Preserve the original deadline.
    revoke();
    wait_deadline(&deadline);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_rejects_stale_failed_and_duplicate_completions() {
        assert!(open(true));
        let stale = arm();
        assert_ne!(stale, 0);
        assert_eq!(cc_sbm_wakeup_snapshot(), stale);
        revoke();
        let current = arm();
        assert_ne!(stale, current);
        cc_sbm_wakeup_complete(stale, 0);
        cc_sbm_wakeup_complete(stale, -1);
        assert_eq!(cc_sbm_wakeup_snapshot(), current);
        unsafe { __errno_location().write(31) };
        cc_sbm_wakeup_complete(current, 0);
        let errno_after = unsafe { __errno_location().read() };
        assert_eq!(errno_after, 31);
        assert_eq!(WORD.load(Acquire), current | 1);
        cc_sbm_wakeup_complete(current, -1);
        assert_eq!(WORD.load(Acquire), current | 1);
        // A stale waiter must not claim the current generation, even now.
        assert!(first_empty(stale).is_none());
        assert_eq!(WORD.load(Acquire), IDLE);
        let failed = arm();
        cc_sbm_wakeup_complete(failed, -1);
        assert_eq!(WORD.load(Acquire), IDLE);
        assert!(!open(true));
        assert_eq!(arm(), 0);
        assert_eq!(WORD.load(Acquire), DISABLED);
    }
}
