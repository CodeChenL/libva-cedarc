# Single non-Tina decoder ABI for both the loader and the decoder session.
decoder_abi_header := native/ffi/cedar_decoder_abi.h
decoder_abi_types := cc_(codec_id|stream_codec_(caps|api|status)|stream_fbm_(probe|output)|fbm_(bind_fn|bind_vp8_fn|original|scope)|vp8_isr_fn|sbm_(wakeup_bind_fn|add_fn|snapshot_fn|complete_fn))|Elf64_(Ehdr|Phdr|Dyn)|link_map|EVDECODERESULT|EPIXELFORMAT|stat|timespec
decoder_abi_vars := CC_.*|VIDEO_CODEC_FORMAT_.*|VDECODE_RESULT_.*|LM_ID_.*|RTLD_.*|E(INVAL|NOTSUP|NOENT|NOMEM|LIBBAD|LIBACC|BUSY|IO|INTR|AGAIN)|PATH_MAX|O_(RDONLY|NOFOLLOW|CLOEXEC|NONBLOCK)|AT_SYMLINK_NOFOLLOW|S_IF(MT|REG)|F_(DUPFD_CLOEXEC|GETFD)|PROT_.*|MAP_(SHARED|PRIVATE|ANONYMOUS)|EI_(CLASS|DATA)|ELFCLASS64|ELFDATA2LSB|EM_AARCH64|ET_DYN|PT_(DYNAMIC|LOAD)|DT_(NULL|STRTAB|STRSZ|RUNPATH|FILTER|AUXILIARY|DEPAUDIT|AUDIT|RPATH|NEEDED|SONAME)|PIXEL_FORMAT_NV12|DISABLE_AFBC_ALL_SIZE|VE_SUPPORT_DECODER_LBC_MODE|IS_MIRACAST_STREAM|SEEK_END|MFD_CLOEXEC|_SC_PAGESIZE|CLOCK_MONOTONIC|TIMER_ABSTIME|SYS_futex|FUTEX_.*
decoder_abi_funcs := __errno_location|access|asprintf|close|dirfd|closedir|opendir|readdir|dl(addr1?|close|info|mopen|sym)|fstat(at)?|fcntl|mmap|munmap|realpath|snprintf|free|getenv|open|pthread_mutex_(init|lock|unlock)|cc_sbm_wakeup_(snapshot|complete)|CreateVideoDecoder|InitializeVideoDecoder|DestroyVideoDecoder|ResetVideoDecoder|RequestVideoStreamBuffer|SubmitVideoStreamData|DecodeVideoStream|RequestPicture|ReturnPicture|AddVDPlugin|MemAdapterGetOpsS|cc_stream_codec_(load|caps)|cc_legacy_decode_abi_ready|cc_stream_vp9_p2_runtime_ready|hevc_matched_runtime_ready|lseek|nanosleep|clock_gettime|clock_nanosleep|syscall|sysconf|mprotect|memfd_create|pread|ftruncate

define generate_decoder_abi
"$(3)" "$(decoder_abi_header)" --use-core --rust-edition 2021 --no-prepend-enum-name \
	--allowlist-type '$(decoder_abi_types)' --allowlist-var '$(decoder_abi_vars)' \
	--allowlist-function '$(decoder_abi_funcs)' --formatter none --output "$@" --depfile "$@.d" \
	-- --target=$(1) $(2)
endef
