//! Rust components of the CedarC VA driver. The installed libva interface stays C.
//! Private Cedar structs are never exposed as public Rust types.

// Diagnostics must not abort the host application when stderr is closed.
#[cfg(any(feature = "cedar-decoder", feature = "cedar-encoder", feature = "va-encode"))]
macro_rules! log {
    ($($args:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($args)*);
    }};
}

#[cfg(any(feature = "h264", feature = "hevc"))]
mod au_output;
#[cfg(feature = "cedar-decoder")]
mod cedar_decoder;
#[cfg(any(feature = "cedar-decoder", feature = "runtime-loader"))]
#[allow(unknown_lints)]
#[allow(dead_code, non_camel_case_types, non_snake_case, non_upper_case_globals, unnecessary_transmutes)]
mod cedar_decoder_abi {
    include!(env!("CC_CEDAR_DECODER_BINDINGS"));
}
#[cfg(feature = "cedar-encoder")]
mod cedar_encoder;
#[cfg(feature = "cedar-stream")]
mod cedar_stream;
#[cfg(feature = "encode-config")]
mod encode_config;
#[cfg(feature = "encode-packet")]
mod encode_packet;
#[cfg(feature = "anchor")]
mod fbm;
pub mod ffi;
#[cfg(feature = "h263")]
mod h263;
#[cfg(feature = "h264")]
mod h264;
#[cfg(feature = "hevc")]
mod hevc;
#[cfg(feature = "jpeg")]
mod jpeg;
#[cfg(feature = "mpeg2")]
mod mpeg2;
#[cfg(feature = "mpeg4")]
mod mpeg4;
#[cfg(any(feature = "mpeg4", feature = "va-caps"))]
mod mpeg4_geometry;
#[cfg(feature = "sbm-wakeup-anchor")]
mod sbm_wakeup_anchor;
#[cfg(feature = "runtime-loader")]
mod stream_codec;
#[cfg(feature = "surface")]
mod surface;
#[cfg(feature = "va-abi")]
#[allow(dead_code, non_camel_case_types, non_snake_case, non_upper_case_globals)]
mod va_abi {
    include!(env!("CC_LIBVA_BINDINGS"));
}
#[cfg(feature = "va-caps")]
mod va_caps;
#[cfg(feature = "va-encode")]
mod va_encode;
#[cfg(feature = "va-objects")]
mod va_objects;
#[cfg(feature = "va-submit")]
mod va_submit;
#[cfg(feature = "vpx")]
mod vpx;

#[cfg(feature = "driver")]
mod va_driver;
