//! Host-only: real fd/mmap/PRIME and bind/unbind, synthetic VE and SDK reset.
use super::*;
use crate::surface::{
    alloc_vp9_p2, cc_surface_drop, cc_surface_export, CcBacking, VADRMPRIMESurfaceDescriptor,
};
use core::cell::Cell;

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
    assert!((*m).maps == (*m).unmaps && !fd_live(owned) && fd_live(b.fd));

    let mut idle = [const { EMPTY }; HEVC_IDLE_MAX + 1];
    for b in &mut idle {
        assert_eq!(alloc(b, 4096), 0);
        let slot = pending(d, &backing(b));
        assert_eq!(bind_picture(pool, pool, &mut p), 0);
        completed(slot);
        picture_returned(pool, pool, &mut p);
        clear_pending(s);
        reap_slots(s);
    }
    assert_eq!((*m).maps - (*m).unmaps, HEVC_IDLE_MAX);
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
            let backings: [Backing; HEVC_IDLE_MAX + 1] = core::array::from_fn(|_| Backing {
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
                if free_error && i == HEVC_IDLE_MAX {
                    (*m).free_error_fd = Some((*slot).iommu.fd);
                }
                reap_slots(s);
            }
            assert_eq!((*s).iova_hits, 1); // No hit for another backing.
            let kept = if free_error { 0 } else { HEVC_IDLE_MAX };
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
        assert!(
            (*m).resets == 1
                && (*m).unmaps == (*m).maps
                && !fd_live(owned)
                && fd_live(b.fd)
                && p.nBufFd == vendor_fd
        );
        (*s).drop_idle = false;

        let mut distinct = [const { EMPTY }; P2_IDLE_MAX + 2];
        for va in &mut distinct {
            assert_eq!(alloc(va, 4096), 0);
            let fresh = map_target(d, &backing(va), &mut busy);
            assert!(!fresh.is_null() && !(*fresh).detached);
            (*fresh).detached = true;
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
