use super::asp_policy::{Key, HISTORY_CAPACITY};
use super::*;

pub(super) const ASP_RUN: u8 = 0;
pub(super) const ASP_RESET: u8 = 1;
pub(super) const ASP_CLOSE: u8 = 2;
const ASP_FALLBACK_CAPACITY: u8 = 1;
const ASP_FALLBACK_MISSING: u8 = 2;
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const ROWS: u32 = 1088;
const UV: u32 = WIDTH * ROWS;
pub(super) const SPAN: u32 = UV * 3 / 2;

#[derive(Clone, Copy)]
pub(super) struct AspLease {
    token: i64,
    fbm: *mut c_void,
    picture: *mut VideoPicture,
    target_fd: c_int,
    dup_fd: c_int,
    target: Identity,
    dup: Identity,
    dup_ok: bool,
    dup_size: i64,
    size: u32,
    pitch: u32,
    uv: u32,
    width: u32,
    height: u32,
    offset: u32,
    iova: u32,
    span: u32,
    pub(super) idle_logged: bool,
}

impl AspLease {
    pub(super) const EMPTY: Self = Self {
        token: -1,
        fbm: null_mut(),
        picture: null_mut(),
        target_fd: -1,
        dup_fd: -1,
        target: Identity { dev: 0, ino: 0 },
        dup: Identity { dev: 0, ino: 0 },
        dup_ok: false,
        dup_size: -1,
        size: 0,
        pitch: 0,
        uv: 0,
        width: 0,
        height: 0,
        offset: 0,
        iova: 0,
        span: 0,
        idle_logged: false,
    };
}

pub(super) unsafe fn asp_tracking(s: *const Stream) -> bool {
    (*s).asp_reuse || (*s).asp_audit
}

pub(super) fn asp_write_record(mut record: String) {
    use std::io::Write;

    // Keep each record below Linux PIPE_BUF so concurrent stderr writers
    // cannot interleave with a record written to the runner's pipe.
    record.push('\n');
    if record.len() < 4096 {
        let _ = std::io::stderr().lock().write_all(record.as_bytes());
    }
}

unsafe fn asp_predict_active(s: *const Stream) -> bool {
    (*s).asp_predict_requested && (*s).asp_reuse && (*s).asp_predict_fallback == 0
}

pub(super) unsafe fn asp_policy_event(s: *const Stream, event: &str) {
    let fallback = match (*s).asp_predict_fallback {
        ASP_FALLBACK_CAPACITY => "history_capacity",
        ASP_FALLBACK_MISSING => "missing_history",
        _ => "none",
    };
    let requested = u8::from((*s).asp_predict_requested);
    let active = u8::from(asp_predict_active(s));
    let history = (*s).asp_history.len();
    asp_write_record(format!(
        "ASP_POLICY event={event} ctx={s:p} requested={requested} active={active} \
         fallback={fallback} history={history} capacity={HISTORY_CAPACITY}"
    ));
}

fn history_key(lease: &AspLease) -> Key {
    Key {
        dev: lease.target.dev,
        ino: lease.target.ino,
        fbm: lease.fbm as usize,
        size: lease.size,
        width: lease.width,
        height: lease.height,
        pitch: lease.pitch,
        uv_offset: lease.uv,
        phy_offset: lease.offset,
        span: lease.span,
    }
}

pub(super) unsafe fn asp_remember_bind(s: *mut Stream, slot: *const Slot) {
    if asp_predict_active(s) && !(*s).asp_history.remember(history_key(&(*slot).asp)) {
        (*s).asp_predict_fallback = ASP_FALLBACK_CAPACITY;
        asp_policy_event(s, "fallback");
    }
}

pub(super) unsafe fn asp_predicted_idle_mask(s: *mut Stream) -> Option<u32> {
    if !asp_predict_active(s) || (*s).asp_phase != ASP_RUN || (*s).failed || (*s).drop_idle {
        return None;
    }
    // Take the complete set before reap changes any slots. History ranks
    // only candidates that have independently qualified for idle retention.
    let eligible = (0..MAX_HELD).filter_map(|index| {
        let slot = slot_at(s, index);
        asp_idle_mapping(s, slot).then(|| (index, history_key(&(*slot).asp)))
    });
    let keep = (*s).asp_history.keep(eligible);
    if keep.is_none() {
        (*s).asp_predict_fallback = ASP_FALLBACK_MISSING;
        asp_policy_event(s, "fallback");
    }
    keep
}

pub(super) unsafe fn asp_event(
    s: *const Stream,
    event: &str,
    l: &AspLease,
    extra: core::fmt::Arguments<'_>,
) {
    let phase = match (*s).asp_phase {
        ASP_CLOSE => "close",
        ASP_RESET => "reset",
        _ => "run",
    };
    asp_write_record(format!(
        "ASP_IOVA event={event} ctx={s:p} ve={:p} ve_self={:p} phase={phase} token={} slot_token={} \
         fbm={:p} picture={:p} target_fd={} dup_fd={} dev={} ino={} dup_dev={} dup_ino={} dup_size={} \
         size={} width={} height={} pitch={} uv_offset={} phy_offset={:#x} span={} iova={:#x} {extra}",
        (*s).ve, (*s).ve_self, (*s).asp_token, l.token, l.fbm, l.picture, l.target_fd, l.dup_fd,
        l.target.dev, l.target.ino, l.dup.dev, l.dup.ino, l.dup_size, l.size, l.width, l.height,
        l.pitch, l.uv, l.offset, l.span, l.iova,
    ));
}

