# Rust driver with generated bindings to libva and the external CedarC SDK.
RUST_TARGET ?= $(if $(filter aarch64%,$(shell $(CC) -dumpmachine)),aarch64-unknown-linux-gnu,$(shell rustc -vV | sed -n 's/^host: //p'))
CARGO ?= cargo
rs_required_ports := surface va-objects va-submit va-caps va-encode cedar-stream \
	encode-config encode-packet h264 hevc vpx jpeg mpeg2 mpeg4
RUST_PORTS ?= $(rs_required_ports)
RS_DIR = $(BUILD)/rust
RS_CARGO = $(RS_DIR)/cargo
RS_LIB = $(RS_CARGO)/$(RUST_TARGET)/release/libcedarc_va_rs.a
RS_DRIVER = $(RS_DIR)/cedarc_rs_drv_video.so
RS_MAP = native/ffi/driver.map
rs_va_abi := $(RS_DIR)/va-abi.rs
rs_encoder_abi := $(RS_DIR)/cedar-encoder-abi.rs
rs_decoder_abi := $(RS_DIR)/cedar-decoder-abi.rs
rs_build_features = driver $(RUST_PORTS)
rs_sources := $(wildcard src/*.rs src/va_driver/*.rs src/va_driver/submit/*.rs)

.PHONY: rust rust-driver
rust: rust-driver rust-anchors
rust-driver: $(RS_DRIVER)

# Generated header dependencies and the Rust build configuration.
.PHONY: rs-config-check
$(RS_DIR)/.config: rs-config-check
	@mkdir -p "$(@D)"
	$(if $(filter-out $(RUST_PORTS),$(rs_required_ports)),$(error RUST_PORTS is missing required Rust ports: $(filter-out $(RUST_PORTS),$(rs_required_ports)). The C implementations are archived))
	@printf '%s\n' '$(RUST_TARGET)|$(rs_build_features)|$(CC)|$(CARGO)|$(RUSTFLAGS)|$(CARGO_ENCODED_RUSTFLAGS)|$(CPPFLAGS)|$(VA_CFLAGS)|$(CEDAR_CFLAGS)|$(ENCODER_CFLAGS)|$(LDFLAGS)|$(CEDAR_LIBS)|$(ENCODER_LIBS)|$(BINDGEN)|$(BINDGEN_CLANG_ARGS)' > "$@.tmp"
	@cmp -s "$@.tmp" "$@" && rm -f "$@.tmp" || mv -f "$@.tmp" "$@"

$(rs_va_abi): $(va_abi_header) mk/va-abi.mk $(RS_DIR)/.config
	$(call generate_va_abi,$(RUST_TARGET),$(CPPFLAGS) $(VA_CFLAGS) $(BINDGEN_CLANG_ARGS),$(BINDGEN))

# Encoder bindings match the old Debian encoder compilation, not decoder TINA=0.
$(rs_encoder_abi): $(encoder_abi_header) mk/cedar-encoder-abi.mk mk/driver.mk $(RS_DIR)/.config
	$(call generate_encoder_abi,$(RUST_TARGET),$(CPPFLAGS) $(ENCODER_CFLAGS) $(BINDGEN_CLANG_ARGS) -UTINA_LINUX_SUPPORT -DTINA_LINUX_SUPPORT=1,$(BINDGEN))

$(rs_decoder_abi): $(decoder_abi_header) mk/cedar-decoder-abi.mk $(RS_DIR)/.config
	$(call generate_decoder_abi,$(RUST_TARGET),$(CPPFLAGS) $(CEDAR_CFLAGS) $(BINDGEN_CLANG_ARGS) -UTINA_LINUX_SUPPORT -DTINA_LINUX_SUPPORT=0,$(BINDGEN))

$(RS_LIB): Cargo.toml Cargo.lock build.rs native/runtime_hevc.h $(rs_sources) $(RS_DIR)/.config mk/driver.mk $(rs_va_abi) $(rs_encoder_abi) $(rs_decoder_abi)
	CC_LIBVA_BINDINGS="$(abspath $(rs_va_abi))" CC_CEDAR_ENCODER_BINDINGS="$(abspath $(rs_encoder_abi))" \
	CC_CEDAR_DECODER_BINDINGS="$(abspath $(rs_decoder_abi))" \
	$(CARGO) build --offline --locked --manifest-path Cargo.toml --release \
		--no-default-features --features '$(rs_build_features)' --target "$(RUST_TARGET)" \
		--target-dir "$(RS_CARGO)"
	@touch "$@"

$(RS_DRIVER): $(RS_LIB) $(RS_MAP) mk/driver.mk
	$(CC) -shared $(LDFLAGS) -Wl,-z,defs,--version-script=$(RS_MAP),-u,__vaDriverInit_1_22 \
		-o "$@" "$(RS_LIB)" \
		$(CEDAR_LIBS) $(ENCODER_LIBS) -lpthread -ldl -lm -lrt -lutil

-include $(rs_va_abi).d $(rs_encoder_abi).d $(rs_decoder_abi).d
