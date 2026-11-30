use super::*;
use crate::va_objects as store;

mod encode;
pub(super) use encode::close_encoder;

unsafe fn group(s: *mut Submission, i: usize) -> *mut DataGroup {
    (&raw mut (*s).data).cast::<DataGroup>().add(i)
}

pub(super) unsafe fn clear_submission(s: *mut Submission) {
    for i in 0..(*s).ndata {
        let g = group(s, i);
        let owner = (*g).owner;
        let pin = if owner.is_null() {
            null_mut()
        } else {
            (&raw mut (*owner).pin).cast()
        };
        store::cc_rs_data_group_release((*g).data, pin);
        g.write(DataGroup {
            data: null_mut(),
            size: 0,
            owner: null_mut(),
        });
    }
    if !(*s).target.is_null() {
        (*(*s).target).constructing = false;
    }
    (*s).target = null_mut();
    (*s).have_pic = false;
    (*s).have_iq = false;
    (*s).have_huff = false;
    (*s).have_vp8_prob = false;
    (*s).nslices = 0;
    (*s).nparams = 0;
    (*s).ndata = 0;
    (*s).bytes = 0;
}

pub(super) unsafe fn invalidate_vp8(d: *mut Driver) {
    (*d).vp8_generation = 0;
    (*d).vp8_last = VA_INVALID_SURFACE;
    (*d).vp8_golden = VA_INVALID_SURFACE;
    (*d).vp8_alt = VA_INVALID_SURFACE;
}

pub(super) unsafe fn invalidate_mpeg4(d: *mut Driver) {
    (*d).mpeg4 = std::mem::zeroed();
    (*d).mpeg4_reference_token = 0;
}

unsafe fn finish_call(d: *mut Driver, id: VAContextID, status: VAStatus) -> VAStatus {
    if status != 0
        && !d.is_null()
        && (*d).context == id
        && ((*d).profile == VAProfileHEVCMain10 || (id != 0 && (*d).profile == VAProfileHEVCMain))
    {
        cc_stream_discard_hevc_ip_idle((*d).decoder);
    }
    status
}

pub(super) unsafe extern "C" fn begin_picture(
    ctx: VADriverContextP,
    id: VAContextID,
    target: VASurfaceID,
) -> VAStatus {
    let _lock = lock();
    let d = state(ctx);
    let status = begin(d, id, target);
    finish_call(d, id, status)
}

unsafe fn begin(d: *mut Driver, id: VAContextID, target: VASurfaceID) -> VAStatus {
    if d.is_null() || id == 0 || (*d).context != id {
        return CONTEXT;
    }
    if !(*d).sub.target.is_null() {
        return BUSY;
    }
    let s = find_surface(d, target);
    let decoding = (*d).enc.is_null();
    let hevc8 = decoding && (*d).profile == VAProfileHEVCMain;
    if s.is_null()
        || (*s).enc_reconstruction_owner != 0
        || ((*s).hevc_main8_target && !hevc8)
        || if decoding {
            !target_size_matches(s, (*d).width, (*d).height, codec((*d).profile))
        } else {
            encode::input_geometry_status(d, s, None) != 0
        }
    {
        return SURFACE;
    }
    if (*s).legacy_exported || upload_leased(s) {
        return BUSY;
    }
    if (*d).last_token == i64::MAX {
        return LIMIT;
    }
    let p2 = (*d).profile == VAProfileVP9Profile2;
    let hevc10 = (*d).profile == VAProfileHEVCMain10;
    if !decoding {
        if !upload_encode_input(s) {
            return MEMORY;
        }
        let st = cc_va_enc_begin((*d).enc, (*s).id);
        if st != 0 {
            return st;
        }
    } else if upload_owned(s) {
        return MEMORY;
    } else if stream_mode() {
        let backing = &raw mut (*s).backing;
        let st = if p2 || hevc10 {
            if !split10(s) {
                return MEMORY;
            }
            cc_surface_alloc_vp9_p2(backing, (*s).width, (*s).height, CC_VP9_P2_RESERVE)
        } else {
            if hevc8 && !hevc_main8_surface(s) {
                return MEMORY;
            }
            cc_surface_alloc(backing, (*s).width, (*s).height)
        };
        if st != 0 {
            return st;
        }
        let st = cc_surface_prepare_write(backing);
        if st != 0 {
            return st;
        }
    } else {
        (*s).legacy_decoded = true;
    }
    if !(*s).frame.picture.is_null() {
        cc_release((*d).decoder, &raw mut (*s).frame);
    }
    (*s).frame = std::mem::zeroed();
    (*s).bound = true;
    (*s).vp8_generation = 0;
    (*s).vp9_generation = 0;
    (*s).vp9_p2_target = p2;
    (*s).hevc_main8_target = hevc8;
    (*s).hevc_main10_target = hevc10;
    (*d).last_token += 1;
    (*s).token = (*d).last_token;
    (*s).result = 0;
    (*s).constructing = true;
    (*d).sub.target = s;
    0
}

