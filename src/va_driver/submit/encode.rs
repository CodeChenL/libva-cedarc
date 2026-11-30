use super::*;
use crate::encode_config::{ENC_UHD, ENC_UHD_PITCH, ENC_UHD_SIZE, ENC_UHD_UV_OFFSET};
use crate::va_caps::encode_profile_supports_uhd;

fn encode_error(error: i32) -> VAStatus {
    match error {
        -12 => ALLOC,    // ENOMEM
        -11 => BUSY,     // EAGAIN
        -95 => MEMORY,   // ENOTSUP
        -28 => NO_SPACE, // ENOSPC
        _ => ENCODE,
    }
}

pub(super) unsafe fn input_geometry_status(
    d: *const Driver,
    input: *const Surface,
    finished: Option<&cc_va_enc_request>,
) -> VAStatus {
    if ((*d).width, (*d).height) == ENC_UHD {
        let (w, h) = ENC_UHD;
        let b = (*input).backing;
        // Equal visible sizes alone also match imported or unwritten inputs.
        if !encode_profile_supports_uhd((*d).profile)
            || ((*input).width, (*input).height) != (w, h)
            || (*input).imported
            || (*input).upload_state != UploadState::CmaReady
            || !upload_encode_input(input)
            || (b.width, b.height, b.pitch, b.uv_offset, b.size)
                != (w, h, ENC_UHD_PITCH, ENC_UHD_UV_OFFSET, ENC_UHD_SIZE)
        {
            return SURFACE;
        }
        if let Some(req) = finished {
            let geometry = (w, h, ENC_UHD_PITCH);
            if (req.config.width, req.config.height, req.config.pitch) != geometry
                || (req.input.width, req.input.height, req.input.pitch) != geometry
            {
                return PARAM;
            }
        }
        return 0;
    }

    if target_size_matches(input, (*d).width, (*d).height, CC_CODEC_H264) {
        return 0;
    }

    let (w, h) = ((*input).width, (*input).height);
    // Stock FFmpeg aligns the H.264 context/recon to macroblocks, but
    // hwupload keeps the visible size. Admit only the completed NV12 upload.
    if ((*d).profile, (*d).width, (*d).height) != (VAProfileH264High, 1920, 1088)
        || (w, h) != (1920, 1080)
        || (*input).imported
        || (*input).upload_state != UploadState::CmaReady
        || !upload_encode_input(input)
    {
        return SURFACE;
    }
    let b = (*input).backing;
    // Keep visible metadata and prove the real allocation, including the
    // UV offset after 1088 physical luma rows and the page-rounded size.
    if !crate::surface::upload_layout(w, h).is_ok_and(|l| {
        (b.width, b.height, b.pitch, b.uv_offset, b.size)
            == (l.width, l.height, l.pitch, l.uv_offset, l.size)
    }) {
        return SURFACE;
    }
    // At End, Finish projects the validated SPS crop into both dimensions.
    if let Some(req) = finished {
        if (req.config.width, req.config.height) != (w, h)
            || (req.input.width, req.input.height) != (w, h)
        {
            return PARAM;
        }
    }
    0
}

unsafe fn recon_matches(d: *mut Driver, s: *mut Surface) -> bool {
    !s.is_null()
        && (*s).width == (*d).width
        && (*s).height == (*d).height
        && !(*s).imported
        && !upload_owned(s)
        && !upload_leased(s)
        && (*s).backing.fd < 0
        && !(*s).legacy_exported
}

pub(in crate::va_driver) unsafe fn close_encoder(d: *mut Driver) {
    if !(*d).encoder.is_null() {
        cc_encode_close((*d).encoder);
    }
    (*d).encoder = null_mut();
    (*d).encoder_jpeg_quality = 0;
}

unsafe fn submit(d: *mut Driver, input: *mut Surface, req: &mut cc_va_enc_request) -> VAStatus {
    let status = input_geometry_status(d, input, Some(req));
    if status != 0 {
        return status;
    }
    let recon = find_surface(d, req.reconstructed_surface);
    if req.input_surface != (*input).id || !recon_matches(d, recon) {
        return SURFACE;
    }
    if req.reference_surface != VA_INVALID_SURFACE {
        let r = find_surface(d, req.reference_surface);
        if !recon_matches(d, r)
            || (*r).enc_reconstruction_owner != (*d).context
            || (*d).encoder.is_null()
        {
            return SURFACE;
        }
    }
    let b = find_buffer(d, req.coded_buf);
    if b.is_null() || (*b).ty != VAEncCodedBufferType {
        return BUFFER;
    }
    let coded = &raw mut (*b).coded;
    let status = cc_va_enc_coded_reset(coded);
    if status != 0 {
        return status;
    }
    (*b).encoding = false;

    req.input.fd = (*input).backing.fd;
    req.input.size = (*input).backing.size;
    req.input.y_offset = 0;
    req.input.uv_offset = (*input).backing.uv_offset;
    req.input.pts = (*input).token;
    let r = cc_encode_validate_input(&req.config, &req.input);
    if r != 0 {
        return if r == -22 { PARAM } else { encode_error(r) };
    }

    if !(*d).encoder.is_null() && (*d).encoder_jpeg_quality != req.config.jpeg_quality {
        close_encoder(d);
    }
    if (*d).encoder.is_null() {
        let r = cc_encode_open(&raw mut (*d).encoder, &req.config);
        if r != 0 {
            return encode_error(r);
        }
        (*d).encoder_jpeg_quality = req.config.jpeg_quality;
    }
    let mut packet = std::mem::zeroed();
    let r = cc_encode_submit((*d).encoder, &req.input, &mut packet);
    let mut status = if r != 0 {
        encode_error(r)
    } else {
        cc_va_enc_validate_packet((*d).enc, &packet)
    };
    if status == 0 {
        status = cc_va_enc_coded_publish(coded, (*b).data, (*b).size as usize, &packet);
    }
    cc_encode_packet_free(&mut packet);
    if status != 0 {
        return status;
    }
    // This tracks Cedar's private reconstruction, not exportable pixels.
    (*recon).enc_reconstruction_owner = (*d).context;
    (*recon).bound = true;
    cc_va_enc_commit((*d).enc, true);
    0
}

pub(super) unsafe fn encode_picture(d: *mut Driver, input: *mut Surface) -> VAStatus {
    let mut req = MaybeUninit::<cc_va_enc_request>::uninit();
    let status = cc_va_enc_finish((*d).enc, (*input).backing.pitch, req.as_mut_ptr());
    if status != 0 {
        return status;
    }
    let status = submit(d, input, req.assume_init_mut());
    if status != 0 {
        close_encoder(d);
        cc_va_enc_commit((*d).enc, false);
    }
    status
}
