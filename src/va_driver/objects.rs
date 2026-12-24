use super::*;
use crate::va_caps::{HEVC_MAX, HEVC_POOL_MAX};
use crate::va_objects as store;
use crate::surface::{allocate_upload, rgb_layout, upload_layout, CcBacking};
use std::os::fd::{IntoRawFd, OwnedFd};

// Examine each pin under the same lock that publishes it. Waiting on a
// process-wide counter would block unrelated displays and miss new copies
// between observing an idle counter and acquiring LOCK.
pub(super) unsafe fn lock_surface_idle(
    ctx: VADriverContextP,
    id: VASurfaceID,
) -> MutexGuard<'static, ()> {
    wait_for_work(lock(), VA_TIMEOUT_INFINITE as u64, || {
        let s = find_surface(state(ctx), id);
        !s.is_null() && (*s).async_copying
    })
}

unsafe fn lock_buffer_idle(ctx: VADriverContextP, id: VABufferID) -> MutexGuard<'static, ()> {
    wait_for_work(lock(), VA_TIMEOUT_INFINITE as u64, || {
        let b = find_buffer(state(ctx), id);
        !b.is_null() && (*b).copying
    })
}

unsafe fn import_prime_surface(
    backing: *mut cc_backing,
    width: u32,
    height: u32,
    desc: *const VASurfaceAttribExternalBuffers,
) -> VAStatus {
    if desc.is_null() {
        return PARAM;
    }
    let d = &*desc;
    if (width, height) != crate::encode_config::ENC_UHD
        || d.pixel_format != VA_FOURCC_NV12
        || (d.width, d.height) != (width, height)
        || d.data_size != crate::encode_config::ENC_UHD_SIZE
        || d.num_planes != 2
        || d.pitches[..2] != [crate::encode_config::ENC_UHD_PITCH; 2]
        || d.offsets[..2] != [0, crate::encode_config::ENC_UHD_UV_OFFSET]
        || d.buffers.is_null()
        || d.num_buffers != 1
        || d.flags != 0
    {
        return PARAM;
    }
    let fd = *d.buffers;
    if fd > i32::MAX as usize {
        return PARAM;
    }
    let mut prime: VADRMPRIMESurfaceDescriptor = std::mem::zeroed();
    prime.fourcc = VA_FOURCC_NV12;
    prime.width = width;
    prime.height = height;
    prime.num_objects = 1;
    prime.objects[0].fd = fd as i32;
    prime.objects[0].size = d.data_size;
    prime.num_layers = 1;
    prime.layers[0].drm_format = VA_FOURCC_NV12;
    prime.layers[0].num_planes = 2;
    prime.layers[0].pitch[..2].copy_from_slice(&d.pitches[..2]);
    prime.layers[0].offset[..2].copy_from_slice(&d.offsets[..2]);
    cc_surface_import(backing, width, height, &prime)
}

pub(super) unsafe extern "C" fn create_surfaces(
    ctx: VADriverContextP,
    format: u32,
    width: u32,
    height: u32,
    ids: *mut VASurfaceID,
    n: u32,
    attrs: *mut VASurfaceAttrib,
    nattrs: u32,
) -> VAStatus {
    let mut policy = MaybeUninit::<cc_rs_caps_surface_policy>::uninit();
    let status =
        cc_rs_caps_surface_creation(caps_snapshot(), format, width, height, policy.as_mut_ptr());
    if status != 0 {
        return status;
    }
    let policy = policy.assume_init();
    let can_import_prime =
        policy.memory_types & VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME != 0;
    let can_import_prime2 =
        policy.memory_types & VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2 != 0;
    if n == 0 || ids.is_null() || (nattrs != 0 && attrs.is_null()) {
        return PARAM;
    }
    if n as usize > MAX_SURFACES || nattrs > policy.max_attrs {
        return LIMIT;
    }
    let mut mem_type = None;
    let mut external: *mut c_void = null_mut();
    for i in 0..nattrs as usize {
        let a = attrs.add(i);
        if (*a).type_ == VASurfaceAttribExternalBufferDescriptor {
            if !external.is_null()
                || (*a).value.type_ != VAGenericValueTypePointer
                || (*a).value.value.p.is_null()
            {
                return PARAM;
            }
            external = (*a).value.value.p;
            continue;
        }
        if (*a).value.type_ != VAGenericValueTypeInteger {
            return ATTR;
        }
        let value = (*a).value.value.i as u32;
        match (*a).type_ {
            VASurfaceAttribPixelFormat if value != policy.fourcc => return FORMAT,
            VASurfaceAttribPixelFormat => {}
            VASurfaceAttribMemoryType => {
                if mem_type.is_some() {
                    return PARAM;
                }
                if value != VA_SURFACE_ATTRIB_MEM_TYPE_VA
                    && !(can_import_prime
                        && value == VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME)
                    && !(can_import_prime2
                        && value == VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2)
                {
                    return MEMORY;
                }
                mem_type = Some(value);
            }
            VASurfaceAttribUsageHint if value & !policy.usage == 0 => {}
            _ => return ATTR,
        }
    }
    let imported = match mem_type {
        Some(VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME) => {
            if external.is_null() || n != 1 {
                return PARAM;
            }
            true
        }
        Some(VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2) => {
            if external.is_null() {
                return PARAM;
            }
            true
        }
        Some(VA_SURFACE_ATTRIB_MEM_TYPE_VA) | None => {
            if !external.is_null() {
                return PARAM;
            }
            false
        }
        Some(_) => return MEMORY,
    };
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() || !have_ids(d, n) {
        return LIMIT;
    }
    let n = n as usize;
    if (*d).surfaces.iter().filter(|s| s.id == 0).count() < n {
        return LIMIT;
    }
    let mut backing = [cc_backing {
        fd: -1,
        size: 0,
        pitch: 0,
        uv_offset: 0,
        width: 0,
        height: 0,
    }; MAX_SURFACES];
    if imported {
        let status = if mem_type == Some(VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME) {
            import_prime_surface(
                &mut backing[0],
                width,
                height,
                external.cast::<VASurfaceAttribExternalBuffers>(),
            )
        } else {
            let descs = external.cast::<VADRMPRIMESurfaceDescriptor>();
            for k in 0..n {
                let status =
                    cc_surface_import(&mut backing[k], width, height, descs.add(k));
                if status != 0 {
                    for prev in backing[..k].iter_mut().rev() {
                        cc_surface_drop(prev);
                    }
                    return status;
                }
            }
            0
        };
        if status != 0 {
            for prev in backing[..n].iter_mut().rev() {
                cc_surface_drop(prev);
            }
            return status;
        }
    }
    for (k, slot) in (*d)
        .surfaces
        .iter_mut()
        .filter(|s| s.id == 0)
        .take(n)
        .enumerate()
    {
        (*d).last_id += 1;
        // Surface consists of integers, booleans, raw handles and C records.
        *slot = Surface {
            id: (*d).last_id,
            width,
            height,
            imported,
            backing: backing[k],
            ..std::mem::zeroed()
        };
        ids.add(k).write(slot.id);
    }
    0
}

pub(super) unsafe extern "C" fn create_surfaces_legacy(
    ctx: VADriverContextP,
    w: i32,
    h: i32,
    format: i32,
    n: i32,
    ids: *mut VASurfaceID,
) -> VAStatus {
    if w < 0 || h < 0 || format < 0 || n < 0 {
        return PARAM;
    }
    create_surfaces(
        ctx,
        format as u32,
        w as u32,
        h as u32,
        ids,
        n as u32,
        null_mut(),
        0,
    )
}

pub(super) unsafe extern "C" fn destroy_surfaces(
    ctx: VADriverContextP,
    ids: *mut VASurfaceID,
    n: i32,
) -> VAStatus {
    if ids.is_null() || n <= 0 || n as usize > MAX_SURFACES {
        return PARAM;
    }
    let mut guard = lock();
    loop {
        let d = state(ctx);
        if d.is_null() {
            return DISPLAY;
        }
        let mut slots = [null_mut(); MAX_SURFACES];
        let mut need_idle = false;
        for i in 0..n as usize {
            let s = find_surface(d, *ids.add(i));
            if s.is_null() {
                return SURFACE;
            }
            if (*s).async_copying {
                need_idle = true;
            }
            if (*s).bound
                || (*s).context_bound
                || (*s).constructing
                || upload_leased(s)
                || submit::vpp_owns_surface(d, s)
            {
                return BUSY;
            }
            if slots[..i].contains(&s) {
                return PARAM;
            }
            if (*d).encoder_in_flight && (upload_owned(s) || (*s).imported) {
                need_idle = true;
            }
            slots[i] = s;
        }
        if need_idle {
            guard = WORK_DONE.wait(guard).unwrap_or_else(|e| e.into_inner());
            continue;
        }
        for &s in &slots[..n as usize] {
            retire_upload_mapping(d, s);
            purge_cpu_map(s);
            cc_surface_drop(&raw mut (*s).backing);
            s.write(std::mem::zeroed());
        }
        return 0;
    }
}

pub(super) unsafe fn target_size_matches(
    s: *const Surface,
    w: u32,
    h: u32,
    c: cc_codec_id,
) -> bool {
    if c == CC_CODEC_MPEG4 {
        return crate::va_caps::cc_rs_mpeg4_target_size(w, h, (*s).width, (*s).height);
    }
    let padding = c != CC_CODEC_H264;
    ((*s).width == w || (padding && (*s).width == w.wrapping_add(31) & !31))
        && ((*s).height == h || (padding && (*s).height == h.wrapping_add(31) & !31))
}

pub(super) unsafe fn imported_uhd_decode_target(
    s: *const Surface,
    encode: bool,
    width: u32,
    height: u32,
) -> bool {
    !encode && unsafe { (*s).imported } && width >= 3840 && height >= 2160
}

pub(super) unsafe fn split10(s: *const Surface) -> bool {
    !(*s).imported && ((*s).backing.fd < 0 || (*s).backing.size >= CC_VP9_P2_RESERVE)
}

pub(super) unsafe fn hevc_main8_surface(s: *const Surface) -> bool {
    let (w, h) = ((*s).width, (*s).height);
    if !matches!((w, h), HEVC_MAX | HEVC_POOL_MAX)
        || (*s).imported
        || (*s).legacy_decoded
        || (*s).vp9_p2_target
        || (*s).hevc_main10_target
        || upload_owned(s)
        || upload_leased(s)
    {
        return false;
    }
    let b = (*s).backing;
    // The pure layout helper shares the normal NV12 allocator's geometry.
    // Check any existing backing precisely, including its aligned UV offset.
    b.fd < 0
        || crate::surface::upload_layout(w, h).is_ok_and(|layout| {
            (b.width, b.height, b.pitch, b.uv_offset, b.size)
                == (w, h, layout.pitch, layout.uv_offset, layout.size)
        })
}

impl Surface {
    // The UHD FBM stores up to 2176 rows. Padding and split-10 low bits
    // are never part of a client-visible NV12 image.
    pub(super) fn visible_size(&self) -> (u32, u32) {
        if self.hevc_main8_target || self.hevc_main10_target {
            HEVC_MAX
        } else if self.vp9_p2_target {
            (CC_VP9_P2_WIDTH, CC_VP9_P2_HEIGHT)
        } else {
            (self.width, self.height)
        }
    }
}

pub(super) unsafe fn check_copy_source(s: *const Surface) -> Result<(), VAStatus> {
    if (*s).constructing || (*s).upload_state == UploadState::CmaNeedsWrite {
        return Err(BUSY);
    }
    if (*s).result != 0 {
        return Err((*s).result);
    }
    let split = (*s).hevc_main10_target || (*s).vp9_p2_target;
    if (((*s).hevc_main8_target || split) && (*s).token <= 0)
        || ((*s).hevc_main8_target && !hevc_main8_surface(s))
        || (split && !split10(s))
        || ((*s).vp9_p2_target && (*s).vp9_generation <= 0)
    {
        return Err(DECODE);
    }
    Ok(())
}

