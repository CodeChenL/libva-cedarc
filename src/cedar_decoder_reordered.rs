use super::*;

pub(super) unsafe fn reordered_mapping(s: *const Stream, slot: *const Slot) -> bool {
    let fd = (*slot).iommu.fd;
    let allocation = &(*slot).allocation;
    !(*slot).mapping.is_null()
        && (*slot).iova_mapped
        && (*slot).mapping == allocation.base
        && (*slot).b.size == allocation.size
        && fd == allocation.iommu.fd
        && (*slot).iommu.iommu_addr == allocation.iommu.iommu_addr
        && allocation.ve == (*s).ve
        && allocation.ve_self == (*s).ve_self
        && (*slot).phys_offset == phy_offset(s)
        && identity(fd) == Some((*slot).identity)
        && lseek(fd, 0, SEEK_END as _) == i64::from((*slot).b.size)
        && valid_span(
            (*slot).iommu.iommu_addr,
            (*slot).phys_offset,
            CC_VP9_P2_RESERVE,
            true,
        )
}

pub(super) unsafe fn reordered_backing_bound(
    s: *const Stream,
    slot: *const Slot,
    p: *mut VideoPicture,
) -> bool {
    !p.is_null()
        && !(*slot).detached
        && !(*s).hevc_fbm.is_null()
        && (*slot).fbm == (*s).hevc_fbm
        && (*slot).picture == p
        && (*p).nBufFd == (*slot).iommu.fd
        && reordered_mapping(s, slot)
}

pub(super) unsafe fn reordered_bound(
    s: *const Stream,
    slot: *const Slot,
    p: *mut VideoPicture,
) -> bool {
    reordered_backing_bound(s, slot, p) && split10_bound_layout(s, slot, p)
}

pub(super) unsafe fn reordered_bind_ready(
    s: *mut Stream,
    slot: *mut Slot,
    fbm: *mut c_void,
    p: *mut VideoPicture,
) -> bool {
    (*slot).picture.is_null()
        && reordered_mapping(s, slot)
        && (0..MAX_HELD).all(|i| (*slot_at(s, i)).picture != p)
        && (!(*s).hevc_deferred
            || ((*slot).fbm == fbm
                && (*slot).detached
                && (*slot).hevc_complete
                && (*slot).hevc_decoder_returned
                && (*slot).hevc_display_returned))
}

pub(super) unsafe fn reordered_defer_same_target(
    s: *mut Stream,
    target: *const Backing,
) -> *mut Slot {
    let Some(wanted) = identity((*target).fd) else {
        return null_mut();
    };
    let mut candidate: *mut Slot = null_mut();
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if (*slot).mapping.is_null() || (*slot).identity != wanted {
            continue;
        }
        if !candidate.is_null()
            || !same_geometry(addr_of!((*slot).b), target)
            || lseek((*target).fd, 0, SEEK_END as _) != i64::from((*target).size)
            || !(*slot).hevc_complete
            || !(*slot).hevc_display_returned
            || (*slot).hevc_decoder_returned
            || !reordered_bound(s, slot, (*slot).picture)
        {
            return null_mut();
        }
        candidate = slot;
    }
    candidate
}

pub(super) unsafe fn log_reordered_busy(s: *mut Stream, target: *const Backing, token: i64) {
    let Some(wanted) = identity((*target).fd) else {
        return;
    };
    for i in 0..MAX_HELD {
        let slot = slot_at(s, i);
        if (*slot).mapping.is_null() || (*slot).identity != wanted {
            continue;
        }
        let decoder_returned = (*slot).hevc_decoder_returned;
        let display_returned = (*slot).hevc_display_returned;
        let complete = (*slot).hevc_complete;
        let detached = (*slot).detached;
        let same_fbm = !(*s).hevc_fbm.is_null() && (*slot).fbm == (*s).hevc_fbm;
        let same_ve =
            ((*s).ve, (*s).ve_self) == ((*slot).allocation.ve, (*slot).allocation.ve_self);
        let same_backing = identity((*slot).iommu.fd) == Some(wanted);
        let same_layout = same_geometry(addr_of!((*slot).b), target);
        log!(
            "cedarc HEVC Main10: busy slot={i} token={token} dev={} ino={} complete={complete} \
             decoder_returned={decoder_returned} display_returned={display_returned} \
             detached={detached} same_fbm={same_fbm} same_ve={same_ve} \
             same_backing={same_backing} same_layout={same_layout}",
            wanted.dev,
            wanted.ino,
        );
    }
}

pub(super) unsafe fn reordered_detach_returned(s: *const Stream, slot: *mut Slot) {
    if !(*s).hevc_resetting_gop
        && !(*s).failed
        && (*slot).hevc_complete
        && (*slot).hevc_decoder_returned
        && (*slot).hevc_display_returned
    {
        detach(slot);
    }
}

