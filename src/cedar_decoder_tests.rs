//! Host-only: real fd/mmap/PRIME and bind/unbind, synthetic VE and SDK reset.
use super::*;
use crate::surface::{
    alloc_vp9_p2, cc_surface_drop, cc_surface_export, CcBacking, VADRMPRIMESurfaceDescriptor,
};
use core::cell::Cell;

fn asp_key(ino: u64) -> asp_policy::Key {
    asp_policy::Key {
        ino,
        ..Default::default()
    }
}

#[test]
fn asp_iova_policy_remember_updates_and_caps_history() {
    let mut history = AspHistory::default();
    for ino in 0..32 {
        assert!(history.remember(asp_key(ino)));
    }
    assert_eq!(history.len(), 32);
    assert_eq!(
        history.keep((0..5).map(|slot| (slot, asp_key(slot as u64)))),
        Some(0b01111)
    );

    assert!(history.remember(asp_key(0)));
    assert!(!history.remember(asp_key(32)));
    assert_eq!(history.len(), 32);
    assert_eq!(
        history.keep((0..5).map(|slot| (slot, asp_key(slot as u64)))),
        Some(0b11110)
    );
}

#[test]
fn asp_iova_policy_keep_ranks_only_eligible_slots_and_caps_at_four() {
    let mut history = AspHistory::default();
    for ino in 0..8 {
        assert!(history.remember(asp_key(ino)));
    }
    let eligible = [(31, 7), (0, 6), (2, 5), (4, 3), (6, 1)];
    assert_eq!(
        history.keep(eligible.into_iter().map(|(slot, ino)| (slot, asp_key(ino)))),
        Some(0b1010101)
    );
}

#[test]
fn asp_iova_policy_keep_uses_current_history_len_for_first_bind() {
    let mut history = AspHistory::default();
    for ino in [0, 1, 1, 2, 2, 5, 3, 3, 3, 3, 4, 4] {
        assert!(history.remember(asp_key(ino)));
    }
    // First-bind scores are 1+6 and 6+6. Slot 3 scores 10+1,
    // so only the earlier first bind makes the cut.
    assert_eq!(
        history.keep((0..6).map(|slot| (slot, asp_key(slot as u64)))),
        Some(0b001111)
    );
}

#[test]
fn asp_iova_policy_keep_returns_none_for_unknown_candidate() {
    let mut history = AspHistory::default();
    assert!(history.remember(asp_key(0)));
    assert_eq!(history.keep([(0, asp_key(0)), (1, asp_key(1))].into_iter()), None);
}

const EMPTY: CcBacking = CcBacking {
    fd: -1,
    size: 0,
    pitch: 0,
    uv_offset: 0,
    width: 0,
    height: 0,
};

struct Mock {
    iova: u32,
    offset: u32,
    maps: usize,
    unmaps: usize,
    resets: usize,
    fds: [c_int; 64],
    destroy_on_reset: *mut c_void,
    free_error_fd: Option<c_int>,
}

unsafe extern "C" fn mock_offset(p: *mut c_void) -> u32 {
    (*p.cast::<Mock>()).offset
}

unsafe fn fd_live(fd: c_int) -> bool {
    fcntl(fd, F_GETFD as _) >= 0
}

unsafe fn assert_alias_released(alias: c_int, original: c_int) {
    // Another parallel test can reuse the closed fd number immediately.
    let backing = identity(original).expect("original backing must remain open");
    assert!(identity(alias) != Some(backing), "mapping still owns the original backing");
}

unsafe extern "C" fn mock_get(p: *mut c_void, a: *mut user_iommu_param) -> c_int {
    let m = p.cast::<Mock>();
    assert!(!m.is_null() && (*a).fd >= 0 && fd_live((*a).fd) && (*m).maps < 64);
    (*m).fds[(*m).maps] = (*a).fd;
    (*m).maps += 1;
    (*a).iommu_addr = (*m).iova;
    0
}

unsafe extern "C" fn mock_free(p: *mut c_void, a: *mut user_iommu_param) -> c_int {
    let m = p.cast::<Mock>();
    assert!(!m.is_null() && fd_live((*a).fd));
    let i = (0..(*m).maps).find(|&i| (*m).fds[i] == (*a).fd).unwrap();
    (*m).fds[i] = -1;
    (*m).unmaps += 1;
    if (*m).free_error_fd == Some((*a).fd) {
        -1
    } else {
        0
    }
}

thread_local! {
    static SCOPE: Cell<*const cc_fbm_scope> = const { Cell::new(null()) };
}

unsafe extern "C" fn mock_scope(scope: *const cc_fbm_scope) {
    SCOPE.set(scope);
}

unsafe extern "C" fn mock_reset(d: *mut VideoDecoder) {
    let m = d.cast::<Mock>();
    assert!(!m.is_null());
    (*m).resets += 1;
    let fbm = (*m).destroy_on_reset;
    if !fbm.is_null() {
        let scope = SCOPE.get();
        assert!(!scope.is_null());
        // Synchronous callback through the real scope during reset.
        (*scope).destroy.unwrap()((*scope).opaque, fbm);
    }
}

unsafe fn memfd(size: i64) -> c_int {
    let fd = memfd_create(c"cedarc-local-test".as_ptr(), MFD_CLOEXEC as _);
    assert!(fd >= 0 && ftruncate(fd, size) == 0);
    fd
}

unsafe fn alloc(b: &mut CcBacking, adjust: i64) -> c_int {
    alloc_vp9_p2(
        b,
        P2_WIDTH,
        P2_ROWS,
        CC_VP9_P2_RESERVE,
        |requested| {
            assert_eq!(requested, 0xef1000);
            memfd(i64::from(requested) + adjust)
        },
        |fd| lseek(fd, 0, SEEK_END as _),
    )
}

fn backing(b: &CcBacking) -> Backing {
    Backing {
        fd: b.fd,
        size: b.size,
        pitch: b.pitch,
        uv_offset: b.uv_offset,
        width: b.width,
        height: b.height,
    }
}

unsafe fn pending(d: *mut Decoder, b: &Backing) -> *mut Slot {
    let slot = map_target(d, b, &mut false);
    assert!(!slot.is_null());
    (*(*d).stream).pending = slot;
    slot
}

unsafe fn completed(slot: *mut Slot) {
    (*slot).hevc_complete = true;
    (*slot).hevc_display_returned = true;
}

unsafe fn clear_pending(s: *mut Stream) {
    (*s).pending = null_mut();
    (*s).selected = null_mut();
}

