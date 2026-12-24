# Host-only codec regression. Existing test scripts generate and check the
# media; Make builds every Rust-backed test library once for all lanes.
HOSTCC ?= cc
HOST_CFLAGS ?= -O2 -g
PKG_CONFIG ?= pkg-config
HOST_VA_CFLAGS ?= $(shell $(PKG_CONFIG) --cflags libva 2>/dev/null)
ifeq ($(strip $(HOST_VA_CFLAGS)),)
ifeq ($(filter command environment command line,$(origin HOST_VA_CFLAGS)),)
# No libva.pc (for example the devcontainer without libva-dev): fall back to
# the system header directory when the VA headers are installed there.
HOST_VA_CFLAGS := $(if $(wildcard /usr/include/va/va.h),-I/usr/include,)
endif
endif
CEDAR_INCLUDE_DIR ?= /usr/include
CARGO ?= cargo
RUSTC ?= rustc
FFMPEG ?= ffmpeg
PYTHON ?= python3
BUILD ?= build
# Keep old-layout .d files out of the new build's dependency graph.
RUST_CHECK_DIR ?= $(BUILD)/rust-check

# Honor explicit VA_CFLAGS for native-only callers unless they supply the
# host-specific variable. Do not inherit a cross build's ordinary SDK flags.
rc_explicit_va = $(filter command environment,$(origin VA_CFLAGS))
rc_explicit_host_va = $(filter command environment,$(origin HOST_VA_CFLAGS))
rc_va = $(if $(and $(rc_explicit_va),$(if $(rc_explicit_host_va),,1)),$(VA_CFLAGS),$(HOST_VA_CFLAGS))
rc_flags = $(HOST_CFLAGS) -std=gnu11 -Wall -Wextra -Werror -Inative $(rc_va)
rc_features := h264 hevc jpeg mpeg2 mpeg4 vpx h263
rc_lib := $(RUST_CHECK_DIR)/libcodecs.so
rc_archive := $(RUST_CHECK_DIR)/libcedarc_va_rs.a
rc_va_abi := $(RUST_CHECK_DIR)/va-abi.rs
rc_decoder_abi := $(RUST_CHECK_DIR)/cedar-decoder-abi.rs
rc_symbols := cc_h264_au cc_h264_au_profile cc_hevc_au cc_hevc_au_reordered \
	cc_hevc_au_length4 cc_hevc_au_length4_p_prefix cc_jpeg_au \
	cc_mpeg2_au cc_mpeg2_gop_au cc_mpeg2_main_stream_au cc_mpeg2_gop_finish \
	cc_mpeg4_au cc_vp8_frame cc_vp8_frame_normalize cc_vp9_frame cc_h263_au
rc_captures := $(addprefix $(RUST_CHECK_DIR)/,test_hevc_capture.so test_mpeg_va_capture.so \
	test_mpeg4_va_sink.so test_vpx_va.so)
rc_sinks := $(addprefix $(RUST_CHECK_DIR)/,test_hevc_va_sink.so test_mpeg2_va_sink.so)
rc_env = FFMPEG="$(FFMPEG)" VA_CFLAGS="$(rc_va)" CC="$(HOSTCC)"
rc_comma := ,

.PHONY: rust-check-codecs rust-test-binaries $(addprefix rust-check-,h264 hevc mpeg-jpeg mpeg4 vpx h263) rc-config-force host-ffmpeg-check
# The codec lanes shell out to host ffmpeg through the test scripts. Fail
# with an actionable message instead of a Python traceback when it is missing.
host-ffmpeg-check:
	@command -v "$(FFMPEG)" >/dev/null 2>&1 || { \
		echo "rust-check-codecs needs host ffmpeg (FFMPEG=$(FFMPEG)), which is missing."; \
		echo "Run make devcontainer_setup to install the build dependencies."; \
		exit 1; }
rust-check-codecs: host-ffmpeg-check rust-check-h264 rust-check-hevc rust-check-mpeg-jpeg \
	rust-check-mpeg4 rust-check-vpx rust-check-h263
	$(PYTHON) -B tests/test_a733_timing.py
rust-test-binaries: $(rc_lib) $(rc_captures) $(rc_sinks) \
	$(RUST_CHECK_DIR)/test_hevc $(RUST_CHECK_DIR)/test_h263

