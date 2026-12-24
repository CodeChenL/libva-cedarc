use super::*;

#[cfg(feature = "hevc")]
#[test]
fn hevc_reorder_depth_two_checks_poc_before_commit() {
    let empty = HevcReorder::default();
    assert!(empty.next(7, 4, 4, false).is_none());
    let idr = empty.next(7, 0, 4, true).unwrap();
    let mut order = idr;
    for poc in [4, 2, 1, 3, 8, 6, 5, 7] {
        order = order.next(7, poc, 4, false).unwrap();
    }
    assert_eq!(order.pending, [7, 8]);
    assert_eq!(order.output_floor, 6);
    assert!(order.next(7, 7, 4, false).is_none());
    assert!(order.next(7, 6, 4, false).is_none());
    let mut over = idr;
    for poc in [4, 5, 6] {
        over = over.next(7, poc, 4, false).unwrap();
    }
    assert!(over.next(7, 1, 4, false).is_none());
    assert!(over.next(7, 7, 4, false).is_some());
    assert_eq!(over.next(7, 0, 4, true), Some(idr));
    assert!(over.next(8, 4, 4, false).is_none());
    assert!(over.next(8, 0, 4, true).unwrap().next(8, 4, 4, false).is_some());
}

#[cfg(feature = "hevc")]
#[test]
fn hevc_reorder_epoch_checks_poc_lsb_range() {
    let idr = HevcReorder::default().next(7, 0, 4, true).unwrap();
    assert!(idr.next(7, 127, 4, false).is_some());
    for poc in [-1, 128, 256 + 4] {
        assert!(idr.next(7, poc, 4, false).is_none());
    }
    assert!(idr.next(7, 4, 5, false).is_none());
    assert!(idr.next(7, 0, 13, true).is_none());
    assert!(idr.next(7, 0, 5, true).unwrap().next(7, 128, 5, false).is_some());
}

#[test]
fn end_releases_only_encoder_transient_target_bindings() {
    unsafe {
        let mut s: Surface = std::mem::zeroed();
        s.bound = true;
        s.context_bound = true;
        publish_end_result(&mut s, 0, true);
        assert_eq!(s.result, 0);
        assert!(s.bound);
        assert!(s.context_bound);
        s.context_bound = false;
        publish_end_result(&mut s, 0, false);
        assert!(s.bound);
        publish_end_result(&mut s, 0, true);
        assert!(!s.bound);
        publish_end_result(&mut s, DECODE, true);
        assert_eq!(s.result, DECODE);
    }
}

#[test]
fn vpp_end_refuses_surfaces_owned_by_async_copy() {
    unsafe {
        let f = Fixture::new();
        let d = f.0;
        let slots = (&raw mut (*d).surfaces).cast::<Surface>();
        (*slots).id = 1;
        (*slots).constructing = true;
        (*slots.add(1)).id = 2;
        (*slots.add(1)).async_copying = true;
        let vpp = &raw mut (*d).vpp_contexts[0];
        (*vpp).id = 9;
        (*vpp).submission.target = slots;
        (*vpp).submission.source = 2;

        assert_eq!(end_vpp(d, vpp), BUSY);
        assert_eq!((*slots).result, BUSY);
        assert!(!(*slots).constructing);
        assert!((*vpp).submission.target.is_null());
        assert_eq!((*vpp).submission.source, 0);
    }
}

#[test]
fn vpp_surface_conflict_is_limited_to_the_active_source_and_target() {
    unsafe {
        let f = Fixture::new();
        let d = f.0;
        let slots = (&raw mut (*d).surfaces).cast::<Surface>();
        (*slots).id = 1;
        (*slots.add(1)).id = 2;
        (*slots.add(2)).id = 3;
        let first = &raw mut (*d).vpp_contexts[0];
        (*first).submission.target = slots;
        (*first).submission.source = 2;
        assert!(vpp_owns_surface(d, slots));
        assert!(vpp_owns_surface(d, slots.add(1)));
        assert!(!vpp_owns_surface(d, slots.add(2)));

        (*first).submission.target = null_mut();
        assert!(!vpp_owns_surface(d, slots.add(1)));

        let second = &raw mut (*d).vpp_contexts[1];
        (*second).submission.target = slots.add(2);
        (*second).submission.source = 1;
        assert!(vpp_owns_surface(d, slots));
        assert!(vpp_owns_surface(d, slots.add(2)));
    }
}

#[test]
fn vpp_reads_only_the_completed_uhd_crop() {
    unsafe {
        let f = Fixture::new();
        let d = f.0;
        let source = &raw mut (*d).surfaces[0];
        let target = &raw mut (*d).surfaces[1];
        (*source).id = 1;
        (*target).id = 2;
        ((*source).width, (*source).height) = crate::va_caps::HEVC_POOL_MAX;
        ((*target).width, (*target).height) = crate::va_caps::HEVC_MAX;
        (*source).hevc_main10_target = true;
        (*source).backing.fd = -1;
        assert_eq!(check_copy_source(source), Err(DECODE));
        (*source).token = 1;
        assert_eq!(check_copy_source(source), Ok(()));
        let vpp = &raw mut (*d).vpp_contexts[0];
        (*vpp).submission.target = target;
        let mut pipeline: VAProcPipelineParameterBuffer = std::mem::zeroed();
        pipeline.surface = 1;
        let op = validate_vpp_pipeline(d, vpp, &pipeline).unwrap();
        assert_eq!(op.source_region.height, 2160);
        assert!(is_identity(&op, &*source, &*target));
        let mut padding = VARectangle { x: 0, y: 2160, width: 3840, height: 16 };
        pipeline.surface_region = &mut padding;
        assert_eq!(validate_vpp_pipeline(d, vpp, &pipeline).err(), Some(RESOLUTION));
    }
}

#[test]
fn vpp_regions_are_even_and_bounded() {
    unsafe {
        let full = vpp_region(null(), 640, 360).unwrap();
        assert_eq!(
            full,
            g2d::Rect {
                x: 0,
                y: 0,
                width: 640,
                height: 360,
            }
        );
        let crop = VARectangle {
            x: 2,
            y: 4,
            width: 320,
            height: 352,
        };
        assert_eq!(
            vpp_region(&crop, 640, 360).unwrap(),
            g2d::Rect {
                x: 2,
                y: 4,
                width: 320,
                height: 352,
            }
        );
        for invalid in [
            VARectangle {
                x: 1,
                y: 0,
                width: 320,
                height: 352,
            },
            VARectangle {
                x: 0,
                y: 0,
                width: 319,
                height: 352,
            },
            VARectangle {
                x: 0,
                y: 0,
                width: 642,
                height: 352,
            },
        ] {
            assert_eq!(
                vpp_region(&invalid, 640, 360).unwrap_err(),
                RESOLUTION
            );
        }
    }
}