extern "C" {
    fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32;
}

unsafe fn copy_param<T>(dst: *mut T, src: *const u8) {
    // Preserve bytes (including padding) without assuming a whole VA struct
    // initialized; validators later read only the needed fields.
    ptr::copy_nonoverlapping(src, dst.cast::<u8>(), size_of::<T>());
}

unsafe fn merge_jpeg_iq(s: *mut Submission, src: *const VAIQMatrixBufferJPEGBaseline) -> VAStatus {
    let dst = (*s).iq.jpeg.as_mut_ptr();
    if !(*s).have_iq {
        dst.write(std::mem::zeroed());
    }
    for i in 0..4 {
        if (*src).load_quantiser_table[i] == 0 {
            continue;
        }
        let from = &raw const (*src).quantiser_table[i];
        let to = &raw mut (*dst).quantiser_table[i];
        if (*dst).load_quantiser_table[i] != 0 && memcmp(to.cast(), from.cast(), 64) != 0 {
            return PARAM;
        }
        copy_param(to, from.cast());
        (*dst).load_quantiser_table[i] = 1;
    }
    (*s).have_iq = true;
    0
}

unsafe fn merge_jpeg_huff(
    s: *mut Submission,
    src: *const VAHuffmanTableBufferJPEGBaseline,
) -> VAStatus {
    let dst = (*s).huff.as_mut_ptr();
    if !(*s).have_huff {
        dst.write(std::mem::zeroed());
    }
    for i in 0..2 {
        if (*src).load_huffman_table[i] == 0 {
            continue;
        }
        let from = &raw const (*src).huffman_table[i];
        let to = &raw mut (*dst).huffman_table[i];
        if (*dst).load_huffman_table[i] != 0
            && memcmp(
                to.cast(),
                from.cast(),
                size_of::<_VAHuffmanTableBufferJPEGBaseline__bindgen_ty_1>(),
            ) != 0
        {
            return PARAM;
        }
        copy_param(to, from.cast());
        (*dst).load_huffman_table[i] = 1;
    }
    (*s).have_huff = true;
    0
}

macro_rules! slice_ptr {
    ($s:expr, $name:ident, $ty:ty) => {
        (&raw mut (*$s).slices.$name).cast::<$ty>()
    };
}