unsafe fn hevc_ip_cache(d: *mut Decoder, b: Backing, reference: VideoPicture, m: *mut Mock) {
    let s = (*d).stream;
    // A fresh policy window. Later destruction must not clear an active slot
    // merely because the caller returns the same picture through a wrong FBM.
    s.write(zeroed());
    let mut ops: VeOpsS = zeroed();
    ops.getPhyOffset = Some(mock_offset);
    ops.getIommuAddr = Some(mock_get);
    ops.freeIommuAddr = Some(mock_free);
    let mut api: cc_stream_codec_api = zeroed();
    api.scope = Some(mock_scope);
    api.reset = Some(mock_reset);
    (*s).api = &api;
    (*s).ve = &mut ops;
    (*s).ve_self = m.cast();
    (*s).hevc_main10 = true;
    (*s).hevc_ip_iova = IOVA_ON;
    (*s).codec = CC_CODEC_H265;
    let pool = s.cast();
    let other_pool = d.cast();
    let mut p = reference;
    let slot = pending(d, &b);
    assert_eq!(bind_picture(pool, pool, &mut p), 0);
    let owned = (*slot).iommu.fd;
    clear_pending(s);
    completed(slot);
    picture_returned(pool, other_pool, &mut p);
    let mut busy = false;
    assert!(map_target(d, &b, &mut busy).is_null() && busy && !(*slot).hevc_decoder_returned);
    (*s).pending = slot;
    picture_returned(pool, pool, &mut p);
    assert!((*slot).hevc_decoder_returned && p.nBufFd == reference.nBufFd);
    assert!(map_target(d, &b, &mut busy).is_null());
    (*s).pending = null_mut();
    reap_slots(s);
    assert!((*m).maps - (*m).unmaps == 1 && hevc_idle_mapping(s, slot));

    let alias = Backing {
        fd: fcntl(b.fd, F_DUPFD_CLOEXEC as _, 3 as c_int),
        ..b
    };
    assert!(alias.fd >= 0 && alias.fd != owned);
    let bad = Backing {
        height: P2_HEIGHT,
        ..alias
    };
    assert!(map_target(d, &bad, &mut busy).is_null());
    (*m).offset += 1024;
    assert!(map_target(d, &alias, &mut busy).is_null());
    (*m).offset -= 1024;
    let saved = (*slot).iommu.iommu_addr;
    (*slot).iommu.iommu_addr = 0x10000000;
    assert!(map_target(d, &alias, &mut busy).is_null());
    (*slot).iommu.iommu_addr = saved;
    assert!(
        map_target(d, &alias, &mut busy) == slot
            && (*slot).iommu.fd == owned
            && (*s).iova_hits == 1
            && !(*slot).detached
            && !(*slot).hevc_complete
            && !(*slot).hevc_decoder_returned
            && !(*slot).hevc_display_returned
            && (*s).iova_gets == 1
    );
    close(alias.fd);
    (*s).pending = slot;
    assert_eq!(bind_picture(pool, pool, &mut p), 0);
    picture_returned(pool, pool, &mut p);
    clear_pending(s);
    (*slot).hevc_complete = true; // Missing display return on this lease.
    reap_slots(s);
    assert_eq!((*m).maps, (*m).unmaps);
    assert_alias_released(owned, b.fd);

    let mut idle = [const { EMPTY }; HEVC_IP_IDLE_MAX + 1];
    for b in &mut idle {
        assert_eq!(alloc(b, 4096), 0);
        let slot = pending(d, &backing(b));
        assert_eq!(bind_picture(pool, pool, &mut p), 0);
        completed(slot);
        picture_returned(pool, pool, &mut p);
        clear_pending(s);
        reap_slots(s);
    }
    assert_eq!((*m).maps - (*m).unmaps, HEVC_IP_IDLE_MAX);
    let slot = pending(d, &b);
    assert_eq!(bind_picture(pool, pool, &mut p), 0);
    completed(slot);
    clear_pending(s);
    let scope = decoder_scope(s);
    busy = false;
    assert!(map_target(d, &b, &mut busy).is_null() && busy);
    (*m).destroy_on_reset = pool;
    let slot = hevc_ip_retry_busy_idr(d, &scope, &b, true, busy, 61);
    (*m).destroy_on_reset = null_mut();
    assert!(
        !slot.is_null()
            && (*m).maps - (*m).unmaps == 1
            && !(*s).drop_idle
            && (*s).hevc_fbm.is_null()
            && !(*s).failed
            && (*s).iova_hits == 1
    );
    (*s).pending = slot;
    assert_eq!(bind_picture(pool, other_pool, &mut p), 0);
    completed(slot);
    picture_returned(pool, other_pool, &mut p);
    clear_pending(s);
    reap_slots(s);
    assert_eq!((*m).maps - (*m).unmaps, 1);
    cc_stream_discard_hevc_ip_idle(d);
    assert_eq!((*m).maps, (*m).unmaps);

    let slot = pending(d, &b);
    assert_eq!(bind_picture(pool, other_pool, &mut p), 0);
    completed(slot);
    picture_returned(pool, other_pool, &mut p);
    clear_pending(s);
    reap_slots(s);
    fbm_destroying(pool, other_pool);
    reap_slots(s);
    assert!(
        (*s).failed
            && (*m).maps == (*m).unmaps
            && (*s).iova_gets == (*s).iova_frees
            && (*s).iova_free_errors == 0
    );
    for b in &mut idle {
        cc_surface_drop(b);
    }
}

fn main8_test_picture(bytes: &[u8]) -> VideoPicture {
    unsafe {
        let mut picture: VideoPicture = zeroed();
        picture.ePixelFormat = PIXEL_FORMAT_NV12 as _;
        picture.bIsProgressive = 1;
        picture.nWidth = MAIN8_WIDTH as _;
        picture.nHeight = MAIN8_ROWS as _;
        picture.nLineStride = MAIN8_WIDTH as _;
        picture.nBufSize = MAIN8_END as _;
        picture.pData0 = bytes.as_ptr().cast_mut().cast();
        picture.pData1 = picture.pData0.add(MAIN8_UV as usize);
        picture.phyYBufAddr = 0x20000000;
        picture.phyCBufAddr = picture.phyYBufAddr + MAIN8_UV as size_addr;
        picture
    }
}

#[test]
fn hevc_main8_cache_requires_both_returns_and_drains() {
    unsafe {
        let mut ops: VeOpsS = zeroed();
        ops.getPhyOffset = Some(mock_offset);
        ops.getIommuAddr = Some(mock_get);
        ops.freeIommuAddr = Some(mock_free);
        let mut api: cc_stream_codec_api = zeroed();
        api.reset = Some(mock_reset);
        api.scope = Some(mock_scope);
        let bytes = vec![0u8; MAIN8_END as usize];
        let mut picture: VideoPicture = zeroed();
        picture.ePixelFormat = PIXEL_FORMAT_NV12 as _;
        picture.bIsProgressive = 1;
        picture.nWidth = MAIN8_WIDTH as _;
        picture.nHeight = MAIN8_ROWS as _;
        picture.nLineStride = MAIN8_WIDTH as _;
        picture.nBufSize = MAIN8_END as _;
        picture.pData0 = bytes.as_ptr().cast_mut().cast();
        picture.pData1 = picture.pData0.add(MAIN8_UV as usize);
        picture.phyYBufAddr = 0x20000000;
        picture.phyCBufAddr = picture.phyYBufAddr + MAIN8_UV as size_addr;

        for free_error in [false, true] {
            let mut mock = Mock {
                iova: 0x40000008, // Valid Main8 span, not 1 KiB aligned.
                offset: 0x10000000,
                maps: 0,
                unmaps: 0,
                resets: 0,
                fds: [-1; 64],
                destroy_on_reset: null_mut(),
                free_error_fd: None,
            };
            let m = addr_of_mut!(mock);
            let mut state: Stream = zeroed();
            let s = addr_of_mut!(state);
            (*s).hevc_main8 = true;
            (*s).codec = CC_CODEC_H265;
            (*s).ve = &mut ops;
            (*s).ve_self = m.cast();
            (*s).api = &api;
            let pool = s.cast();
            let mut decoder: Decoder = zeroed();
            let d = addr_of_mut!(decoder);
            (*d).stream = s;
            (*d).decoder = m.cast();
            let backings: [Backing; MAIN8_IDLE_MAX + 1] = core::array::from_fn(|_| Backing {
                fd: memfd(MAIN8_END.into()),
                width: MAIN8_WIDTH,
                height: MAIN8_HEIGHT,
                pitch: MAIN8_WIDTH,
                uv_offset: MAIN8_UV,
                size: MAIN8_END,
            });
            let b = backings[0];
            let mut p = picture;
            let slot = pending(d, &b);
            assert_eq!(bind_picture(pool, pool, &mut p), 0);
            completed(slot);
            clear_pending(s);
            picture_returned(pool, d.cast(), &mut p);
            let mut busy = false;
            assert!(map_target(d, &b, &mut busy).is_null() && busy);
            assert!(!(*slot).hevc_decoder_returned);
            picture_returned(pool, pool, &mut p);
            reap_slots(s);
            assert!(hevc_idle_mapping(s, slot));

            let alias = Backing {
                fd: fcntl(b.fd, F_DUPFD_CLOEXEC as _, 3 as c_int),
                ..b
            };
            assert!(alias.fd >= 0);
            assert!(map_target(d, &alias, &mut false).is_null());
            close(alias.fd);
            (*m).offset += 8;
            assert!(map_target(d, &b, &mut false).is_null());
            (*m).offset -= 8;
            assert_eq!(pending(d, &b), slot);
            assert_eq!(((*m).maps, (*s).iova_hits), (1, 1));
            assert!(!(*slot).hevc_complete && !(*slot).hevc_decoder_returned);
            assert!(!(*slot).hevc_display_returned);
            assert_eq!(bind_picture(pool, pool, &mut p), 0);
            (*slot).hevc_complete = true;
            picture_returned(pool, pool, &mut p); // No display return on this lease.
            clear_pending(s);
            reap_slots(s);
            assert_eq!((*m).unmaps, 1);

            for (i, b) in backings.iter().enumerate() {
                let slot = pending(d, b);
                assert_eq!(bind_picture(pool, pool, &mut p), 0);
                completed(slot);
                picture_returned(pool, pool, &mut p);
                clear_pending(s);
                if free_error && i == MAIN8_IDLE_MAX {
                    (*m).free_error_fd = Some((*slot).iommu.fd);
                }
                reap_slots(s);
            }
            assert_eq!((*s).iova_hits, 1); // No hit for another backing.
            let kept = if free_error { 0 } else { MAIN8_IDLE_MAX };
            assert_eq!((*m).maps - (*m).unmaps, kept);
            assert_eq!(((*s).failed, (*s).drop_idle), (free_error, free_error));

            fbm_destroying(pool, pool);
            assert!((*s).failed && (*s).drop_idle);
            assert_eq!((*m).maps - (*m).unmaps, kept); // No FREE in pre-destroy hook.
            let maps = (*m).maps;
            assert!(map_target(d, &b, &mut false).is_null());
            assert_eq!(((*m).maps, (*s).iova_hits), (maps, 1));
            reset_bindings(d);
            assert_eq!(((*m).resets, (*m).unmaps), (1, maps));
            assert_eq!((*s).iova_gets, (*s).iova_frees);
            assert_eq!((*s).iova_free_errors, u64::from(free_error));
            for b in backings {
                assert!(fd_live(b.fd));
                close(b.fd);
            }
        }
    }
}