pub(super) unsafe fn asp_map(s: *mut Stream, slot: *mut Slot, span: u32, previous: Option<i64>) {
    let b = (*slot).b;
    let fd = (*slot).iommu.fd;
    let dup = identity(fd);
    let dup_size = lseek(fd, 0, SEEK_END as _);
    (*slot).asp = AspLease {
        token: (*s).asp_token,
        target_fd: b.fd,
        dup_fd: fd,
        target: (*slot).identity,
        dup: dup.unwrap_or(AspLease::EMPTY.dup),
        dup_ok: dup.is_some(),
        dup_size,
        size: b.size,
        pitch: b.pitch,
        uv: b.uv_offset,
        width: b.width,
        height: b.height,
        offset: (*slot).phys_offset,
        iova: (*slot).iommu.iommu_addr,
        span,
        ..AspLease::EMPTY
    };
    (*slot).asp_proven = false;
    if let Some(prev_slot_token) = previous {
        if (*s).asp_audit {
            asp_event(
                s,
                "hit",
                &(*slot).asp,
                format_args!("prev_slot_token={prev_slot_token}"),
            );
        }
    }
}

pub(super) unsafe fn asp_slot_token(slot: *const Slot) -> i64 {
    (*slot).asp.token
}

pub(super) unsafe fn asp_ambiguous(
    s: *mut Stream,
    fbm: *mut c_void,
    p: *mut VideoPicture,
    reason: &str,
) {
    if (*s).asp_audit {
        asp_event(
            s,
            "ambiguous",
            &AspLease {
                fbm,
                picture: p,
                ..AspLease::EMPTY
            },
            format_args!("reason={reason}"),
        );
    }
    if (*s).asp_reuse {
        (*s).failed = true;
        (*s).drop_idle = true;
    }
}

unsafe fn tombstone_at(s: *mut Stream, i: usize) -> *mut AspLease {
    addr_of_mut!((*s).asp_tombstones).cast::<AspLease>().add(i)
}

pub(super) unsafe fn asp_bind(
    s: *mut Stream,
    slot: *mut Slot,
    fbm: *mut c_void,
    p: *mut VideoPicture,
    offset: u32,
) -> bool {
    // A vendor descriptor can be requested again after both queues release
    // it. A collision with any outstanding generation is ambiguous.
    let collision = (0..MAX_HELD).any(|i| {
        let old = slot_at(s, i);
        (old != slot
            && (*old).asp.picture == p
            && !((*old).hevc_complete
                && (*old).hevc_decoder_returned
                && (*old).hevc_display_returned))
            || (*tombstone_at(s, i)).picture == p
    });
    let l = &mut (*slot).asp;
    l.fbm = fbm;
    l.picture = p;
    let planes = picture_planes(p);
    (*slot).asp_proven = !fbm.is_null()
        && ((*s).asp_fbm.is_null() || (*s).asp_fbm == fbm)
        && !collision
        && l.dup_ok
        && l.target == l.dup
        && l.dup_size == i64::from(l.size)
        && l.offset == offset
        && l.span == SPAN
        && l.uv == UV
        && l.pitch == WIDTH
        && (l.width, l.height) == (WIDTH, HEIGHT)
        && (*p).nWidth == WIDTH as _
        && planes.rows == ROWS as _
        && planes.linear_nv12 != 0
        && valid_span(l.iova, offset, l.span, false);
    if (*s).asp_fbm.is_null() {
        (*s).asp_fbm = fbm;
    }
    if collision {
        asp_ambiguous(s, fbm, p, "overlapping_picture_generations");
    } else if (*s).asp_reuse && !(*slot).asp_proven {
        asp_ambiguous(s, fbm, p, "unqualified_binding");
    }
    !(*s).asp_reuse || (!(*s).failed && (*s).asp_phase == ASP_RUN)
}

unsafe fn bound(s: *const Stream, slot: *const Slot, p: *const VideoPicture) -> bool {
    let l = &(*slot).asp;
    let planes = picture_planes(p);
    let y = l.iova.wrapping_sub(l.offset);
    p == (*slot).picture
        && p == l.picture
        && l.fbm == (*slot).fbm
        && l.fbm == (*s).asp_fbm
        && l.offset == phy_offset(s)
        && (*slot).iova_mapped
        && (*p).nBufFd == l.dup_fd
        && (*p).phyYBufAddr == y as _
        && (*p).phyCBufAddr == (y + l.uv) as _
        && (*p).nWidth == WIDTH as _
        && planes.y == (*slot).mapping as usize
        && cc_rust_bind_picture(&planes, addr_of!((*slot).b), y.into(), (y + l.uv).into()) != 0
}

