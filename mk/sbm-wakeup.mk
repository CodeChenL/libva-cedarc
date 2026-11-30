# Include explicitly with -f mk/sbm-wakeup.mk; do not mix with ordinary goals.
ifneq ($(filter rust-hevc-wakeup,$(MAKECMDGOALS)),)
ifneq ($(MAKECMDGOALS),rust-hevc-wakeup)
$(error rust-hevc-wakeup must be the only goal)
endif
ifneq ($(origin BUILD),command line)
$(error rust-hevc-wakeup requires an explicit isolated BUILD)
endif
ifeq ($(strip $(BUILD)),)
$(error BUILD must not be empty)
endif
ifneq ($(origin RS_DIR),file)
$(error rust-hevc-wakeup requires the standard BUILD/rust layout)
endif
wake_build := $(shell realpath -m -- "$(RS_DIR)")
wake_default := $(shell realpath -m -- build)
ifeq ($(wake_build),)
$(error cannot resolve the wakeup output directory)
endif
ifneq ($(filter $(wake_default) $(wake_default)/%,$(wake_build)),)
$(error rust-hevc-wakeup must not use the default build directory)
endif

WAKE_RUNTIME_DIR ?= $(anchor_sdk)
export WAKE_RUNTIME_DIR
wake_anchor := $(RS_DIR)/libcedarc_va_fbm-h265-matched-wakeup.so
wake_rs_dir := $(RS_DIR)/cargo-anchor/hevc-wakeup
wake_archive := $(wake_rs_dir)/$(RUST_TARGET)/release/libcedarc_va_rs.a
wake_map := native/ffi/anchor-hevc-wakeup.map
wake_stamp := $(anchor_rsdir)/.wakeup-runtime

.PHONY: rust-hevc-wakeup wake-runtime-check
rust-hevc-wakeup: rs_build_features += runtime-loader-wakeup sbm-wakeup
rust-hevc-wakeup: $(wake_anchor) $(RS_DRIVER)
$(RS_DIR)/.config: | $(wake_stamp)

$(wake_stamp): wake-runtime-check mk/sbm-wakeup.mk
	@set -eu; dir=$$WAKE_RUNTIME_DIR; \
	case "$$dir" in ''|/|[!/]*|*[!A-Za-z0-9_./+-]*) \
	    echo 'WAKE_RUNTIME_DIR must be a plain absolute SDK path' >&2; exit 1;; esac; \
	case "$$dir/" in *//*|*/./*|*/../*) \
	    echo 'WAKE_RUNTIME_DIR must be canonical (no empty, . or .. components)' >&2; exit 1;; esac; \
	mkdir -p "$(@D)"; tmp=$$(mktemp "$(@D)/.wakeup-runtime.XXXXXX"); \
	trap 'rm -f -- "$$tmp"' EXIT; \
	printf '%s\n' "$$dir" >"$$tmp"; \
	cmp -s "$$tmp" "$@" || mv -fT -- "$$tmp" "$@"

$(wake_archive): Cargo.toml Cargo.lock $(wildcard src/*.rs) $(anchor_rs_config) mk/anchors.mk mk/sbm-wakeup.mk
	$(CARGO) rustc --manifest-path Cargo.toml --target-dir "$(wake_rs_dir)" \
		--target "$(RUST_TARGET)" --release --offline --locked --no-default-features \
		--features sbm-wakeup-anchor -- -C relocation-model=pic \
		$(if $(filter aarch64%,$(RUST_TARGET)),-C target-feature=-outline-atomics)
	@test -f "$@"
	@touch "$@"

$(wake_anchor): $(wake_archive) $(wake_map) $(wake_stamp) \
               $(anchor_manifest) $(anchor_checker) tools/check-sbm-wakeup.py \
               $(addprefix $(anchor_sdk)/,$(anchor_hevc_libs))
	$(PYTHON) "$(anchor_checker)" --readelf "$(READELF)" --sdk "$(anchor_sdk)" \
	    --codec h265-matched --plugin libawh265.so --soname "$(@F)" --manifest "$(anchor_manifest)"
	@set -eu; tmp=$$(mktemp "$(@D)/.$(@F).XXXXXX"); \
	trap 'rm -f -- "$$tmp"' EXIT; \
	$(CC) -fPIC -shared -nostdlib -Wl,-soname,"$(@F)",-z,defs,-rpath-link,"$(anchor_sdk)" \
	    -Wl,--gc-sections,-u,cc_fbm_bind,-u,cc_sbm_wakeup_bind,--disable-new-dtags,-rpath,"$$WAKE_RUNTIME_DIR" \
	    -Wl,--version-script="$(wake_map)" "$(wake_archive)" \
	    -L"$(anchor_sdk)" -Wl,--no-as-needed $(addprefix -l:,$(anchor_hevc_libs)) -o "$$tmp"; \
	$(PYTHON) tools/check-sbm-wakeup.py "$(READELF)" "$(anchor_manifest)" "$$tmp" "$(@F)" "$$WAKE_RUNTIME_DIR"; \
	chmod 0755 "$$tmp"; mv -fT -- "$$tmp" "$@"
endif