unsafe fn copy_buffer(s: *mut Submission, b: *mut Buffer, c: cc_codec_id) -> VAStatus {
    let src = (*b).data.cast::<u8>();
    let size = (*b).size as usize;
    let n = (*b).count as usize;
    match (*b).ty {
        VAPictureParameterBufferType => {
            if (*s).have_pic {
                return PARAM;
            }
            ptr::copy_nonoverlapping(src, (&raw mut (*s).pic).cast(), size);
            (*s).have_pic = true;
        }
        VAIQMatrixBufferType => {
            if c == CC_CODEC_JPEG {
                return merge_jpeg_iq(s, src.cast());
            }
            if (*s).have_iq {
                return PARAM;
            }
            if c == CC_CODEC_VP8 {
                let iq = src.cast::<VAIQMatrixBufferVP8>();
                for i in 0..4 {
                    for j in 0..6 {
                        if (*iq).quantization_index[i][j] > 127 {
                            return PARAM;
                        }
                    }
                }
            } else {
                ptr::copy_nonoverlapping(src, (&raw mut (*s).iq).cast(), size);
            }
            (*s).have_iq = true;
        }
        VAProbabilityBufferType => {
            if c != CC_CODEC_VP8 {
                return BUFFER_TYPE;
            }
            if (*s).have_vp8_prob {
                return PARAM;
            }
            (*s).have_vp8_prob = true;
        }
        VAHuffmanTableBufferType => {
            return if c == CC_CODEC_JPEG {
                merge_jpeg_huff(s, src.cast())
            } else {
                BUFFER_TYPE
            };
        }
        VASliceParameterBufferType => {
            let first = (*s).nslices;
            if n > MAX_SLICES - first {
                return LIMIT;
            }
            if (matches!(c, CC_CODEC_VP8 | CC_CODEC_VP9 | CC_CODEC_MPEG4) && first != 0)
                || (c == CC_CODEC_MPEG4 && n != 1)
            {
                return PARAM;
            }
            let params = (&raw mut (*s).params).cast::<ParamGroup>();
            params
                .add((*s).nparams)
                .write(ParamGroup { first, count: n });
            (*s).nparams += 1;
            macro_rules! many {
                ($name:ident, $ty:ty) => {{
                    let p = slice_ptr!(s, $name, $ty);
                    for i in 0..n {
                        copy_param(&raw mut (*p.add(first + i)).param, src.add(i * size));
                    }
                }};
            }
            match c {
                CC_CODEC_H264 => many!(h264, cc_slice),
                CC_CODEC_H265 => many!(hevc, cc_hevc_slice),
                CC_CODEC_JPEG => many!(jpeg, cc_jpeg_slice),
                CC_CODEC_MPEG2 => many!(mpeg2, cc_mpeg2_slice),
                CC_CODEC_MPEG4 => many!(mpeg4, cc_mpeg4_slice),
                CC_CODEC_VP8 => copy_param((*s).slices.vp8.as_mut_ptr(), src),
                CC_CODEC_VP9 => copy_param((*s).slices.vp9.as_mut_ptr(), src),
                _ => return PROFILE,
            }
            (*s).nslices += n;
        }
        VASliceDataBufferType => {
            let size = size * n;
            if (*s).ndata == MAX_SLICES || size > MAX_AU_BYTES - (*s).bytes {
                return LIMIT;
            }
            let g = group(s, (*s).ndata);
            if matches!(c, CC_CODEC_VP8 | CC_CODEC_VP9) {
                if (*s).ndata != 0 {
                    return PARAM;
                }
                let status = store::cc_rs_buffer_pin(
                    (&raw mut (*b).pin).cast(),
                    g.cast(),
                    b.cast(),
                    (&raw mut (*g).owner).cast(),
                );
                if status != 0 {
                    return status;
                }
                (*g).data = src;
                (*g).size = size;
            } else {
                if c == CC_CODEC_MPEG4 && (*s).ndata != 0 {
                    return PARAM;
                }
                let copy = malloc(size).cast::<u8>();
                if copy.is_null() {
                    return ALLOC;
                }
                ptr::copy_nonoverlapping(src, copy, size);
                g.write(DataGroup {
                    data: copy,
                    size,
                    owner: null_mut(),
                });
            }
            (*s).ndata += 1;
            (*s).bytes += size;
        }
        _ => return BUFFER_TYPE,
    }
    0
}

pub(super) unsafe extern "C" fn render_picture(
    ctx: VADriverContextP,
    id: VAContextID,
    ids: *mut VABufferID,
    n: i32,
) -> VAStatus {
    if n < 0 || n as usize > MAX_BUFFERS || (n != 0 && ids.is_null()) {
        if !ctx.is_null() {
            let _lock = lock();
            let d = state(ctx);
            if !d.is_null() && (*d).profile == VAProfileHEVCMain {
                return finish_call(d, id, PARAM);
            }
        }
        return PARAM;
    }
    let _lock = lock();
    let d = state(ctx);
    let status = render(d, id, ids, n as usize);
    finish_call(d, id, status)
}

unsafe fn render(d: *mut Driver, id: VAContextID, ids: *const VABufferID, n: usize) -> VAStatus {
    if d.is_null() || id == 0 || (*d).context != id {
        return CONTEXT;
    }
    let s = &raw mut (*d).sub;
    let target = (*s).target;
    if target.is_null() {
        return PARAM;
    }
    let c = codec((*d).profile);
    for i in 0..n {
        let b = find_buffer(d, *ids.add(i));
        let status = if b.is_null() {
            BUFFER
        } else if (*b).mapped {
            BUSY
        } else if !(*d).enc.is_null() {
            let status = cc_va_enc_add((*d).enc, (*b).ty, (*b).size, (*b).count, (*b).data);
            if (*b).ty == VAEncCodedBufferType {
                (*b).encoding = true;
            }
            status
        } else {
            copy_buffer(s, b, c)
        };
        if status != 0 {
            (*target).result = status;
            if !(*d).enc.is_null() {
                cc_va_enc_abort((*d).enc);
            }
            if c == CC_CODEC_VP8 {
                invalidate_vp8(d);
            }
            if c == CC_CODEC_VP9 {
                (*d).vp9_generation = 0;
            }
            if c == CC_CODEC_MPEG4 {
                invalidate_mpeg4(d);
            }
            clear_submission(s);
            return status;
        }
    }
    0
}