# Optional target-ABI fixtures. Build only, never part of the driver or HIL.
.PHONY: va-abi-fixtures
va-abi-fixtures:
	@set -eu; dir="$(BUILD)/va-abi-fixtures"; mkdir -p "$$dir"; \
	for src in tests/test_va_copy_surface*.c tests/test_va_derive_imported.c \
	           tests/test_va_vpp_*.c tests/test_g2d_*.c; do \
		name=$$(basename "$$src" .c); \
		$(CC) $(CPPFLAGS) $(CFLAGS) $(VA_CFLAGS) -std=gnu11 -Wall -Wextra -Werror \
			"$$src" $(LDFLAGS) -lva-drm -lva -lm -o "$$dir/$$name"; \
	done

$(RUST_CHECK_DIR)/.c-config: rc-config-force
	@mkdir -p "$(@D)"
	@printf '%s\n' '$(HOSTCC)|$(rc_flags)' > "$@.tmp"
	@cmp -s "$@.tmp" "$@" && rm -f "$@.tmp" || mv -f "$@.tmp" "$@"

$(RUST_CHECK_DIR)/.cargo-config: rc-config-force
	@mkdir -p "$(@D)"
	@printf '%s\n' '$(RUSTC)|$(CARGO)|$(RUSTFLAGS)|$(CARGO_ENCODED_RUSTFLAGS)|$(HOST_BINDGEN)|$(HOST_BINDGEN_CLANG_ARGS)|$(CEDAR_INCLUDE_DIR)' > "$@.tmp"
	@cmp -s "$@.tmp" "$@" && rm -f "$@.tmp" || mv -f "$@.tmp" "$@"

$(rc_va_abi): $(va_abi_header) mk/va-abi.mk $(RUST_CHECK_DIR)/.c-config $(RUST_CHECK_DIR)/.cargo-config
	host=$$($(RUSTC) -vV | sed -n 's/^host: //p'); test -n "$$host" && \
		$(call generate_va_abi,$$host,$(rc_va) $(HOST_BINDGEN_CLANG_ARGS),$(HOST_BINDGEN))