pub(super) unsafe extern "C" fn create_context(
    ctx: VADriverContextP,
    cfg_id: VAConfigID,
    width: i32,
    height: i32,
    flags: i32,
    targets: *mut VASurfaceID,
    n: i32,
    id: *mut VAContextID,
) -> VAStatus {
    if id.is_null()
        || width < 0
        || height < 0
        || n < 0
        || n as usize > MAX_SURFACES
        || (n != 0 && targets.is_null())
    {
        return PARAM;
    }
    if (flags as u32) & !VA_PROGRESSIVE != 0 {
        return FLAG;
    }
    let _lock = lock();
    let d = state(ctx);
    let Some(cfg) = config(d, cfg_id) else {
        return CONFIG;
    };
    if !(*d).sub.target.is_null() || has_active_vpp_submission(d) {
        return BUSY;
    }
    let (w, h) = (width as u32, height as u32);
    let encode = encode_entrypoint(cfg.entrypoint);
    if !cc_rs_caps_context_size(cfg.profile, encode, w, h) {
        return RESOLUTION;
    }
    if video_proc_profile(cfg.profile) {
        if n != 0 {
            return PARAM;
        }
        let vpp = free_vpp_context_slot(d);
        if vpp.is_null() || !have_ids(d, 1) {
            return LIMIT;
        }
        (*d).last_id += 1;
        (*vpp).id = (*d).last_id;
        id.write((*vpp).id);
        return 0;
    }
    let c = codec(cfg.profile);
    if (*d).context != 0 || !have_ids(d, 1) {
        return LIMIT;
    }
    let p2 = cfg.profile == VAProfileVP9Profile2;
    let hevc8 = !encode && cfg.profile == VAProfileHEVCMain;
    let hevc10 = cfg.profile == VAProfileHEVCMain10;
    let mut slots = [null_mut(); MAX_SURFACES];
    for (i, slot) in slots[..n as usize].iter_mut().enumerate() {
        let s = find_surface(d, *targets.add(i));
        if s.is_null()
            || (*s).async_copying
            || (*s).legacy_exported
            || imported_uhd_decode_target(s, encode, w, h)
            || (!encode
                && ((*s).enc_reconstruction_owner != 0 || upload_owned(s) || upload_leased(s)))
            || ((*s).hevc_main8_target && !hevc8)
            || (hevc8 && !hevc_main8_surface(s))
            || ((p2 || hevc10) && !split10(s))
            || !target_size_matches(s, w, h, if encode { CC_CODEC_H264 } else { c })
        {
            return SURFACE;
        }
        *slot = s;
    }
    if encode {
        let status = cc_va_enc_create(
            &raw mut (*d).enc,
            cfg.profile,
            cfg.entrypoint,
            cfg.rate_control,
            0,
            w,
            h,
        );
        if status != 0 {
            return status;
        }
    } else {
        let dest = &raw mut (*d).decoder;
        let r = if !stream_mode() {
            cc_open(dest, w, h)
        } else if p2 {
            cc_stream_open_vp9_p2(dest, w, h)
        } else if hevc8 {
            cc_stream_open_hevc_main8(dest, w, h)
        } else if hevc10 {
            cc_stream_open_hevc_main10(dest, w, h)
        } else if cfg.profile == VAProfileMPEG4AdvancedSimple {
            crate::cedar_decoder::stream_open_mpeg4_asp(dest.cast(), w, h)
        } else if c == CC_CODEC_H264 || c == CC_CODEC_H265 {
            cc_stream_open(dest, w, h, i32::from(c == CC_CODEC_H265))
        } else {
            cc_stream_open_codec(dest, w, h, c)
        };
        if r != 0 {
            (*d).decoder = null_mut();
            return OPERATION;
        }
    }
    (*d).width = w;
    (*d).height = h;
    (*d).profile = cfg.profile;
    (*d).last_id += 1;
    (*d).context = (*d).last_id;
    id.write((*d).context);
    for &s in &slots[..n as usize] {
        (*s).bound = true;
        (*s).context_bound = true;
        if hevc8 {
            (*s).hevc_main8_target = true;
            (*s).token = 0;
        }
        if hevc10 {
            (*s).hevc_main10_target = true;
            (*s).token = 0;
        }
        if p2 {
            (*s).vp9_p2_target = true;
            (*s).vp9_generation = 0;
        }
    }
    0
}

unsafe fn view(b: *mut Buffer) -> store::BufferView {
    store::BufferView {
        capacity_bytes: (*b).size as usize * (*b).capacity as usize,
        data: &raw mut (*b).data,
        mapped: &raw mut (*b).mapped,
        pin: (&raw mut (*b).pin).cast(),
        pin_owner: if (*b).pin.is_null() {
            null_mut()
        } else {
            (&raw mut (*(*b).pin).owner).cast()
        },
    }
}

unsafe extern "C" fn coded_map(b: *mut store::CodedBuffer, p: *mut *mut c_void) -> VAStatus {
    cc_va_enc_coded_map(b.cast(), p)
}
unsafe extern "C" fn coded_unmap(b: *mut store::CodedBuffer) -> VAStatus {
    cc_va_enc_coded_unmap(b.cast())
}
unsafe fn coded(b: *mut Buffer) -> *mut store::CodedBuffer {
    if (*b).ty == VAEncCodedBufferType {
        (&raw mut (*b).coded).cast()
    } else {
        null_mut()
    }
}

unsafe fn discard_buffer(d: *mut Driver, b: *mut Buffer, force: bool) -> VAStatus {
    if b.is_null() {
        return BUFFER;
    }
    if !force && ((*b).encoding || (*b).copying) {
        return BUSY;
    }
    let status = store::cc_rs_buffer_drop(&view(b), &raw mut (*d).buffer_bytes, force);
    if status == 0 {
        b.write(std::mem::zeroed());
    }
    status
}

unsafe fn clear_context(d: *mut Driver) {
    let context = (*d).context;
    if context == 0 {
        return;
    }
    let encoding = !(*d).enc.is_null();
    if (stream_mode() || encoding) && !(*d).sub.target.is_null() {
        (*(*d).sub.target).result = if encoding { ENCODE } else { DECODE };
    }
    clear_submission(&raw mut (*d).sub);
    let buffers = (&raw mut (*d).buffers).cast::<Buffer>();
    for i in 0..MAX_BUFFERS {
        let b = buffers.add(i);
        if (*b).id != 0 && ((*b).context == 0 || (*b).context == context) {
            discard_buffer(d, b, true);
        }
    }
    let surfaces = (&raw mut (*d).surfaces).cast::<Surface>();
    for i in 0..MAX_SURFACES {
        let s = surfaces.add(i);
        if !(*s).frame.picture.is_null() {
            cc_release((*d).decoder, &raw mut (*s).frame);
        }
        (*s).frame = std::mem::zeroed();
        // An unrelated encoder context must not invalidate a completed decode.
        if (encoding && (*s).bound) || (*s).constructing || (*s).result != 0 || (*s).token <= 0 {
            (*s).token = 0;
        }
        (*s).bound = false;
        (*s).context_bound = false;
        (*s).vp8_generation = 0;
        if !stream_mode() && !encoding {
            (*s).result = 0;
        }
    }
    if encoding {
        close_encoder(d);
        cc_va_enc_destroy((*d).enc);
        (*d).enc = null_mut();
        for s in &mut (*d).surfaces {
            if s.enc_reconstruction_owner == context {
                // Retire the private reference; the VA surface still has no pixels.
                s.enc_reconstruction_owner = 0;
            }
        }
    }
    if !(*d).decoder.is_null() {
        if stream_mode() {
            cc_stream_close((*d).decoder);
        } else {
            cc_close((*d).decoder);
        }
    }
    (*d).decoder = null_mut();
    (*d).context = 0;
    #[cfg(feature = "hevc")]
    {
        (*d).hevc_main8_ps_cache = None;
    }
    invalidate_vp8(d);
    (*d).vp9_generation = 0;
    invalidate_mpeg2(d);
    invalidate_mpeg4(d);
}

unsafe fn clear_vpp_context(d: *mut Driver, vpp: *mut VppContext) {
    let context = (*vpp).id;
    clear_vpp_submission(vpp);
    let buffers = (&raw mut (*d).buffers).cast::<Buffer>();
    for i in 0..MAX_BUFFERS {
        let b = buffers.add(i);
        if (*b).id != 0 && (*b).context == context {
            discard_buffer(d, b, true);
        }
    }
    if (*vpp).temp.size != 0 {
        cc_surface_drop(&raw mut (*vpp).temp);
    }
    if (*vpp).rgb_temp.size != 0 {
        cc_surface_drop(&raw mut (*vpp).rgb_temp);
    }
    reset_vpp_context_slot(vpp);
}

pub(super) unsafe extern "C" fn destroy_context(
    ctx: VADriverContextP,
    id: VAContextID,
) -> VAStatus {
    let mut guard = lock();
    loop {
        let d = state(ctx);
        if d.is_null() || id == 0 {
            return CONTEXT;
        }
        if (*d).buffers.iter().any(|b| b.context == id && b.copying) {
            guard = WORK_DONE.wait(guard).unwrap_or_else(|e| e.into_inner());
            continue;
        }
        let vpp = find_vpp_context(d, id);
        if !vpp.is_null() {
            let buffers = (&raw mut (*d).buffers).cast::<Buffer>();
            if (0..MAX_BUFFERS)
                .map(|i| buffers.add(i))
                .any(|b| (*b).id != 0 && (*b).context == id && (*b).mapped)
            {
                return BUSY;
            }
            let surfaces = (&raw mut (*d).surfaces).cast::<Surface>();
            if (0..MAX_SURFACES).any(|i| (*surfaces.add(i)).surface_locked) {
                return BUSY;
            }
            clear_vpp_context(d, vpp);
            return 0;
        }
        if (*d).context != id {
            return CONTEXT;
        }
        if has_active_vpp_submission(d) {
            return BUSY;
        }
        if (*d).encoder_in_flight {
            guard = wait_encoder_idle(ctx, guard);
            continue;
        }
        let slots = (&raw mut (*d).buffers).cast::<Buffer>();
        if (0..MAX_BUFFERS).any(|i| (*slots.add(i)).context == id && (*slots.add(i)).mapped) {
            return BUSY;
        }
        let surfaces = (&raw mut (*d).surfaces).cast::<Surface>();
        if (0..MAX_SURFACES).any(|i| (*surfaces.add(i)).surface_locked) {
            return BUSY;
        }
        clear_context(d);
        return 0;
    }
}

