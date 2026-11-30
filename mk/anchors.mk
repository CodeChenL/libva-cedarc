# Build only project-owned hooks; vendor DSOs remain unmodified.
PYTHON ?= python3
READELF ?= readelf
CARGO ?= cargo
RUST_TARGET ?= aarch64-unknown-linux-gnu
RS_DIR ?= $(BUILD)/rust
CEDAR_INCLUDE_DIR ?= /usr/include
CEDAR_LIBRARY_DIR ?= /usr/lib/aarch64-linux-gnu
ANCHOR_CODECS ?= h264 h265 jpeg mpeg2 mpeg4 vp8 vp9

anchor_manifest := native/runtime_hevc.h
anchor_checker := tools/check-cedar-abi.py
anchor_sdk := $(or $(realpath $(CEDAR_LIBRARY_DIR)),$(abspath $(CEDAR_LIBRARY_DIR)))
HEVC_RUNTIME_DIR ?= $(anchor_sdk)
export HEVC_RUNTIME_DIR
anchor_rsdir := $(RS_DIR)/obj/anchors
anchor_rs_config := $(anchor_rsdir)/.config
anchor_hevc_config := $(anchor_rsdir)/.hevc-runtime
anchor_rs_settings := $(CC)|$(anchor_sdk)|$(CARGO)|$(RUST_TARGET)

# Force the stamp only on a changed configuration, not on every make.
# This also catches switching SDK directories whose files have older mtimes.
.PHONY: anchor-config-changed
ifneq ($(file <$(anchor_rs_config)),$(anchor_rs_settings))
$(anchor_rs_config): anchor-config-changed
endif
$(anchor_rs_config): private anchor_settings := $(anchor_rs_settings)
$(anchor_rs_config):
	@mkdir -p "$(@D)"
	@printf '%s\n' "$(anchor_settings)" > "$@"

# Changing the installed runtime path only relinks the matched HEVC DSO.
.PHONY: anchor-hevc-runtime-changed
ifneq ($(file <$(anchor_hevc_config)),$(HEVC_RUNTIME_DIR))
$(anchor_hevc_config): anchor-hevc-runtime-changed
endif
$(anchor_hevc_config): mk/anchors.mk
	@set -eu; dir=$$HEVC_RUNTIME_DIR; \
	case "$$dir" in ''|/|[!/]*|*[!A-Za-z0-9_./+-]*) \
	    echo 'HEVC_RUNTIME_DIR must be a plain absolute path' >&2; exit 1;; esac; \
	case "$$dir/" in *//*|*/./*|*/../*) \
	    echo 'HEVC_RUNTIME_DIR must not contain empty, . or .. components' >&2; exit 1;; esac; \
	mkdir -p "$(@D)"; printf '%s\n' "$$dir" > "$@"

anchor_plugin_h264 := libawh264.so
anchor_plugin_h265 := libawh265.so
anchor_plugin_h265-matched := $(anchor_plugin_h265)
anchor_plugin_jpeg := libawmjpeg.so
anchor_plugin_mpeg2 := libawmpeg2.so
anchor_plugin_mpeg4 := libawmpeg4normal.so
anchor_plugin_vp8 := libawvp8.so
anchor_plugin_vp9 := libawvp9HwAL.so
anchor_hevc_libs := $(shell awk -F '"' '/^[[:space:]]*X/{print $$2}' $(anchor_manifest))
anchor_codecs := h264 h265 h265-matched jpeg mpeg2 mpeg4 vp8 vp9
anchor_rs_outputs := $(foreach codec,$(anchor_codecs),$(RS_DIR)/libcedarc_va_fbm-$(codec).so)

.PHONY: rust-anchors
rust-anchors: $(foreach codec,$(ANCHOR_CODECS),$(RS_DIR)/libcedarc_va_fbm-$(codec).so)