#[test]
fn hevc_main8_deferred_idr_requires_sdk_return_and_reuses_mapping() {
    unsafe {
        let mut ops: VeOpsS = zeroed();
        ops.getPhyOffset = Some(mock_offset);
        ops.getIommuAddr = Some(mock_get);
        ops.freeIommuAddr = Some(mock_free);
        let mut api: cc_stream_codec_api = zeroed();
        api.reset = Some(mock_reset);
        let bytes = vec![0u8; MAIN8_END as usize];
        let picture = main8_test_picture(&bytes);
        let b = Backing {
            fd: memfd(MAIN8_END.into()),
            width: MAIN8_WIDTH,
            height: MAIN8_HEIGHT,
            pitch: MAIN8_WIDTH,
            uv_offset: MAIN8_UV,
            size: MAIN8_END,
        };
        for sdk_returns in [false, true] {
            let mut mock = Mock {
                iova: 0x40000008,
                offset: 0x10000000,
                maps: 0,
                unmaps: 0,
                resets: 0,
                fds: [-1; 64],
                destroy_on_reset: null_mut(),
                free_error_fd: None,
            };
            let mut state: Stream = zeroed();
            let s = addr_of_mut!(state);
            (*s).hevc_main8 = true;
            (*s).hevc_ip_length4 = true;
            (*s).codec = CC_CODEC_H265;
            (*s).ve = &mut ops;
            (*s).ve_self = addr_of_mut!(mock).cast();
            (*s).api = &api;
            let mut decoder: Decoder = zeroed();
            decoder.stream = s;
            decoder.decoder = addr_of_mut!(mock).cast();
            let d = addr_of_mut!(decoder);
            let pool = s.cast();
            let mut old = picture;
            let slot = pending(d, &b);
            assert_eq!(bind_picture(pool, pool, &mut old), 0);
            old.nRightOffset = MAIN8_WIDTH as _;
            old.nBottomOffset = MAIN8_HEIGHT as _;
            completed(slot);
            clear_pending(s);
            let (mapped, owned, y) = (old.pData0, old.nBufFd, old.phyYBufAddr);
            let mut busy = false;
            assert!(map_target(d, &b, &mut busy).is_null() && busy);
            (*s).pending = main8_defer_busy_idr(s, &b);
            assert_eq!((*s).pending, slot);
            (*s).main8_deferred = true;
            assert!((*slot).hevc_complete && (*slot).hevc_display_returned);
            assert!(!(*slot).detached && !(*slot).hevc_decoder_returned);

            let mut next = picture;
            if sdk_returns {
                picture_returned(pool, pool, &mut old);
                assert_eq!((old.pData0, old.nBufFd), (picture.pData0, picture.nBufFd));
                reap_slots(s);
                assert_eq!(bind_picture(pool, pool, &mut next), 0);
                assert_eq!(
                    (next.pData0, next.nBufFd, next.phyYBufAddr),
                    (mapped, owned, y)
                );
                assert!(!(*slot).hevc_complete && !(*slot).hevc_display_returned);
                assert!(!(*slot).detached && !(*slot).hevc_decoder_returned);
                assert_eq!((*s).selected, addr_of_mut!(next));
            } else {
                assert_eq!(bind_picture(pool, pool, &mut next), -1);
                assert!((*s).failed && (*s).selected.is_null());
                assert_eq!((next.pData0, next.nBufFd), (picture.pData0, picture.nBufFd));
                assert_eq!(
                    (old.pData0, old.nBufFd, old.phyYBufAddr),
                    (mapped, owned, y)
                );
            }
            assert_eq!(
                (mock.maps, mock.unmaps, (*s).iova_hits),
                (1, 0, u64::from(sdk_returns))
            );
            reset_bindings(d);
            assert!((*s).pending.is_null() && !(*s).main8_deferred);
            assert_eq!((mock.resets, mock.unmaps), (1, 1));
        }
        close(b.fd);
    }
}