unsafe fn prepare_picture(d: *mut Driver, s: *mut Submission, c: cc_codec_id) -> bool {
    match c {
        CC_CODEC_H264 => {
            use crate::va_abi::{
                _VAPictureParameterBufferH264__bindgen_ty_1__bindgen_ty_1 as Seq,
                _VAPictureParameterBufferH264__bindgen_ty_2__bindgen_ty_1 as Pic,
            };
            let p = (*s).pic.h264.as_ptr();
            let t = (*s).target;
            ((*s).have_iq || (*d).profile == VAProfileH264Baseline)
                && (*p).CurrPic.picture_id == (*t).id
                && Seq::frame_mbs_only_flag_raw(&raw const (*p).seq_fields.bits) != 0
                && Pic::field_pic_flag_raw(&raw const (*p).pic_fields.bits) == 0
                && (*p).CurrPic.flags & (VA_PICTURE_H264_TOP_FIELD | VA_PICTURE_H264_BOTTOM_FIELD)
                    == 0
                && u32::from((*p).picture_width_in_mbs_minus1) + 1 == (*t).width.div_ceil(16)
                && u32::from((*p).picture_height_in_mbs_minus1) + 1 == (*t).height.div_ceil(16)
        }
        CC_CODEC_H265 => {
            use crate::va_abi::_VAPictureParameterBufferHEVC__bindgen_ty_1__bindgen_ty_1 as Pic;
            let p = (*s).pic.hevc.as_ptr();
            let f = &raw const (*p).pic_fields.bits;
            let depth = if (*d).profile == VAProfileHEVCMain10 {
                2
            } else {
                0
            };
            (*p).CurrPic.picture_id == (*(*s).target).id
                && (*p).CurrPic.flags & (VA_PICTURE_HEVC_FIELD_PIC | VA_PICTURE_HEVC_BOTTOM_FIELD)
                    == 0
                && u32::from((*p).pic_width_in_luma_samples) == (*d).width
                && u32::from((*p).pic_height_in_luma_samples) == (*d).height
                && Pic::chroma_format_idc_raw(f) == 1
                && Pic::separate_colour_plane_flag_raw(f) == 0
                && (*p).bit_depth_luma_minus8 == depth
                && (*p).bit_depth_chroma_minus8 == depth
                && (Pic::scaling_list_enabled_flag_raw(f) == 0 || (*s).have_iq)
        }
        CC_CODEC_JPEG => {
            let p = (*s).pic.jpeg.as_ptr();
            let slice = slice_ptr!(s, jpeg, cc_jpeg_slice);
            (*s).have_iq
                && (*s).have_huff
                && u32::from((*p).picture_width) == (*d).width
                && u32::from((*p).picture_height) == (*d).height
                && ((*d).height != 1080
                    || ((*s).nslices == 1 && (*slice).param.num_components == 3))
                && (*p).num_components == 3
                && (*p).color_space == 0
                && (0..3).all(|i| {
                    let factor = if i == 0 { 2 } else { 1 };
                    (*p).components[i].h_sampling_factor == factor
                        && (*p).components[i].v_sampling_factor == factor
                })
        }
        CC_CODEC_MPEG2 => {
            use crate::va_abi::_VAPictureParameterBufferMPEG2__bindgen_ty_1__bindgen_ty_1 as Ext;
            let p = (*s).pic.mpeg2.as_ptr();
            let f = &raw const (*p).picture_coding_extension.bits;
            (*s).have_iq
                && u32::from((*p).horizontal_size) == (*d).width
                && u32::from((*p).vertical_size) == (*d).height
                && Ext::picture_structure_raw(f) == 3
                && Ext::progressive_frame_raw(f) != 0
                && Ext::repeat_first_field_raw(f) == 0
                && (*p).picture_coding_type == 1
        }
        CC_CODEC_MPEG4 => {
            let p = (*s).pic.mpeg4.as_ptr();
            (*s).nslices == 1
                && u32::from((*p).vop_width) == (*d).width
                && u32::from((*p).vop_height) == (*d).height
        }
        _ => false,
    }
}

struct Projection {
    submission: *mut Submission,
    codec: cc_codec_id,
}

unsafe extern "C" fn project_group(ctx: *mut c_void, i: usize, out: *mut cc_rs_submit_group) {
    let s = (*ctx.cast::<Projection>()).submission;
    let p = (&raw const (*s).params).cast::<ParamGroup>().add(i);
    let g = group(s, i);
    out.write(cc_rs_submit_group {
        first: (*p).first,
        count: (*p).count,
        data: (*g).data,
        bytes: (*g).size,
    });
}