anchor_rs_base := $(RS_DIR)/cargo-anchor/base
anchor_rs_vp8 := $(RS_DIR)/cargo-anchor/vp8
anchor_base_archive := $(anchor_rs_base)/$(RUST_TARGET)/release/libcedarc_va_rs.a
anchor_vp8_archive := $(anchor_rs_vp8)/$(RUST_TARGET)/release/libcedarc_va_rs.a
$(anchor_base_archive): private anchor_target_dir := $(anchor_rs_base)
$(anchor_base_archive): private anchor_features := anchor
$(anchor_vp8_archive): private anchor_target_dir := $(anchor_rs_vp8)
$(anchor_vp8_archive): private anchor_features := anchor,vp8-isr
$(anchor_base_archive) $(anchor_vp8_archive): Cargo.toml Cargo.lock $(wildcard src/*.rs) $(anchor_rs_config) mk/anchors.mk
	$(CARGO) rustc --manifest-path Cargo.toml --target-dir "$(anchor_target_dir)" \
		--target "$(RUST_TARGET)" --release --offline --locked --no-default-features \
		--features "$(anchor_features)" -- -C relocation-model=pic \
		$(if $(filter aarch64%,$(RUST_TARGET)),-C target-feature=-outline-atomics)
	@test -f "$@"
	@touch "$@"

# Link the matched closure in manifest order. All nine must be direct
# dependencies, so vendor-internal search paths cannot select other versions.
anchor_deps = $(if $(filter h265-matched,$(1)),$(anchor_hevc_libs),$(anchor_plugin_$(1)) libvdecoder.so libfbm.so)
anchor_rs_archive = $(if $(filter vp8,$(1)),$(anchor_vp8_archive),$(anchor_base_archive))
anchor_rs_map = $(if $(filter vp8,$(1)),native/ffi/anchor-vp8.map,native/ffi/anchor.map)

# $(1): output, $(2): codec, $(3): object/archive input(s), $(4): Rust map.
define anchor_rule
$(1): private anchor_codec := $(2)
$(1): private anchor_vendor_libs := $(call anchor_deps,$(2))
$(1): private anchor_plugin := $(anchor_plugin_$(2))
$(1): private anchor_objects := $(3)
$(1): private anchor_map := $(4)
$(1): $(3) $(4) $(addprefix $(anchor_sdk)/,$(call anchor_deps,$(2))) $(if $(filter mpeg4,$(2)),$(anchor_sdk)/libawmpeg4base.so) $(if $(filter h265-matched,$(2)),$(anchor_manifest) $(anchor_hevc_config))
endef
$(foreach c,$(anchor_codecs),$(eval $(call anchor_rule,$(RS_DIR)/libcedarc_va_fbm-$(c).so,$(c),$(call anchor_rs_archive,$(c)),$(call anchor_rs_map,$(c)))))

anchor_check = $(PYTHON) "$(anchor_checker)" --readelf "$(READELF)" \
	--sdk "$(1)" --codec "$(anchor_codec)" --plugin "$(anchor_plugin)" --soname "$(@F)" \
	$(if $(filter h265-matched,$(anchor_codec)),--manifest "$(anchor_manifest)")
anchor_comma := ,
$(anchor_rs_outputs): mk/anchors.mk $(anchor_checker)
	@mkdir -p "$(@D)"
	$(call anchor_check,$(anchor_sdk))
	@set -eu; tmp=$$(mktemp "$(@D)/.$(@F).XXXXXX"); \
	trap 'rm -f -- "$$tmp"' EXIT; \
	$(CC) -fPIC -shared -Wl,-soname,"$(@F)",-z,defs,-rpath-link,"$(anchor_sdk)" \
		-nostdlib -Wl,--gc-sections,-u,cc_fbm_bind "-Wl,--version-script=$(anchor_map)" \
		$(if $(filter vp8,$(anchor_codec)),-Wl$(anchor_comma)-u$(anchor_comma)cc_fbm_bind_vp8_v1) \
		$(if $(filter h265-matched,$(anchor_codec)),-Wl$(anchor_comma)--disable-new-dtags$(anchor_comma)-rpath$(anchor_comma)"$$HEVC_RUNTIME_DIR") \
		$(foreach obj,$(anchor_objects),"$(obj)") -L"$(anchor_sdk)" \
		-Wl,--no-as-needed $(addprefix -l:,$(anchor_vendor_libs)) -Wl,--as-needed -o "$$tmp"; \
	$(call anchor_check,$(if $(filter h265-matched,$(anchor_codec)),$$HEVC_RUNTIME_DIR,$(anchor_sdk))) --elf "$$tmp"; \
	chmod 0755 "$$tmp"; \
	mv -fT -- "$$tmp" "$@"