#[test]
fn vpp_scaling_flags_map_to_the_single_g2d_scaler() {
    for supported in [
        0,
        VPP_SCALING_FAST,
        VPP_SCALING_HQ,
        VPP_SCALING_NL_ANAMORPHIC,
        VPP_INTERPOLATION_NEAREST,
        VPP_SCALING_FAST | VPP_INTERPOLATION_NEAREST,
        VPP_SCALING_HQ | VPP_INTERPOLATION_BILINEAR,
        VPP_SCALING_NL_ANAMORPHIC | VPP_INTERPOLATION_ADVANCED,
    ] {
        assert!(vpp_filter_flags_supported(supported));
    }
    for unsupported in [
        VPP_SCALING_MASK,
        VPP_SCALING_HQ | 0x400,
        VPP_SCALING_FAST | 1,
        VPP_INTERPOLATION_MASK,
        VPP_SCALING_FAST | VPP_INTERPOLATION_BILINEAR | 0x400,
    ] {
        assert!(!vpp_filter_flags_supported(unsupported));
    }
}

#[test]
fn vpp_partial_output_requires_transparent_background() {
    let partial = g2d::Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    assert!(vpp_output_background_supported(partial, 1920, 1080, 0xff00_0000));
    assert!(vpp_output_background_supported(partial, 1920, 1088, 0));
    assert!(!vpp_output_background_supported(partial, 1920, 1088, 0xff00_0000));
    assert!(!vpp_output_background_supported(partial, 1936, 1088, 0));
    assert!(!vpp_output_background_supported(
        g2d::Rect { x: 2, ..partial },
        1920,
        1088,
        0
    ));
}

#[test]
fn vpp_pipeline_is_owned_by_its_context_and_rejects_partial_identity() {
    unsafe {
        let f = Fixture::new();
        let d = f.0;
        let source = (&raw mut (*d).surfaces).cast::<Surface>();
        let target = source.add(1);
        for (s, id) in [(source, 1), (target, 2)] {
            ((*s).id, (*s).width, (*s).height) = (id, 64, 64);
        }
        let first = &raw mut (*d).vpp_contexts[0];
        let second = &raw mut (*d).vpp_contexts[1];
        (*first).id = 3;
        (*second).id = 4;
        (*d).last_id = 4;
        let mut ctx: VADriverContext = std::mem::zeroed();
        ctx.pDriverData = d.cast();
        let mut params: VAProcPipelineParameterBuffer = std::mem::zeroed();
        params.surface = 1;
        let mut buf = 0;
        assert_eq!(
            objects::create_buffer(
                &mut ctx, 3, VAProcPipelineParameterBufferType,
                size_of::<VAProcPipelineParameterBuffer>() as u32, 1,
                (&raw mut params).cast(), &mut buf,
            ),
            0
        );
        assert_eq!(begin_picture(&mut ctx, 4, 2), 0);
        assert_eq!(render_picture(&mut ctx, 4, &mut buf, 1), BUFFER);
        assert!(!(*target).constructing);
        assert_eq!(begin_picture(&mut ctx, 3, 2), 0);
        assert_eq!(render_picture(&mut ctx, 3, &mut buf, 1), 0);
        assert!(is_identity(&(*first).submission, &*source, &*target));
        (*first).submission.output_region.height = 32;
        assert!(!is_identity(&(*first).submission, &*source, &*target));
        clear_vpp_submission(first);
        assert_eq!(objects::destroy_buffer(&mut ctx, buf), 0);
    }
}

struct Fixture(*mut Driver);
impl Fixture {
    fn new() -> Self {
        let d = unsafe { calloc(1, size_of::<Driver>()) }.cast::<Driver>();
        assert!(!d.is_null());
        Self(d)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe {
            cc_va_enc_destroy((*self.0).enc);
            free(self.0.cast());
        }
    }
}

#[cfg(feature = "hevc")]
#[test]
fn hevc_a1_slice_borrow_gate_and_ownership() {
    use crate::va_abi::_VAPictureParameterBufferHEVC__bindgen_ty_1__bindgen_ty_1 as Pic;

    crate::cedar_decoder::with_test_hevc_length4(|decoder| unsafe {
        let f = Fixture::new();
        let d = f.0;
        ((*d).context, (*d).profile, (*d).width, (*d).height) =
            (1, VAProfileHEVCMain10, 3840, 2160);
        (*d).decoder = decoder.cast();
        let mut ctx: VADriverContext = std::mem::zeroed();
        ctx.pDriverData = d.cast();
        let ctx = &raw mut ctx;
        let s = &raw mut (*d).sub;
        let target = (&raw mut (*d).surfaces).cast::<Surface>();
        let start = || {
            let _guard = lock();
            (*s).target = target;
            (*target).constructing = true;
        };
        let clear = || {
            let _guard = lock();
            clear_submission(s);
        };
        let create = |ty, size, count, data| {
            let mut id = 0;
            assert_eq!(
                objects::create_buffer(ctx, 1, ty, size as u32, count, data, &mut id),
                0
            );
            id
        };
        let render = |ids: &mut [VABufferID]| {
            assert_eq!(render_picture(ctx, 1, ids.as_mut_ptr(), ids.len() as i32), 0);
        };

        let mut pic: VAPictureParameterBufferHEVC = std::mem::zeroed();
        (pic.pic_width_in_luma_samples, pic.pic_height_in_luma_samples) = (3840, 2160);
        (pic.bit_depth_luma_minus8, pic.bit_depth_chroma_minus8) = (2, 2);
        pic.sps_max_dec_pic_buffering_minus1 = 4;
        Pic::set_entropy_coding_sync_enabled_flag_raw(&raw mut pic.pic_fields.bits, 1);
        let pic_id = create(
            VAPictureParameterBufferType,
            size_of::<VAPictureParameterBufferHEVC>(),
            1,
            (&raw mut pic).cast(),
        );
        Pic::set_NoPicReorderingFlag_raw(&raw mut pic.pic_fields.bits, 1);
        let no_reorder = create(
            VAPictureParameterBufferType,
            size_of::<VAPictureParameterBufferHEVC>(),
            1,
            (&raw mut pic).cast(),
        );

        let mut slices: [VASliceParameterBufferHEVC; 2] = std::mem::zeroed();
        slices[0].slice_data_size = 4;
        slices[0].slice_data_flag = VA_SLICE_DATA_FLAG_ALL;
        let slice_params = slices.as_mut_ptr().cast();
        let param = |count| {
            create(
                VASliceParameterBufferType,
                size_of::<VASliceParameterBufferHEVC>(),
                count,
                slice_params,
            )
        };
        let single = param(1);
        let multiple = param(2);
        let mut input = [1u8, 2, 3, 4];
        let data = create(VASliceDataBufferType, input.len(), 1, input.as_mut_ptr().cast());
        let b = find_buffer(d, data);
        let original = (*b).data.cast::<u8>();
        let first = group(s, 0);
        let second = group(s, 1);
        let bytes = |g: *mut DataGroup| core::slice::from_raw_parts((*g).data, (*g).size);

        for (mut ids, length4) in [
            ([pic_id, data, single], true), // Slice parameters arrive later.
            ([single, data, pic_id], true), // Picture parameters arrive later.
            ([pic_id, multiple, data], true),
            ([no_reorder, single, data], true),
            ([pic_id, single, data], false),
        ] {
            (*d).decoder = if length4 { decoder.cast() } else { null_mut() };
            start();
            render(&mut ids);
            assert_ne!((*first).data, original, "{ids:?}, length4={length4}");
            assert!((*first).owner.is_null() && (*b).pin.is_null());
            assert_eq!(bytes(first), input);
            clear();
        }
        (*d).decoder = decoder.cast();

        start();
        render(&mut [pic_id, single, data, data]);
        assert_eq!(((*first).data, (*first).owner, (*b).pin), (original, b, first));
        assert_ne!((*second).data, original);
        assert!((*second).owner.is_null());
        let mut mapped = null_mut();
        assert_eq!(objects::map_buffer(ctx, data, &mut mapped), 0);
        assert_ne!(mapped.cast::<u8>(), original);
        assert!((*first).owner.is_null() && (*b).pin.is_null());
        mapped.cast::<u8>().write(9);
        assert_eq!(objects::unmap_buffer(ctx, data), 0);
        assert_eq!(bytes(first), input);
        assert_eq!(bytes(second), input);
        clear();
        assert_eq!((*b).data, mapped);

        start();
        render(&mut [pic_id, single, data]);
        assert_eq!(((*first).owner, (*b).pin), (b, first));
        assert_eq!(objects::destroy_buffer(ctx, data), 0);
        assert!(find_buffer(d, data).is_null() && (*first).owner.is_null());
        assert_eq!(bytes(first), &[9, 2, 3, 4]);
        clear();
        assert!((*first).data.is_null() && !(*target).constructing);
        for id in [pic_id, no_reorder, single, multiple] {
            assert_eq!(objects::destroy_buffer(ctx, id), 0);
        }
        assert_eq!(((*s).ndata, (*d).buffer_bytes), (0, 0));
    });
}

