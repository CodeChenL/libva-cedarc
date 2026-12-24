# Generate with the Debian synchronous encoder SDK, never the decoder view.
# ENCODER_CFLAGS may select a different include root from CEDAR_CFLAGS.
ENCODER_CFLAGS ?= $(CEDAR_CFLAGS)
encoder_abi_header := native/ffi/cedar_encoder_abi.h
encoder_abi_types := cc_encode_(profile|config|input|packet)|cc_encoder|Venc(HeaderData|H264ConstraintFlag|H264Param|H265Param|H265TranS|H265SaoS|QPRange|RcParam|GopParam)|VENC_RESULT_TYPE
encoder_abi_funcs := MemAdapterGetOpsS|VideoEnc(Create|Destroy|Init|UnInit|GetParameter|SetParameter)|VideoEncodeOneFrame|VideoEncoder(Get|Free)VeIommuAddr|AddOneInputBuffer|AlreadyUsedInputBuffer|ValidBitstreamFrameNum|GetOneBitstreamFrame|FreeOneBitStreamFrame|cc_(rs_encode_(validate_config|input_layout|input_size)|encode_validate_video_(headers|packet))|f?stat64|faccessat|fopen64|fgets|fclose|fcntl64|lseek64|close|poll|snprintf|free|__errno_location
encoder_abi_vars := VENC_BUFFERFLAG_KEYFRAME|AT_(FDCWD|EACCESS)|S_IF(MT|CHR)|R_OK|W_OK|F_DUPFD_CLOEXEC|POLL(IN|ERR|HUP|NVAL)|SEEK_END|E(INVAL|NOMEM|NODEV|NOENT|NOTSUP|IO|NOSPC|PROTO|AGAIN|INTR)

define generate_encoder_abi
"$(3)" "$(encoder_abi_header)" --use-core --rust-edition 2021 \
	--no-prepend-enum-name --allowlist-type '$(encoder_abi_types)' \
	--allowlist-function '$(encoder_abi_funcs)' --allowlist-var '$(encoder_abi_vars)' \
	--formatter none --output "$@" --depfile "$@.d" \
	-- --target=$(1) $(2)
endef