#[test]
fn vp9_p2_and_hevc_same_fds_split10_dual_return_and_busy_idr() {
    unsafe {
        let mut va = EMPTY;
        assert_eq!(alloc(&mut va, -1), 2); // VA_STATUS_ERROR_ALLOCATION_FAILED
        assert_eq!(va.fd, -1);
        assert_eq!(alloc(&mut va, 4096), 0);
        assert_eq!((va.size, va.uv_offset), (0xef1000 + 4096, 0x7f8000));
        let own = va.fd;
        assert_eq!(alloc(&mut va, 4096), 0);
        assert_eq!(va.fd, own);
        let b = backing(&va);

        let mut mock = Mock {
            iova: 0x40000000,
            offset: 0x10000000,
            maps: 0,
            unmaps: 0,
            resets: 0,
            fds: [-1; 64],
            destroy_on_reset: null_mut(),
            free_error_fd: None,
        };
        let m = addr_of_mut!(mock);
        let mut ops: VeOpsS = zeroed();
        ops.getPhyOffset = Some(mock_offset);
        ops.getIommuAddr = Some(mock_get);
        ops.freeIommuAddr = Some(mock_free);
        let mut api: cc_stream_codec_api = zeroed();
        api.reset = Some(mock_reset);
        api.scope = Some(mock_scope);
        let mut state: Stream = zeroed();
        let s = addr_of_mut!(state);
        (*s).codec = CC_CODEC_VP9;
        (*s).vp9_p2 = true;
        (*s).ve = &mut ops;
        (*s).ve_self = m.cast();
        (*s).api = &api;
        let pool = s.cast::<c_void>();
        let mut decoder: Decoder = zeroed();
        let d = addr_of_mut!(decoder);
        (*d).stream = s;
        (*d).width = P2_WIDTH;
        (*d).height = P2_HEIGHT;
        (*d).decoder = m.cast();
        let mut busy = false;
        for wrong in [
            Backing { height: 1080, ..b },
            Backing {
                size: CC_VP9_P2_LOWER_OFFSET,
                ..b
            },
            Backing {
                size: b.size + 1,
                ..b
            },
        ] {
            assert!(map_target(d, &wrong, &mut busy).is_null() && (*m).maps == 0);
        }
        (*m).iova += 8;
        assert!(map_target(d, &b, &mut busy).is_null() && (*m).maps == 1 && (*m).unmaps == 1);
        assert!(!valid_span(0xfff00000, 0, CC_VP9_P2_RESERVE, false));
        (*m).iova = 0x40000000;
        let slot = pending(d, &b);
        assert_eq!((*m).maps, 2);

        let bytes = vec![0u8; CC_VP9_P2_SPLIT_END as usize];
        let vendor_fd = memfd(CC_VP9_P2_SPLIT_END.into());
        let mut reference: VideoPicture = zeroed();
        reference.ePixelFormat = PIXEL_FORMAT_NV12 as _;
        reference.bIsProgressive = 1;
        reference.b10BitPicFlag = 1;
        reference.nWidth = P2_WIDTH as _;
        reference.nHeight = P2_ROWS as _;
        reference.nLineStride = P2_WIDTH as _;
        reference.nRightOffset = P2_WIDTH as _;
        reference.nBottomOffset = P2_HEIGHT as _;
        reference.pData0 = bytes.as_ptr().cast_mut().cast();
        reference.pData1 = reference.pData0.add(CC_VP9_P2_UV as usize);
        reference.phyYBufAddr = 0x20000000;
        reference.phyCBufAddr = 0x20000000 + CC_VP9_P2_UV as size_addr;
        reference.nBufFd = vendor_fd;
        reference.nBufSize = CC_VP9_P2_SPLIT_END as _;
        reference.nLower2BitBufSize = CC_VP9_P2_LOWER_SIZE as _;
        reference.nLower2BitBufOffset = CC_VP9_P2_LOWER_OFFSET as _;
        reference.nLower2BitBufStride = CC_VP9_P2_LOWER_STRIDE as _;
        macro_rules! reject {
            ($field:ident, $value:expr) => {{
                let mut bad = reference;
                bad.$field = $value;
                let saved_fd = bad.nBufFd;
                assert!(
                    bind_picture(pool, pool, &mut bad) < 0
                        && (*s).failed
                        && (*slot).picture.is_null()
                        && (*s).selected.is_null()
                );
                assert_eq!((bad.pData0, bad.nBufFd), (reference.pData0, saved_fd));
                (*s).failed = false;
            }};
        }
        reject!(nHeight, 1088);
        reject!(nBottomOffset, 2176);
        reject!(bEnableAfbcFlag, 1);
        reject!(pData2, reference.pData0);
        reject!(nLower2BitBufStride, 952);
        reject!(nLower2BitBufOffset, 0xbf0000);
        reject!(nLower2BitBufSize, 3110399);
        reject!(nBufSize, CC_VP9_P2_SPLIT_END as i32 - 1);
        reject!(nBufFd, b.fd + 4096);
        reject!(phyCBufAddr, reference.phyCBufAddr + 1024);

        let mut p = reference;
        assert_eq!(bind_picture(pool, pool, &mut p), 0);
        assert!(split10_bound_layout(s, slot, &p));
        let relative = (p.phyCBufAddr - p.phyYBufAddr) + 3840 * 2176 / 2;
        assert_eq!(
            (relative, p.phyYBufAddr + relative),
            (p.nLower2BitBufOffset as _, 0x30bf4000)
        );
        assert!(p.pData0 != reference.pData0 && p.nBufFd != vendor_fd);
        assert!(map_target(d, &b, &mut busy).is_null());
        (*s).pending = null_mut();
        assert!(map_target(d, &b, &mut busy).is_null() && busy);
        (*s).pending = slot;

        let mut out = VADRMPRIMESurfaceDescriptor::default();
        let visible = CcBacking {
            height: P2_HEIGHT,
            ..va
        };
        assert_eq!(cc_surface_export(&visible, 1 | 4, &mut out), 0);
        assert_eq!(
            (out.width, out.height, out.fourcc),
            (P2_WIDTH, P2_HEIGHT, u32::from_le_bytes(*b"NV12"))
        );
        assert_eq!(
            (out.num_objects, out.num_layers, out.objects[0].size),
            (1, 2, b.size)
        );
        assert_eq!(out.objects[0].drm_format_modifier, 0);
        assert_eq!(
            (
                out.layers[0].pitch[0],
                out.layers[1].pitch[0],
                out.layers[1].offset[0]
            ),
            (3840, 3840, 0x7f8000)
        );
        let prime = out.objects[0].fd;
        assert!(identity(b.fd).is_some() && identity(b.fd) == identity(prime));

        picture_returned(pool, pool, &mut p);
        assert_eq!(
            (p.pData0, p.pData1, p.nBufFd, p.phyYBufAddr, p.phyCBufAddr),
            (
                reference.pData0,
                reference.pData1,
                vendor_fd,
                reference.phyYBufAddr,
                reference.phyCBufAddr
            )
        );
        assert!(map_target(d, &b, &mut busy).is_null());
        clear_pending(s);
        assert!((*slot).hevc_decoder_returned);
        assert!(!shared_idle_mapping(s, slot));
        (*slot).hevc_complete = true;
        assert!(!shared_idle_mapping(s, slot));
        assert!(map_target(d, &b, &mut busy).is_null() && busy);
        h264_mark_display_returned(s, slot);
        assert!(shared_idle_mapping(s, slot));
        reap_slots(s);
        assert!((*m).unmaps == 1 && (*slot).detached);
        let owned = (*slot).iommu.fd;
        assert!(owned != b.fd && owned != prime);
        for bad in [
            Backing {
                height: P2_HEIGHT,
                ..b
            },
            Backing {
                uv_offset: b.uv_offset - 4096,
                ..b
            },
        ] {
            assert!(map_target(d, &bad, &mut busy).is_null() && (*m).maps == 2);
        }
        assert!(
            map_target(d, &Backing { fd: prime, ..b }, &mut busy) == slot
                && (*slot).iommu.fd == owned
                && (*m).maps == 2
                && (*s).iova_hits == 1
                && !(*slot).detached
        );
        (*s).pending = slot;
        assert_eq!(bind_picture(pool, pool, &mut p), 0);
        assert_eq!((*slot).picture, addr_of_mut!(p));
        reset_bindings(d);
        assert_eq!((*m).resets, 1);
        assert_eq!((*m).unmaps, (*m).maps);
        assert_eq!(p.nBufFd, vendor_fd);
        assert_alias_released(owned, b.fd);
        (*s).drop_idle = false;

        let mut distinct = [const { EMPTY }; P2_IDLE_MAX + 2];
        for va in &mut distinct {
            assert_eq!(alloc(va, 4096), 0);
            let fresh = map_target(d, &backing(va), &mut busy);
            assert!(!fresh.is_null() && !(*fresh).detached);
            (*s).pending = fresh;
            assert_eq!(bind_picture(pool, pool, &mut p), 0);
            completed(fresh);
            picture_returned(pool, pool, &mut p);
            clear_pending(s);
            reap_slots(s);
        }
        assert_eq!(((*m).maps - (*m).unmaps, (*s).iova_hits), (P2_IDLE_MAX, 1));
        cc_stream_discard_vp9_idle(d);
        reap_slots(s);
        assert_eq!((*m).maps, (*m).unmaps);
        let gone = map_target(d, &backing(&distinct[0]), &mut busy);
        assert!(!gone.is_null() && (*m).maps == (*m).unmaps + 1);
        (*gone).detached = true;
        fbm_destroying(pool, pool);
        reap_slots(s);
        assert_eq!((*m).maps, (*m).unmaps);
        for va in &mut distinct {
            cc_surface_drop(va);
        }

        (*s).vp9_p2 = false;
        (*s).codec = CC_CODEC_H264;
        (*d).height = P2_ROWS;
        let plain = map_target(d, &b, &mut busy);
        assert!(!plain.is_null() && (*m).maps == (*m).unmaps + 1);
        (*plain).detached = true;
        reap_slots(s);
        assert_eq!((*m).maps, (*m).unmaps);

        (*s).codec = CC_CODEC_H265;
        (*s).hevc_main10 = true;
        (*d).height = P2_HEIGHT;
        let mut other = EMPTY;
        assert_eq!(alloc(&mut other, 4096), 0);
        let mut old = reference;
        let mut old_other = reference;
        let held = pending(d, &b);
        assert_eq!(bind_picture(pool, pool, &mut old), 0);
        clear_pending(s);
        let held_other = pending(d, &backing(&other));
        assert_eq!(bind_picture(pool, pool, &mut old_other), 0);
        let scope = decoder_scope(s);
        completed(held);
        assert!(hevc_ip_retry_busy_idr(d, &scope, &b, true, true, 61).is_null());
        clear_pending(s);
        busy = false;
        assert!(map_target(d, &b, &mut busy).is_null() && busy);
        assert!(hevc_ip_retry_busy_idr(d, &scope, &b, true, busy, 61).is_null()); // Old write incomplete.
        (*held_other).hevc_complete = true;
        assert!(hevc_ip_retry_busy_idr(d, &scope, &b, true, busy, 61).is_null()); // Display not returned.
        (*held_other).hevc_display_returned = true;
        assert!(hevc_ip_retry_busy_idr(d, &scope, &b, false, busy, 61).is_null());
        assert!(hevc_ip_retry_busy_idr(d, &scope, &b, true, false, 61).is_null());
        assert!(hevc_ip_retry_busy_idr(
            d,
            &scope,
            &Backing {
                height: P2_HEIGHT,
                ..b
            },
            true,
            busy,
            61
        )
        .is_null());
        let pixel = 37u8;
        (*held).mapping.cast::<u8>().write(pixel);
        (*held_other).mapping.cast::<u8>().write(pixel);
        let before = (*m).resets;
        (*m).destroy_on_reset = pool;
        let remapped = hevc_ip_retry_busy_idr(d, &scope, &b, true, busy, 61);
        (*m).destroy_on_reset = null_mut();
        assert!(
            !remapped.is_null()
                && (*m).resets == before + 1
                && (*m).maps == (*m).unmaps + 1
                && !(*s).failed
                && (*s).hevc_fbm.is_null()
                && SCOPE.get().is_null()
        );
        assert_eq!(
            (old.nBufFd, old_other.nBufFd, old.pData0, old_other.pData0),
            (vendor_fd, vendor_fd, reference.pData0, reference.pData0)
        );
        let mut value = 0u8;
        for fd in [b.fd, other.fd] {
            assert_eq!(pread(fd, addr_of_mut!(value).cast(), 1, 0), 1);
            assert_eq!(value, pixel);
        }
        (*s).pending = remapped;
        assert_eq!(bind_picture(pool, d.cast(), &mut old), 0);
        assert_eq!((*s).hevc_fbm, d.cast());
        reset_bindings(d);
        assert!((*m).maps == (*m).unmaps && fd_live(b.fd) && old.nBufFd == vendor_fd);
        cc_surface_drop(&mut other);

        hevc_ip_cache(d, b, reference, m);
        cc_surface_drop(&mut va);
        assert!(fd_live(prime));
        close(prime);
        close(vendor_fd);
    }
}

