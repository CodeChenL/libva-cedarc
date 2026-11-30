use super::*;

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
        (*d).profile = VAProfileH264Main;
        assert_eq!(geometry(), SURFACE);
        (*d).profile = VAProfileH264High;
        (*s).height = 1082;
        assert_eq!(geometry(), SURFACE);
        (*s).height = 1080;
        (*d).height = 1086;
        assert_eq!(geometry(), SURFACE);
        (*d).height = 1088;
        assert_eq!(geometry(), 0);
    }
}

#[test]
fn encode_uhd_only_accepts_completed_upload() {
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
            assert_eq!(geometry(), SURFACE);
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
