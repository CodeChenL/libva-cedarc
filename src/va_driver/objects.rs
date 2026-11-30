use super::*;
use crate::va_caps::{HEVC_MAX, HEVC_POOL_MAX};
use crate::va_objects as store;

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
    let can_import = policy.memory_types & VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2 != 0;
    if n == 0 || ids.is_null() || (nattrs != 0 && attrs.is_null()) {
        return PARAM;
    }
    if n as usize > MAX_SURFACES || nattrs > policy.max_attrs {
        return LIMIT;
    }
    let mut mem_type = None;
    let mut descs: *const VADRMPRIMESurfaceDescriptor = null();
    for i in 0..nattrs as usize {
        let a = attrs.add(i);
        if (*a).type_ == VASurfaceAttribExternalBufferDescriptor {
            if !can_import {
                return MEMORY;
            }
            if !descs.is_null()
                || (*a).value.type_ != VAGenericValueTypePointer
                || (*a).value.value.p.is_null()
            {
                return PARAM;
            }
            descs = (*a).value.value.p.cast();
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
                    && !(can_import && value == VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2)
                {
                    return MEMORY;
                }
                mem_type = Some(value);
            }
            VASurfaceAttribUsageHint if value & !policy.usage == 0 => {}
            _ => return ATTR,
        }
    }
    if (mem_type == Some(VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2)) == descs.is_null() {
        return PARAM;
    }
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
    if !descs.is_null() {
        for k in 0..n {
            let status = cc_surface_import(&mut backing[k], width, height, descs.add(k));
            if status != 0 {
                for prev in backing[..k].iter_mut().rev() {
                    cc_surface_drop(prev);
                }
                return status;
            }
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
            imported: !descs.is_null(),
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
    let _lock = lock();
    let d = state(ctx);
    let mut slots = [null_mut(); MAX_SURFACES];
    for i in 0..n as usize {
        let s = find_surface(d, *ids.add(i));
        if s.is_null() {
            return SURFACE;
        }
        if (*s).bound || upload_leased(s) {
            return BUSY;
        }
        if slots[..i].contains(&s) {
            return PARAM;
        }
        slots[i] = s;
    }
    for &s in &slots[..n as usize] {
        cc_surface_drop(&raw mut (*s).backing);
        s.write(std::mem::zeroed());
    }
    0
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
    if id.is_null() || n < 0 || n as usize > MAX_SURFACES || (n != 0 && targets.is_null()) {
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
    let (w, h) = (width as u32, height as u32);
    let c = codec(cfg.profile);
    let encode = cfg.entrypoint != VAEntrypointVLD;
    if !cc_rs_caps_context_size(cfg.profile, encode, w, h) {
        return RESOLUTION;
    }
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
            || (*s).legacy_exported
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
        if (*b).id != 0 {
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
        (*s).bound = false;
        // Retain the Main8 marker so an unbound surface cannot use generic export.
        (*s).token = 0;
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
    invalidate_vp8(d);
    (*d).vp9_generation = 0;
    invalidate_mpeg4(d);
}

pub(super) unsafe extern "C" fn destroy_context(
    ctx: VADriverContextP,
    id: VAContextID,
) -> VAStatus {
    let _lock = lock();
    let d = state(ctx);
    if d.is_null() || id == 0 || (*d).context != id {
        return CONTEXT;
    }
    let slots = (&raw mut (*d).buffers).cast::<Buffer>();
    if (0..MAX_BUFFERS).any(|i| (*slots.add(i)).mapped) {
        return BUSY;
    }
    clear_context(d);
    0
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
    if d.is_null() || id == 0 || (*d).context != id {
        return CONTEXT;
    }
    let status = if (*d).enc.is_null() {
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
    if (*b).mapped {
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
    let _lock = lock();
    let d = state(ctx);
    if hwupload_enabled() {
        if let Some(status) = upload_map_buffer(d, id, out, access) {
            return status;
        }
    }
    let b = find_buffer(d, id);
    if b.is_null() {
        return BUFFER;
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
    let _lock = lock();
    let d = state(ctx);
    if hwupload_enabled() {
        if let Some(status) = upload_unmap_buffer(d, id) {
            return status;
        }
    }
    let b = find_buffer(d, id);
    if b.is_null() {
        return BUFFER;
    }
    store::cc_rs_buffer_unmap(&view(b), coded(b), coded_unmap)
}

pub(super) unsafe extern "C" fn destroy_buffer(ctx: VADriverContextP, id: VABufferID) -> VAStatus {
    let _lock = lock();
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
    if hwupload_enabled() {
        if let Some(bytes) = upload_buffer_size(d, id) {
            ty.write(VAImageBufferType);
            size.write(bytes);
            n.write(1);
            return 0;
        }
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
    if (*s).result != 0 {
        return (*s).result;
    }
    out.write(if (*s).constructing {
        VASurfaceRendering
    } else {
        VASurfaceReady
    });
    0
}

pub(super) unsafe extern "C" fn sync_surface2(
    ctx: VADriverContextP,
    id: VASurfaceID,
    timeout: u64,
) -> VAStatus {
    let Some(_lock) = sync_lock(timeout) else {
        return TIMEOUT;
    };
    let s = find_surface(state(ctx), id);
    if s.is_null() {
        return SURFACE;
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
    let Some(_lock) = sync_lock(timeout) else {
        return TIMEOUT;
    };
    let b = find_buffer(state(ctx), id);
    if b.is_null() {
        return BUFFER;
    }
    if (*b).ty != VAEncCodedBufferType {
        return BUFFER_TYPE;
    }
    if !(*b).encoding {
        0
    } else if timeout == 0 {
        BUSY
    } else {
        TIMEOUT
    }
}

pub(super) unsafe extern "C" fn export_surface(
    ctx: VADriverContextP,
    id: VASurfaceID,
    mem: u32,
    flags: u32,
    out: *mut c_void,
) -> VAStatus {
    let layers = VA_EXPORT_SURFACE_SEPARATE_LAYERS | VA_EXPORT_SURFACE_COMPOSED_LAYERS;
    if out.is_null() {
        return PARAM;
    }
    if mem != VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2 {
        return MEMORY;
    }
    if flags & VA_EXPORT_SURFACE_READ_ONLY == 0
        || flags & !(layers | VA_EXPORT_SURFACE_READ_ONLY) != 0
        || flags & layers == layers
    {
        return FLAG;
    }
    let _lock = lock();
    let d = state(ctx);
    let s = find_surface(d, id);
    if s.is_null() || (*s).enc_reconstruction_owner != 0 {
        return SURFACE;
    }
    if upload_leased(s) {
        return BUSY;
    }
    if upload_owned(s) {
        return MEMORY;
    }
    let out = out.cast::<VADRMPRIMESurfaceDescriptor>();
    let hevc8 = (*d).context != 0 && (*d).enc.is_null() && (*d).profile == VAProfileHEVCMain;
    if (*s).hevc_main8_target || hevc8 {
        if !(*s).hevc_main8_target
            || (*s).token <= 0
            || (*s).constructing
            || (*s).result != 0
            || !hevc_main8_surface(s)
            || (*s).backing.fd < 0
        {
            return DECODE;
        }
        let view = cc_backing {
            width: HEVC_MAX.0,
            height: HEVC_MAX.1,
            ..(*s).backing
        };
        return cc_surface_export(&view, flags, out);
    }
    if (*s).vp9_p2_target || ((*d).context != 0 && (*d).profile == VAProfileVP9Profile2) {
        if !(*s).vp9_p2_target
            || (*s).vp9_generation == 0
            || (*s).constructing
            || (*s).result != 0
            || !split10(s)
            || (*s).backing.fd < 0
        {
            return DECODE;
        }
        let view = cc_backing {
            width: CC_VP9_P2_WIDTH,
            height: CC_VP9_P2_HEIGHT,
            ..(*s).backing
        };
        return cc_surface_export(&view, flags, out);
    }
    if (*s).hevc_main10_target || ((*d).context != 0 && (*d).profile == VAProfileHEVCMain10) {
        if !(*s).hevc_main10_target
            || (*s).token <= 0
            || (*s).constructing
            || (*s).result != 0
            || !split10(s)
            || (*s).backing.fd < 0
        {
            return DECODE;
        }
        let view = cc_backing {
            width: 3840,
            height: 2160,
            ..(*s).backing
        };
        return cc_surface_export(&view, flags, out);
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
    let _lock = lock();
    let d = state(ctx);
    if !d.is_null() {
        cleanup_uploads(d);
        clear_context(d);
        let slots = (&raw mut (*d).surfaces).cast::<Surface>();
        for i in 0..MAX_SURFACES {
            let s = slots.add(i);
            if (*s).id != 0 {
                cc_surface_drop(&raw mut (*s).backing);
            }
        }
        free(d.cast());
        (*ctx).pDriverData = null_mut();
    }
    0
}
