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

pub(super) unsafe fn clear_vpp_submission(vpp: *mut VppContext) {
    let submission = &raw mut (*vpp).submission;
    if !(*submission).target.is_null() {
        (*(*submission).target).constructing = false;
    }
    submission.write(VppSubmission::default());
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

pub(super) unsafe fn invalidate_mpeg2(d: *mut Driver) {
    (*d).mpeg2_reference_token = 0;
    (*d).mpeg2_next_tr = 0;
}

unsafe fn finish_call(d: *mut Driver, id: VAContextID, status: VAStatus) -> VAStatus {
    if status != 0 && !d.is_null() && id != 0 && (*d).context == id && (*d).enc.is_null() {
        match (*d).profile {
            VAProfileHEVCMain10 | VAProfileHEVCMain => cc_stream_discard_hevc_ip_idle((*d).decoder),
            VAProfileMPEG2Simple => invalidate_mpeg2(d),
            _ => {}
        }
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
    if d.is_null() || id == 0 {
        return CONTEXT;
    }
    let vpp = find_vpp_context(d, id);
    if !vpp.is_null() {
        return begin_vpp(d, vpp, target);
    }
    if (*d).context != id {
        return CONTEXT;
    }
    if !(*d).sub.target.is_null() {
        return BUSY;
    }
    let s = find_surface(d, target);
    if s.is_null() {
        return SURFACE;
    }
    if (*s).constructing || (*s).async_copying || vpp_owns_surface(d, s) {
        return BUSY;
    }
    let decoding = (*d).enc.is_null();
    let hevc8 = decoding && (*d).profile == VAProfileHEVCMain;
    if (*s).image_owned
        || super::objects::imported_uhd_decode_target(
            s,
            !decoding,
            (*d).width,
            (*d).height,
        )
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
    (*s).vpp_target = false;
    (*d).last_token += 1;
    (*s).token = (*d).last_token;
    (*s).result = 0;
    (*s).constructing = true;
    (*d).sub.target = s;
    0
}

pub(super) unsafe fn vpp_owns_surface(d: *const Driver, s: *const Surface) -> bool {
    let slots = (&raw const (*d).vpp_contexts).cast::<VppContext>();
    (0..MAX_VPP_CONTEXTS).any(|i| {
        let submission = &(*slots.add(i)).submission;
        !submission.target.is_null()
            && (submission.target == s.cast_mut() || submission.source == (*s).id)
    })
}

unsafe fn begin_vpp(d: *mut Driver, vpp: *mut VppContext, target: VASurfaceID) -> VAStatus {
    let submission = &raw mut (*vpp).submission;
    if !(*submission).target.is_null() {
        return BUSY;
    }
    let s = find_surface(d, target);
    if s.is_null() {
        warn_vpp_begin(target, SURFACE, s);
        return SURFACE;
    }
    if vpp_owns_surface(d, s) {
        warn_vpp_begin(target, BUSY, s);
        return BUSY;
    }
    if (*s).image_owned
        || (*s).legacy_decoded
        || (*s).enc_reconstruction_owner != 0
        || (*s).constructing
    {
        warn_vpp_begin(target, SURFACE, s);
        return SURFACE;
    }
    if (*s).legacy_exported
        || (*s).async_copying
        || ((*s).bound && !(*d).decoder.is_null())
        || (*s).surface_locked
        || upload_leased(s)
        || upload_io_busy(s)
    {
        warn_vpp_begin(target, BUSY, s);
        return BUSY;
    }
    (*s).result = 0;
    (*s).vpp_target = false;
    (*s).constructing = true;
    (*submission).target = s;
    0
}

static VPP_BEGIN_WARNING: OnceLock<()> = OnceLock::new();

unsafe fn warn_vpp_begin(target: VASurfaceID, status: VAStatus, s: *const Surface) {
    VPP_BEGIN_WARNING.get_or_init(|| {
        if s.is_null() {
            log!(
                "cedarc: VideoProc begin rejected status={} target={} present=false",
                status, target
            );
            return;
        }
        log!(
            "cedarc: VideoProc begin rejected status={} target={} present=true \
             constructing={} image_owned={} legacy_decoded={} enc_owner={} \
             legacy_exported={} async_copy={} locked={} leased={} io_busy={} \
             result={}",
            status,
            target,
            (*s).constructing,
            (*s).image_owned,
            (*s).legacy_decoded,
            (*s).enc_reconstruction_owner,
            (*s).legacy_exported,
            (*s).async_copying,
            (*s).surface_locked,
            upload_leased(s),
            upload_io_busy(s),
            (*s).result,
        );
    });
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

unsafe fn copy_buffer(d: *mut Driver, b: *mut Buffer, c: cc_codec_id) -> VAStatus {
    let s = &raw mut (*d).sub;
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
            let pin = matches!(c, CC_CODEC_VP8 | CC_CODEC_VP9);
            if pin && (*s).ndata != 0 {
                return PARAM;
            }
            #[cfg(feature = "hevc")]
            let pin = pin
                || (c == CC_CODEC_H265
                    && (*s).ndata == 0
                    && (*b).pin.is_null()
                    && (*s).nparams == 1
                    // Use the picture and slice count already seen by Render.
                    && hevc_main10_reordered(d, s)
                    && (*slice_ptr!(s, hevc, cc_hevc_slice)).param.slice_data_flag
                        == VA_SLICE_DATA_FLAG_ALL);
            if pin {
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
    if ctx.is_null() {
        return PARAM;
    }
    let _lock = lock();
    let d = state(ctx);
    let vpp = find_vpp_context(d, id);
    let status = if n < 0 || n as usize > MAX_BUFFERS || (n != 0 && ids.is_null()) {
        PARAM
    } else if !vpp.is_null() {
        render_vpp(d, vpp, id, ids, n as usize)
    } else {
        render(d, id, ids, n as usize)
    };
    if status != 0 {
        if !vpp.is_null() {
            return finish_vpp(vpp, status);
        }
        // A bad argument array and a rejected buffer both end this submission.
        // Never abort another context or a VE2 submission outside the lock.
        if let Ok(target) = active_target(d, id) {
            let encoding = !(*d).enc.is_null();
            if encoding {
                cc_va_enc_abort((*d).enc);
            } else {
                match codec((*d).profile) {
                    CC_CODEC_VP8 => invalidate_vp8(d),
                    CC_CODEC_VP9 => (*d).vp9_generation = 0,
                    CC_CODEC_MPEG4 => invalidate_mpeg4(d),
                    _ => {}
                }
            }
            publish_end_result(target, status, encoding);
            clear_submission(&raw mut (*d).sub);
        }
    }
    finish_call(d, id, status)
}

fn is_identity(op: &VppSubmission, source: &Surface, target: &Surface) -> bool {
    op.color_conversion.is_none()
        && op.transform_flags == 0
        && op.source_region == op.output_region
        && op.source_region.x == 0
        && op.source_region.y == 0
        && (op.source_region.width, op.source_region.height) == source.visible_size()
        && (target.width, target.height) == source.visible_size()
}

static VPP_REJECT_WARNING: OnceLock<()> = OnceLock::new();
static VPP_BACKEND_WARNING: OnceLock<()> = OnceLock::new();

unsafe fn warn_vpp_rejected(
    p: *const VAProcPipelineParameterBuffer,
    status: VAStatus,
) {
    if p.is_null() || matches!(status, BUSY | SURFACE | CONTEXT | BUFFER) {
        return;
    }
    VPP_REJECT_WARNING.get_or_init(|| {
        let source_region = (*p).surface_region;
        let output_region = (*p).output_region;
        let source_geometry = if source_region.is_null() {
            (0, 0, 0, 0)
        } else {
            (
                (*source_region).x,
                (*source_region).y,
                (*source_region).width,
                (*source_region).height,
            )
        };
        let output_geometry = if output_region.is_null() {
            (0, 0, 0, 0)
        } else {
            (
                (*output_region).x,
                (*output_region).y,
                (*output_region).width,
                (*output_region).height,
            )
        };
        log!(
            "cedarc: VideoProc pipeline rejected status={} filters={} \
             pipeline_flags={:#x} filter_flags={:#x} rotation={} mirror={} \
             input_flags={:#x} output_flags={:#x} \
             color_standard={}->{} \
             input_color={}/{}/{}/{}/{} output_color={}/{}/{}/{}/{} \
             source_rect={}x{}+{},{} output_rect={}x{}+{},{}",
            status,
            (*p).num_filters,
            (*p).pipeline_flags,
            (*p).filter_flags,
            (*p).rotation_state,
            (*p).mirror_state,
            (*p).input_surface_flag,
            (*p).output_surface_flag,
            (*p).surface_color_standard,
            (*p).output_color_standard,
            (*p).input_color_properties.chroma_sample_location,
            (*p).input_color_properties.color_range,
            (*p).input_color_properties.colour_primaries,
            (*p).input_color_properties.transfer_characteristics,
            (*p).input_color_properties.matrix_coefficients,
            (*p).output_color_properties.chroma_sample_location,
            (*p).output_color_properties.color_range,
            (*p).output_color_properties.colour_primaries,
            (*p).output_color_properties.transfer_characteristics,
            (*p).output_color_properties.matrix_coefficients,
            source_geometry.2,
            source_geometry.3,
            source_geometry.0,
            source_geometry.1,
            output_geometry.2,
            output_geometry.3,
            output_geometry.0,
            output_geometry.1,
        );
    });
}

unsafe fn vpp_region(
    region: *const VARectangle,
    width: u32,
    height: u32,
) -> Result<g2d::Rect, VAStatus> {
    let rect = if region.is_null() {
        g2d::Rect {
            x: 0,
            y: 0,
            width,
            height,
        }
    } else {
        g2d::Rect {
            x: i32::from((*region).x),
            y: i32::from((*region).y),
            width: u32::from((*region).width),
            height: u32::from((*region).height),
        }
    };
    if rect.x < 0
        || rect.y < 0
        || rect.width == 0
        || rect.height == 0
        || rect.x & 1 != 0
        || rect.y & 1 != 0
        || rect.width & 1 != 0
        || rect.height & 1 != 0
        || u64::try_from(rect.x).unwrap() + u64::from(rect.width) > u64::from(width)
        || u64::try_from(rect.y).unwrap() + u64::from(rect.height) > u64::from(height)
    {
        return Err(RESOLUTION);
    }
    Ok(rect)
}

fn vpp_filter_flags_supported(flags: u32) -> bool {
    let scaling = flags & VPP_SCALING_MASK;
    let interpolation = flags & VPP_INTERPOLATION_MASK;
    flags & !(VPP_SCALING_MASK | VPP_INTERPOLATION_MASK) == 0
        && matches!(
            scaling,
            0 | VPP_SCALING_FAST | VPP_SCALING_HQ | VPP_SCALING_NL_ANAMORPHIC
        )
        && matches!(
            interpolation,
            0 | VPP_INTERPOLATION_NEAREST
                | VPP_INTERPOLATION_BILINEAR
                | VPP_INTERPOLATION_ADVANCED
        )
}

fn vpp_output_background_supported(
    output_region: g2d::Rect,
    target_width: u32,
    target_height: u32,
    background_color: u32,
) -> bool {
    output_region.x == 0
        && output_region.y == 0
        && output_region.width == target_width
        && (output_region.height == target_height || background_color == 0)
}

unsafe fn validate_vpp_pipeline(
    d: *mut Driver,
    vpp: *mut VppContext,
    p: *const VAProcPipelineParameterBuffer,
) -> Result<VppSubmission, VAStatus> {
    let target = (*vpp).submission.target;
    if target.is_null() {
        return Err(PARAM);
    }
    if p.is_null() {
        return Err(PARAM);
    }
    let source = find_surface(d, (*p).surface);
    if source.is_null() {
        return Err(SURFACE);
    }
    if source == target {
        return Err(PARAM);
    }
    if (*source).constructing || (*source).async_copying || (*target).async_copying {
        return Err(BUSY);
    }
    if (*p).num_filters != 0 {
        return Err(UNSUPPORTED_FILTER);
    }
    let Some(transform_flags) =
        g2d::transform_flags((*p).rotation_state, (*p).mirror_state)
    else {
        return Err(PARAM);
    };
    if (*p).pipeline_flags != 0
        || !vpp_filter_flags_supported((*p).filter_flags)
        || (*p).num_forward_references != 0
        || (*p).num_backward_references != 0
        || !(*p).blend_state.is_null()
        || (*p).num_additional_outputs != 0
        || (*p).input_surface_flag != 0
        || (*p).output_surface_flag != 0
        || !(*p).output_hdr_metadata.is_null()
        || (*p).processing_mode > VAProcPerformanceMode
        || (*p).va_reserved.iter().any(|&value| value != 0)
    {
        return Err(PARAM);
    }
    let Some(color_conversion) = g2d::color_conversion(
        (*p).surface_color_standard,
        (*p).output_color_standard,
        &(*p).input_color_properties,
        &(*p).output_color_properties,
    ) else {
        return Err(PARAM);
    };
    let (width, height) = (*source).visible_size();
    let source_region = vpp_region((*p).surface_region, width, height)?;
    let output_region =
        vpp_region((*p).output_region, (*target).width, (*target).height)?;
    if output_region.x != 0 || output_region.y != 0 {
        return Err(RESOLUTION);
    }
    if !vpp_output_background_supported(
        output_region,
        (*target).width,
        (*target).height,
        (*p).output_background_color,
    ) {
        return Err(UNIMPLEMENTED);
    }
    let op = VppSubmission {
        target,
        source: (*p).surface,
        source_region,
        output_region,
        transform_flags,
        color_conversion,
    };
    if !is_identity(&op, &*source, &*target) && !g2d::available() {
        return Err(UNIMPLEMENTED);
    }
    Ok(op)
}

unsafe fn render_vpp(
    d: *mut Driver,
    vpp: *mut VppContext,
    id: VAContextID,
    ids: *const VABufferID,
    n: usize,
) -> VAStatus {
    if d.is_null() || vpp.is_null() || id == 0 || (*vpp).id != id {
        return CONTEXT;
    }
    let submission = &raw mut (*vpp).submission;
    let target = (*submission).target;
    if target.is_null() || n != 1 || ids.is_null() || (*submission).source != 0 {
        return PARAM;
    }
    let b = find_buffer(d, *ids);
    if b.is_null() || (*b).context != id {
        return BUFFER;
    }
    if (*b).ty != VAProcPipelineParameterBufferType
        || (*b).size as usize != size_of::<VAProcPipelineParameterBuffer>()
        || (*b).count != 1
    {
        return PARAM;
    }
    if (*b).mapped || (*b).copying {
        return BUSY;
    }
    match validate_vpp_pipeline(d, vpp, (*b).data.cast()) {
        Ok(operation) => {
            submission.write(operation);
            0
        }
        Err(status) => {
            warn_vpp_rejected((*b).data.cast(), status);
            status
        }
    }
}

unsafe fn render(d: *mut Driver, id: VAContextID, ids: *const VABufferID, n: usize) -> VAStatus {
    if let Err(status) = active_target(d, id) {
        return status;
    }
    let c = codec((*d).profile);
    for i in 0..n {
        let b = find_buffer(d, *ids.add(i));
        let status = if b.is_null() || (*b).context != id {
            BUFFER
        } else if (*b).mapped || (*b).copying {
            BUSY
        } else if !(*d).enc.is_null() {
            cc_va_enc_add((*d).enc, (*b).ty, (*b).size, (*b).count, (*b).data)
        } else {
            copy_buffer(d, b, c)
        };
        if status != 0 {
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
                && matches!((*p).picture_coding_type, 1 | 2)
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

#[cfg(feature = "hevc")]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct HevcReorder {
    context: VAContextID,
    log2_poc_minus4: u8,
    pending: [i32; 2],
    output_floor: i32,
}

#[cfg(feature = "hevc")]
impl HevcReorder {
    fn next(
        self,
        context: VAContextID,
        poc: i32,
        log2_poc_minus4: u8,
        independent_idr: bool,
    ) -> Option<Self> {
        if context == 0 || !crate::hevc::main10_reordered_poc_valid(poc, log2_poc_minus4) {
            return None;
        }
        if independent_idr {
            return (poc == 0).then_some(Self {
                context,
                log2_poc_minus4,
                pending: [-1, 0],
                output_floor: -1,
            });
        }
        if self.context != context
            || self.log2_poc_minus4 != log2_poc_minus4
            || poc <= self.output_floor
            || self.pending.contains(&poc)
        {
            return None;
        }
        // This models the minimum output required by a depth of two.
        // Only Cedar/FBM reports actual output and backing release.
        let mut ordered = [self.pending[0], self.pending[1], poc];
        ordered.sort_unstable();
        Some(Self {
            pending: [ordered[1], ordered[2]],
            output_floor: ordered[0],
            ..self
        })
    }
}

#[cfg(feature = "hevc")]
unsafe fn hevc_main10_reordered(d: *mut Driver, s: *mut Submission) -> bool {
    (*s).have_pic
        && crate::hevc::hevc_main10_reorder_candidate(
            (*d).profile,
            (*s).pic.hevc.as_ptr(),
            (*s).nslices,
        )
        && cc_stream_hevc_length4((*d).decoder) != 0
}

unsafe fn hevc_length4_single_p(d: *mut Driver, s: *mut Submission) -> bool {
    let profile = (*d).profile;
    if !matches!(profile, VAProfileHEVCMain | VAProfileHEVCMain10)
        || (*d).width != 3840
        || (*d).height != 2160
        || (*s).nslices != 1
        || cc_stream_hevc_length4((*d).decoder) == 0
    {
        return false;
    }
    #[cfg(feature = "hevc")]
    if hevc_main10_reordered(d, s) {
        // Reordered P pictures carry the same ordering parameters as I/B.
        return false;
    }
    let pic = (*s).pic.hevc.as_ptr();
    let flags = &raw const (*pic).slice_parsing_fields.bits;
    let slice = slice_ptr!(s, hevc, cc_hevc_slice);
    let slice_flags = &raw const (*slice).param.LongSliceFlags.fields;
    HevcHdr::RapPicFlag_raw(flags) == 0
        && HevcHdr::IdrPicFlag_raw(flags) == 0
        && HevcSlice::slice_type_raw(slice_flags) == 1
        && (profile == VAProfileHEVCMain10 || HevcSlice::LastSliceOfPic_raw(slice_flags) != 0)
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
    #[cfg(feature = "hevc")]
    if pn == 0 && hevc_main10_reordered(d, &raw mut (*d).sub) {
        let pic = (*d).sub.pic.hevc.as_ptr();
        // The length4 packer checked this flag against the original NAL and
        // verified that an IDR has no references.
        let independent_idr =
            HevcHdr::IdrPicFlag_raw(&raw const (*pic).slice_parsing_fields.bits) != 0;
        let Some(next) = (*d).hevc_reorder.next(
            (*d).context,
            (*pic).CurrPic.pic_order_cnt,
            (*pic).log2_max_pic_order_cnt_lsb_minus4,
            independent_idr,
        ) else {
            return DECODE;
        };
        return if crate::cedar_decoder::stream_submit_hevc_reordered(
            dec.cast(),
            data,
            n,
            token,
            (&raw mut view).cast(),
            independent_idr,
        ) == 0
        {
            (*d).hevc_reorder = next;
            0
        } else {
            DECODE
        };
    }
    let r = if pn != 0 && matches!(p, VAProfileHEVCMain | VAProfileHEVCMain10) {
        cc_stream_submit_hevc_length4_p(dec, prefix, pn, data, n, token, &mut view)
    } else if (p == VAProfileHEVCMain10
        || (p == VAProfileHEVCMain && pn == 0 && cc_stream_hevc_length4(dec) != 0))
        && hevc_idr(&raw mut (*d).sub)
    {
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

unsafe fn submit_mpeg2(d: *mut Driver, s: *mut Submission, t: *mut Surface) -> VAStatus {
    let trace = std::env::var_os("LIBVA_CEDARC_MPEG2_TRACE").is_some_and(|value| value == "1");
    if !prepare_slices(d, s, CC_CODEC_MPEG2) {
        if trace {
            let pic = (*s).pic.mpeg2.as_ptr();
            log!(
                "cedarc MPEG-2 trace: prepare failed picture={} iq={} slices={} params={} data={} \
                 size={}x{} type={}",
                (*s).have_pic,
                (*s).have_iq,
                (*s).nslices,
                (*s).nparams,
                (*s).ndata,
                (*pic).horizontal_size,
                (*pic).vertical_size,
                (*pic).picture_coding_type,
            );
        }
        return PARAM;
    }
    let pic = (*s).pic.mpeg2.as_ptr();
    let kind = (*pic).picture_coding_type;
    let tr = match kind {
        1 => {
            if (*pic).forward_reference_picture != VA_INVALID_SURFACE
                || (*pic).backward_reference_picture != VA_INVALID_SURFACE
            {
                if trace {
                    log!(
                        "cedarc MPEG-2 trace: rejected I refs forward=0x{:x} backward=0x{:x}",
                        (*pic).forward_reference_picture,
                        (*pic).backward_reference_picture,
                    );
                }
                return PARAM;
            }
            0
        }
        2 => {
            let r = find_surface(d, (*pic).forward_reference_picture);
            if (*pic).backward_reference_picture != VA_INVALID_SURFACE
                || (*d).mpeg2_reference_token == 0
                || r.is_null()
                || r == t
                || (*r).token != (*d).mpeg2_reference_token
                || (*r).result != 0
                || (*r).backing.fd < 0
                || (*d).mpeg2_next_tr == 0
                || (*d).mpeg2_next_tr > 1023
            {
                if trace {
                    let found = if r.is_null() {
                        "none".to_owned()
                    } else {
                        format!(
                            "token={} result={} bound={} fd={}",
                            (*r).token,
                            (*r).result,
                            u8::from((*r).bound),
                            (*r).backing.fd,
                        )
                    };
                    log!(
                        "cedarc MPEG-2 trace: rejected P forward=0x{:x} target=0x{:x} \
                         backward=0x{:x} expected_token={} next_tr={} reference={}",
                        (*pic).forward_reference_picture,
                        (*t).id,
                        (*pic).backward_reference_picture,
                        (*d).mpeg2_reference_token,
                        (*d).mpeg2_next_tr,
                        found,
                    );
                }
                return PARAM;
            }
            (*d).mpeg2_next_tr
        }
        3 => return UNIMPLEMENTED,
        _ => return PARAM,
    };
    let mut au = null_mut();
    let mut size = 0;
    let packed = cc_mpeg2_au(
        (*d).profile,
        tr,
        pic,
        (*s).iq.mpeg2.as_ptr(),
        slice_ptr!(s, mpeg2, cc_mpeg2_slice),
        (*s).nslices,
        &mut au,
        &mut size,
    );
    if packed != 0 && trace {
        log!(
            "cedarc MPEG-2 trace: pack failed rc={} type={} tr={} slices={}",
            packed,
            kind,
            tr,
            (*s).nslices,
        );
    }
    let status = match packed {
        0 => stream_submit(d, t, null(), 0, au, size),
        -12 => ALLOC,
        -22 => PARAM,
        -95 => UNIMPLEMENTED,
        _ => DECODE,
    };
    free(au.cast());
    if status == 0 {
        (*d).mpeg2_reference_token = (*t).token;
        (*d).mpeg2_next_tr = tr + 1;
    } else if trace {
        log!(
            "cedarc MPEG-2 trace: submit failed status={} type={} tr={} size={}",
            status,
            kind,
            tr,
            size,
        );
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
        if c == CC_CODEC_H265 && hevc_length4_single_p(d, s) {
            let slice = slice_ptr!(s, hevc, cc_hevc_slice);
            let pic = (*s).pic.hevc.as_ptr();
            let iq = if (*s).have_iq { (*s).iq.hevc.as_ptr() } else { null() };
            #[cfg(feature = "hevc")]
            if (*d).profile == VAProfileHEVCMain {
                let cache = (*d).hevc_main8_ps_cache.get_or_insert_with(Default::default);
                let queued = cache.submit(pic, iq, slice, |prefix, vcl, _hit| {
                    let st = stream_submit(d, t, prefix.as_ptr(), prefix.len(), vcl.as_ptr(), vcl.len());
                    if st == 0 { Ok(()) } else { Err(st) }
                });
                return match queued {
                    Ok(()) => 0,
                    Err(st) if st > 0 => st,
                    Err(_) => DECODE,
                };
            }
            if cc_hevc_au_length4_p_prefix(
                (*d).profile,
                pic,
                iq,
                slice,
                &mut au,
                &mut size,
            ) == 0
            {
                // The submission owns the VCL bytes through the synchronous queue call.
                status = stream_submit(d, t, au, size, (*slice).data, (*slice).size);
            }
        } else if c == CC_CODEC_H265
            && (*d).profile == VAProfileHEVCMain10
            && hevc_main10_reordered(d, s)
        {
            let slice = slice_ptr!(s, hevc, cc_hevc_slice);
            let pic = (*s).pic.hevc.as_ptr();
            let iq = if (*s).have_iq { (*s).iq.hevc.as_ptr() } else { null() };
            let cache = (*d)
                .hevc_main10_reordered_ps_cache
                .get_or_insert_with(Default::default);
            let queued = cache.submit(pic, iq, slice, |prefix, vcl, _hit| {
                let total = prefix.len().checked_add(vcl.len()).ok_or(-7)?;
                let mut au = Vec::new();
                au.try_reserve_exact(total).map_err(|_| -12)?;
                au.extend_from_slice(prefix);
                au.extend_from_slice(vcl);
                let st = stream_submit(d, t, null(), 0, au.as_ptr(), au.len());
                if st == 0 { Ok(()) } else { Err(st) }
            });
            return match queued {
                Ok(()) => 0,
                Err(st) if st > 0 => st,
                Err(_) => DECODE,
            };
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

unsafe fn active_target(d: *mut Driver, id: VAContextID) -> Result<*mut Surface, VAStatus> {
    if d.is_null() || id == 0 || (*d).context != id {
        return Err(CONTEXT);
    }
    let t = (*d).sub.target;
    if t.is_null() {
        return Err(PARAM);
    }
    if (*d).encoder_in_flight {
        return Err(BUSY);
    }
    Ok(t)
}

pub(super) unsafe fn publish_end_result(
    t: *mut Surface,
    status: VAStatus,
    release_transient: bool,
) {
    (*t).result = status;
    if status == DECODE {
        static WARNING: OnceLock<()> = OnceLock::new();
        WARNING.get_or_init(|| {
            log!(
                "cedarc: decode failed; CedarC exposes a frame-level error without \
                 macroblock coordinates; vaQuerySurfaceError reports one frame-level \
                 record with num_mb=0"
            );
        });
    }
    // Encoder-only dynamic targets are released after synchronous completion.
    // Decoder pools are supplied as external surfaces even when the VA context
    // was created with n=0, and later AUs still use them as references until
    // DestroyContext.
    if release_transient && !(*t).context_bound {
        (*t).bound = false;
    }
}

unsafe fn end(d: *mut Driver, id: VAContextID, guard: &mut Option<MutexGuard<'static, ()>>) -> VAStatus {
    let vpp = find_vpp_context(d, id);
    if !vpp.is_null() {
        return end_vpp(d, vpp);
    }
    let t = match active_target(d, id) {
        Ok(t) => t,
        Err(status) => return status,
    };
    let s = &raw mut (*d).sub;
    let c = codec((*d).profile);
    let status = if !(*d).enc.is_null() {
        encode::encode_picture(d, t, guard)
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
    } else if c == CC_CODEC_MPEG2 {
        submit_mpeg2(d, s, t)
    } else {
        submit_nals(d, s, t, c)
    };
    publish_end_result(t, status, !(*d).enc.is_null());
    clear_submission(s);
    status
}

unsafe fn finish_vpp(vpp: *mut VppContext, status: VAStatus) -> VAStatus {
    let target = (*vpp).submission.target;
    if !target.is_null() {
        (*target).vpp_target = status == 0;
        (*target).result = status;
    }
    clear_vpp_submission(vpp);
    status
}

unsafe fn end_vpp(d: *mut Driver, vpp: *mut VppContext) -> VAStatus {
    let submission = &raw mut (*vpp).submission;
    let target = (*submission).target;
    if target.is_null() || (*submission).source == 0 {
        return finish_vpp(vpp, PARAM);
    }
    let source = find_surface(d, (*submission).source);
    if source.is_null() {
        return finish_vpp(vpp, SURFACE);
    }
    if (*source).async_copying || (*target).async_copying {
        return finish_vpp(vpp, BUSY);
    }
    (*target).constructing = false;
    let identity = is_identity(&*submission, &*source, &*target);
    let status = if identity {
        objects::copy_surfaces_for_vpp(d, (*target).id, (*submission).source)
    } else if g2d::available() {
        objects::g2d_surfaces(
            d,
            vpp,
            (*target).id,
            (*submission).source,
            (*submission).source_region,
            (*submission).output_region,
            (*submission).transform_flags,
            (*submission).color_conversion,
        )
    } else {
        UNIMPLEMENTED
    };
    if status != 0 && !identity {
        VPP_BACKEND_WARNING.get_or_init(|| {
            log!(
                "cedarc: VideoProc G2D backend failed status={} \
                 source_rect={}x{}+{},{} output_rect={}x{}+{},{}",
                status,
                (*submission).source_region.width,
                (*submission).source_region.height,
                (*submission).source_region.x,
                (*submission).source_region.y,
                (*submission).output_region.width,
                (*submission).output_region.height,
                (*submission).output_region.x,
                (*submission).output_region.y,
            );
        });
    }
    finish_vpp(vpp, status)
}

pub(super) unsafe extern "C" fn end_picture(ctx: VADriverContextP, id: VAContextID) -> VAStatus {
    let mut guard = Some(lock());
    let d = state(ctx);
    let status = end(d, id, &mut guard);
    finish_call(d, id, status)
}

#[cfg(test)]
mod tests;