unsafe extern "C" fn project_slice(
    ctx: *mut c_void,
    i: usize,
    out: *mut cc_rs_submit_slice,
) -> bool {
    let projection = ctx.cast::<Projection>();
    let s = (*projection).submission;
    macro_rules! project {
        ($name:ident, $ty:ty, $i:expr) => {{
            let p = slice_ptr!(s, $name, $ty).add($i);
            cc_rs_submit_slice {
                offset: (*p).param.slice_data_offset as usize,
                bytes: (*p).param.slice_data_size as usize,
                complete: (*p).param.slice_data_flag == VA_SLICE_DATA_FLAG_ALL,
                data_out: &raw mut (*p).data,
                size_out: &raw mut (*p).size,
            }
        }};
    }
    let v = match (*projection).codec {
        CC_CODEC_H264 => project!(h264, cc_slice, i),
        CC_CODEC_H265 => project!(hevc, cc_hevc_slice, i),
        CC_CODEC_JPEG => project!(jpeg, cc_jpeg_slice, i),
        CC_CODEC_MPEG2 => project!(mpeg2, cc_mpeg2_slice, i),
        CC_CODEC_MPEG4 => project!(mpeg4, cc_mpeg4_slice, 0),
        _ => return false,
    };
    out.write(v);
    true
}

unsafe fn prepare_slices(d: *mut Driver, s: *mut Submission, c: cc_codec_id) -> bool {
    if !(*s).have_pic
        || (*s).nslices == 0
        || (*s).nparams != (*s).ndata
        || !prepare_picture(d, s, c)
        || (*s).nslices > MAX_SLICES
        || (*s).nparams > MAX_SLICES
    {
        return false;
    }
    // Rust projection callbacks use only raw pointers into the stable storage;
    // no &mut to the submission or driver survives a callback.
    let mut projection = Projection {
        submission: s,
        codec: c,
    };
    cc_rs_submit_slices(
        (&raw mut projection).cast(),
        (*s).nslices,
        (*s).nparams,
        Some(project_group),
        Some(project_slice),
    )
}

unsafe fn vp8_slots(d: *mut Driver) -> cc_rs_submit_vp8_slots {
    cc_rs_submit_vp8_slots {
        generation: (*d).vp8_generation,
        last: (*d).vp8_last,
        golden: (*d).vp8_golden,
        alt: (*d).vp8_alt,
    }
}

unsafe fn project_ref(
    ctx: *const c_void,
    id: VASurfaceID,
    out: *mut cc_rs_submit_ref,
    vp8: bool,
) -> bool {
    let d = ctx.cast_mut().cast::<Driver>();
    let r = find_surface(d, id);
    if r.is_null() {
        return false;
    }
    out.write(cc_rs_submit_ref {
        generation: if vp8 {
            (*r).vp8_generation
        } else {
            (*r).vp9_generation
        },
        is_target: r == (*d).sub.target,
        bound: (*r).bound,
        decoded: (*r).result == 0,
        has_backing: (*r).backing.fd >= 0,
    });
    true
}
unsafe extern "C" fn lookup_vp8(ctx: *const c_void, id: u32, out: *mut cc_rs_submit_ref) -> bool {
    project_ref(ctx, id, out, true)
}
unsafe extern "C" fn lookup_vp9(ctx: *const c_void, id: u32, out: *mut cc_rs_submit_ref) -> bool {
    project_ref(ctx, id, out, false)
}

unsafe fn vpx_layout(d: *mut Driver, w: u32, h: u32, no_out_of_loop: bool, vp8: bool) -> bool {
    let s = &raw const (*d).sub;
    cc_rs_submit_vpx_layout(
        &cc_rs_submit_vpx_layout {
            nslices: (*s).nslices,
            nparams: (*s).nparams,
            ndata: (*s).ndata,
            width: w,
            height: h,
            expected_width: (*d).width,
            expected_height: (*d).height,
            picture: (*s).have_pic,
            iq: (*s).have_iq,
            probability: (*s).have_vp8_prob,
            no_out_of_loop,
        },
        vp8,
    )
}

unsafe fn vp8_refs(
    d: *mut Driver,
    p: *const VAPictureParameterBufferVP8,
    frame: &cc_vpx_frame,
) -> bool {
    cc_rs_submit_vp8_refs(
        d.cast(),
        frame.key_frame != 0,
        &vp8_slots(d),
        (*p).last_ref_frame,
        (*p).golden_ref_frame,
        (*p).alt_ref_frame,
        Some(lookup_vp8),
    )
}

unsafe fn vp9_refs(
    d: *mut Driver,
    p: *const VADecPictureParameterBufferVP9,
    frame: &cc_vpx_frame,
) -> bool {
    cc_rs_submit_vp9_refs(
        d.cast(),
        frame.key_frame != 0,
        frame.prefix_size,
        (*d).vp9_generation,
        (&raw const (*p).reference_frames).cast(),
        8,
        VA_INVALID_SURFACE,
        Some(lookup_vp9),
    )
}