#[test]
fn hevc_reordered_reuse_requires_both_returns_and_keeps_only_returned_gop_mappings() {
    thread_local! {
        static DISPLAY_PICTURE: Cell<*mut VideoPicture> = const { Cell::new(null_mut()) };
        static RESET_PICTURES: Cell<[*mut VideoPicture; 2]> =
            const { Cell::new([null_mut(); 2]) };
        static RESET_CHANGE_IOVA: Cell<*mut Slot> = const { Cell::new(null_mut()) };
    }
    unsafe extern "C" fn get(_: *mut VideoDecoder, _: c_int) -> *mut VideoPicture {
        DISPLAY_PICTURE.replace(null_mut())
    }
    unsafe extern "C" fn put(_: *mut VideoDecoder, _: *mut VideoPicture) -> c_int {
        0
    }
    unsafe extern "C" fn free_original(ve: *mut c_void, iommu: *mut user_iommu_param) -> c_int {
        assert_eq!((*iommu).iommu_addr, (*ve.cast::<Mock>()).iova);
        mock_free(ve, iommu)
    }
    unsafe extern "C" fn reset(d: *mut VideoDecoder) {
        mock_reset(d);
        let scope = SCOPE.get();
        for p in RESET_PICTURES.replace([null_mut(); 2]) {
            if !p.is_null() {
                (*scope).returned.unwrap()((*scope).opaque, d.cast(), p);
            }
        }
        let slot = RESET_CHANGE_IOVA.replace(null_mut());
        if !slot.is_null() {
            (*slot).iommu.iommu_addr += 1024;
        }
    }

    unsafe {
        let mut m = Mock {
            iova: 0x40000000,
            offset: 0,
            maps: 0,
            unmaps: 0,
            resets: 0,
            fds: [-1; 64],
            destroy_on_reset: null_mut(),
            free_error_fd: None,
        };
        let mut ops: VeOpsS = zeroed();
        ops.getPhyOffset = Some(mock_offset);
        ops.getIommuAddr = Some(mock_get);
        ops.freeIommuAddr = Some(free_original);
        let mut api: cc_stream_codec_api = zeroed();
        api.scope = Some(mock_scope);
        api.reset = Some(reset);
        api.get_picture = Some(get);
        api.put_picture = Some(put);
        let mut state: Stream = zeroed();
        let s = &raw mut state;
        (*s).hevc_main10 = true;
        (*s).hevc_reordered = true;
        (*s).hevc_ip_iova = IOVA_ON;
        (*s).ve = &mut ops;
        (*s).ve_self = (&raw mut m).cast();
        (*s).api = &api;
        let mut decoder: Decoder = zeroed();
        let d = &raw mut decoder;
        (*d).stream = s;
        (*d).decoder = (&raw mut m).cast();
        (*d).width = P2_WIDTH;
        (*d).height = P2_HEIGHT;
        let pool = (*d).decoder.cast();

        let mut a = EMPTY;
        let mut b = EMPTY;
        assert_eq!(alloc(&mut a, 0), 0);
        assert_eq!(alloc(&mut b, 0), 0);
        let (first, second) = (backing(&a), backing(&b));
        let vendor_fd = memfd(CC_VP9_P2_SPLIT_END.into());
        let vendor = mmap(
            null_mut(),
            CC_VP9_P2_SPLIT_END as usize,
            (PROT_READ | PROT_WRITE) as _,
            MAP_SHARED as _,
            vendor_fd,
            0,
        );
        assert_ne!(vendor as usize, usize::MAX);
        let mut reference: VideoPicture = zeroed();
        reference.ePixelFormat = PIXEL_FORMAT_NV12 as _;
        reference.bIsProgressive = 1;
        reference.b10BitPicFlag = 1;
        reference.nWidth = P2_WIDTH as _;
        reference.nHeight = P2_ROWS as _;
        reference.nLineStride = P2_WIDTH as _;
        reference.nRightOffset = P2_WIDTH as _;
        reference.nBottomOffset = P2_HEIGHT as _;
        reference.pData0 = vendor.cast();
        reference.pData1 = reference.pData0.add(CC_VP9_P2_UV as usize);
        reference.phyYBufAddr = 0x20000000;
        reference.phyCBufAddr = 0x20000000 + CC_VP9_P2_UV as size_addr;
        reference.nBufFd = vendor_fd;
        reference.nBufSize = CC_VP9_P2_SPLIT_END as _;
        reference.nLower2BitBufSize = CC_VP9_P2_LOWER_SIZE as _;
        reference.nLower2BitBufOffset = CC_VP9_P2_LOWER_OFFSET as _;
        reference.nLower2BitBufStride = CC_VP9_P2_LOWER_STRIDE as _;
        let (mut old, mut newer, mut unseen) = (reference, reference, reference);

        let slot = pending(d, &first);
        assert_eq!(bind_picture(s.cast(), pool, &mut old), 0);
        (*slot).hevc_complete = true;
        clear_pending(s);
        assert!(reordered_display(d, s)); // No picture ready for display.
        assert!(reordered_defer_same_target(s, &first).is_null());

        // An earlier picture may leave the display queue while a different
        // picture is bound to the current submission.
        let other = pending(d, &second);
        assert_eq!(bind_picture(s.cast(), pool, &mut unseen), 0);
        (*other).hevc_complete = true;
        DISPLAY_PICTURE.set(&raw mut old);
        assert!(reordered_display(d, s));
        assert!((*slot).hevc_display_returned && !(*other).hevc_display_returned);
        clear_pending(s);

        assert_eq!(reordered_defer_same_target(s, &first), slot);
        (*s).pending = slot;
        (*s).hevc_deferred = true;
        assert!(!reordered_bind_ready(s, slot, pool, &mut newer));
        picture_returned(s.cast(), pool, &mut old);
        assert_eq!(old.nBufFd, vendor_fd);
        assert!(reordered_bind_ready(s, slot, pool, &mut newer));
        assert_eq!(bind_picture(s.cast(), pool, &mut newer), 0);
        assert_eq!((m.maps, (*s).iova_hits), (2, 1));
        assert!(!(*slot).hevc_display_returned && !(*slot).hevc_decoder_returned);
        (*slot).hevc_complete = true;
        DISPLAY_PICTURE.set(&raw mut newer);
        assert!(reordered_display(d, s));
        clear_pending(s);

        let scope = decoder_scope(s);
        assert!(!reset_reordered_gop(d, &scope, |_| [2, 1, 9]));
        assert_eq!(m.resets, 0);
        RESET_PICTURES.set([&raw mut unseen, &raw mut newer]);
        let mock = &raw mut m;
        assert!(reset_reordered_gop(d, &scope, |_| {
            if (*mock).resets == 0 {
                [2, 0, 9]
            } else {
                [0, 0, 11]
            }
        }));
        assert_eq!((m.resets, m.unmaps), (1, 0));
        assert_eq!((newer.nBufFd, unseen.nBufFd), (vendor_fd, vendor_fd));
        assert!(!(*other).mapping.is_null());
        assert!(hevc_idle_mapping(s, slot) && hevc_idle_mapping(s, other));
        let mapped_fd = (*slot).iommu.fd;
        RESET_CHANGE_IOVA.set(slot);
        assert!(!reset_reordered_gop(d, &scope, |_| [0, 0, 11]));
        assert_eq!(m.resets, 2);
        assert!(valid_span((*slot).iommu.iommu_addr, 0, CC_VP9_P2_RESERVE, true));
        assert!(!hevc_idle_mapping(s, slot));
        (*s).ve_self = d.cast();
        (*s).failed = true;
        mock_scope(&scope);
        reset_bindings(d);
        mock_scope(null());
        assert_eq!(m.unmaps, m.maps);
        assert_alias_released(mapped_fd, a.fd);
        cc_surface_drop(&mut a);
        cc_surface_drop(&mut b);
        munmap(vendor, CC_VP9_P2_SPLIT_END as usize);
        close(vendor_fd);
    }
}