$(rc_archive): Cargo.toml Cargo.lock $(wildcard src/*.rs) \
		mk/check-codecs.mk $(RUST_CHECK_DIR)/.cargo-config $(rc_va_abi)
	@mkdir -p "$(@D)"
	host=$$($(RUSTC) -vV | sed -n 's/^host: //p'); test -n "$$host" && \
		CC_LIBVA_BINDINGS="$(abspath $(rc_va_abi))" RUSTC="$(RUSTC)" $(CARGO) build --manifest-path Cargo.toml \
			--locked --offline --release --no-default-features --features '$(rc_features) va-submit' \
			--target "$$host" --target-dir "$(RUST_CHECK_DIR)/cargo" && \
		cp "$(RUST_CHECK_DIR)/cargo/$$host/release/libcedarc_va_rs.a" "$@"

$(RUST_CHECK_DIR)/test_%.o: tests/test_%.c $(RUST_CHECK_DIR)/.c-config mk/check-codecs.mk
	$(HOSTCC) $(rc_flags) $(if $(filter test_vpx_va.o,$(@F)),-Wno-unused-parameter) \
		-fPIC -MMD -MP -c "$<" -o "$@"

$(rc_lib): $(rc_archive)
	$(HOSTCC) -shared -Wl,-z,defs $(foreach s,$(rc_symbols),-Wl$(rc_comma)--require-defined=$(s)) \
		-o "$@" $^ -lpthread -ldl -lm -lrt -lutil

$(rc_captures): $(RUST_CHECK_DIR)/%.so: $(RUST_CHECK_DIR)/%.o $(rc_lib)
	$(HOSTCC) -shared -Wl,-z,defs -o "$@" "$<" "$(abspath $(rc_lib))" -ldl

$(rc_sinks): $(RUST_CHECK_DIR)/%.so: $(RUST_CHECK_DIR)/%.o
	$(HOSTCC) -shared -Wl,-z,defs -o "$@" "$<"

$(RUST_CHECK_DIR)/test_hevc $(RUST_CHECK_DIR)/test_h263: %: %.o $(rc_lib)
	$(HOSTCC) -o "$@" "$<" "$(abspath $(rc_lib))"

.PHONY: rust-check-hevc-a1
rust-check-hevc-a1: $(RUST_CHECK_DIR)/test_hevc_capture.so $(RUST_CHECK_DIR)/test_hevc_va_sink.so
	$(rc_env) CC_TEST_VA_CAPTURE="$(abspath $(RUST_CHECK_DIR)/test_hevc_capture.so)" \
		CC_TEST_VA_SINK="$(abspath $(RUST_CHECK_DIR)/test_hevc_va_sink.so)" \
		$(PYTHON) tests/test_hevc_a1.py \
		--capture "$(abspath $(RUST_CHECK_DIR)/test_hevc_capture.so)" \
		--sink "$(abspath $(RUST_CHECK_DIR)/test_hevc_va_sink.so)"

rust-check-h264: $(rc_lib)
	$(rc_env) CC_TEST_H264_LIB="$(abspath $(rc_lib))" $(PYTHON) tests/test_h264.py

rust-check-hevc: $(RUST_CHECK_DIR)/test_hevc $(RUST_CHECK_DIR)/test_hevc_capture.so \
		$(RUST_CHECK_DIR)/test_hevc_va_sink.so
	"$(RUST_CHECK_DIR)/test_hevc"
	$(rc_env) CC_TEST_VA_CAPTURE="$(abspath $(RUST_CHECK_DIR)/test_hevc_capture.so)" \
		CC_TEST_VA_SINK="$(abspath $(RUST_CHECK_DIR)/test_hevc_va_sink.so)" sh tests/test_hevc_reorder.sh

rust-check-mpeg-jpeg: $(RUST_CHECK_DIR)/test_mpeg_va_capture.so $(RUST_CHECK_DIR)/test_mpeg2_va_sink.so
	$(rc_env) CC_TEST_VA_CAPTURE="$(abspath $(word 1,$^))" \
		CC_TEST_VA_SINK="$(abspath $(word 2,$^))" sh tests/test_mpeg_jpeg.sh --sink

rust-check-mpeg4: $(RUST_CHECK_DIR)/test_mpeg4_va_sink.so
	$(rc_env) CC_TEST_VA_SINK="$(abspath $<)" sh tests/test_mpeg4.sh

rust-check-vpx: $(RUST_CHECK_DIR)/test_vpx_va.so
	$(rc_env) CC_TEST_VA_SINK="$(abspath $<)" sh tests/test_vpx.sh

rust-check-h263: $(RUST_CHECK_DIR)/test_h263
	$(rc_env) CC_TEST_H263_EXE="$(abspath $<)" $(PYTHON) tests/test_h263.py

# The encoder checks link a separate Rust archive; the SDK calls in use
# are satisfied by the existing mocks, not a vendor runtime.
re_archive := $(RUST_CHECK_DIR)/encode/libcedar_encoder.a
re_abi := $(RUST_CHECK_DIR)/encode/cedar-encoder-abi.rs
re_test_objs := $(addprefix $(RUST_CHECK_DIR)/encode/,test_va_encode.o test_cedar_encode.o)
re_flags = $(rc_flags) -Inative/ffi -isystem "$(CEDAR_INCLUDE_DIR)" \
	-ffunction-sections -fdata-sections
$(RUST_CHECK_DIR)/encode/.config: rc-config-force
	@mkdir -p "$(@D)"
	@printf '%s\n' '$(HOSTCC)|$(re_flags)' > "$@.tmp"
	@cmp -s "$@.tmp" "$@" && rm -f "$@.tmp" || mv -f "$@.tmp" "$@"
$(re_abi): $(encoder_abi_header) mk/cedar-encoder-abi.mk mk/check-codecs.mk $(RUST_CHECK_DIR)/encode/.config $(RUST_CHECK_DIR)/.cargo-config
	host=$$($(RUSTC) -vV | sed -n 's/^host: //p'); test -n "$$host" && \
		$(call generate_encoder_abi,$$host,-isystem "$(CEDAR_INCLUDE_DIR)" $(HOST_BINDGEN_CLANG_ARGS),$(HOST_BINDGEN))
$(re_archive): Cargo.toml Cargo.lock $(wildcard src/*.rs) mk/check-codecs.mk $(RUST_CHECK_DIR)/.cargo-config $(re_abi) $(rc_va_abi)
	host=$$($(RUSTC) -vV | sed -n 's/^host: //p'); test -n "$$host" && \
		CC_CEDAR_ENCODER_BINDINGS="$(abspath $(re_abi))" CC_LIBVA_BINDINGS="$(abspath $(rc_va_abi))" \
		RUSTC="$(RUSTC)" $(CARGO) build --manifest-path Cargo.toml \
			--locked --offline --release --no-default-features --features 'encode-test-hooks va-encode' \
			--target "$$host" --target-dir "$(RUST_CHECK_DIR)/encode/cargo" && \
		cp "$(RUST_CHECK_DIR)/encode/cargo/$$host/release/libcedarc_va_rs.a" "$@"
$(re_test_objs): $(RUST_CHECK_DIR)/encode/%.o: tests/%.c $(RUST_CHECK_DIR)/encode/.config mk/check-codecs.mk
	$(HOSTCC) $(re_flags) -MMD -MP -c "$<" -o "$@"
$(RUST_CHECK_DIR)/encode/test_va_encode: $(RUST_CHECK_DIR)/encode/test_va_encode.o $(re_archive)
	$(HOSTCC) -Wl,--gc-sections -o "$@" $^ -lpthread -ldl -lm -lrt -lutil
$(RUST_CHECK_DIR)/encode/test_cedar_encode: $(RUST_CHECK_DIR)/encode/test_cedar_encode.o \
		$(re_archive)
	$(HOSTCC) -Wl,--gc-sections,--wrap=stat64,--wrap=faccessat,--wrap=fstatfs64,--wrap=fopen64,--wrap=poll \
		-o "$@" $^ -lpthread -ldl -lm -lrt -lutil
.PHONY: rust-check-encode
rust-check-encode: $(RUST_CHECK_DIR)/encode/test_va_encode $(RUST_CHECK_DIR)/encode/test_cedar_encode
	$(RUST_CHECK_DIR)/encode/test_va_encode
	$(RUST_CHECK_DIR)/encode/test_cedar_encode

# Keep other fixtures out of the process-wide lock while a test controls
# thread ordering. The concurrency tests still run their own workers.
.PHONY: rust-check-submit rust-check
rust-check-submit: $(rc_va_abi) $(re_abi) $(rc_decoder_abi)
	host=$$($(RUSTC) -vV | sed -n 's/^host: //p'); test -n "$$host" && \
		CC_CEDAR_ENCODER_BINDINGS="$(abspath $(re_abi))" CC_LIBVA_BINDINGS="$(abspath $(rc_va_abi))" \
		CC_CEDAR_DECODER_BINDINGS="$(abspath $(rc_decoder_abi))" RUSTC="$(RUSTC)" $(CARGO) test --lib \
			--locked --offline --no-default-features --features 'driver surface $(rc_features)' \
			--target "$$host" --target-dir "$(RUST_CHECK_DIR)/submit/cargo" -- --test-threads=1
rust-check: rust-check-submit rust-check-encode rust-check-codecs

# Opt-in host check: requires the Cedar SDK headers but no vendor runtime.
$(rc_decoder_abi): $(decoder_abi_header) mk/cedar-decoder-abi.mk mk/check-codecs.mk $(RUST_CHECK_DIR)/.cargo-config
	host=$$($(RUSTC) -vV | sed -n 's/^host: //p'); test -n "$$host" && \
		$(call generate_decoder_abi,$$host,-isystem "$(CEDAR_INCLUDE_DIR)" $(HOST_BINDGEN_CLANG_ARGS),$(HOST_BINDGEN))

# The capability and decoder test modules import generated VA ABI constants.
.PHONY: rust-check-vp9-p2
rust-check-vp9-p2: $(rc_va_abi) $(rc_decoder_abi)
	CC_LIBVA_BINDINGS="$(abspath $(rc_va_abi))" RUSTC="$(RUSTC)" \
		$(CARGO) test --locked --offline --no-default-features \
		--features va-caps,va-abi --target-dir "$(RUST_CHECK_DIR)/vp9-p2" va_caps::tests
	CC_CEDAR_DECODER_BINDINGS="$(abspath $(rc_decoder_abi))" \
		CC_LIBVA_BINDINGS="$(abspath $(rc_va_abi))" RUSTC="$(RUSTC)" \
		$(CARGO) test --locked --offline --no-default-features \
		--features cedar-decoder,surface,sbm-wakeup,va-abi \
		--target-dir "$(RUST_CHECK_DIR)/vp9-p2" cedar_decoder::

-include $(rc_va_abi).d $(rc_decoder_abi).d
-include $(re_test_objs:.o=.d) $(re_abi).d
-include $(rc_captures:.so=.d) $(rc_sinks:.so=.d) \
	$(RUST_CHECK_DIR)/test_h263.d $(RUST_CHECK_DIR)/test_hevc.d