unsafe fn h264_upload_1080p(d: *mut Driver) -> *mut Surface {
    ((*d).profile, (*d).width, (*d).height) = (VAProfileH264High, 1920, 1088);
    let s = (&raw mut (*d).surfaces).cast::<Surface>();
    ((*s).id, (*s).width, (*s).height) = (2, 1920, 1080);
    let l = crate::surface::upload_layout(1920, 1080).unwrap();
    (*s).backing = cc_backing {
        fd: 10, // Metadata fixture only; no DMA-BUF operations.
        size: l.size,
        pitch: l.pitch,
        uv_offset: l.uv_offset,
        width: l.width,
        height: l.height,
    };
    (*s).upload_state = UploadState::CmaReady;
    s
}

#[test]
fn render_failure_releases_transient_inputs_and_allows_a_retry() {
    let f = Fixture::new();
    unsafe {
        let d = f.0;
        let input = h264_upload_1080p(d);
        (*d).context = 3;
        let mut ctx: VADriverContext = std::mem::zeroed();
        ctx.pDriverData = d.cast();
        assert_eq!(
            cc_va_enc_create(
                &raw mut (*d).enc, VAProfileH264High, VAEntrypointEncSlice,
                VA_RC_CBR, 0, 1920, 1088,
            ),
            0
        );
        let mut invalid = VA_INVALID_ID;
        for (ids, n, expected, bound) in [
            (&raw mut invalid, 1, BUFFER, false),
            (null_mut(), 1, PARAM, false),
            (null_mut(), -1, PARAM, false),
            (&raw mut invalid, 1, BUFFER, true),
        ] {
            (*input).context_bound = bound;
            assert_eq!(begin_picture(&mut ctx, 3, (*input).id), 0);
            assert_eq!(render_picture(&mut ctx, 3, ids, n), expected);
            assert!((*d).sub.target.is_null());
            assert!(!(*input).constructing);
            assert_eq!((*input).bound, bound);
            assert_eq!(objects::sync_surface(&mut ctx, (*input).id), expected);
        }
    }
}

#[test]
fn h264_1080p_begin_only_relaxes_completed_upload() {
    let _guard = lock();
    let f = Fixture::new();
    unsafe {
        let d = f.0;
        let s = h264_upload_1080p(d);
        let b = (*s).backing;
        let geometry = move || encode::input_geometry_status(d, s, None);

        (*s).imported = true;
        (*s).upload_state = UploadState::Native;
        assert!(upload_encode_input(s));
        assert_eq!(geometry(), SURFACE); // PRIME2 still requires exact geometry.
        (*s).height = 1088;
        (*s).backing.height = 1088;
        assert_eq!(geometry(), 0);
        (*s).height = 1080;
        (*s).imported = false;

        (*s).backing = b;
        for state in [UploadState::Native, UploadState::CmaNeedsWrite] {
            (*s).upload_state = state;
            assert_eq!(geometry(), SURFACE);
        }
        (*s).upload_state = UploadState::CmaReady;
        for backing in [
            cc_backing { fd: -1, ..b },
            cc_backing { height: 1088, ..b },
            cc_backing { pitch: 1952, ..b },
            cc_backing {
                uv_offset: 1920 * 1080,
                ..b
            },
            cc_backing {
                size: b.size - 1,
                ..b
            },
        ] {
            (*s).backing = backing;
            assert_eq!(geometry(), SURFACE, "{backing:?}");
        }
        (*s).backing = b;
        for profile in [
            VAProfileH264Baseline,
            VAProfileH264ConstrainedBaseline,
            VAProfileH264Main,
            VAProfileH264High,
            VAProfileHEVCMain,
        ] {
            (*d).profile = profile;
            assert_eq!(geometry(), 0);
        }
        (*s).height = 1082;
        assert_eq!(geometry(), SURFACE);
        (*s).height = 1080;
        (*d).profile = VAProfileJPEGBaseline;
        assert_eq!(geometry(), SURFACE);
        (*d).profile = VAProfileH264High;
        (*d).height = 1086;
        assert_eq!(geometry(), SURFACE);
        (*d).height = 1088;
        assert_eq!(geometry(), 0);
    }
}