#[test]
fn hevc_reordered_idle_cache_caps_at_eleven_returned_mappings() {
    unsafe {
        let mut mock = Mock {
            iova: 0x40000000,
            offset: 0,
            maps: 0,
            unmaps: 0,
            resets: 0,
            fds: [-1; 64],
            destroy_on_reset: null_mut(),
            free_error_fd: None,
        };
        let m = &raw mut mock;
        let mut ops: VeOpsS = zeroed();
        ops.getPhyOffset = Some(mock_offset);
        ops.getIommuAddr = Some(mock_get);
        ops.freeIommuAddr = Some(mock_free);
        let mut api: cc_stream_codec_api = zeroed();
        api.scope = Some(mock_scope);
        api.reset = Some(mock_reset);
        let mut state: Stream = zeroed();
        let s = &raw mut state;
        (*s).codec = CC_CODEC_H265;
        (*s).hevc_main10 = true;
        (*s).hevc_reordered = true;
        (*s).hevc_ip_iova = IOVA_ON;
        (*s).ve = &mut ops;
        (*s).ve_self = m.cast();
        (*s).api = &api;
        let mut decoder: Decoder = zeroed();
        let d = &raw mut decoder;
        (*d).stream = s;
        (*d).decoder = m.cast();
        (*d).width = P2_WIDTH;
        (*d).height = P2_HEIGHT;
        let pool = (*d).decoder.cast();

        let vendor_fd = memfd(CC_VP9_P2_SPLIT_END.into());
        let vendor = mmap(
            null_mut(),
            CC_VP9_P2_SPLIT_END as usize,
            (PROT_READ | PROT_WRITE) as _,
            MAP_SHARED as _,
            vendor_fd,
            0,
        );
        assert_ne!(vendor as usize, usize::MAX);
        let mut picture: VideoPicture = zeroed();
        picture.ePixelFormat = PIXEL_FORMAT_NV12 as _;
        picture.bIsProgressive = 1;
        picture.b10BitPicFlag = 1;
        picture.nWidth = P2_WIDTH as _;
        picture.nHeight = P2_ROWS as _;
        picture.nLineStride = P2_WIDTH as _;
        picture.nRightOffset = P2_WIDTH as _;
        picture.nBottomOffset = P2_HEIGHT as _;
        picture.pData0 = vendor.cast();
        picture.pData1 = picture.pData0.add(CC_VP9_P2_UV as usize);
        picture.phyYBufAddr = 0x20000000;
        picture.phyCBufAddr = 0x20000000 + CC_VP9_P2_UV as size_addr;
        picture.nBufFd = vendor_fd;
        picture.nBufSize = CC_VP9_P2_SPLIT_END as _;
        picture.nLower2BitBufSize = CC_VP9_P2_LOWER_SIZE as _;
        picture.nLower2BitBufOffset = CC_VP9_P2_LOWER_OFFSET as _;
        picture.nLower2BitBufStride = CC_VP9_P2_LOWER_STRIDE as _;

        let mut backings = [const { EMPTY }; HEVC_REORDERED_IDLE_MAX + 1];
        for surface in &mut backings {
            assert_eq!(alloc(surface, 0), 0);
            let slot = pending(d, &backing(surface));
            let mut p = picture;
            assert_eq!(bind_picture(s.cast(), pool, &mut p), 0);
            completed(slot);
            picture_returned(s.cast(), pool, &mut p);
            clear_pending(s);
            reap_slots(s);
        }
        assert_eq!(
            (*m).maps - (*m).unmaps,
            HEVC_REORDERED_IDLE_MAX,
            "the reordered cache must dispose the twelfth returned mapping"
        );

        let scope = decoder_scope(s);
        mock_scope(&scope);
        reset_bindings(d);
        mock_scope(null());
        assert_eq!((*m).maps, (*m).unmaps);
        assert_eq!((*s).iova_gets, (*s).iova_frees);
        for surface in &mut backings {
            cc_surface_drop(surface);
        }
        munmap(vendor, CC_VP9_P2_SPLIT_END as usize);
        close(vendor_fd);
    }
}

#[cfg(test)]
mod h264_reuse {
    use super::*;

    #[test]
    fn h264_idle_slot_override_is_bounded() {
        use std::ffi::OsStr;

        assert_eq!(h264_idle_slots_from(None), H264_IDLE_MAX);
        for value in ["1", "4", "8", "12", "16", "32"] {
            assert_eq!(
                h264_idle_slots_from(Some(OsStr::new(value))),
                value.parse().unwrap()
            );
        }
        for value in ["", "0", "33", "-1", "junk"] {
            assert_eq!(
                h264_idle_slots_from(Some(OsStr::new(value))),
                H264_IDLE_MAX
            );
        }
    }