fn decode_layout(c: cc_codec_id, ty: VABufferType, size: u32, n: u32) -> VAStatus {
    macro_rules! sizes {
        ($p:ty, $iq:ty, $s:ty) => {
            (size_of::<$p>(), size_of::<$iq>(), size_of::<$s>())
        };
    }
    let (pic, iq, slice) = match c {
        CC_CODEC_H264 => sizes!(
            VAPictureParameterBufferH264,
            VAIQMatrixBufferH264,
            VASliceParameterBufferH264
        ),
        CC_CODEC_H265 => sizes!(
            VAPictureParameterBufferHEVC,
            VAIQMatrixBufferHEVC,
            VASliceParameterBufferHEVC
        ),
        CC_CODEC_MPEG2 => sizes!(
            VAPictureParameterBufferMPEG2,
            VAIQMatrixBufferMPEG2,
            VASliceParameterBufferMPEG2
        ),
        CC_CODEC_MPEG4 => sizes!(
            VAPictureParameterBufferMPEG4,
            (),
            VASliceParameterBufferMPEG4
        ),
        CC_CODEC_JPEG => sizes!(
            VAPictureParameterBufferJPEGBaseline,
            VAIQMatrixBufferJPEGBaseline,
            VASliceParameterBufferJPEGBaseline
        ),
        CC_CODEC_VP8 => sizes!(
            VAPictureParameterBufferVP8,
            VAIQMatrixBufferVP8,
            VASliceParameterBufferVP8
        ),
        CC_CODEC_VP9 => sizes!(
            VADecPictureParameterBufferVP9,
            (),
            VASliceParameterBufferVP9
        ),
        _ => return PROFILE,
    };
    let size = size as usize;
    let good = match ty {
        VAPictureParameterBufferType => size == pic && n == 1,
        VAIQMatrixBufferType if iq != 0 => size == iq && n == 1,
        VAHuffmanTableBufferType if c == CC_CODEC_JPEG => {
            size == size_of::<VAHuffmanTableBufferJPEGBaseline>() && n == 1
        }
        VAProbabilityBufferType if c == CC_CODEC_VP8 => {
            size == size_of::<VAProbabilityDataBufferVP8>() && n == 1
        }
        VASliceParameterBufferType => {
            size == slice
                && n as usize
                    <= if matches!(c, CC_CODEC_VP8 | CC_CODEC_VP9 | CC_CODEC_MPEG4) {
                        1
                    } else {
                        MAX_SLICES
                    }
        }
        VASliceDataBufferType => {
            return if n as usize
                <= (if c == CC_CODEC_MPEG4 {
                    MPEG4_MAX_AU_BYTES
                } else {
                    MAX_AU_BYTES
                }) / size
            {
                0
            } else {
                LIMIT
            }
        }
        _ => return BUFFER_TYPE,
    };
    if good {
        0
    } else {
        PARAM
    }
}

fn vpp_buffer_layout(ty: VABufferType, size: u32, n: u32) -> VAStatus {
    if ty != VAProcPipelineParameterBufferType {
        return BUFFER_TYPE;
    }
    if size as usize != size_of::<VAProcPipelineParameterBuffer>() || n != 1 {
        return PARAM;
    }
    0
}

pub(super) unsafe extern "C" fn create_buffer(
    ctx: VADriverContextP,
    id: VAContextID,
    ty: VABufferType,
    size: u32,
    n: u32,
    data: *mut c_void,
    out: *mut VABufferID,
) -> VAStatus {
    if out.is_null() || size == 0 || n == 0 {
        return PARAM;
    }
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() || id == 0 {
        return CONTEXT;
    }
    let vpp = find_vpp_context(d, id);
    if id != (*d).context && vpp.is_null() {
        return CONTEXT;
    }
    let status = if !vpp.is_null() {
        vpp_buffer_layout(ty, size, n)
    } else if (*d).enc.is_null() {
        decode_layout(codec((*d).profile), ty, size, n)
    } else {
        cc_va_enc_buffer_layout((*d).profile, ty, size, n)
    };
    if status != 0 {
        return status;
    }
    if !have_ids(d, 1) {
        return LIMIT;
    }
    // An occupied slot can contain a coded segment still mapped by the
    // client. Read IDs without borrowing those slots, and write only a free one.
    let slots = (&raw mut (*d).buffers).cast::<Buffer>();
    let Some(b) = (0..MAX_BUFFERS)
        .map(|i| slots.add(i))
        .find(|&slot| (*slot).id == 0)
    else {
        return LIMIT;
    };
    let mut copy = null_mut();
    let status = store::cc_rs_buffer_alloc(
        size,
        n,
        data,
        &raw mut (*d).buffer_bytes,
        MAX_BUFFER_BYTES,
        &mut copy,
    );
    if status != 0 {
        return status;
    }
    (*d).last_id += 1;
    b.write(Buffer {
        id: (*d).last_id,
        context: id,
        ty,
        size,
        count: n,
        capacity: n,
        data: copy,
        ..std::mem::zeroed()
    });
    out.write((*d).last_id);
    0
}

pub(super) unsafe extern "C" fn buffer_num_elements(
    ctx: VADriverContextP,
    id: VABufferID,
    n: u32,
) -> VAStatus {
    let _lock = lock();
    let b = find_buffer(state(ctx), id);
    if b.is_null() {
        return BUFFER;
    }
    if (*b).mapped || (*b).copying || (*b).encoding {
        return BUSY;
    }
    if n == 0 || n > (*b).capacity {
        return PARAM;
    }
    (*b).count = n;
    0
}

pub(super) unsafe extern "C" fn map_buffer(
    ctx: VADriverContextP,
    id: VABufferID,
    out: *mut *mut c_void,
) -> VAStatus {
    map_buffer2(ctx, id, out, VA_MAPBUFFER_FLAG_DEFAULT)
}

pub(super) unsafe extern "C" fn map_buffer2(
    ctx: VADriverContextP,
    id: VABufferID,
    out: *mut *mut c_void,
    flags: u32,
) -> VAStatus {
    let access = match upload_access(flags) {
        Ok(access) => access,
        Err(status) => return status,
    };
    if out.is_null() {
        return PARAM;
    }
    let mut guard = Some(lock_buffer_idle(ctx, id));
    if let Some(status) = upload_map_buffer(ctx, id, out, access, &mut guard) {
        return status;
    }
    let d = state(ctx);
    let b = find_buffer(d, id);
    if b.is_null() {
        return BUFFER;
    }
    if (*b).encoding {
        return BUSY;
    }
    store::cc_rs_buffer_map(
        &view(b),
        (*d).profile == VAProfileVP8Version0_3,
        coded(b),
        coded_map,
        out,
    )
}

pub(super) unsafe extern "C" fn unmap_buffer(ctx: VADriverContextP, id: VABufferID) -> VAStatus {
    unmap_buffer_with(ctx, id, crate::surface::upload_end,
        |ptr, size| crate::surface::upload_munmap(ptr, size))
}

pub(super) unsafe fn unmap_buffer_with(
    ctx: VADriverContextP,
    id: VABufferID,
    end_sync: impl FnOnce(i32, crate::surface::UploadAccess) -> VAStatus,
    release_map: impl FnOnce(*mut c_void, u32) -> VAStatus,
) -> VAStatus {
    let _gate = lock_upload_unmap();
    let display = ctx as usize;
    if let Some(ticket) = take_upload_unmap(display, id) {
        // END/munmap require no Driver access. The gate and the live lease
        // preserve the backing while this thread is outside the public lock.
        let (end, unmapped) = ticket.run(end_sync, release_map);
        let mut guard = lock();
        if end != 0 || unmapped != 0 {
            guard = wait_encoder_idle(ctx, guard);
        }
        let _guard = guard;
        return ticket.commit(state(ctx), end, unmapped);
    }
    let mut guard = lock();
    // A concurrent map may have published its lease while we waited for LOCK.
    take_upload_unmap(display, id);
    let mut d = state(ctx);
    if !d.is_null() && (*d).encoder_in_flight && upload_unmap_needs_encoder_idle(d, id) {
        guard = wait_encoder_idle(ctx, guard);
        d = state(ctx);
    }
    let _guard = guard;
    if let Some(status) = upload_unmap_buffer_with(d, id, end_sync, release_map) {
        return status;
    }
    let b = find_buffer(d, id);
    if b.is_null() {
        return BUFFER;
    }
    if (*b).encoding || (*b).copying {
        return BUSY;
    }
    store::cc_rs_buffer_unmap(&view(b), coded(b), coded_unmap)
}

pub(super) unsafe extern "C" fn destroy_buffer(ctx: VADriverContextP, id: VABufferID) -> VAStatus {
    let _lock = lock_buffer_idle(ctx, id);
    let d = state(ctx);
    discard_buffer(d, find_buffer(d, id), false)
}

pub(super) unsafe extern "C" fn buffer_info(
    ctx: VADriverContextP,
    id: VABufferID,
    ty: *mut VABufferType,
    size: *mut u32,
    n: *mut u32,
) -> VAStatus {
    if ty.is_null() || size.is_null() || n.is_null() {
        return PARAM;
    }
    let _lock = lock();
    let d = state(ctx);
    if let Some(bytes) = upload_buffer_size(d, id) {
        ty.write(VAImageBufferType);
        size.write(bytes);
        n.write(1);
        return 0;
    }
    let b = find_buffer(d, id);
    if b.is_null() {
        return BUFFER;
    }
    ty.write((*b).ty);
    size.write((*b).size);
    n.write((*b).count);
    0
}

pub(super) unsafe extern "C" fn copy_objects(
    ctx: VADriverContextP,
    dst: *mut VACopyObject,
    src: *mut VACopyObject,
    option: VACopyOption,
) -> VAStatus {
    if ctx.is_null() || dst.is_null() || src.is_null() {
        return PARAM;
    }
    let bits = unsafe { option.bits };
    let sync = bits.va_copy_sync();
    if !matches!(sync, VA_EXEC_SYNC | VA_EXEC_ASYNC)
        || !matches!(
            bits.va_copy_mode(),
            VA_EXEC_MODE_DEFAULT | VA_EXEC_MODE_POWER_SAVING | VA_EXEC_MODE_PERFORMANCE
        )
        || bits.reserved() != 0
    {
        return PARAM;
    }
    let guard = lock();
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    let (dst_id, src_id, job) = match ((*dst).obj_type, (*src).obj_type) {
        (VACopyObjectSurface, VACopyObjectSurface) => {
            let dst_id = (*dst).object.surface_id;
            let src_id = (*src).object.surface_id;
            let dst = find_surface(d, dst_id);
            let src = find_surface(d, src_id);
            let status = prepare_surface_copy(d, dst, src, false, allocate_upload);
            if status != 0 {
                return status;
            }
            (*dst).async_copying = true;
            (*src).async_copying = true;
            let job = CopyJob::Surface {
                dst: (*dst).backing,
                src: (*src).backing,
                size: (*src).visible_size(),
            };
            (dst_id, src_id, job)
        }
        (VACopyObjectBuffer, VACopyObjectBuffer) => {
            let dst_id = (*dst).object.buffer_id;
            let src_id = (*src).object.buffer_id;
            let dst = find_buffer(d, dst_id);
            let src = find_buffer(d, src_id);
            if dst.is_null() || src.is_null() {
                return BUFFER;
            }
            if dst == src
                || (*dst).ty == VAEncCodedBufferType
                || (*dst).ty != (*src).ty
                || (*dst).size != (*src).size
                || (*dst).count != (*src).count
                || (*dst).capacity != (*src).capacity
                || (*dst).data.is_null()
                || (*src).data.is_null()
            {
                return PARAM;
            }
            for b in [dst, src] {
                if (*b).mapped || (*b).copying || (*b).encoding || !(*b).pin.is_null() {
                    return BUSY;
                }
            }
            // Buffer allocation bounded capacity * size. Copy only live elements.
            let bytes = (*dst).size as usize * (*dst).count as usize;
            if bytes == 0 {
                return PARAM;
            }
            (*dst).copying = true;
            (*src).copying = true;
            let job = CopyJob::Buffer {
                dst: (*dst).data as usize,
                src: (*src).data as usize,
                bytes,
            };
            (dst_id, src_id, job)
        }
        _ => return UNIMPLEMENTED,
    };

    // Both objects stay pinned across the unlocked copy. No client-provided
    // descriptor or VA object pointer is borrowed by the worker.
    let display = ctx as usize;
    if sync == VA_EXEC_ASYNC {
        let workers = (*d).copy_workers.get_or_insert_with(Default::default);
        for i in (0..workers.len()).rev() {
            if workers[i].is_finished() {
                let _ = workers.swap_remove(i).join();
            }
        }
        if let Ok(worker) = std::thread::Builder::new()
            .name("cedarc-va-copy".into())
            .spawn(move || {
                job.run(display, dst_id, src_id);
            })
        {
            workers.push(worker);
            return 0;
        }
        static FALLBACK: OnceLock<()> = OnceLock::new();
        FALLBACK.get_or_init(|| {
            log!("cedarc: async vaCopy thread unavailable; copying synchronously");
        });
    }
    drop(guard);
    job.run(display, dst_id, src_id)
}