#[test]
fn encode_uhd_accepts_completed_upload_and_imported_input() {
    use crate::encode_config::{ENC_UHD, ENC_UHD_PITCH, ENC_UHD_SIZE, ENC_UHD_UV_OFFSET};

    let f = Fixture::new();
    unsafe {
        let d = f.0;
        let s = (&raw mut (*d).surfaces).cast::<Surface>();
        let (w, h) = ENC_UHD;
        ((*d).width, (*d).height) = (w, h);
        ((*s).width, (*s).height) = (w, h);
        (*s).backing = cc_backing {
            fd: 10, // Metadata fixture only; no DMA-BUF operations.
            pitch: ENC_UHD_PITCH,
            uv_offset: ENC_UHD_UV_OFFSET,
            size: ENC_UHD_SIZE,
            width: w,
            height: h,
        };
        let geometry = move || encode::input_geometry_status(d, s, None);
        let imported_geometry =
            move || encode::uhd_input_geometry_status(d, s, None, true);
        for profile in [VAProfileH264High, VAProfileJPEGBaseline] {
            (*d).profile = profile;
            (*s).upload_state = UploadState::CmaReady;
            assert_eq!(geometry(), 0);
            (*s).backing.uv_offset = w * h;
            assert_eq!(geometry(), SURFACE);
            (*s).backing.uv_offset = ENC_UHD_UV_OFFSET;
            (*s).upload_state = UploadState::CmaNeedsWrite;
            assert_eq!(geometry(), SURFACE);
            (*s).upload_state = UploadState::Native;
            (*s).imported = true;
            assert!(upload_encode_input(s));
            assert_eq!(geometry(), 0);
            assert_eq!(
                encode::uhd_input_geometry_status(d, s, None, false),
                SURFACE
            );
            assert_eq!(imported_geometry(), 0);
            let mut req: cc_va_enc_request = std::mem::zeroed();
            ((req.config.width, req.config.height, req.config.pitch) =
                (w, h, ENC_UHD_PITCH));
            ((req.input.width, req.input.height, req.input.pitch) =
                (w, h, ENC_UHD_PITCH));
            assert_eq!(
                encode::uhd_input_geometry_status(d, s, Some(&req), true),
                0
            );
            req.input.pitch -= 1;
            assert_eq!(
                encode::uhd_input_geometry_status(d, s, Some(&req), true),
                PARAM
            );
            (*s).backing.uv_offset = w * h;
            assert_eq!(imported_geometry(), SURFACE);
            (*s).backing.uv_offset = ENC_UHD_UV_OFFSET;
            (*s).upload_state = UploadState::CmaNeedsWrite;
            assert_eq!(imported_geometry(), SURFACE);
            (*s).upload_state = UploadState::Native;
            (*s).imported = false;
        }
        (*d).profile = VAProfileHEVCMain;
        (*s).upload_state = UploadState::CmaReady;
        assert_eq!(geometry(), SURFACE);
    }
}

#[test]
fn h264_1080p_end_requires_validated_visible_crop() {
    unsafe fn add<T>(enc: *mut cc_va_enc, ty: VABufferType, data: &T) {
        let data = ptr::from_ref(data).cast();
        assert_eq!(cc_va_enc_add(enc, ty, size_of::<T>() as u32, 1, data), 0);
    }

    #[repr(C)]
    struct FrameRate {
        ty: VAEncMiscParameterType,
        value: VAEncMiscParameterFrameRate,
    }

    let _guard = lock();
    let f = Fixture::new();
    unsafe {
        let d = f.0;
        let s = h264_upload_1080p(d);
        assert_eq!(
            cc_va_enc_create(
                &raw mut (*d).enc,
                VAProfileH264High,
                VAEntrypointEncSlice,
                VA_RC_CBR,
                0,
                1920,
                1088,
            ),
            0
        );

        use _VAEncPictureParameterBufferH264__bindgen_ty_1__bindgen_ty_1 as Pic;
        use _VAEncSequenceParameterBufferH264__bindgen_ty_1__bindgen_ty_1 as Seq;
        let mut q = VAEncSequenceParameterBufferH264 {
            level_idc: 40,
            intra_period: 30,
            intra_idr_period: 30,
            ip_period: 1,
            bits_per_second: 1_000_000,
            picture_width_in_mbs: 120,
            picture_height_in_mbs: 68,
            ..std::mem::zeroed()
        };
        Seq::set_chroma_format_idc_raw(&raw mut q.seq_fields.bits, 1);
        Seq::set_frame_mbs_only_flag_raw(&raw mut q.seq_fields.bits, 1);
        let unused = VAPictureH264 {
            picture_id: VA_INVALID_SURFACE,
            flags: VA_PICTURE_H264_INVALID,
            ..std::mem::zeroed()
        };
        let mut pic = VAEncPictureParameterBufferH264 {
            CurrPic: VAPictureH264 {
                picture_id: 3,
                ..std::mem::zeroed()
            },
            ReferenceFrames: [unused; 16],
            coded_buf: 4,
            pic_init_qp: 26,
            ..std::mem::zeroed()
        };
        let bits = &raw mut pic.pic_fields.bits;
        Pic::set_idr_pic_flag_raw(bits, 1);
        Pic::set_reference_pic_flag_raw(bits, 1);
        Pic::set_entropy_coding_mode_flag_raw(bits, 1);
        Pic::set_transform_8x8_mode_flag_raw(bits, 1);
        let slice = VAEncSliceParameterBufferH264 {
            num_macroblocks: 120 * 68,
            macroblock_info: VA_INVALID_ID,
            slice_type: 2,
            RefPicList0: [unused; 32],
            RefPicList1: [unused; 32],
            ..std::mem::zeroed()
        };
        let fps = FrameRate {
            ty: VAEncMiscParameterTypeFrameRate,
            value: VAEncMiscParameterFrameRate {
                framerate: 30,
                ..std::mem::zeroed()
            },
        };

        // Use the real frontend validation, without linking vendor calls.
        for (crop, right, bottom, input_height, expected) in [
            (0, 0, 4, 1080, PARAM), // Offsets without the crop flag do not count.
            (1, 0, 3, 1080, PARAM),
            (1, 2, 4, 1080, PARAM),
            (1, 0, 4, 1080, 0),
            (0, 0, 0, 1088, 0), // Exact inputs do not need a crop.
        ] {
            q.frame_cropping_flag = crop;
            q.frame_crop_right_offset = right;
            q.frame_crop_bottom_offset = bottom;
            (*s).height = input_height;
            (*s).backing.height = input_height;
            let enc = (*d).enc;
            assert_eq!(cc_va_enc_begin(enc, (*s).id), 0);
            add(enc, VAEncSequenceParameterBufferType, &q);
            add(enc, VAEncPictureParameterBufferType, &pic);
            add(enc, VAEncSliceParameterBufferType, &slice);
            add(enc, VAEncMiscParameterBufferType, &fps);
            let mut req = MaybeUninit::uninit();
            assert_eq!(
                cc_va_enc_finish(enc, (*s).backing.pitch, req.as_mut_ptr()),
                0
            );
            let req = req.assume_init();
            assert_eq!(
                encode::input_geometry_status(d, s, Some(&req)),
                expected,
                "crop {crop}/{right}/{bottom}, input {input_height}"
            );
            cc_va_enc_commit(enc, false);
        }
    }
}