pub(super) unsafe fn asp_complete(
    s: *mut Stream,
    slot: *mut Slot,
    p: *mut VideoPicture,
    rc: c_int,
) {
    let live = (*slot).asp_proven && bound(s, slot, p);
    if (*s).asp_audit {
        asp_event(
            s,
            "decode_complete",
            &(*slot).asp,
            format_args!("rc={rc} bound={}", u8::from(live)),
        );
    }
    (*slot).hevc_complete = true;
    (*slot).asp_proven &= live;
}

pub(super) unsafe fn asp_sdk_return(s: *mut Stream, slot: *mut Slot, p: *mut VideoPicture) {
    let live = (*slot).asp_proven && bound(s, slot, p);
    if (*s).asp_audit {
        asp_event(
            s,
            "sdk_return",
            &(*slot).asp,
            format_args!("bound={}", u8::from(live)),
        );
    }
    if (*s).asp_phase == ASP_RUN {
        (*slot).hevc_decoder_returned = true;
        (*slot).asp_proven &= live;
    }
}

pub(super) unsafe fn asp_detach(s: *const Stream, slot: *const Slot, cause: &str) {
    if (*s).asp_audit {
        asp_event(
            s,
            "detach",
            &(*slot).asp,
            format_args!(
                "cause={cause} restored_fd={} restored_y={:#x} restored_uv={:#x}",
                (*slot).orig_fd,
                (*slot).orig_phy_y,
                (*slot).orig_phy_uv
            ),
        );
    }
}

pub(super) unsafe fn asp_display_put(
    s: *mut Stream,
    decoder: *mut VideoDecoder,
    p: *mut VideoPicture,
    put: unsafe extern "C" fn(*mut VideoDecoder, *mut VideoPicture) -> c_int,
) -> c_int {
    let mut slot = null_mut();
    let mut tombstone = null_mut();
    let mut matches = 0;
    // ReturnPicture can synchronously invoke FbmReturnBuffer. Capture the
    // generation before invoking it, while any live descriptor is bound.
    for i in 0..MAX_HELD {
        let candidate = slot_at(s, i);
        if (*candidate).asp.picture == p && !(*candidate).hevc_display_returned {
            slot = candidate;
            matches += 1;
        }
        let candidate = tombstone_at(s, i);
        if (*candidate).picture == p {
            tombstone = candidate;
            matches += 1;
        }
    }
    let lease = if matches != 1 {
        AspLease {
            picture: p,
            ..AspLease::EMPTY
        }
    } else if !slot.is_null() {
        if (*slot).asp_proven && !(*slot).detached && !bound(s, slot, p) {
            (*slot).asp_proven = false;
        }
        (*slot).asp
    } else {
        *tombstone
    };
    let rc = put(decoder, p);
    if (*s).asp_audit {
        asp_event(
            s,
            "display_put",
            &lease,
            format_args!("rc={rc} matches={matches}"),
        );
    }
    if matches != 1 {
        asp_ambiguous(s, null_mut(), p, "display_generation");
    } else if rc == 0 && (*s).asp_phase == ASP_RUN {
        if !slot.is_null() {
            (*slot).hevc_display_returned = true;
        } else {
            *tombstone = AspLease::EMPTY;
        }
    }
    rc
}

pub(super) unsafe fn asp_remember_display(s: *mut Stream, slot: *const Slot) {
    // Audit-only preserves v16's FREE timing. Keep identity metadata even
    // when display has yet to return the descriptor.
    if (*s).asp_phase != ASP_RUN || (*slot).asp.picture.is_null() || (*slot).hevc_display_returned {
        return;
    }
    for i in 0..MAX_HELD {
        let entry = tombstone_at(s, i);
        if (*entry).picture.is_null() {
            *entry = (*slot).asp;
            return;
        }
    }
    asp_ambiguous(
        s,
        (*slot).asp.fbm,
        (*slot).asp.picture,
        "display_ledger_full",
    );
}

pub(super) unsafe fn asp_retire(s: *mut Stream) {
    for i in 0..MAX_HELD {
        let entry = tombstone_at(s, i);
        if !(*entry).picture.is_null() {
            if (*s).asp_audit {
                asp_event(s, "retire", &*entry, format_args!("display_returned=0"));
            }
            *entry = AspLease::EMPTY;
        }
    }
    (*s).asp_fbm = null_mut();
}

pub(super) unsafe fn asp_waiting_display(s: *const Stream, slot: *const Slot) -> bool {
    (*s).asp_reuse
        && (*s).asp_phase == ASP_RUN
        && !(*s).failed
        && !(*s).drop_idle
        && (*slot).asp_proven
        && (*slot).hevc_complete
        && (*slot).hevc_decoder_returned
        && !(*slot).hevc_display_returned
}

pub(super) unsafe fn asp_idle_mapping(s: *const Stream, slot: *const Slot) -> bool {
    (*s).asp_reuse
        && (*s).asp_phase == ASP_RUN
        && (*slot).asp_proven
        && returned_idle_mapping(s, slot, (*s).asp_fbm)
}