#[derive(Clone, Copy)]
enum CopyJob {
    Surface { dst: cc_backing, src: cc_backing, size: (u32, u32) },
    Buffer { dst: usize, src: usize, bytes: usize },
}

impl CopyJob {
    unsafe fn run(self, display: usize, dst_id: u32, src_id: u32) -> VAStatus {
        let status = match self {
            Self::Buffer { src, dst, bytes } => {
                ptr::copy_nonoverlapping(src as *const u8, dst as *mut u8, bytes);
                0
            }
            Self::Surface { src, dst, size } => upload::copy_nv12(&src, (0, 0), &dst, (0, 0), size),
        };
        let _lock = lock();
        let d = state(display as VADriverContextP);
        match self {
            Self::Buffer { .. } => {
                (*find_buffer(d, dst_id)).copying = false;
                (*find_buffer(d, src_id)).copying = false;
            }
            Self::Surface { .. } => {
                let dst = find_surface(d, dst_id);
                finish_surface_copy(dst, status);
                (*dst).async_copying = false;
                (*find_surface(d, src_id)).async_copying = false;
            }
        }
        WORK_DONE.notify_all();
        status
    }
}

unsafe fn prepare_surface_copy(
    d: *mut Driver,
    dst: *mut Surface,
    src: *mut Surface,
    allow_active_vpp: bool,
    allocate: impl FnOnce(&CcBacking) -> Result<OwnedFd, VAStatus>,
) -> VAStatus {
    if dst.is_null() || src.is_null() {
        return SURFACE;
    }
    if dst == src {
        return PARAM;
    }
    if (*dst).async_copying || (*src).async_copying {
        return BUSY;
    }
    if (*src).image_owned
        || (*dst).image_owned
        || (*dst).vp9_p2_target
        || (*dst).hevc_main8_target
        || (*dst).hevc_main10_target
        || (*dst).legacy_decoded
        || !(*dst).frame.picture.is_null()
    {
        return MEMORY;
    }
    if (*src).constructing
        || (*dst).constructing
        || ((*dst).bound && !(*d).decoder.is_null())
        || (*src).surface_locked
        || (*dst).surface_locked
        || upload_leased(src)
        || upload_leased(dst)
        || upload_io_busy(src)
        || upload_io_busy(dst)
        || (*src).enc_reconstruction_owner != 0
        || (*dst).enc_reconstruction_owner != 0
        || (!allow_active_vpp
            && (submit::vpp_owns_surface(d, src) || submit::vpp_owns_surface(d, dst)))
        || (*dst).legacy_exported
        || (*d).encoder_in_flight
    {
        return BUSY;
    }
    if let Err(status) = check_copy_source(src) {
        return status;
    }
    if (*src).visible_size() != ((*dst).width, (*dst).height) {
        return RESOLUTION;
    }
    if (*src).width & 1 != 0 || (*src).height & 1 != 0 {
        return RESOLUTION;
    }
    if (*src).backing.fd < 0 {
        return SURFACE;
    }
    let sb = (*src).backing;
    if !g2d::valid_nv12_backing(&sb)
        || (*src).width > sb.width
        || (*src).height > sb.height
    {
        return RESOLUTION;
    }
    if (*dst).backing.fd < 0 {
        let layout = match upload_layout((*dst).width, (*dst).height) {
            Ok(layout) => layout,
            Err(status) => return status,
        };
        let fd = match allocate(&layout) {
            Ok(fd) => fd,
            Err(status) => return status,
        };
        (*dst).backing = cc_backing {
            fd: fd.into_raw_fd(),
            size: layout.size,
            pitch: layout.pitch,
            uv_offset: layout.uv_offset,
            width: layout.width,
            height: layout.height,
        };
        (*dst).upload_state = UploadState::CmaNeedsWrite;
    } else if !(*dst).imported && !upload_owned(dst) {
        return MEMORY;
    }
    0
}

pub(super) unsafe fn finish_surface_copy(dst: *mut Surface, status: VAStatus) -> VAStatus {
    if !(*dst).imported {
        (*dst).upload_state = if status == 0 {
            UploadState::CmaReady
        } else {
            UploadState::CmaNeedsWrite
        };
    }
    (*dst).token = 0;
    (*dst).result = status;
    status
}

pub(super) unsafe fn copy_surfaces_for_vpp(
    d: *mut Driver,
    dst_id: VASurfaceID,
    src_id: VASurfaceID,
) -> VAStatus {
    let dst = find_surface(d, dst_id);
    let src = find_surface(d, src_id);
    let status = prepare_surface_copy(d, dst, src, true, allocate_upload);
    if status != 0 {
        return status;
    }
    let size = (*src).visible_size();
    let status = upload::copy_nv12(&(*src).backing, (0, 0), &(*dst).backing, (0, 0), size);
    finish_surface_copy(dst, status)
}

unsafe fn ensure_vpp_temp(
    vpp: *mut VppContext,
    width: u32,
    height: u32,
) -> Result<cc_backing, VAStatus> {
    let layout = upload_layout(width, height)?;
    let backing = &raw mut (*vpp).temp;
    if (*backing).fd >= 0
        && (
            (*backing).size,
            (*backing).pitch,
            (*backing).uv_offset,
            (*backing).width,
            (*backing).height,
        ) == (
            layout.size,
            layout.pitch,
            layout.uv_offset,
            layout.width,
            layout.height,
        )
    {
        return Ok(*backing);
    }
    if (*backing).size != 0 {
        cc_surface_drop(backing);
    }
    let fd = allocate_upload(&layout)?;
    (*backing) = cc_backing {
        fd: fd.into_raw_fd(),
        size: layout.size,
        pitch: layout.pitch,
        uv_offset: layout.uv_offset,
        width: layout.width,
        height: layout.height,
    };
    Ok(*backing)
}

unsafe fn ensure_vpp_rgb_temp(
    vpp: *mut VppContext,
    width: u32,
    height: u32,
) -> Result<cc_backing, VAStatus> {
    let layout = rgb_layout(width, height)?;
    let backing = &raw mut (*vpp).rgb_temp;
    if (*backing).fd >= 0
        && (
            (*backing).size,
            (*backing).pitch,
            (*backing).width,
            (*backing).height,
        ) == (layout.size, layout.pitch, layout.width, layout.height)
    {
        return Ok(*backing);
    }
    if (*backing).size != 0 {
        cc_surface_drop(backing);
    }
    let fd = allocate_upload(&layout)?;
    (*backing) = cc_backing {
        fd: fd.into_raw_fd(),
        size: layout.size,
        pitch: layout.pitch,
        uv_offset: 0,
        width: layout.width,
        height: layout.height,
    };
    Ok(*backing)
}

fn csc_stage_size(
    dst_region: g2d::Rect,
    transform_flags: u32,
) -> (u32, u32) {
    if g2d::rotates_axes(transform_flags) {
        (dst_region.height, dst_region.width)
    } else {
        (dst_region.width, dst_region.height)
    }
}

unsafe fn g2d_color_convert(
    vpp: *mut VppContext,
    src: *const Surface,
    dst: *const Surface,
    src_region: g2d::Rect,
    dst_region: g2d::Rect,
    transform_flags: u32,
    conversion: g2d::ColorConversion,
) -> VAStatus {
    let (stage_width, stage_height) = csc_stage_size(dst_region, transform_flags);
    let stage = g2d::Rect {
        x: 0,
        y: 0,
        width: stage_width,
        height: stage_height,
    };
    let rgb = match ensure_vpp_rgb_temp(vpp, stage_width, stage_height) {
        Ok(backing) => backing,
        Err(status) => return status,
    };
    let converted =
        g2d::blit_nv12_to_rgb(&(*src).backing, src_region, &rgb, stage, conversion);
    if converted != 0 || transform_flags == 0 {
        return if converted == 0 {
            g2d::blit_rgb_to_nv12(
                &rgb,
                stage,
                &(*dst).backing,
                dst_region,
                conversion,
            )
        } else {
            converted
        };
    }

    let nv12 = match ensure_vpp_temp(vpp, stage_width, stage_height) {
        Ok(backing) => backing,
        Err(status) => return status,
    };
    let converted =
        g2d::blit_rgb_to_nv12(&rgb, stage, &nv12, stage, conversion);
    if converted == 0 {
        g2d::blit_nv12(
            &nv12,
            stage,
            &(*dst).backing,
            dst_region,
            transform_flags,
        )
    } else {
        converted
    }
}

pub(super) unsafe fn g2d_surfaces(
    d: *mut Driver,
    vpp: *mut VppContext,
    dst_id: VASurfaceID,
    src_id: VASurfaceID,
    src_region: g2d::Rect,
    dst_region: g2d::Rect,
    transform_flags: u32,
    color_conversion: Option<g2d::ColorConversion>,
) -> VAStatus {
    if d.is_null() || dst_id == src_id {
        return PARAM;
    }
    let dst = find_surface(d, dst_id);
    let src = find_surface(d, src_id);
    if dst.is_null() || src.is_null() {
        return SURFACE;
    }
    if (*src).image_owned
        || (*dst).image_owned
        || (*dst).vp9_p2_target
        || (*dst).hevc_main8_target
        || (*dst).hevc_main10_target
        || (*dst).legacy_decoded
        || !(*dst).frame.picture.is_null()
    {
        return MEMORY;
    }
    if (*src).constructing
        || (*dst).constructing
        || (*src).surface_locked
        || (*dst).surface_locked
        || upload_leased(src)
        || upload_leased(dst)
        || upload_io_busy(src)
        || upload_io_busy(dst)
        || (*src).enc_reconstruction_owner != 0
        || (*dst).enc_reconstruction_owner != 0
        || (*src).async_copying
        || (*dst).async_copying
        || (*dst).legacy_exported
        || (*d).encoder_in_flight
    {
        return BUSY;
    }
    if let Err(status) = check_copy_source(src) {
        return status;
    }
    if (*src).backing.fd < 0 {
        return SURFACE;
    }
    if (*dst).backing.fd < 0 {
        let layout = match upload_layout((*dst).width, (*dst).height) {
            Ok(layout) => layout,
            Err(status) => return status,
        };
        let fd = match allocate_upload(&layout) {
            Ok(fd) => fd,
            Err(status) => return status,
        };
        (*dst).backing = cc_backing {
            fd: fd.into_raw_fd(),
            size: layout.size,
            pitch: layout.pitch,
            uv_offset: layout.uv_offset,
            width: layout.width,
            height: layout.height,
        };
        (*dst).upload_state = UploadState::CmaNeedsWrite;
    } else if !(*dst).imported && !upload_owned(dst) {
        return MEMORY;
    }
    let src_identity = super::upload::backing_identity((*src).backing.fd);
    let dst_identity = super::upload::backing_identity((*dst).backing.fd);
    if src_identity.is_none() || dst_identity.is_none() || src_identity == dst_identity {
        return PARAM;
    }
    for (surface, backing) in [(src, &(*src).backing), (dst, &(*dst).backing)] {
        if !g2d::valid_nv12_backing(backing)
            || (*surface).width > backing.width
            || (*surface).height > backing.height
        {
            return RESOLUTION;
        }
    }
    let post_width = if g2d::rotates_axes(transform_flags) {
        src_region.height
    } else {
        src_region.width
    };
    let post_height = if g2d::rotates_axes(transform_flags) {
        src_region.width
    } else {
        src_region.height
    };
    let status = if let Some(conversion) = color_conversion {
        g2d_color_convert(
            vpp,
            src,
            dst,
            src_region,
            dst_region,
            transform_flags,
            conversion,
        )
    } else if transform_flags != 0
        && (post_width != dst_region.width || post_height != dst_region.height)
    {
        let (stage_width, stage_height) = if g2d::rotates_axes(transform_flags) {
            (dst_region.height, dst_region.width)
        } else {
            (dst_region.width, dst_region.height)
        };
        match ensure_vpp_temp(vpp, stage_width, stage_height) {
            Ok(temp) => {
                let stage = g2d::Rect {
                    x: 0,
                    y: 0,
                    width: stage_width,
                    height: stage_height,
                };
                let scaled =
                    g2d::blit_nv12(&(*src).backing, src_region, &temp, stage, 0);
                if scaled == 0 {
                    g2d::blit_nv12(
                        &temp,
                        stage,
                        &(*dst).backing,
                        dst_region,
                        transform_flags,
                    )
                } else {
                    scaled
                }
            }
            Err(status) => status,
        }
    } else {
        g2d::blit_nv12(
            &(*src).backing,
            src_region,
            &(*dst).backing,
            dst_region,
            transform_flags,
        )
    };
    finish_surface_copy(dst, status)
}