unsafe fn prepare_vpx(d: *mut Driver, frame: *mut cc_vpx_frame, vp8: bool) -> bool {
    let s = &raw mut (*d).sub;
    // Read no fields from the picture record until render has supplied it.
    if !(*s).have_pic {
        return false;
    }
    let g = group(s, 0);
    if vp8 {
        let p = (*s).pic.vp8.as_ptr();
        vpx_layout(
            d,
            u32::from((*p).frame_width),
            u32::from((*p).frame_height),
            (*p).out_of_loop_frame == VA_INVALID_SURFACE,
            true,
        ) && cc_vp8_frame_normalize(p, (*s).slices.vp8.as_ptr(), (*g).data, (*g).size, frame) == 0
            && vp8_refs(d, p, &*frame)
    } else {
        let p = (*s).pic.vp9.as_ptr();
        vpx_layout(
            d,
            u32::from((*p).frame_width),
            u32::from((*p).frame_height),
            true,
            false,
        ) && cc_vp9_frame(
            (*d).profile,
            p,
            (*s).slices.vp9.as_ptr(),
            (*g).data,
            (*g).size,
            frame,
        ) == 0
            && vp9_refs(d, p, &*frame)
    }
}

unsafe fn commit_vp8(d: *mut Driver, frame: &cc_vpx_frame, t: *mut Surface) {
    let u = frame.vp8_refs;
    let mut slots = vp8_slots(d);
    cc_rs_submit_vp8_commit(
        &mut slots,
        &cc_rs_submit_vp8_update {
            refresh_last: u.refresh_last,
            refresh_golden: u.refresh_golden,
            refresh_alt: u.refresh_alt,
            copy_to_golden: u.copy_to_golden,
            copy_to_alt: u.copy_to_alt,
        },
        frame.key_frame != 0,
        (*t).id,
        (*t).token,
    );
    (*d).vp8_generation = slots.generation;
    (*d).vp8_last = slots.last;
    (*d).vp8_golden = slots.golden;
    (*d).vp8_alt = slots.alt;
    (*t).vp8_generation = slots.generation;
}

unsafe fn build_au(
    d: *mut Driver,
    s: *mut Submission,
    c: cc_codec_id,
    au: *mut *mut u8,
    size: *mut usize,
) -> i32 {
    let profile = (*d).profile;
    let n = (*s).nslices;
    match c {
        CC_CODEC_H264 => cc_h264_au_profile(
            profile,
            (*s).pic.h264.as_ptr(),
            if (*s).have_iq {
                (*s).iq.h264.as_ptr()
            } else {
                null()
            },
            slice_ptr!(s, h264, cc_slice),
            n,
            au,
            size,
        ),
        CC_CODEC_H265 => {
            let p = (*s).pic.hevc.as_ptr();
            let iq = if (*s).have_iq {
                (*s).iq.hevc.as_ptr()
            } else {
                null()
            };
            let slices = slice_ptr!(s, hevc, cc_hevc_slice);
            if cc_stream_hevc_length4((*d).decoder) != 0 {
                cc_hevc_au_length4(profile, p, iq, slices, n, au, size)
            } else {
                cc_hevc_au(profile, p, iq, slices, n, au, size)
            }
        }
        CC_CODEC_JPEG => cc_jpeg_au(
            (*s).pic.jpeg.as_ptr(),
            (*s).iq.jpeg.as_ptr(),
            (*s).huff.as_ptr(),
            slice_ptr!(s, jpeg, cc_jpeg_slice),
            n,
            au,
            size,
        ),
        CC_CODEC_MPEG2 => cc_mpeg2_au(
            profile,
            0,
            (*s).pic.mpeg2.as_ptr(),
            (*s).iq.mpeg2.as_ptr(),
            slice_ptr!(s, mpeg2, cc_mpeg2_slice),
            n,
            au,
            size,
        ),
        _ => -1,
    }
}

use crate::va_abi::_VAPictureParameterBufferHEVC__bindgen_ty_2__bindgen_ty_1 as HevcHdr;
use crate::va_abi::_VASliceParameterBufferHEVC__bindgen_ty_1__bindgen_ty_1 as HevcSlice;

unsafe fn hevc_idr(s: *mut Submission) -> bool {
    let pic = (*s).pic.hevc.as_ptr();
    let slice = slice_ptr!(s, hevc, cc_hevc_slice);
    let data = (*slice).data;
    HevcHdr::IdrPicFlag_raw(&raw const (*pic).slice_parsing_fields.bits) != 0
        && (*s).nslices == 1
        && (*slice).size >= 3
        && *data == 0x28
        && *data.add(1) == 1
        && *data.add(2) & 0x80 != 0
        && (0..15).all(|i| {
            let r = &raw const (*pic).ReferenceFrames[i];
            (*r).picture_id == VA_INVALID_SURFACE && (*r).flags & VA_PICTURE_HEVC_INVALID != 0
        })
}