#[test]
fn h264_spans() {
    let _guard = lock();
    let f = Fixture::new();
    unsafe {
        let d = f.0;
        let s = &raw mut (*d).sub;
        let t = (&raw mut (*d).surfaces).cast::<Surface>();
        (*d).profile = VAProfileH264Baseline;
        (*s).target = t;
        (*t).id = 1;
        (*t).width = 32;
        (*t).height = 16;
        let pic = (*s).pic.h264.as_mut_ptr();
        (*pic).CurrPic.picture_id = 1;
        (*pic).picture_width_in_mbs_minus1 = 1;
        _VAPictureParameterBufferH264__bindgen_ty_1__bindgen_ty_1::set_frame_mbs_only_flag_raw(
            &raw mut (*pic).seq_fields.bits,
            1,
        );
        assert!(!prepare_slices(d, s, CC_CODEC_H264));
        (*s).have_pic = true;
        (*s).nslices = 3;
        (*s).nparams = 2;
        (*s).ndata = 1;
        assert!(!prepare_slices(d, s, CC_CODEC_H264));
        (*s).ndata = 2;
        let params = (&raw mut (*s).params).cast::<ParamGroup>();
        params.write(ParamGroup { first: 0, count: 2 });
        params.add(1).write(ParamGroup { first: 2, count: 1 });
        let mut a = [0_u8; 8];
        let mut b = [0_u8; 12];
        *group(s, 0) = DataGroup {
            data: a.as_mut_ptr(),
            size: a.len(),
            owner: null_mut(),
        };
        *group(s, 1) = DataGroup {
            data: b.as_mut_ptr(),
            size: b.len(),
            owner: null_mut(),
        };
        let slices = slice_ptr!(s, h264, cc_slice);
        for i in 0..3 {
            let sl = slices.add(i);
            (*sl).param.slice_data_offset = i as u32 * 2;
            (*sl).param.slice_data_size = 8;
            (*sl).param.slice_data_flag = VA_SLICE_DATA_FLAG_ALL;
        }
        assert!(!prepare_slices(d, s, CC_CODEC_H264));
        assert_eq!((*slices).data, a.as_ptr());
        assert!((*slices.add(1)).data.is_null());
        (*slices.add(1)).param.slice_data_size = 6;
        assert!(prepare_slices(d, s, CC_CODEC_H264));
        assert_eq!(
            ((*slices.add(1)).data, (*slices.add(1)).size),
            (a.as_ptr().add(2), 6)
        );
        assert_eq!(
            ((*slices.add(2)).data, (*slices.add(2)).size),
            (b.as_ptr().add(4), 8)
        );
        let last = slices.add(2);
        (*last).param.slice_data_offset = b.len() as u32;
        assert!(!prepare_slices(d, s, CC_CODEC_H264));
        (*last).param.slice_data_offset = 0;
        (*last).param.slice_data_size = 0;
        assert!(!prepare_slices(d, s, CC_CODEC_H264));
        (*last).param.slice_data_size = 5;
        (*last).param.slice_data_flag = 1; // partial-slice BEGIN
        assert!(!prepare_slices(d, s, CC_CODEC_H264));
    }
}

#[test]
fn vpx_reference_and_commit_contract() {
    let _guard = lock();
    let f = Fixture::new();
    unsafe {
        let d = f.0;
        let s = &raw mut (*d).sub;
        let t = (&raw mut (*d).surfaces).cast::<Surface>();
        (*s).target = t;
        (*d).width = 16;
        (*d).height = 16;
        (*d).vp8_generation = 33;
        (*d).vp9_generation = 33;
        ((*d).vp8_last, (*d).vp8_golden, (*d).vp8_alt) = (2, 3, 4);
        for i in 0..4 {
            let r = t.add(i);
            (*r).id = i as u32 + 1;
            (*r).token = 55;
            (*r).bound = true;
            (*r).vp8_generation = 33;
            (*r).vp9_generation = 33;
            (*r).backing.fd = 10;
        }
        (*s).have_pic = true;
        (*s).have_iq = true;
        (*s).have_vp8_prob = true;
        (*s).nslices = 1;
        (*s).nparams = 1;
        (*s).ndata = 1;
        assert!(vpx_layout(d, 16, 16, true, true));
        (*s).have_vp8_prob = false;
        assert!(!vpx_layout(d, 16, 16, true, true));
        (*s).have_vp8_prob = true;

        // Exercise the frontend with metadata after bitstream normalization.
        // No decoder is called or stubbed to report success.
        let mut frame: cc_vpx_frame = std::mem::zeroed();
        let mut p: VAPictureParameterBufferVP8 = std::mem::zeroed();
        (p.last_ref_frame, p.golden_ref_frame, p.alt_ref_frame) = (2, 3, 4);
        assert!(vp8_refs(d, &p, &frame));
        (*t.add(2)).vp8_generation = 32;
        assert!(!vp8_refs(d, &p, &frame));
        (*t.add(2)).vp8_generation = 33;
        (*t.add(2)).backing.fd = -1;
        assert!(!vp8_refs(d, &p, &frame));
        (*t.add(2)).backing.fd = 10;
        p.alt_ref_frame = 3;
        assert!(!vp8_refs(d, &p, &frame));
        frame.key_frame = 1;
        assert!(vp8_refs(d, &p, &frame));
        frame.vp8_refs = cc_vp8_ref_update {
            refresh_last: 1,
            refresh_golden: 1,
            refresh_alt: 1,
            copy_to_golden: 0,
            copy_to_alt: 0,
        };
        commit_vp8(d, &frame, t);
        assert_eq!(((*d).vp8_last, (*d).vp8_golden, (*d).vp8_alt), (1, 1, 1));
        assert_eq!(((*d).vp8_generation, (*t).vp8_generation), (55, 55));
        ((*d).vp8_last, (*d).vp8_golden, (*d).vp8_alt) = (2, 3, 4);
        frame.key_frame = 0;
        frame.vp8_refs = cc_vp8_ref_update {
            refresh_last: 1,
            refresh_golden: 0,
            refresh_alt: 0,
            copy_to_golden: 2,
            copy_to_alt: 1,
        };
        commit_vp8(d, &frame, t);
        // The current validator applies ALT <- old LAST, then GOLDEN <-
        // copied ALT, then refreshes LAST to the target.
        assert_eq!(((*d).vp8_last, (*d).vp8_golden, (*d).vp8_alt), (1, 2, 2));
        assert_eq!((*d).vp8_generation, 55);

        // Original C regression: refreshing ALT happens after GOLDEN copies it.
        ((*d).vp8_last, (*d).vp8_golden, (*d).vp8_alt) = (2, 3, 4);
        frame.vp8_refs.refresh_alt = 1;
        commit_vp8(d, &frame, t);
        assert_eq!(((*d).vp8_last, (*d).vp8_golden, (*d).vp8_alt), (1, 2, 1));
        assert_eq!((*d).vp8_generation, 55);

        let mut p: VADecPictureParameterBufferVP9 = std::mem::zeroed();
        p.reference_frames = [VA_INVALID_SURFACE; 8];
        p.reference_frames[0] = 2;
        (*t.add(1)).backing.fd = -1;
        assert!(vp9_refs(d, &p, &frame));
        (*t.add(1)).bound = false;
        assert!(!vp9_refs(d, &p, &frame));
        (*t.add(1)).bound = true;
        (*t.add(1)).result = DECODE;
        assert!(!vp9_refs(d, &p, &frame));
        (*t.add(1)).result = 0;
        (*t.add(1)).vp9_generation -= 1;
        assert!(!vp9_refs(d, &p, &frame));
        p.reference_frames[0] = 1;
        assert!(!vp9_refs(d, &p, &frame));
        p.reference_frames[0] = 999;
        assert!(!vp9_refs(d, &p, &frame));
        (*d).vp9_generation = 0;
        frame.key_frame = 1;
        assert!(vp9_refs(d, &p, &frame));
        frame.prefix_size = 1;
        assert!(!vp9_refs(d, &p, &frame));
        (*s).ndata = 0;
        assert!(!vpx_layout(d, 16, 16, true, false));
    }
}