pub(super) unsafe extern "C" fn query_surface_status(
    ctx: VADriverContextP,
    id: VASurfaceID,
    out: *mut VASurfaceStatus,
) -> VAStatus {
    if out.is_null() {
        return PARAM;
    }
    let _lock = lock();
    let s = find_surface(state(ctx), id);
    if s.is_null() {
        return SURFACE;
    }
    // Status reports pending work only. Completion errors are surfaced by
    // vaSyncSurface and can be queried through vaQuerySurfaceError.
    out.write(if (*s).constructing || (*s).async_copying {
        VASurfaceRendering
    } else {
        VASurfaceReady
    });
    0
}

pub(super) unsafe extern "C" fn query_surface_error(
    ctx: VADriverContextP,
    id: VASurfaceID,
    error_status: VAStatus,
    error_info: *mut *mut c_void,
) -> VAStatus {
    if error_info.is_null() {
        return PARAM;
    }
    error_info.write(null_mut());
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() {
        return DISPLAY;
    }
    let surface = find_surface(d, id);
    if surface.is_null() {
        return SURFACE;
    }
    // The API uses a status=-1 record as the end of the error-detail array.
    // CedarC reports a frame-level decode failure without MB coordinates.
    static NO_DETAILS: [VASurfaceDecodeMBErrors; 1] = [VASurfaceDecodeMBErrors {
        status: -1,
        start_mb: 0,
        end_mb: 0,
        decode_error_type: VADecodeSliceMissing as u32,
        num_mb: 0,
        va_reserved: [0; 3],
    }];
    static FRAME_DECODE_ERROR: [VASurfaceDecodeMBErrors; 2] = [
        VASurfaceDecodeMBErrors {
            status: 0,
            start_mb: 0,
            end_mb: 0,
            decode_error_type: VADecodeMBError as u32,
            num_mb: 0,
            va_reserved: [0; 3],
        },
        VASurfaceDecodeMBErrors {
            status: -1,
            start_mb: 0,
            end_mb: 0,
            decode_error_type: VADecodeSliceMissing as u32,
            num_mb: 0,
            va_reserved: [0; 3],
        },
    ];
    let details = if error_status == DECODE && (*surface).result == DECODE {
        (&raw const FRAME_DECODE_ERROR[0])
    } else {
        (&raw const NO_DETAILS[0])
    };
    error_info.write(details.cast_mut().cast::<c_void>());
    0
}

pub(super) unsafe extern "C" fn sync_surface2(
    ctx: VADriverContextP,
    id: VASurfaceID,
    timeout: u64,
) -> VAStatus {
    let Some(_guard) = sync_work(timeout, || {
        let d = state(ctx);
        let s = find_surface(d, id);
        !s.is_null() && ((*s).async_copying || ((*s).constructing && (*d).encoder_in_flight))
    }) else {
        return TIMEOUT;
    };
    let s = find_surface(state(ctx), id);
    if s.is_null() {
        return SURFACE;
    }
    if (*s).async_copying {
        return if timeout == 0 { BUSY } else { TIMEOUT };
    }
    if (*s).result != 0 {
        return (*s).result;
    }
    if !(*s).constructing {
        0
    } else if timeout == 0 {
        BUSY
    } else {
        TIMEOUT
    }
}

pub(super) unsafe extern "C" fn sync_surface(ctx: VADriverContextP, id: VASurfaceID) -> VAStatus {
    sync_surface2(ctx, id, VA_TIMEOUT_INFINITE as u64)
}

pub(super) unsafe extern "C" fn sync_buffer(
    ctx: VADriverContextP,
    id: VABufferID,
    timeout: u64,
) -> VAStatus {
    let Some(_guard) = sync_work(timeout, || {
        let b = find_buffer(state(ctx), id);
        !b.is_null() && ((*b).copying || (*b).encoding)
    }) else {
        return TIMEOUT;
    };
    let b = find_buffer(state(ctx), id);
    if b.is_null() {
        BUFFER
    } else if !(*b).copying && !(*b).encoding {
        0
    } else if timeout == 0 {
        BUSY
    } else {
        TIMEOUT
    }
}

unsafe fn vpp_export_backing(s: *const Surface) -> Option<cc_backing> {
    if !(*s).vpp_target || (*s).upload_state != UploadState::CmaReady {
        return None;
    }
    let layout = upload_layout((*s).width, (*s).height).ok()?;
    let b = (*s).backing;
    ((b.fd >= 0)
        && (b.width, b.height, b.pitch, b.uv_offset, b.size)
            == (
                layout.width,
                layout.height,
                layout.pitch,
                layout.uv_offset,
                layout.size,
            ))
    .then_some(b)
}

/// Standard `vaExportSurfaceHandle` flag shape: at least one access bit, no
/// unknown bits and at most one layer flag. Clients such as GstVA request
/// `VA_EXPORT_SURFACE_SEPARATE_LAYERS | VA_EXPORT_SURFACE_READ_WRITE`; the
/// per-surface read-only restriction for split-10 views is applied by the
/// caller once the surface is known.
fn export_flags_shaped(flags: u32) -> bool {
    let access = VA_EXPORT_SURFACE_READ_ONLY | VA_EXPORT_SURFACE_WRITE_ONLY;
    let layers = VA_EXPORT_SURFACE_SEPARATE_LAYERS | VA_EXPORT_SURFACE_COMPOSED_LAYERS;
    flags & access != 0 && flags & !(access | layers) == 0 && flags & layers != layers
}

pub(super) unsafe extern "C" fn export_surface(
    ctx: VADriverContextP,
    id: VASurfaceID,
    mem: u32,
    flags: u32,
    out: *mut c_void,
) -> VAStatus {
    if out.is_null() {
        return PARAM;
    }
    if mem != VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2 {
        return MEMORY;
    }
    if !export_flags_shaped(flags) {
        return FLAG;
    }
    let _lock = lock_surface_idle(ctx, id);
    let d = state(ctx);
    let s = find_surface(d, id);
    if s.is_null() || (*s).enc_reconstruction_owner != 0 {
        return SURFACE;
    }
    if (*s).surface_locked {
        return BUSY;
    }
    if (*s).constructing || upload_leased(s) {
        return BUSY;
    }
    if (*s).imported {
        if upload_owned(s)
            || (*s).legacy_decoded
            || (*s).legacy_exported
            || !(*s).frame.picture.is_null()
            || !g2d::valid_nv12_backing(&(*s).backing)
        {
            return MEMORY;
        }
        let view = cc_backing {
            width: (*s).width,
            height: (*s).height,
            ..(*s).backing
        };
        return cc_surface_export(&view, flags, out.cast());
    }
    if upload_owned(s) {
        if (*s).vpp_target {
            if flags & VA_EXPORT_SURFACE_WRITE_ONLY != 0 {
                return FLAG;
            }
            let Some(b) = vpp_export_backing(s) else {
                return BUSY;
            };
            return cc_surface_export(&b, flags, out.cast());
        }
        let (w, h) = crate::encode_config::ENC_UHD;
        let b = (*s).backing;
        if !uhd_import_enabled() {
            return MEMORY;
        }
        if flags & VA_EXPORT_SURFACE_READ_ONLY == 0 {
            return FLAG;
        }
        if (*s).upload_state != UploadState::CmaReady
            || b.fd < 0
            || (b.width, b.height, b.pitch, b.uv_offset, b.size)
                != (
                    w,
                    h,
                    crate::encode_config::ENC_UHD_PITCH,
                    crate::encode_config::ENC_UHD_UV_OFFSET,
                    crate::encode_config::ENC_UHD_SIZE,
                )
        {
            return MEMORY;
        }
        if uhd_prime1_fallback_enabled() {
            static WARN: OnceLock<()> = OnceLock::new();
            WARN.get_or_init(|| {
                use std::io::Write;
                let _ = writeln!(
                    std::io::stderr(),
                    "cedarc: diagnostic exact-UHD export fallback to \
                     vaAcquireBufferHandle/PRIME 1"
                );
            });
            return UNIMPLEMENTED;
        }
        let view = cc_backing {
            width: w,
            height: h,
            ..b
        };
        return cc_surface_export(&view, flags, out.cast());
    }
    let out = out.cast::<VADRMPRIMESurfaceDescriptor>();
    let split = (*s).vp9_p2_target || (*s).hevc_main10_target;
    if split || (*s).hevc_main8_target {
        // A completed surface can outlive its decoder and overlap a new context.
        if split && flags & VA_EXPORT_SURFACE_WRITE_ONLY != 0 {
            return FLAG;
        }
        if (*s).backing.fd < 0 || check_copy_source(s).is_err() {
            return DECODE;
        }
        let (width, height) = (*s).visible_size();
        let view = cc_backing { width, height, ..(*s).backing };
        return cc_surface_export(&view, flags, out);
    }
    if (*d).context != 0 && (*d).enc.is_null() && (*s).token <= 0
        && matches!((*d).profile, VAProfileHEVCMain | VAProfileHEVCMain10 | VAProfileVP9Profile2)
    {
        // Do not preallocate an ordinary NV12 backing for a pending UHD target.
        return DECODE;
    }
    if stream_mode() {
        let status = cc_surface_alloc(&raw mut (*s).backing, (*s).width, (*s).height);
        return if status == 0 {
            cc_surface_export(&raw const (*s).backing, flags, out)
        } else {
            status
        };
    }
    let f = &(*s).frame;
    if f.picture.is_null() {
        return SURFACE;
    }
    let view = cc_backing {
        fd: f.fd,
        size: f.size,
        pitch: f.pitch,
        uv_offset: f.uv_offset,
        width: f.width,
        height: f.height,
    };
    let status = cc_surface_export(&view, flags, out);
    if status == 0 {
        (*s).legacy_exported = true;
    }
    status
}