unsafe fn hevc_single_p(d: *mut Driver, s: *mut Submission) -> bool {
    if (*d).profile != VAProfileHEVCMain10
        || (*d).width != 3840
        || (*d).height != 2160
        || (*s).nslices != 1
        || cc_stream_hevc_length4((*d).decoder) == 0
    {
        return false;
    }
    let pic = (*s).pic.hevc.as_ptr();
    let flags = &raw const (*pic).slice_parsing_fields.bits;
    let slice = slice_ptr!(s, hevc, cc_hevc_slice);
    HevcHdr::RapPicFlag_raw(flags) == 0
        && HevcHdr::IdrPicFlag_raw(flags) == 0
        && HevcSlice::slice_type_raw(&raw const (*slice).param.LongSliceFlags.fields) == 1
}

// Called only after prepare_slices has validated and projected the long slices.
// cc_hevc_au then checks the actual VCL header against these VA fields.
unsafe fn hevc_main8_picture(s: *mut Submission) -> bool {
    if (*s).nslices != 1 {
        return false;
    }
    let pic = (*s).pic.hevc.as_ptr();
    let flags = &raw const (*pic).slice_parsing_fields.bits;
    let slice = slice_ptr!(s, hevc, cc_hevc_slice);
    match HevcSlice::slice_type_raw(&raw const (*slice).param.LongSliceFlags.fields) {
        1 => HevcHdr::RapPicFlag_raw(flags) == 0 && HevcHdr::IdrPicFlag_raw(flags) == 0,
        2 => hevc_idr(s),
        _ => false,
    }
}

unsafe fn stream_submit(
    d: *mut Driver,
    t: *mut Surface,
    prefix: *const u8,
    pn: usize,
    data: *const u8,
    n: usize,
) -> VAStatus {
    if data.is_null()
        || n == 0
        || (pn != 0 && (prefix.is_null() || n > MAX_AU_BYTES || pn > MAX_AU_BYTES - n))
    {
        return DECODE;
    }
    let p = (*d).profile;
    let mut view = (*t).backing;
    if !matches!(
        p,
        VAProfileJPEGBaseline | VAProfileVP9Profile2 | VAProfileHEVCMain10
    ) {
        view.width = (*d).width;
        view.height = (*d).height;
    }
    let status = cc_surface_prepare_write(&raw const (*t).backing);
    if status != 0 {
        return status;
    }
    let (dec, token) = ((*d).decoder, (*t).token);
    let r = if pn != 0 && p == VAProfileHEVCMain10 {
        cc_stream_submit_hevc_length4_p(dec, prefix, pn, data, n, token, &mut view)
    } else if p == VAProfileHEVCMain10 && hevc_idr(&raw mut (*d).sub) {
        cc_stream_submit_hevc_idr(dec, data, n, token, &mut view)
    } else if pn != 0 {
        cc_stream_submit_spans(dec, prefix, pn, data, n, token, &mut view)
    } else {
        cc_stream_submit(dec, data, n, token, &mut view)
    };
    if r == 0 {
        0
    } else {
        DECODE
    }
}

unsafe fn submit_mpeg4(d: *mut Driver, s: *mut Submission, t: *mut Surface) -> VAStatus {
    use crate::va_abi::_VAPictureParameterBufferMPEG4__bindgen_ty_2__bindgen_ty_1 as Bits;
    if !prepare_slices(d, s, CC_CODEC_MPEG4) {
        return PARAM;
    }
    let pic = (*s).pic.mpeg4.as_ptr();
    if Bits::vop_coding_type_raw(&raw const (*pic).vop_fields.bits) == 1 {
        let r = find_surface(d, (*pic).forward_reference_picture);
        if (*d).mpeg4_reference_token == 0
            || r.is_null()
            || r == t
            || !(*r).bound
            || (*r).token != (*d).mpeg4_reference_token
            || (*r).result != 0
            || (*r).backing.fd < 0
        {
            return PARAM;
        }
    }
    let mut next = (*d).mpeg4;
    let mut au = null_mut();
    let mut n = 0;
    match cc_mpeg4_au(
        &mut next,
        (*d).profile,
        (*t).id,
        pic,
        slice_ptr!(s, mpeg4, cc_mpeg4_slice),
        &mut au,
        &mut n,
    ) {
        0 => {}
        -12 => return ALLOC,
        -22 => return PARAM,
        _ => return DECODE,
    }
    let status = if n <= MPEG4_MAX_AU_BYTES {
        stream_submit(d, t, null(), 0, au, n)
    } else {
        LIMIT
    };
    free(au.cast());
    if status == 0 {
        (*d).mpeg4 = next;
        (*d).mpeg4_reference_token = (*t).token;
    }
    status
}

