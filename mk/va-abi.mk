# The Rust adapters read the real libva layouts, including C bitfields.
# Cross builds must give bindgen the target's Clang sysroot/headers.
BINDGEN ?= bindgen
HOST_BINDGEN ?= $(BINDGEN)
BINDGEN_CLANG_ARGS ?=
HOST_BINDGEN_CLANG_ARGS ?=
va_abi_header := native/ffi/va_abi.h
va_abi_types := VAProfile|VA(DecPictureParameterBuffer|PictureParameterBuffer|SliceParameterBuffer|IQMatrixBuffer|HuffmanTableBuffer)(H264|HEVC|JPEGBaseline|MPEG2|MPEG4|VP8|VP9)
va_abi_types := $(va_abi_types)|VA(Status|Entrypoint|BufferType|Enc(SequenceParameterBuffer|PictureParameterBuffer|SliceParameterBuffer)(H264|HEVC|JPEG)|QMatrixBufferJPEG|EncMiscParameter(Buffer|FrameRate|RateControl|HRD))|VASurfaceAttribExternalBuffers|cc_va_enc(_request|_coded)?|cc_encode_packet
va_abi_constants := VA_INVALID_(SURFACE|ID)|VA_PICTURE_H264_.*|VA_SLICE_DATA_FLAG_ALL|VA_STATUS_(SUCCESS|ERROR_.*)|VA_RC_(NONE|CQP|CBR)|VA_CODED_BUF_STATUS_SLICE_OVERFLOW_MASK
va_abi_types := $(va_abi_types)|VADriver(Context|VTable)|VAProbabilityDataBufferVP8|VASurfaceDecodeMBErrors|VADecodeErrorType
va_abi_types := $(va_abi_types)|VADriverVTableVPP|VAProc(FilterType|PipelineCaps|PipelineParameterBuffer|ColorStandardType|ColorProperties|Mode)|VARectangle|VABlendState|VAHdrMetaData
va_abi_constants := $(va_abi_constants)|VA_PICTURE_HEVC_.*|VA_ATTRIB_NOT_SUPPORTED|VA_TIMEOUT_INFINITE|VA_PROGRESSIVE|VA_(SURFACE_ATTRIB_MEM_TYPE|EXPORT_SURFACE)_.*|CC_CAP_.*|CC_VP9_P2_.*|VA_DRIVER_VTABLE_VPP_VERSION
va_abi_constants := $(va_abi_constants)|VA_FOURCC_NV12|VA_LSB_FIRST|VA_MAPBUFFER_FLAG_(DEFAULT|READ|WRITE)
va_abi_constants := $(va_abi_constants)|VA_EXEC_(SYNC|ASYNC|MODE_.*)
va_abi_functions := cc_(open|close|decode|release|surface_.*|stream_.*|va_enc_.*|encode_.*|rs_caps_.*|rs_submit_.*|h264_au.*|hevc_au.*|jpeg_au|mpeg2_au|mpeg4_au|vp8_frame_normalize|vp9_frame)

define generate_va_abi
"$(3)" "$(va_abi_header)" --use-core --rust-edition 2021 \
	--no-prepend-enum-name --allowlist-type '$(va_abi_types)' \
	--allowlist-var '$(va_abi_constants)' \
	--allowlist-function '$(va_abi_functions)' \
	--formatter none --output "$@" --depfile "$@.d" \
	-- --target=$(1) $(2)
endef