pub(super) unsafe extern "C" fn terminate(ctx: VADriverContextP) -> VAStatus {
    let _gate = lock_upload_unmap();
    let _lock = wait_for_work(lock(), VA_TIMEOUT_INFINITE as u64, || {
        let d = state(ctx);
        !d.is_null() && ((*d).encoder_in_flight
            || (*d).surfaces.iter().any(|s| s.async_copying)
            || (*d).buffers.iter().any(|b| b.copying))
    });
    clear_upload_unmaps(ctx as usize);
    let d = state(ctx);
    if !d.is_null() {
        // Clearing a pin precedes thread exit. libva can unload us immediately
        // after terminate, so wait for the workers to leave the driver as well.
        if let Some(workers) = (*d).copy_workers.take() {
            for worker in *workers {
                let _ = worker.join();
            }
        }
        cleanup_uploads(d);
        let vpp_slots = (&raw mut (*d).vpp_contexts).cast::<VppContext>();
        for slot in 0..MAX_VPP_CONTEXTS {
            let vpp = vpp_slots.add(slot);
            if (*vpp).id != 0 {
                clear_vpp_context(d, vpp);
            }
        }
        g2d::release_device();
        clear_context(d);
        let slots = (&raw mut (*d).surfaces).cast::<Surface>();
        for i in 0..MAX_SURFACES {
            let s = slots.add(i);
            if (*s).id != 0 {
                cc_surface_drop(&raw mut (*s).backing);
            }
        }
        if (*d).image_cache.size != 0 {
            cc_surface_drop(&raw mut (*d).image_cache);
        }
        #[cfg(feature = "hevc")]
        {
            if std::env::var_os("LIBVA_CEDARC_HEVC_PS_STATS")
                .is_some_and(|value| value == "1")
            {
                if let Some(cache) = (*d).hevc_main10_reordered_ps_cache.as_ref() {
                    let (hits, misses) = cache.stats();
                    log!(
                        "cedarc HEVC Main10 PS cache: hits={hits} misses={misses}"
                    );
                }
            }
            let _ = (*d).hevc_main8_ps_cache.take();
            let _ = (*d).hevc_main10_reordered_ps_cache.take();
        }
        free(d.cast());
        (*ctx).pDriverData = null_mut();
    }
    0
}