pub(super) unsafe fn reordered_display(d: *mut Decoder, s: *mut Stream) -> bool {
    let api = (*s).api;
    let get = (*api).get_picture.unwrap_unchecked();
    let put = (*api).put_picture.unwrap_unchecked();
    let decoder = (*d).decoder;

    // The display queue can return earlier pictures, or be empty even
    // when the binding and decode result proved this AU complete.
    for _ in 0..=MAX_HELD {
        let p = get(decoder, 0);
        if p.is_null() {
            return !(*s).failed;
        }
        let mut matches = (0..MAX_HELD)
            .map(|i| slot_at(s, i))
            .filter(|&slot| (*slot).picture == p && (*slot).fbm == (*s).hevc_fbm);
        let slot = matches.next().unwrap_or(null_mut());
        let valid = !slot.is_null()
            && matches.next().is_none()
            && (*slot).hevc_complete
            && !(*slot).hevc_display_returned
            && reordered_bound(s, slot, p);
        // An invalid match must still be returned. A decoder-side callback
        // inside put can record its return, but may not infer display return.
        (*s).failed |= !valid;
        let rc = put(decoder, p);
        if rc != 0 || (*s).failed {
            return false;
        }
        (*slot).hevc_display_returned = true;
        reordered_detach_returned(s, slot);
    }
    false
}

#[cfg(any(test, feature = "driver"))]
#[derive(Clone, Copy, PartialEq, Eq)]
struct GopMapping {
    base: *mut c_void,
    iova: u32,
    offset: u32,
    backing: Identity,
    mapped_fd: c_int,
    view_fd: c_int,
    geometry: [u32; 5],
    ve: (*mut VeOpsS, *mut c_void),
    picture: *mut VideoPicture,
    detached: bool,
    display_returned: bool,
}

#[cfg(any(test, feature = "driver"))]
unsafe fn gop_mapping(s: *const Stream, slot: *const Slot) -> Option<GopMapping> {
    let p = (*slot).picture;
    if !(*slot).hevc_complete
        || (if p.is_null() {
            !hevc_idle_mapping(s, slot)
        } else {
            !reordered_bound(s, slot, p)
        })
    {
        return None;
    }
    let b = &(*slot).b;
    Some(GopMapping {
        base: (*slot).mapping,
        iova: (*slot).iommu.iommu_addr,
        offset: (*slot).phys_offset,
        backing: (*slot).identity,
        mapped_fd: (*slot).iommu.fd,
        view_fd: b.fd,
        geometry: [b.size, b.pitch, b.uv_offset, b.width, b.height],
        ve: ((*slot).allocation.ve, (*slot).allocation.ve_self),
        picture: p,
        detached: (*slot).detached,
        display_returned: (*slot).hevc_display_returned,
    })
}

#[cfg(any(test, feature = "driver"))]
pub(super) unsafe fn reset_reordered_gop(
    d: *mut Decoder,
    scope: &cc_fbm_scope,
    counts: impl Fn(*mut c_void) -> [c_int; 3],
) -> bool {
    let s = (*d).stream;
    let pool = (*s).hevc_fbm;
    if (*s).failed || pool.is_null() || !(*s).pending.is_null() || !(*s).selected.is_null() {
        return false;
    }
    let ve = ((*s).ve, (*s).ve_self, phy_offset(s));
    let mut mappings = [None; MAX_HELD];
    let mut held = 0;
    for (i, saved) in mappings.iter_mut().enumerate() {
        let slot = slot_at(s, i);
        if (*slot).mapping.is_null() && (*slot).allocation.ve.is_null() {
            continue;
        }
        let Some(mapping) = gop_mapping(s, slot) else {
            return false;
        };
        *saved = Some(mapping);
        held += c_int::from(!(*slot).hevc_decoder_returned);
    }
    let [decoder, display, empty] = counts(pool);
    let Some(expected_empty) = empty.checked_add(held) else {
        return false;
    };
    if display != 0 || empty < 0 || decoder != held {
        return false;
    }

    let api = (*s).api;
    let set_scope = (*api).scope.unwrap_unchecked();
    revoke(s);
    (*s).hevc_resetting_gop = true;
    set_scope(scope);
    (*api).reset.unwrap_unchecked()((*d).decoder);
    set_scope(null());
    (*s).hevc_resetting_gop = false;
    let post_counts = counts(pool);
    if (*s).failed
        || (*s).hevc_fbm != pool
        || ((*s).ve, (*s).ve_self, phy_offset(s)) != ve
        || post_counts != [0, 0, expected_empty]
        || !mappings.iter().enumerate().all(|(i, saved)| {
            let slot = slot_at(s, i);
            match *saved {
                Some(mapping) => {
                    (*slot).hevc_decoder_returned && gop_mapping(s, slot) == Some(mapping)
                }
                None => (*slot).mapping.is_null() && (*slot).allocation.ve.is_null(),
            }
        })
    {
        return false;
    }
    // The pre-reset display count was zero and the post-reset ledger matched
    // every retained mapping exactly. Pictures that never entered the display
    // queue therefore have no remaining display owner, so quiescent reset is
    // sufficient return evidence for those mappings.
    let mut reset_returned = 0;
    for (i, saved) in mappings.iter().enumerate() {
        if saved.is_none() {
            continue;
        }
        let slot = slot_at(s, i);
        if (*slot).hevc_decoder_returned && !(*slot).hevc_display_returned {
            (*slot).hevc_display_returned = true;
            reset_returned += 1;
        }
    }
    if (*s).hevc_iova_audit && reset_returned != 0 {
        log!(
            "HEVC IOVA reset_return token={} mappings={} display=0 decoder=0 post_empty={}",
            (*s).last_token,
            reset_returned,
            post_counts[2],
        );
    }
    detach_bound(s);
    reap_slots(s);
    !(*s).failed
}