#[test]
fn vpx_bad_spans_are_rejected_by_real_adapters() {
    let _guard = lock();
    let f = Fixture::new();
    unsafe {
        let d = f.0;
        let s = &raw mut (*d).sub;
        let mut bytes = [0_u8; 8];
        *group(s, 0) = DataGroup {
            data: bytes.as_mut_ptr(),
            size: 8,
            owner: null_mut(),
        };
        (*s).have_pic = true;
        (*s).have_iq = true;
        (*s).have_vp8_prob = true;
        (*s).nslices = 1;
        (*s).nparams = 1;
        (*s).ndata = 1;
        (*d).width = 16;
        (*d).height = 16;
        let p = (*s).pic.vp8.as_mut_ptr();
        (*p).frame_width = 16;
        (*p).frame_height = 16;
        (*p).out_of_loop_frame = VA_INVALID_SURFACE;
        let sp = (*s).slices.vp8.as_mut_ptr();
        (*sp).slice_data_offset = 3;
        (*sp).slice_data_size = 6;
        let mut frame = MaybeUninit::<cc_vpx_frame>::uninit();
        assert!(!prepare_vpx(d, frame.as_mut_ptr(), true));

        (*d).profile = VAProfileVP9Profile0;
        let p = (*s).pic.vp9.as_mut_ptr();
        p.write(std::mem::zeroed());
        (*p).frame_width = 16;
        (*p).frame_height = 16;
        (*p).bit_depth = 8;
        let bits = &raw mut (*p).pic_fields.bits;
        _VADecPictureParameterBufferVP9__bindgen_ty_1__bindgen_ty_1::set_subsampling_x_raw(bits, 1);
        _VADecPictureParameterBufferVP9__bindgen_ty_1__bindgen_ty_1::set_subsampling_y_raw(bits, 1);
        let sp = (*s).slices.vp9.as_mut_ptr();
        sp.write(std::mem::zeroed());
        (*sp).slice_data_offset = 2;
        (*sp).slice_data_size = 7;
        assert!(vpx_layout(d, 16, 16, true, false));
        assert!(!prepare_vpx(d, frame.as_mut_ptr(), false));
    }
}

unsafe fn vpx_keyframe_input(
    d: *mut Driver,
    profile: VAProfile,
    bytes: &mut [u8],
) -> *mut Submission {
    let s = &raw mut (*d).sub;
    (*d).profile = profile;
    (*d).width = 16;
    (*d).height = 16;
    (*s).target = (&raw mut (*d).surfaces).cast::<Surface>();
    (*(*s).target).id = 1;
    (*s).have_pic = true;
    (*s).nslices = 1;
    (*s).nparams = 1;
    (*s).ndata = 1;
    *group(s, 0) = DataGroup {
        data: bytes.as_mut_ptr(),
        size: bytes.len(),
        owner: null_mut(),
    };
    s
}

#[test]
fn prepare_vp8_keyframe_borrows_stripped_payload() {
    let _guard = lock();
    let f = Fixture::new();
    // libvpx 16x16 black YUV420 keyframe. The ten-byte tag is outside
    // the VA slice; the adapter must synthesize it, not include it in data.
    let mut bytes = [
        0x10, 0x02, 0x00, 0x9d, 0x01, 0x2a, 0x10, 0x00, 0x10, 0x00, 0x00, 0x47, 0x08, 0x85, 0x85,
        0x88, 0x99, 0x84, 0x88, 0x02, 0x02, 0x00, 0x0c, 0x0d, 0x60, 0x00, 0xfe, 0xff, 0xab, 0x50,
        0x80,
    ];
    unsafe {
        let s = vpx_keyframe_input(f.0, VAProfileVP8Version0_3, &mut bytes);
        (*s).have_iq = true;
        (*s).have_vp8_prob = true;
        let p = (*s).pic.vp8.as_mut_ptr();
        p.write(VAPictureParameterBufferVP8 {
            frame_width: 16,
            frame_height: 16,
            last_ref_frame: VA_INVALID_SURFACE,
            golden_ref_frame: VA_INVALID_SURFACE,
            alt_ref_frame: VA_INVALID_SURFACE,
            out_of_loop_frame: VA_INVALID_SURFACE,
            loop_filter_level: [1; 4],
            loop_filter_deltas_ref_frame: [2, 0, -2, -2],
            loop_filter_deltas_mode: [4, -12, 2, 4],
            ..std::mem::zeroed()
        });
        use _VAPictureParameterBufferVP8__bindgen_ty_1__bindgen_ty_1 as Flags;
        let bits = &raw mut (*p).pic_fields.bits;
        Flags::set_loop_filter_adj_enable_raw(bits, 1);
        Flags::set_mode_ref_lf_delta_update_raw(bits, 1);
        (*p).bool_coder_ctx.range = 128;
        (*s).slices
            .vp8
            .as_mut_ptr()
            .write(VASliceParameterBufferVP8 {
                slice_data_offset: 10,
                slice_data_size: 21,
                slice_data_flag: VA_SLICE_DATA_FLAG_ALL,
                // 11 bytes through the tested control prefix, 5 more in the
                // control partition, then one five-byte token partition.
                macroblock_offset: 88,
                num_of_partitions: 2,
                partition_size: [5, 5, 0, 0, 0, 0, 0, 0, 0],
                ..std::mem::zeroed()
            });
        let mut frame = MaybeUninit::<cc_vpx_frame>::uninit();
        assert!(prepare_vpx(f.0, frame.as_mut_ptr(), true));
        let frame = frame.assume_init();
        assert_eq!((frame.data, frame.size), (bytes.as_ptr().add(10), 21));
        assert_eq!(
            (frame.key_frame, frame.show_frame, frame.prefix_size),
            (1, 1, 10)
        );
        assert_eq!(frame.prefix, bytes[..10]);
    }
}

#[test]
fn prepare_vp9_keyframe_borrows_complete_frame() {
    let _guard = lock();
    let f = Fixture::new();
    // libvpx-vp9 16x16 black YUV420 keyframe, bracketed by non-slice bytes.
    let mut bytes = [
        0xa5, 0x5a, 0x82, 0x49, 0x83, 0x42, 0x00, 0x00, 0xf0, 0x00, 0xf6, 0x00, 0x38, 0x24, 0x1c,
        0x18, 0x4a, 0x00, 0x00, 0x30, 0x60, 0x00, 0x00, 0x10, 0xbf, 0xff, 0xfd, 0x48, 0x8c, 0x00,
        0xa5,
    ];
    unsafe {
        let s = vpx_keyframe_input(f.0, VAProfileVP9Profile0, &mut bytes);
        let p = (*s).pic.vp9.as_mut_ptr();
        p.write(VADecPictureParameterBufferVP9 {
            frame_width: 16,
            frame_height: 16,
            reference_frames: [VA_INVALID_SURFACE; 8],
            bit_depth: 8,
            frame_header_length_in_bytes: 18,
            first_partition_size: 3,
            ..std::mem::zeroed()
        });
        use _VADecPictureParameterBufferVP9__bindgen_ty_1__bindgen_ty_1 as Flags;
        let bits = &raw mut (*p).pic_fields.bits;
        Flags::set_subsampling_x_raw(bits, 1);
        Flags::set_subsampling_y_raw(bits, 1);
        Flags::set_show_frame_raw(bits, 1);
        Flags::set_frame_parallel_decoding_mode_raw(bits, 1);
        Flags::set_refresh_frame_context_raw(bits, 1);
        (*s).slices
            .vp9
            .as_mut_ptr()
            .write(VASliceParameterBufferVP9 {
                slice_data_offset: 2,
                slice_data_size: 28,
                slice_data_flag: VA_SLICE_DATA_FLAG_ALL,
                ..std::mem::zeroed()
            });
        let mut frame = MaybeUninit::<cc_vpx_frame>::uninit();
        assert!(prepare_vpx(f.0, frame.as_mut_ptr(), false));
        let frame = frame.assume_init();
        assert_eq!((frame.data, frame.size), (bytes.as_ptr().add(2), 28));
        assert_eq!(
            (frame.key_frame, frame.show_frame, frame.prefix_size),
            (1, 1, 0)
        );
    }
}