unsafe fn submit_nals(
    d: *mut Driver,
    s: *mut Submission,
    t: *mut Surface,
    c: cc_codec_id,
) -> VAStatus {
    if !prepare_slices(d, s, c) {
        return PARAM;
    }
    if (*d).profile == VAProfileHEVCMain && !hevc_main8_picture(s) {
        return PARAM;
    }
    let mut au = null_mut();
    let mut size = 0;
    let mut status = DECODE;
    if stream_mode() {
        if c == CC_CODEC_H265 && hevc_single_p(d, s) {
            let slice = slice_ptr!(s, hevc, cc_hevc_slice);
            if cc_hevc_au_length4_p_prefix(
                (*d).profile,
                (*s).pic.hevc.as_ptr(),
                if (*s).have_iq {
                    (*s).iq.hevc.as_ptr()
                } else {
                    null()
                },
                slice,
                &mut au,
                &mut size,
            ) == 0
            {
                status = stream_submit(d, t, au, size, (*slice).data, (*slice).size);
            }
        } else if build_au(d, s, c, &mut au, &mut size) == 0 {
            status = stream_submit(d, t, null(), 0, au, size);
        }
    } else {
        let mut frame = cc_frame {
            fd: -1,
            ..std::mem::zeroed()
        };
        if cc_h264_au(
            (*s).pic.h264.as_ptr(),
            (*s).iq.h264.as_ptr(),
            slice_ptr!(s, h264, cc_slice),
            (*s).nslices,
            &mut au,
            &mut size,
        ) == 0
            && !au.is_null()
            && size != 0
            && cc_decode((*d).decoder, au, size, (*t).token, &mut frame) == 0
            && !frame.picture.is_null()
            && frame.fd >= 0
            && frame.width == (*t).width
            && frame.height == (*t).height
            && frame.pitch >= (*t).width
            && u64::from(frame.pitch) * u64::from((*t).height) <= u64::from(frame.uv_offset)
            && u64::from(frame.uv_offset) + u64::from(frame.pitch) * u64::from((*t).height / 2)
                <= u64::from(frame.size)
        {
            (*t).frame = frame;
            status = 0;
        } else if !frame.picture.is_null() {
            cc_release((*d).decoder, &mut frame);
        }
    }
    free(au.cast());
    status
}

unsafe fn end(d: *mut Driver, id: VAContextID) -> VAStatus {
    if d.is_null() || id == 0 || (*d).context != id {
        return CONTEXT;
    }
    let s = &raw mut (*d).sub;
    let t = (*s).target;
    if t.is_null() {
        return PARAM;
    }
    let c = codec((*d).profile);
    let status = if !(*d).enc.is_null() {
        encode::encode_picture(d, t)
    } else if matches!(c, CC_CODEC_VP8 | CC_CODEC_VP9) {
        let mut frame = MaybeUninit::<cc_vpx_frame>::uninit();
        let vp8 = c == CC_CODEC_VP8;
        let p2 = (*d).profile == VAProfileVP9Profile2;
        let mut status = PARAM;
        if prepare_vpx(d, frame.as_mut_ptr(), vp8) {
            let frame = frame.assume_init();
            if vp8 {
                status = stream_submit(
                    d,
                    t,
                    frame.prefix.as_ptr(),
                    frame.prefix_size as usize,
                    frame.data,
                    frame.size,
                );
                if status == 0 {
                    commit_vp8(d, &frame, t);
                }
            } else if !p2 || frame.show_frame != 0 {
                status = stream_submit(d, t, null(), 0, frame.data, frame.size);
                if status == 0 {
                    if frame.key_frame != 0 {
                        (*d).vp9_generation = (*t).token;
                    }
                    (*t).vp9_generation = (*d).vp9_generation;
                }
            }
        }
        if status != 0 {
            if vp8 {
                invalidate_vp8(d);
            } else {
                if p2 {
                    cc_stream_discard_vp9_idle((*d).decoder);
                }
                (*d).vp9_generation = 0;
            }
        }
        status
    } else if c == CC_CODEC_MPEG4 {
        let status = submit_mpeg4(d, s, t);
        if status != 0 {
            invalidate_mpeg4(d);
        }
        status
    } else {
        submit_nals(d, s, t, c)
    };
    (*t).result = status;
    clear_submission(s);
    status
}

pub(super) unsafe extern "C" fn end_picture(ctx: VADriverContextP, id: VAContextID) -> VAStatus {
    let _lock = lock();
    let d = state(ctx);
    let status = end(d, id);
    finish_call(d, id, status)
}

#[cfg(test)]
mod tests;