    unsafe fn h264_stream(reuse: bool) -> Stream {
        let mut s: Stream = zeroed();
        s.codec = CC_CODEC_H264;
        s.h264_iova_reuse = reuse;
        s.h264_mark_all_display_returns = reuse;
        s
    }

    #[test]
    fn h264_reuse_default_is_exact_for_verified_uhd_sizes() {
        for size in [
            (720, 576),
            (1920, 1080),
            (1920, 1088),
            (3840, 2160),
            (4096, 2304),
        ] {
            assert!(h264_reuse_default_dimensions(size.0, size.1));
        }
        for size in [
            (1920, 1090),
            (2560, 1440),
            (3838, 2160),
            (3840, 2162),
            (4094, 2304),
            (4096, 2306),
        ] {
            assert!(!h264_reuse_default_dimensions(size.0, size.1));
        }
    }

    /// One lease that satisfies every return-evidence condition.
    unsafe fn returned_lease(s: *mut Stream, fbm: *mut c_void) -> *mut Slot {
        let slot = slot_at(s, 0);
        (*slot).fbm = fbm;
        (*slot).generation = (*s).h264_generation;
        (*slot).mapping = 0x1000usize as *mut c_void;
        (*slot).iova_mapped = true;
        (*slot).iommu.fd = 7;
        (*slot).iommu.iommu_addr = 0x2000;
        (*slot).phys_offset = 0;
        (*slot).detached = true;
        (*slot).picture = null_mut();
        (*slot).hevc_complete = true;
        (*slot).hevc_decoder_returned = true;
        (*slot).hevc_display_returned = true;
        slot
    }

    #[test]
    fn h264_display_return_marks_the_reordered_picture_slot() {
        unsafe {
            let mut state = h264_stream(true);
            let s = addr_of_mut!(state);
            let pool = s.cast();
            (*s).h264_fbm = pool;
            let mut first: VideoPicture = zeroed();
            let mut second: VideoPicture = zeroed();
            for (slot, picture) in [
                (slot_at(s, 0), addr_of_mut!(first)),
                (slot_at(s, 1), addr_of_mut!(second)),
            ] {
                (*slot).fbm = pool;
                (*slot).picture = picture;
                (*slot).hevc_complete = true;
            }
            assert_eq!(h264_display_target(s, addr_of_mut!(first)), slot_at(s, 0));
            assert_eq!(h264_display_target(s, addr_of_mut!(second)), slot_at(s, 1));

            h264_mark_display_returned(s, slot_at(s, 1));
            assert!(!(*slot_at(s, 0)).hevc_display_returned);
            assert!((*slot_at(s, 1)).hevc_display_returned);
            assert_eq!((*s).h264_disp_ret_sets, 1);
            h264_mark_display_returned(s, slot_at(s, 1));
            assert_eq!((*s).h264_disp_ret_sets, 1);

            (*slot_at(s, 1)).hevc_complete = false;
            assert!(h264_display_target(s, addr_of_mut!(second)).is_null());
            (*slot_at(s, 1)).hevc_complete = true;
            (*s).h264_mark_all_display_returns = false;
            assert!(h264_display_target(s, addr_of_mut!(second)).is_null());
        }
    }

    #[test]
    fn h264_idle_mapping_requires_every_return_evidence() {
        unsafe {
            let mut state = h264_stream(true);
            let s = addr_of_mut!(state);
            let pool = s.cast();
            (*s).h264_fbm = pool;
            let slot = returned_lease(s, pool);
            assert!(shared_idle_mapping(s, slot));

            // Each missing piece of evidence alone forbids keeping the lease.
            (*slot).hevc_decoder_returned = false;
            assert!(!shared_idle_mapping(s, slot));
            (*slot).hevc_decoder_returned = true;
            (*slot).hevc_display_returned = false;
            assert!(!shared_idle_mapping(s, slot));
            (*slot).hevc_display_returned = true;
            (*slot).hevc_complete = false;
            assert!(!shared_idle_mapping(s, slot));
            (*slot).hevc_complete = true;
            (*slot).detached = false;
            assert!(!shared_idle_mapping(s, slot), "detached alone is not evidence");
            (*slot).detached = true;
            (*slot).picture = 0x2000usize as *mut VideoPicture;
            assert!(!shared_idle_mapping(s, slot));
            (*slot).picture = null_mut();
            (*slot).mapping = null_mut();
            assert!(!shared_idle_mapping(s, slot));
            (*slot).mapping = 0x1000usize as *mut c_void;
            (*slot).iova_mapped = false;
            assert!(!shared_idle_mapping(s, slot));
            (*slot).iova_mapped = true;
            (*slot).iommu.fd = -1;
            assert!(!shared_idle_mapping(s, slot));
            (*slot).iommu.fd = 7;
            (*slot).fbm = 0x3000usize as *mut c_void;
            assert!(!shared_idle_mapping(s, slot), "a foreign pool is not the pinned pool");
            (*slot).fbm = pool;
            (*slot).generation = (*s).h264_generation.wrapping_add(1);
            assert!(!shared_idle_mapping(s, slot), "an older generation is invalidated");
            (*slot).generation = (*s).h264_generation;
            (*s).failed = true;
            assert!(!shared_idle_mapping(s, slot));
            (*s).failed = false;
            (*s).drop_idle = true;
            assert!(!shared_idle_mapping(s, slot));
            (*s).drop_idle = false;
            (*s).pending = slot;
            assert!(!shared_idle_mapping(s, slot));
            (*s).pending = null_mut();
            (*s).selected = 0x2000usize as *mut VideoPicture;
            assert!(!shared_idle_mapping(s, slot));
            (*s).selected = null_mut();
            assert!(shared_idle_mapping(s, slot));
        }
    }

    #[test]
    fn h264_quiescent_ledger_marks_decoder_returned_pictures_only() {
        unsafe {
            let mut state = h264_stream(true);
            let s = addr_of_mut!(state);
            let pool = s.cast();
            (*s).h264_fbm = pool;
            let returned = returned_lease(s, pool);
            let missing_display = slot_at(s, 1);
            let decoder_owned = slot_at(s, 2);
            for (slot, address) in [
                (missing_display, 0x3000usize),
                (decoder_owned, 0x4000usize),
            ] {
                (*slot).mapping = address as *mut c_void;
                (*slot).fbm = pool;
                (*slot).hevc_complete = true;
            }
            (*missing_display).hevc_decoder_returned = true;
            (*returned).hevc_display_returned = true;

            assert_eq!(
                h264_mark_quiescent_display_returns(s, [1, 0, 7]),
                1
            );
            assert!((*missing_display).hevc_display_returned);
            assert_eq!((*s).h264_disp_ret_sets, 1);

            (*missing_display).hevc_display_returned = false;
            assert_eq!(
                h264_mark_quiescent_display_returns(s, [1, 1, 7]),
                0
            );
            assert!(!(*missing_display).hevc_display_returned);
            assert_eq!(
                h264_mark_quiescent_display_returns(s, [2, 0, 7]),
                0
            );
        }
    }

    #[test]
    fn h264_reuse_requires_enabled_flag_and_codec() {
        unsafe {
            let mut off = h264_stream(false);
            let s = addr_of_mut!(off);
            let pool = s.cast();
            (*s).h264_fbm = pool;
            let slot = returned_lease(s, pool);
            assert!(!shared_idle_enabled(s) && !shared_idle_mapping(s, slot));

            let mut on = h264_stream(true);
            let s = addr_of_mut!(on);
            let pool = s.cast();
            (*s).h264_fbm = pool;
            let slot = returned_lease(s, pool);
            assert!(shared_idle_enabled(s) && shared_idle_mapping(s, slot));
            (*s).codec = CC_CODEC_VP8;
            assert!(shared_idle_enabled(s) && shared_idle_mapping(s, slot));
            (*s).codec = CC_CODEC_VP9;
            (*s).vp9_p2 = false;
            assert!(shared_idle_enabled(s) && shared_idle_mapping(s, slot));
            (*s).vp9_p2 = true;
            (*s).h264_iova_reuse = false;
            assert!(shared_idle_enabled(s) && shared_idle_mapping(s, slot));
            (*slot).hevc_display_returned = false;
            assert!(!shared_idle_mapping(s, slot));
            (*s).codec = CC_CODEC_H265;
            assert!(!shared_idle_enabled(s) && !shared_idle_mapping(s, slot));
        }
    }