// A zero-timeout poll can fail at try_lock before inspecting the object.
// Only retry that outcome when unrelated tests share the driver lock.
#[cfg(test)]
pub(super) fn poll_object(mut poll: impl FnMut() -> VAStatus) -> VAStatus {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let status = poll();
        if status != TIMEOUT || Instant::now() >= deadline {
            return status;
        }
        std::thread::yield_now();
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;
    use crate::surface::UploadAccess;
    use std::os::fd::RawFd;

    unsafe fn copy_surfaces_with(
        d: *mut Driver,
        allow_active_vpp: bool,
        dst_id: VASurfaceID,
        src_id: VASurfaceID,
        allocate: impl FnOnce(&CcBacking) -> Result<OwnedFd, VAStatus>,
        map: impl FnMut(RawFd, u32, UploadAccess) -> Result<*mut c_void, VAStatus>,
        end: impl FnMut(RawFd, UploadAccess) -> VAStatus,
        unmap: impl FnMut(*mut c_void, u32) -> VAStatus,
    ) -> VAStatus {
        let dst = find_surface(d, dst_id);
        let src = find_surface(d, src_id);
        let status = prepare_surface_copy(d, dst, src, allow_active_vpp, allocate);
        if status != 0 {
            return status;
        }
        let status = upload::copy_nv12_with(
            &(*src).backing, (0, 0), &(*dst).backing, (0, 0),
            (*src).visible_size(), map, end, unmap,
        );
        finish_surface_copy(dst, status)
    }

    #[test]
    fn standard_clients_get_shaped_flags() {
        let read_only = VA_EXPORT_SURFACE_READ_ONLY;
        let read_write = VA_EXPORT_SURFACE_READ_WRITE;
        let write_only = VA_EXPORT_SURFACE_WRITE_ONLY;
        let separate = VA_EXPORT_SURFACE_SEPARATE_LAYERS;
        let composed = VA_EXPORT_SURFACE_COMPOSED_LAYERS;
        // GstVA's modifier probe: SEPARATE_LAYERS | READ_WRITE.
        assert!(export_flags_shaped(separate | read_write));
        assert!(export_flags_shaped(separate | read_only));
        assert!(export_flags_shaped(composed | read_write));
        assert!(export_flags_shaped(read_only));
        assert!(export_flags_shaped(write_only));
        // Rejected shapes stay rejected.
        assert!(!export_flags_shaped(0));
        assert!(!export_flags_shaped(separate));
        assert!(!export_flags_shaped(separate | composed | read_only));
        assert!(!export_flags_shaped(separate | read_write | 0x10));
    }

    #[test]
    fn read_only_views_reject_both_write_access_modes() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            let s = &raw mut (*d).surfaces[0];
            (*s).id = 1;
            let mut desc: VADRMPRIMESurfaceDescriptor = std::mem::zeroed();
            for (hevc, vp9, vpp) in [(true, false, false), (false, true, false), (false, false, true)] {
                (*s).hevc_main10_target = hevc;
                (*s).vp9_p2_target = vp9;
                (*s).vpp_target = vpp;
                if vpp {
                    (*s).upload_state = UploadState::CmaReady;
                }
                for access in [VA_EXPORT_SURFACE_WRITE_ONLY, VA_EXPORT_SURFACE_READ_WRITE] {
                    assert_eq!(
                        export_surface(
                            &mut ctx, 1, VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                            VA_EXPORT_SURFACE_COMPOSED_LAYERS | access,
                            (&raw mut desc).cast(),
                        ),
                        FLAG
                    );
                }
            }
            free(d.cast());
        }
    }

    #[test]
    fn only_completed_exact_layout_vpp_uploads_are_exportable() {
        unsafe {
            let mut s: Surface = std::mem::zeroed();
            (s.width, s.height) = (1920, 1080);
            let layout = upload_layout(s.width, s.height).unwrap();
            s.backing = cc_backing {
                fd: 3,
                size: layout.size,
                pitch: layout.pitch,
                uv_offset: layout.uv_offset,
                width: layout.width,
                height: layout.height,
            };
            s.upload_state = UploadState::CmaReady;
            s.vpp_target = true;
            assert_eq!(
                vpp_export_backing(&s).unwrap().size,
                s.backing.size
            );

            s.upload_state = UploadState::CmaNeedsWrite;
            assert!(vpp_export_backing(&s).is_none());
            s.upload_state = UploadState::CmaReady;
            s.vpp_target = false;
            assert!(vpp_export_backing(&s).is_none());
            s.vpp_target = true;
            s.backing.uv_offset += s.backing.pitch;
            assert!(vpp_export_backing(&s).is_none());
        }
    }

    #[test]
    fn locked_surface_blocks_context_destroy_and_prime2_export() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).context = 10;
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            (*s).id = 1;
            (*s).surface_locked = true;
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();

            let mut desc: VADRMPRIMESurfaceDescriptor = std::mem::zeroed();
            assert_eq!(
                export_surface(
                    &mut ctx,
                    1,
                    VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                    VA_EXPORT_SURFACE_READ_ONLY,
                    (&raw mut desc).cast(),
                ),
                BUSY
            );
            assert_eq!(destroy_context(&mut ctx, 10), BUSY);
            (*s).surface_locked = false;
            assert_eq!(destroy_context(&mut ctx, 10), 0);
            free(d.cast());
        }
    }

    #[test]
    fn imported_linear_nv12_exports_the_original_object() {
        use std::os::fd::{FromRawFd, IntoRawFd};
        use std::os::unix::net::UnixStream;

        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            let (fd, _peer) = UnixStream::pair().unwrap();
            s.write(Surface {
                id: 1,
                width: 64,
                height: 32,
                imported: true,
                backing: cc_backing {
                    fd: fd.into_raw_fd(),
                    size: 8192,
                    pitch: 128,
                    uv_offset: 4096,
                    width: 64,
                    height: 32,
                },
                upload_state: UploadState::Native,
                ..std::mem::zeroed()
            });
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            let mut composed: VADRMPRIMESurfaceDescriptor = std::mem::zeroed();
            for flags in [
                VA_EXPORT_SURFACE_READ_ONLY,
                VA_EXPORT_SURFACE_WRITE_ONLY,
                VA_EXPORT_SURFACE_READ_WRITE,
            ] {
                assert_eq!(
                    export_surface(
                        &mut ctx,
                        1,
                        VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                        flags,
                        (&raw mut composed).cast(),
                    ),
                    0
                );
                drop(OwnedFd::from_raw_fd(composed.objects[0].fd));
            }
            assert_eq!(
                export_surface(
                    &mut ctx,
                    1,
                    VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                    VA_EXPORT_SURFACE_READ_ONLY,
                    (&raw mut composed).cast(),
                ),
                0
            );
            assert_eq!(
                (
                    composed.fourcc,
                    composed.width,
                    composed.height,
                    composed.num_objects,
                    composed.objects[0].size,
                    composed.num_layers,
                    composed.layers[0].num_planes,
                    composed.layers[0].pitch[0],
                    composed.layers[0].pitch[1],
                    composed.layers[0].offset[1],
                ),
                (
                    VA_FOURCC_NV12,
                    64,
                    32,
                    1,
                    8192,
                    1,
                    2,
                    128,
                    128,
                    4096,
                )
            );
            drop(OwnedFd::from_raw_fd(composed.objects[0].fd));

            let mut separate: VADRMPRIMESurfaceDescriptor = std::mem::zeroed();
            assert_eq!(
                export_surface(
                    &mut ctx,
                    1,
                    VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2,
                    VA_EXPORT_SURFACE_SEPARATE_LAYERS | VA_EXPORT_SURFACE_READ_ONLY,
                    (&raw mut separate).cast(),
                ),
                0
            );
            assert_eq!(
                (
                    separate.num_layers,
                    separate.layers[0].num_planes,
                    separate.layers[1].num_planes,
                    separate.layers[1].pitch[0],
                    separate.layers[1].offset[0],
                ),
                (2, 1, 1, 128, 4096)
            );
            drop(OwnedFd::from_raw_fd(separate.objects[0].fd));
            cc_surface_drop(&raw mut (*s).backing);
            free(d.cast());
        }
    }

    #[test]
    fn copy_supports_same_size_plain_buffers_with_sync_or_async_option() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let buffers = (&raw mut (*d).buffers).cast::<Buffer>();
            for (buffer, id, byte) in [(buffers, 1, 0x5a), (buffers.add(1), 2, 0)] {
                (*buffer).id = id;
                (*buffer).ty = VAEncSequenceParameterBufferType;
                (*buffer).size = 4;
                (*buffer).count = 2;
                (*buffer).capacity = 2;
                (*buffer).data = malloc(8);
                std::ptr::write_bytes((*buffer).data, byte, 8);
            }
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            let mut dst: VACopyObject = std::mem::zeroed();
            let mut src: VACopyObject = std::mem::zeroed();
            dst.obj_type = VACopyObjectBuffer;
            src.obj_type = VACopyObjectBuffer;
            dst.object.buffer_id = 2;
            src.object.buffer_id = 1;
            let option: VACopyOption = std::mem::zeroed();

            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, option), 0);
            assert_eq!(
                std::slice::from_raw_parts((*buffers.add(1)).data.cast::<u8>(), 8),
                &[0x5a; 8]
            );
            assert!(!(*buffers).mapped && !(*buffers.add(1)).mapped);

            for mode in [VA_EXEC_MODE_POWER_SAVING, VA_EXEC_MODE_PERFORMANCE] {
                std::ptr::write_bytes((*buffers.add(1)).data, 0, 8);
                let mut mode_option: VACopyOption = std::mem::zeroed();
                let mut mode_bits = mode_option.bits;
                mode_bits.set_va_copy_mode(mode);
                mode_option.bits = mode_bits;
                assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, mode_option), 0);
                assert_eq!(
                    std::slice::from_raw_parts((*buffers.add(1)).data.cast::<u8>(), 8),
                    &[0x5a; 8]
                );
            }

            let mut async_option: VACopyOption = std::mem::zeroed();
            let mut async_bits = async_option.bits;
            async_bits.set_va_copy_sync(1);
            async_option.bits = async_bits;
            std::ptr::write_bytes((*buffers.add(1)).data, 0, 8);
            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, async_option), 0);
            assert_eq!(
                sync_buffer(&mut ctx, 2, VA_TIMEOUT_INFINITE as u64),
                0
            );
            assert_eq!(
                std::slice::from_raw_parts((*buffers.add(1)).data.cast::<u8>(), 8),
                &[0x5a; 8]
            );
            assert!(!(*buffers).mapped && !(*buffers.add(1)).mapped);

            let mut invalid_sync: VACopyOption = std::mem::zeroed();
            let mut invalid_sync_bits = invalid_sync.bits;
            invalid_sync_bits.set_va_copy_sync(2);
            invalid_sync.bits = invalid_sync_bits;
            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, invalid_sync), PARAM);

            let mut invalid_mode: VACopyOption = std::mem::zeroed();
            let mut invalid_mode_bits = invalid_mode.bits;
            invalid_mode_bits.set_va_copy_mode(3);
            invalid_mode.bits = invalid_mode_bits;
            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, invalid_mode), PARAM);

            (*buffers.add(1)).size = 4;
            (*buffers.add(1)).count = 1;
            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, option), PARAM);
            (*buffers.add(1)).size = 4;
            (*buffers.add(1)).count = 2;
            (*buffers.add(1)).pin = std::ptr::NonNull::<DataGroup>::dangling().as_ptr();
            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, option), BUSY);
            (*buffers.add(1)).pin = null_mut();

            dst.obj_type = VACopyObjectSurface;
            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, option), UNIMPLEMENTED);

            dst.obj_type = VACopyObjectBuffer;
            (*d).context = 3;
            (*d).buffer_bytes = 16;
            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, async_option), 0);
            assert_eq!(terminate(&mut ctx), 0);
            assert!(ctx.pDriverData.is_null());
        }
    }

    #[test]
    fn copy_waits_are_scoped_to_the_requested_object() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            (*d).buffers[0].id = 1;
            (*d).buffers[0].copying = true;
            (*d).buffers[1].id = 2;
            (*d).surfaces[0].id = 3;
            (*d).surfaces[0].async_copying = true;
            (*d).surfaces[1].id = 4;
            let held = lock();
            assert_eq!(sync_buffer(&mut ctx, 2, 0), TIMEOUT);
            assert_eq!(sync_surface2(&mut ctx, 4, 0), TIMEOUT);
            drop(held);
            assert_eq!(poll_object(|| sync_buffer(&mut ctx, 1, 0)), BUSY);
            assert_eq!(poll_object(|| sync_surface2(&mut ctx, 3, 0)), BUSY);
            assert_eq!(sync_buffer(&mut ctx, 1, 100_000), TIMEOUT);
            assert_eq!(sync_surface2(&mut ctx, 3, 100_000), TIMEOUT);
            assert_eq!(poll_object(|| sync_buffer(&mut ctx, 2, 0)), 0);
            assert_eq!(poll_object(|| sync_surface2(&mut ctx, 4, 0)), 0);
            assert_eq!(poll_object(|| sync_buffer(&mut ctx, 5, 0)), BUFFER);
            assert_eq!(poll_object(|| sync_surface2(&mut ctx, 5, 0)), SURFACE);
            let mut state = VASurfaceReady;
            assert_eq!(query_surface_status(&mut ctx, 3, &mut state), 0);
            assert_eq!(state, VASurfaceRendering);
            assert_eq!(unmap_buffer(&mut ctx, 1), BUSY);
            assert!((*d).buffers[0].copying);
            assert_eq!(buffer_num_elements(&mut ctx, 1, 1), BUSY);
            free(d.cast());
        }
    }

    #[test]
    fn copy_publishes_failure_until_the_next_write() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            let s = &raw mut (*d).surfaces[0];
            (*s).id = 1;
            (*s).imported = true;
            finish_surface_copy(s, OPERATION);
            assert_eq!(sync_surface(&mut ctx, 1), OPERATION);
            assert_eq!(sync_surface(&mut ctx, 1), OPERATION);
            assert_eq!(check_copy_source(s), Err(OPERATION));
            finish_surface_copy(s, 0);
            assert_eq!(sync_surface(&mut ctx, 1), 0);
            assert_eq!(check_copy_source(s), Ok(()));
            free(d.cast());
        }
    }

    #[test]
    fn sync_surface_copy_is_busy_while_async_copy_owns_a_surface() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let slots = (&raw mut (*d).surfaces).cast::<Surface>();
            (*slots).id = 1;
            (*slots.add(1)).id = 2;
            (*slots.add(1)).async_copying = true;
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();
            let mut dst: VACopyObject = std::mem::zeroed();
            let mut src: VACopyObject = std::mem::zeroed();
            dst.obj_type = VACopyObjectSurface;
            src.obj_type = VACopyObjectSurface;
            dst.object.surface_id = 2;
            src.object.surface_id = 1;
            let option: VACopyOption = std::mem::zeroed();
            assert_eq!(copy_objects(&mut ctx, &mut dst, &mut src, option), BUSY);
            free(d.cast());
        }
    }

    #[test]
    fn surface_copy_exact_nv12_copies_the_visible_storage() {
        use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd};
        use std::os::unix::net::UnixStream;

        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let slots = (&raw mut (*d).surfaces).cast::<Surface>();
            let src = slots;
            let dst = slots.add(1);
            let (src_stream, _src_peer) = UnixStream::pair().unwrap();
            let (dst_stream, _dst_peer) = UnixStream::pair().unwrap();
            let src_fd = src_stream.into_raw_fd();
            let dst_fd = dst_stream.into_raw_fd();
            let backing = cc_backing {
                fd: src_fd,
                size: 48,
                pitch: 8,
                uv_offset: 32,
                width: 4,
                height: 4,
            };
            (*src).id = 1;
            ((*src).width, (*src).height) = (4, 4);
            (*src).backing = backing;
            (*dst).id = 2;
            ((*dst).width, (*dst).height) = (4, 4);
            (*dst).backing = cc_backing { fd: dst_fd, ..backing };
            (*dst).upload_state = UploadState::CmaNeedsWrite;
            let mut source_data = vec![0u8; 48];
            for (i, byte) in source_data.iter_mut().enumerate() {
                *byte = i as u8;
            }
            let mut destination_data = vec![0xa5u8; 48];
            let mut source_maps = 0;
            let mut destination_maps = 0;
            let mut source_ends = 0;
            let mut destination_ends = 0;
            let status = copy_surfaces_with(
                d,
                false,
                2,
                1,
                |_| panic!("existing destination must not allocate"),
                |fd, size, access| {
                    assert_eq!(size, 48);
                    if fd == src_fd {
                        assert!(access == UploadAccess::Read);
                        source_maps += 1;
                        Ok(source_data.as_mut_ptr().cast())
                    } else {
                        assert_eq!(fd, dst_fd);
                        assert!(access == UploadAccess::Write);
                        destination_maps += 1;
                        Ok(destination_data.as_mut_ptr().cast())
                    }
                },
                |fd, access| {
                    if fd == src_fd {
                        assert!(access == UploadAccess::Read);
                        source_ends += 1;
                    } else {
                        assert_eq!(fd, dst_fd);
                        assert!(access == UploadAccess::Write);
                        destination_ends += 1;
                    }
                    0
                },
                |_, size| {
                    assert_eq!(size, 48);
                    0
                },
            );
            assert_eq!(status, 0);
            for row in 0..4 {
                assert_eq!(
                    &destination_data[row * 8..row * 8 + 4],
                    &source_data[row * 8..row * 8 + 4]
                );
            }
            for row in 0..2 {
                assert_eq!(
                    &destination_data[32 + row * 8..32 + row * 8 + 4],
                    &source_data[32 + row * 8..32 + row * 8 + 4]
                );
            }
            assert_eq!((source_maps, destination_maps), (1, 1));
            assert_eq!((source_ends, destination_ends), (1, 1));
            assert!(matches!((*dst).upload_state, UploadState::CmaReady));

            let vpp = &raw mut (*d).vpp_contexts[0];
            (*vpp).submission.target = dst;
            (*vpp).submission.source = (*src).id;
            assert_eq!(
                copy_surfaces_with(
                    d,
                    false,
                    2,
                    1,
                    |_| panic!("VPP-owned copy must not allocate"),
                    |_, _, _| panic!("VPP-owned copy must not map"),
                    |_, _| panic!("VPP-owned copy must not end DMA sync"),
                    |_, _| panic!("VPP-owned copy must not unmap"),
                ),
                BUSY
            );
            destination_data.fill(0xa5);
            assert_eq!(
                copy_surfaces_with(
                    d,
                    true,
                    2,
                    1,
                    |_| panic!("VPP identity copy must not allocate"),
                    |fd, size, access| {
                        assert_eq!(size, 48);
                        if fd == src_fd {
                            assert!(access == UploadAccess::Read);
                            Ok(source_data.as_mut_ptr().cast())
                        } else {
                            assert_eq!(fd, dst_fd);
                            assert!(access == UploadAccess::Write);
                            Ok(destination_data.as_mut_ptr().cast())
                        }
                    },
                    |_, _| 0,
                    |_, _| 0,
                ),
                0
            );
            for row in 0..4 {
                assert_eq!(
                    &destination_data[row * 8..row * 8 + 4],
                    &source_data[row * 8..row * 8 + 4]
                );
            }
            (*vpp).submission.target = null_mut();
            (*vpp).submission.source = 0;

            destination_data.fill(0xa5);
            source_maps = 0;
            destination_maps = 0;
            source_ends = 0;
            destination_ends = 0;
            (*dst).imported = true;
            (*dst).upload_state = UploadState::Native;
            let status = copy_surfaces_with(
                d,
                false,
                2,
                1,
                |_| panic!("imported destination must not allocate"),
                |fd, size, access| {
                    assert_eq!(size, 48);
                    if fd == src_fd {
                        assert!(access == UploadAccess::Read);
                        source_maps += 1;
                        Ok(source_data.as_mut_ptr().cast())
                    } else {
                        assert_eq!(fd, dst_fd);
                        assert!(access == UploadAccess::Write);
                        destination_maps += 1;
                        Ok(destination_data.as_mut_ptr().cast())
                    }
                },
                |fd, access| {
                    if fd == src_fd {
                        assert!(access == UploadAccess::Read);
                        source_ends += 1;
                    } else {
                        assert_eq!(fd, dst_fd);
                        assert!(access == UploadAccess::Write);
                        destination_ends += 1;
                    }
                    0
                },
                |_, size| {
                    assert_eq!(size, 48);
                    0
                },
            );
            assert_eq!(status, 0);
            for row in 0..4 {
                assert_eq!(
                    &destination_data[row * 8..row * 8 + 4],
                    &source_data[row * 8..row * 8 + 4]
                );
            }
            for row in 0..2 {
                assert_eq!(
                    &destination_data[32 + row * 8..32 + row * 8 + 4],
                    &source_data[32 + row * 8..32 + row * 8 + 4]
                );
            }
            assert_eq!((source_maps, destination_maps), (1, 1));
            assert_eq!((source_ends, destination_ends), (1, 1));
            assert!(matches!((*dst).upload_state, UploadState::Native));

            (*dst).imported = false;
            (*dst).upload_state = UploadState::CmaReady;
            (*dst).backing = cc_backing {
                fd: dst_fd,
                size: 96,
                pitch: 16,
                uv_offset: 64,
                width: 4,
                height: 4,
            };
            let mut mixed_destination = vec![0xa5u8; 96];
            let status = copy_surfaces_with(
                d,
                false,
                2,
                1,
                |_| panic!("existing destination must not allocate"),
                |fd, size, access| {
                    if fd == src_fd {
                        assert_eq!(size, 48);
                        assert!(access == UploadAccess::Read);
                        Ok(source_data.as_mut_ptr().cast())
                    } else {
                        assert_eq!(size, 96);
                        assert!(access == UploadAccess::Write);
                        Ok(mixed_destination.as_mut_ptr().cast())
                    }
                },
                |_, _| 0,
                |_, _| 0,
            );
            assert_eq!(status, 0);
            for row in 0..4 {
                assert_eq!(
                    &mixed_destination[row * 16..row * 16 + 4],
                    &source_data[row * 8..row * 8 + 4]
                );
            }
            for row in 0..2 {
                assert_eq!(
                    &mixed_destination[64 + row * 16..64 + row * 16 + 4],
                    &source_data[32 + row * 8..32 + row * 8 + 4]
                );
            }
            assert_eq!(mixed_destination[4], 0xa5);
            assert_eq!(mixed_destination[68], 0xa5);
            assert!(matches!((*dst).upload_state, UploadState::CmaReady));

            drop(OwnedFd::from_raw_fd(src_fd));
            drop(OwnedFd::from_raw_fd(dst_fd));
            free(d.cast());
        }
    }

    #[test]
    fn legacy_prime_import_is_exact_uhd_only() {
        use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd};
        use std::os::unix::net::UnixStream;

        unsafe {
            let (source, _peer) = UnixStream::pair().unwrap();
            let source_fd = source.into_raw_fd();
            let mut buffer = source_fd as usize;
            let mut desc: VASurfaceAttribExternalBuffers = std::mem::zeroed();
            desc.pixel_format = VA_FOURCC_NV12;
            (desc.width, desc.height) = crate::encode_config::ENC_UHD;
            desc.data_size = crate::encode_config::ENC_UHD_SIZE;
            desc.num_planes = 2;
            desc.pitches[0] = crate::encode_config::ENC_UHD_PITCH;
            desc.pitches[1] = crate::encode_config::ENC_UHD_PITCH;
            desc.offsets[0] = 0;
            desc.offsets[1] = crate::encode_config::ENC_UHD_UV_OFFSET;
            desc.buffers = &mut buffer;
            desc.num_buffers = 1;
            let mut backing = cc_backing { fd: -1, ..std::mem::zeroed() };

            // The socket is not a DMA-BUF, but it reaches this check only after
            // the complete encoder layout has been accepted.
            assert_eq!(
                import_prime_surface(
                    &mut backing,
                    crate::encode_config::ENC_UHD.0,
                    crate::encode_config::ENC_UHD.1,
                    &desc,
                ),
                MEMORY
            );
            desc.pitches[1] += 32;
            assert_eq!(
                import_prime_surface(
                    &mut backing,
                    crate::encode_config::ENC_UHD.0,
                    crate::encode_config::ENC_UHD.1,
                    &desc,
                ),
                PARAM
            );
            drop(OwnedFd::from_raw_fd(source_fd));
        }
    }

    #[test]
    fn transient_release_allows_destroy_but_context_binding_waits() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let mut va: VADriverContext = std::mem::zeroed();
            va.pDriverData = d.cast();
            let slots = (&raw mut (*d).surfaces).cast::<Surface>();
            let transient = slots.add(0);
            let context_member = slots.add(1);
            (*transient).id = 1;
            (*transient).bound = true;
            (*transient).backing.fd = -1;
            (*context_member).id = 2;
            (*context_member).context_bound = true;
            (*context_member).backing.fd = -1;

            publish_end_result(transient, 0, true);
            let mut id = 1;
            assert_eq!(destroy_surfaces(&mut va, &mut id, 1), 0);
            id = 2;
            assert_eq!(destroy_surfaces(&mut va, &mut id, 1), BUSY);
            (*context_member).context_bound = false;
            assert_eq!(destroy_surfaces(&mut va, &mut id, 1), 0);
            free(d.cast());
        }
    }

    #[test]
    fn destroying_context_keeps_only_completed_picture_tokens() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).context = 7;
            let slots = (&raw mut (*d).surfaces).cast::<Surface>();
            let complete = slots.add(0);
            let failed = slots.add(1);
            let constructing = slots.add(2);
            for (s, token, result, constructing_now) in [
                (complete, 11, 0, false),
                (failed, 12, DECODE, false),
                (constructing, 13, 0, true),
            ] {
                (*s).id = token as u32;
                (*s).bound = true;
                (*s).context_bound = true;
                (*s).token = token;
                (*s).result = result;
                (*s).constructing = constructing_now;
            }

            clear_context(d);

            assert_eq!((*complete).token, 11);
            assert_eq!((*failed).token, 0);
            assert_eq!((*constructing).token, 0);
            assert!(!(*complete).bound);
            assert!(!(*complete).context_bound);
            free(d.cast());
        }
    }

    #[test]
    fn surface_error_callback_is_safe_and_does_not_invent_details() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let surface = (&raw mut (*d).surfaces).cast::<Surface>();
            surface.write(Surface {
                id: 1,
                ..std::mem::zeroed()
            });
            let mut va: VADriverContext = std::mem::zeroed();
            va.pDriverData = d.cast();
            let mut info = 1usize as *mut c_void;

            assert_eq!(
                query_surface_error(&mut va, 1, DECODE, null_mut()),
                PARAM
            );
            assert_eq!(query_surface_error(&mut va, 2, DECODE, &mut info), SURFACE);
            assert!(info.is_null());
            info = 1usize as *mut c_void;
            assert_eq!(query_surface_error(&mut va, 1, DECODE, &mut info), 0);
            let details = info.cast::<VASurfaceDecodeMBErrors>();
            assert!(!details.is_null());
            assert_eq!((*details).status, -1);
            assert_eq!((*details).num_mb, 0);

            (*surface).result = DECODE;
            info = 1usize as *mut c_void;
            assert_eq!(query_surface_error(&mut va, 1, DECODE, &mut info), 0);
            let details = info.cast::<VASurfaceDecodeMBErrors>();
            assert!(!details.is_null());
            assert_eq!((*details).status, 0);
            assert_eq!((*details).decode_error_type, VADecodeMBError as u32);
            assert_eq!((*details).num_mb, 0);
            assert_eq!((*details.add(1)).status, -1);

            info = 1usize as *mut c_void;
            assert_eq!(query_surface_error(&mut va, 1, 0, &mut info), 0);
            let details = info.cast::<VASurfaceDecodeMBErrors>();
            assert_eq!((*details).status, -1);
            free(d.cast());
        }
    }

    #[test]
    fn surface_status_reports_pending_work_not_decode_errors() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let s = (&raw mut (*d).surfaces).cast::<Surface>();
            s.write(Surface {
                id: 1,
                result: DECODE,
                ..std::mem::zeroed()
            });
            let mut va: VADriverContext = std::mem::zeroed();
            va.pDriverData = d.cast();
            let mut status = 0xffffffffu32;

            assert_eq!(query_surface_status(&mut va, 1, &mut status), 0);
            assert_eq!(status, VASurfaceReady);
            (*s).constructing = true;
            assert_eq!(query_surface_status(&mut va, 1, &mut status), 0);
            assert_eq!(status, VASurfaceRendering);
            assert_eq!(
                query_surface_status(&mut va, 2, &mut status),
                SURFACE
            );
            free(d.cast());
        }
    }

    #[test]
    fn video_proc_context_owns_only_its_buffers() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).last_id = 11;
            (*d).context = 7;
            let vpp = &raw mut (*d).vpp_contexts[0];
            (*vpp).id = 11;
            (*d).profile = VAProfileH264High;
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();

            let mut pipeline_id = 0;
            assert_eq!(
                create_buffer(
                    &mut ctx,
                    11,
                    VAProcPipelineParameterBufferType,
                    size_of::<VAProcPipelineParameterBuffer>() as u32,
                    1,
                    null_mut(),
                    &mut pipeline_id
                ),
                0
            );
            let pipeline = find_buffer(d, pipeline_id);
            assert_eq!((*pipeline).context, 11);

            let mut decode_id = 0;
            assert_eq!(
                create_buffer(
                    &mut ctx,
                    7,
                    VASliceDataBufferType,
                    4,
                    1,
                    null_mut(),
                    &mut decode_id
                ),
                0
            );
            let decode = find_buffer(d, decode_id);
            assert_eq!((*decode).context, 7);

            clear_vpp_context(d, vpp);
            assert_eq!((*pipeline).id, 0);
            assert_eq!((*decode).id, decode_id);
            assert_eq!((*vpp).id, 0);
            assert_eq!((*d).context, 7);

            assert_eq!(discard_buffer(d, decode, true), 0);
            assert_eq!((*decode).id, 0);
            free(d.cast());
        }
    }

    #[test]
    fn video_proc_clear_releases_csc_staging() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            let file = std::fs::OpenOptions::new()
                .read(true)
                .open("/dev/null")
                .unwrap();
            let vpp = &raw mut (*d).vpp_contexts[0];
            (*vpp).id = 11;
            (*vpp).rgb_temp = cc_backing {
                fd: file.into_raw_fd(),
                size: 4096,
                pitch: 256,
                uv_offset: 0,
                width: 64,
                height: 16,
            };
            clear_vpp_context(d, vpp);
            assert_eq!((*vpp).rgb_temp.fd, -1);
            assert_eq!((*vpp).rgb_temp.size, 0);
            free(d.cast());
        }
    }

    #[test]
    fn csc_stage_swaps_axes_before_a_quarter_turn() {
        let dst = g2d::Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        assert_eq!(csc_stage_size(dst, 0), (1920, 1080));
        assert_eq!(
            csc_stage_size(dst, g2d::transform_flags(1, 0).unwrap()),
            (1080, 1920)
        );
        assert_eq!(
            csc_stage_size(dst, g2d::transform_flags(2, 0).unwrap()),
            (1920, 1080)
        );
        assert_eq!(
            csc_stage_size(dst, g2d::transform_flags(0, 1).unwrap()),
            (1920, 1080)
        );
    }

    #[test]
    fn primary_context_does_not_destroy_video_proc_buffers() {
        unsafe {
            let d = calloc(1, size_of::<Driver>()).cast::<Driver>();
            assert!(!d.is_null());
            (*d).last_id = 11;
            (*d).context = 7;
            let vpp = &raw mut (*d).vpp_contexts[0];
            (*vpp).id = 11;
            (*d).profile = VAProfileH264High;
            let mut ctx: VADriverContext = std::mem::zeroed();
            ctx.pDriverData = d.cast();

            let mut pipeline_id = 0;
            assert_eq!(
                create_buffer(
                    &mut ctx,
                    11,
                    VAProcPipelineParameterBufferType,
                    size_of::<VAProcPipelineParameterBuffer>() as u32,
                    1,
                    null_mut(),
                    &mut pipeline_id
                ),
                0
            );
            let pipeline = find_buffer(d, pipeline_id);

            let mut decode_id = 0;
            assert_eq!(
                create_buffer(
                    &mut ctx,
                    7,
                    VASliceDataBufferType,
                    4,
                    1,
                    null_mut(),
                    &mut decode_id
                ),
                0
            );
            let decode = find_buffer(d, decode_id);

            clear_context(d);
            assert_eq!((*pipeline).id, pipeline_id);
            assert_eq!((*decode).id, 0);
            assert_eq!((*d).context, 0);
            assert_eq!((*vpp).id, 11);

            clear_vpp_context(d, vpp);
            assert_eq!((*pipeline).id, 0);
            free(d.cast());
        }
    }

    #[test]
    fn imported_uhd_surfaces_are_reserved_for_encode() {
        unsafe {
            let imported = Surface {
                imported: true,
                ..std::mem::zeroed()
            };
            let native = Surface {
                ..std::mem::zeroed()
            };
            assert!(imported_uhd_decode_target(&imported, false, 3840, 2160));
            assert!(imported_uhd_decode_target(&imported, false, 4096, 2304));
            assert!(!imported_uhd_decode_target(&imported, true, 3840, 2160));
            assert!(!imported_uhd_decode_target(&native, false, 3840, 2160));
            assert!(!imported_uhd_decode_target(&imported, false, 1920, 1080));
        }
    }
}