#[test]
fn owned_uhd_encode_releases_lock_for_concurrent_upload_and_guards_inflight_state() {
    use crate::encode_config::{ENC_UHD, ENC_UHD_PITCH, ENC_UHD_SIZE, ENC_UHD_UV_OFFSET};
    use crate::surface::UploadAccess;
    use std::os::fd::IntoRawFd;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    unsafe fn add<T>(enc: *mut cc_va_enc, ty: VABufferType, data: &T) {
        let data = ptr::from_ref(data).cast();
        assert_eq!(cc_va_enc_add(enc, ty, size_of::<T>() as u32, 1, data), 0);
    }

    #[repr(C)]
    struct FrameRate {
        ty: VAEncMiscParameterType,
        value: VAEncMiscParameterFrameRate,
    }

    unsafe {
        let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
        assert!(!d.is_null());
        let mut ctx: Box<VADriverContext> = Box::new(std::mem::zeroed());
        ctx.pDriverData = d.cast();
        let display = (&mut *ctx as *mut VADriverContext) as usize;

        ((*d).context, (*d).profile, (*d).width, (*d).height, (*d).last_id) =
            (10, VAProfileH264High, ENC_UHD.0, ENC_UHD.1, 20);
        assert_eq!(
            cc_va_enc_create(
                &raw mut (*d).enc,
                VAProfileH264High,
                VAEntrypointEncSlice,
                VA_RC_CBR,
                0,
                ENC_UHD.0,
                ENC_UHD.1,
            ),
            0
        );
        // Dummy non-null encoder handle; test injects run_owned_uhd and clears it before teardown.
        (*d).encoder = 0x2000usize as *mut cc_encoder;

        let (fd_a, _peer_a) = UnixStream::pair().unwrap();
        let (fd_b, _peer_b) = UnixStream::pair().unwrap();
        let slots = (&raw mut (*d).surfaces).cast::<Surface>();
        let surf_a = slots.add(0);
        let surf_b = slots.add(1);
        let recon = slots.add(2);
        for (s, id, fd) in [(surf_a, 1, fd_a.into_raw_fd()), (surf_b, 2, fd_b.into_raw_fd())] {
            ((*s).id, (*s).width, (*s).height) = (id, ENC_UHD.0, ENC_UHD.1);
            (*s).backing = cc_backing {
                fd,
                width: ENC_UHD.0,
                height: ENC_UHD.1,
                pitch: ENC_UHD_PITCH,
                size: ENC_UHD_SIZE,
                uv_offset: ENC_UHD_UV_OFFSET,
            };
            (*s).upload_state = UploadState::CmaReady;
        }
        ((*recon).id, (*recon).width, (*recon).height, (*recon).backing.fd) =
            (3, ENC_UHD.0, ENC_UHD.1, -1);

        let mut coded_id = 0;
        assert_eq!(
            objects::create_buffer(
                display as VADriverContextP,
                10,
                VAEncCodedBufferType,
                4096,
                1,
                null_mut(),
                &mut coded_id,
            ),
            0
        );

        assert_eq!(begin_picture(display as VADriverContextP, 10, 1), 0);
        let coded_buf = find_buffer(d, coded_id);
        assert!(!coded_buf.is_null());

        use _VAEncPictureParameterBufferH264__bindgen_ty_1__bindgen_ty_1 as Pic;
        use _VAEncSequenceParameterBufferH264__bindgen_ty_1__bindgen_ty_1 as Seq;
        let mut q = VAEncSequenceParameterBufferH264 {
            level_idc: 51,
            intra_period: 30,
            intra_idr_period: 30,
            ip_period: 1,
            bits_per_second: 8_000_000,
            picture_width_in_mbs: (ENC_UHD.0 / 16) as u16,
            picture_height_in_mbs: (ENC_UHD.1 / 16) as u16,
            ..std::mem::zeroed()
        };
        Seq::set_chroma_format_idc_raw(&raw mut q.seq_fields.bits, 1);
        Seq::set_frame_mbs_only_flag_raw(&raw mut q.seq_fields.bits, 1);
        let unused = VAPictureH264 {
            picture_id: VA_INVALID_SURFACE,
            flags: VA_PICTURE_H264_INVALID,
            ..std::mem::zeroed()
        };
        let mut pic = VAEncPictureParameterBufferH264 {
            CurrPic: VAPictureH264 {
                picture_id: 3,
                ..std::mem::zeroed()
            },
            ReferenceFrames: [unused; 16],
            coded_buf: coded_id,
            pic_init_qp: 26,
            ..std::mem::zeroed()
        };
        let bits = &raw mut pic.pic_fields.bits;
        Pic::set_idr_pic_flag_raw(bits, 1);
        Pic::set_reference_pic_flag_raw(bits, 1);
        Pic::set_entropy_coding_mode_flag_raw(bits, 1);
        Pic::set_transform_8x8_mode_flag_raw(bits, 1);
        let slice = VAEncSliceParameterBufferH264 {
            num_macroblocks: (ENC_UHD.0 / 16) * (ENC_UHD.1 / 16),
            macroblock_info: VA_INVALID_ID,
            slice_type: 2,
            RefPicList0: [unused; 32],
            RefPicList1: [unused; 32],
            ..std::mem::zeroed()
        };
        let fps = FrameRate {
            ty: VAEncMiscParameterTypeFrameRate,
            value: VAEncMiscParameterFrameRate {
                framerate: 30,
                ..std::mem::zeroed()
            },
        };
        add((*d).enc, VAEncSequenceParameterBufferType, &q);
        add((*d).enc, VAEncPictureParameterBufferType, &pic);
        add((*d).enc, VAEncSliceParameterBufferType, &slice);
        add((*d).enc, VAEncMiscParameterBufferType, &fps);

        let mut req = MaybeUninit::<cc_va_enc_request>::uninit();
        assert_eq!(cc_va_enc_finish((*d).enc, (*surf_a).backing.pitch, req.as_mut_ptr()), 0);
        let req = req.assume_init();
        assert_eq!(encode::input_geometry_status(d, surf_a, Some(&req)), 0);
        let timeout = Duration::from_secs(3);
        let (entered, saw_enter) = mpsc::channel();
        let (release, wait_release) = mpsc::channel();
        let (sync_surf_tx, sync_surf_rx) = mpsc::channel();
        let (sync_buf_tx, sync_buf_rx) = mpsc::channel();
        let (destroy_img_tx, destroy_img_rx) = mpsc::channel();
        let (destroy_ctx_tx, destroy_ctx_rx) = mpsc::channel();

        let surf_a_ptr = surf_a as usize;
        let recon_ptr = recon as usize;
        let coded_ptr = coded_buf as usize;
        let d_ptr = d as usize;
        thread::scope(|scope| {
            let enc_thread = scope.spawn(move || {
                let mut guard = Some(lock());
                let st = encode::submit_prepared_with(
                    d_ptr as *mut Driver,
                    recon_ptr as *mut Surface,
                    coded_ptr as *mut Buffer,
                    (),
                    &mut guard,
                    true,
                    |encoder, (), _pkt| {
                        assert_eq!(encoder as usize, 0x2000);
                        entered.send(()).unwrap();
                        wait_release.recv_timeout(timeout).unwrap();
                        -5 // EIO -> ENCODE without publishing bogus bytes
                    },
                );
                let d = d_ptr as *mut Driver;
                (*d).encoder = null_mut();
                cc_va_enc_commit((*d).enc, false);
                (*(surf_a_ptr as *mut Surface)).result = st;
                clear_submission(&raw mut (*d).sub);
                st
            });

            saw_enter.recv_timeout(timeout).expect("encode must reach unlocked VE2 section");

            // 1. Concurrent upload on DIFFERENT surface B must complete derive,
            // map, and detached unmap+commit without blocking behind VE2.
            let mut img: VAImage = std::mem::zeroed();
            {
                let _l = lock();
                assert_eq!(
                    upload::derive_for_test(d, 2, &mut img),
                    0,
                    "derive on surface B must not block while surface A is encoding"
                );
                let mut mapped = null_mut();
                let s_b = find_surface(d, 2);
                assert_eq!(
                    upload::map_for_test(display, d, s_b, &mut mapped, UploadAccess::Write),
                    0
                );
                assert!(!mapped.is_null());
            }
            // Destroying a still-mapped image must return BUSY immediately.
            assert_eq!(upload::destroy_image(display as VADriverContextP, img.image_id), BUSY);
            assert_eq!(
                objects::unmap_buffer_with(
                    display as VADriverContextP,
                    img.buf,
                    |_, _| 0,
                    |_, _| 0
                ),
                0
            );
            // destroy_image paces UHD pool handoff until the in-flight frame finishes.
            let img_id = img.image_id;
            let destroy_img = scope.spawn(move || {
                destroy_img_tx
                    .send(upload::destroy_image(display as VADriverContextP, img_id))
                    .unwrap();
            });
            assert_eq!(
                destroy_img_rx.recv_timeout(Duration::from_millis(20)),
                Err(mpsc::RecvTimeoutError::Timeout)
            );

            // 2. Concurrent conflicting operations on in-flight state must be rejected with BUSY.
            {
                let _l = lock();
                let mut bad_img: VAImage = std::mem::zeroed();
                assert_eq!(upload::derive_for_test(d, 1, &mut bad_img), BUSY);
                assert_eq!(upload::derive_for_test(d, 3, &mut bad_img), BUSY);
                assert_eq!(active_target(d, 10), Err(BUSY));
            }
            assert_eq!(begin_picture(display as VADriverContextP, 10, 2), BUSY);
            assert_eq!(render_picture(display as VADriverContextP, 10, &mut coded_id, 1), BUSY);
            let mut out_ptr = null_mut();
            assert_eq!(objects::map_buffer(display as VADriverContextP, coded_id, &mut out_ptr), BUSY);
            assert_eq!(objects::unmap_buffer(display as VADriverContextP, coded_id), BUSY);
            assert_eq!(objects::destroy_buffer(display as VADriverContextP, coded_id), BUSY);
            assert_eq!(objects::buffer_num_elements(display as VADriverContextP, coded_id, 1), BUSY);
            let mut s_id = 1;
            assert_eq!(objects::destroy_surfaces(display as VADriverContextP, &mut s_id, 1), BUSY);
            s_id = 3;
            assert_eq!(objects::destroy_surfaces(display as VADriverContextP, &mut s_id, 1), BUSY);
            assert_eq!(poll_object(|| objects::sync_surface2(display as VADriverContextP, 1, 0)), BUSY);
            assert_eq!(poll_object(|| objects::sync_buffer(display as VADriverContextP, coded_id, 0)), BUSY);
            assert_eq!(objects::sync_surface2(display as VADriverContextP, 1, 5_000_000), TIMEOUT);
            assert_eq!(objects::sync_buffer(display as VADriverContextP, coded_id, 5_000_000), TIMEOUT);

            // 3. Blocking sync / teardown callers wait cleanly until encode finishes.
            let sync_s = scope.spawn(move || {
                sync_surf_tx.send(objects::sync_surface(display as VADriverContextP, 1)).unwrap();
            });
            let sync_b = scope.spawn(move || {
                sync_buf_tx
                    .send(objects::sync_buffer(
                        display as VADriverContextP,
                        coded_id,
                        VA_TIMEOUT_INFINITE as u64,
                    ))
                    .unwrap();
            });
            assert_eq!(
                sync_surf_rx.recv_timeout(Duration::from_millis(20)),
                Err(mpsc::RecvTimeoutError::Timeout)
            );
            assert_eq!(
                sync_buf_rx.recv_timeout(Duration::from_millis(20)),
                Err(mpsc::RecvTimeoutError::Timeout)
            );

            release.send(()).unwrap();
            assert_eq!(enc_thread.join().unwrap(), ENCODE);
            assert_eq!(destroy_img_rx.recv_timeout(timeout).unwrap(), 0);
            destroy_img.join().unwrap();
            assert!(upload_encode_input(surf_b));
            assert_eq!(sync_surf_rx.recv_timeout(timeout).unwrap(), ENCODE);
            assert_eq!(sync_buf_rx.recv_timeout(timeout).unwrap(), 0);
            sync_s.join().unwrap();
            sync_b.join().unwrap();
            assert!(!(*recon).bound && !(*recon).constructing);

            // 4. destroy_context waits while encoder_in_flight is true, then succeeds cleanly.
            {
                let _l = lock();
                (*d).encoder_in_flight = true;
            }
            let destroy = scope.spawn(move || {
                destroy_ctx_tx.send(objects::destroy_context(display as VADriverContextP, 10)).unwrap();
            });
            assert_eq!(
                destroy_ctx_rx.recv_timeout(Duration::from_millis(20)),
                Err(mpsc::RecvTimeoutError::Timeout)
            );
            {
                let _l = lock();
                (*d).encoder_in_flight = false;
                notify_encoder_done();
            }
            assert_eq!(destroy_ctx_rx.recv_timeout(timeout).unwrap(), 0);
            destroy.join().unwrap();
        });

        assert_eq!(objects::terminate(display as VADriverContextP), 0);
        assert!(ctx.pDriverData.is_null());
    }
}