    #[test]
    fn h264_bound_layout_requires_our_own_mapping() {
        unsafe {
            let mut state = h264_stream(true);
            let s = addr_of_mut!(state);
            let slot = slot_at(s, 0);
            (*slot).mapping = 0x1000usize as *mut c_void;
            (*slot).b.uv_offset = 0x800;
            (*slot).iommu.fd = 7;
            (*slot).iommu.iommu_addr = 0x2000;
            (*slot).phys_offset = 0x10;
            let mut p: VideoPicture = zeroed();
            p.pData0 = (*slot).mapping.cast();
            p.pData1 = (*slot).mapping.cast::<c_char>().add(0x800);
            p.nBufFd = 7;
            p.phyYBufAddr = (0x2000u32.wrapping_sub(0x10)) as _;
            (*slot).picture = addr_of_mut!(p);
            assert!(h264_bound_layout(slot, addr_of_mut!(p)));

            let mut other = p;
            (*slot).picture = addr_of_mut!(other);
            assert!(!h264_bound_layout(slot, addr_of_mut!(p)), "a foreign picture is not ours");
            (*slot).picture = addr_of_mut!(p);
            other = p;
            other.pData0 = 0x5000usize as *mut c_char;
            assert!(!h264_bound_layout(slot, addr_of_mut!(other)));
            other = p;
            other.nBufFd = 9;
            assert!(!h264_bound_layout(slot, addr_of_mut!(other)));
            other = p;
            other.phyYBufAddr = 0x9000;
            assert!(!h264_bound_layout(slot, addr_of_mut!(other)));
            (*slot).mapping = null_mut();
            assert!(!h264_bound_layout(slot, addr_of_mut!(p)));
        }
    }

    #[test]
    fn h264_pool_destroy_and_reset_invalidate_leases() {
        unsafe {
            let mut ops: VeOpsS = zeroed();
            ops.getPhyOffset = Some(mock_offset);
            ops.getIommuAddr = Some(mock_get);
            ops.freeIommuAddr = Some(mock_free);
            let mut api: cc_stream_codec_api = zeroed();
            api.scope = Some(mock_scope);
            api.reset = Some(mock_reset);
            let mut mock = Mock {
                iova: 0x40000000,
                offset: 0,
                maps: 0,
                unmaps: 0,
                resets: 0,
                fds: [-1; 64],
                destroy_on_reset: null_mut(),
                free_error_fd: None,
            };
            let m = addr_of_mut!(mock);
            let mut state = h264_stream(true);
            let s = addr_of_mut!(state);
            (*s).ve = &mut ops;
            (*s).ve_self = m.cast();
            (*s).api = &api;
            let pool = s.cast();

            let fd = memfd(4096);
            assert!(fd >= 0);
            let map = mmap(
                null_mut(),
                4096,
                (PROT_READ | PROT_WRITE) as _,
                MAP_SHARED as _,
                fd,
                0,
            );
            assert!(!map.is_null() && map as usize != usize::MAX);

            let slot = slot_at(s, 0);
            (*slot).fbm = pool;
            (*slot).generation = 0;
            (*slot).mapping = map;
            (*slot).b.size = 4096;
            (*slot).iova_mapped = true;
            (*slot).iommu.fd = fd;
            (*slot).iommu.iommu_addr = 0x40000000;
            (*slot).phys_offset = 0;
            (*slot).detached = true;
            (*slot).picture = null_mut();
            (*slot).hevc_complete = true;
            (*slot).hevc_decoder_returned = true;
            (*slot).hevc_display_returned = true;
            assert_eq!(mock_get(m.cast(), addr_of_mut!((*slot).iommu)), 0);
            (*s).h264_fbm = pool;
            assert!(shared_idle_mapping(s, slot));

            // Destroying the pinned pool must drop the lease and the pin.
            fbm_destroying(pool, pool);
            assert!((*s).h264_fbm.is_null() && (*s).h264_generation == 1);
            assert!(!shared_idle_mapping(s, slot));
            reap_slots(s);
            assert_eq!((mock.maps, mock.unmaps), (1, 1), "the stale lease is disposed");

            // A deliberate reset also invalidates the pin.
            let mut d: Decoder = zeroed();
            d.stream = s;
            d.decoder = m.cast();
            (*s).h264_fbm = pool;
            (*s).h264_generation = 0;
            let slot = slot_at(s, 1);
            (*slot).fbm = pool;
            (*slot).generation = 0;
            (*slot).mapping = null_mut();
            (*slot).iova_mapped = false;
            (*slot).iommu.fd = -1;
            (*slot).detached = true;
            (*slot).picture = null_mut();
            (*slot).hevc_complete = true;
            (*slot).hevc_decoder_returned = true;
            (*slot).hevc_display_returned = true;
            mock_scope(&decoder_scope(s));
            reset_bindings(&mut d);
            mock_scope(null());
            assert!((*s).h264_fbm.is_null() && (*s).h264_generation == 1);
            assert!(!shared_idle_mapping(s, slot));
            assert_eq!(mock.resets, 1);
        }
    }

    fn mpeg2_au(sequence: bool, kind: u8) -> Vec<u8> {
        let mut au = Vec::new();
        if sequence {
            au.extend_from_slice(&[0, 0, 1, 0xb3]);
        }
        au.extend_from_slice(&[0, 0, 1, 0, 0, kind << 3]);
        au.extend_from_slice(&[0, 0, 1, 1]);
        au
    }

    #[test]
    fn mpeg2_simple_packets_require_i_then_continuous_p() {
        assert_eq!(mpeg2_simple_au_kind(&mpeg2_au(true, 1)), Some(Mpeg2AuKind::I));
        assert_eq!(mpeg2_simple_au_kind(&mpeg2_au(false, 2)), Some(Mpeg2AuKind::P));
        assert_eq!(mpeg2_simple_au_kind(&mpeg2_au(false, 1)), None);
        assert_eq!(mpeg2_simple_au_kind(&mpeg2_au(true, 2)), None);
        assert_eq!(mpeg2_simple_au_kind(&mpeg2_au(true, 3)), None);
    }

    #[test]
    fn mpeg2_repeats_only_the_sequence_from_the_verified_i() {
        let mut i = mpeg2_au(true, 1);
        let picture = i.split_off(4);
        i.resize(MPEG2_HEADER_BYTES, 0x10);
        i.extend_from_slice(&[0, 0, 1, 0xb5, 0x15, 0x8a, 0, 1, 0, 0]);
        i.extend_from_slice(&[0, 0, 1, 0xb8]);
        i.extend_from_slice(&picture);
        let p = mpeg2_au(false, 2);
        let mut seq = [0; MPEG2_SEQUENCE_BYTES];
        assert_eq!(mpeg2_boundary(&p, true, &mut seq), None);
        assert_eq!(mpeg2_boundary(&i, false, &mut seq), Some(Mpeg2AuKind::I));
        assert_eq!(seq, i[..MPEG2_SEQUENCE_BYTES]);
        assert_eq!(mpeg2_boundary(&p, false, &mut seq), None);
        assert_eq!(mpeg2_boundary(&p, true, &mut seq), Some(Mpeg2AuKind::P));
        assert_eq!(seq, i[..MPEG2_SEQUENCE_BYTES]);
        let before = seq;
        i[MPEG2_HEADER_BYTES + 4] = 0x80;
        assert_eq!(mpeg2_boundary(&i, true, &mut seq), None);
        assert_eq!(seq, before);
        assert_eq!(mpeg2_boundary(&[&p[..], &[0, 0, 1, 0xb7]].concat(), true, &mut seq), None);
    }
}
