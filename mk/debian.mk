# Adapted from RSDK infra-package: a5af215 (cross-build), ed21ac1 (release).
.PHONY: deb deb-audit pre_debuild debuild post_debuild dch release
deb: post_debuild

-include .github/local/Makefile.local

DEBUILD ?= debuild
DEB ?=
CUSTOM_DEBUILD_ENV ?= DEB_BUILD_OPTIONS='parallel=1'
CUSTOM_DEBUILD_ARG ?=
DEB_VERSION := $(shell dpkg-parsechangelog -SVersion 2>/dev/null)
DEB_OUTPUT ?= ../libva-cedarc_$(DEB_VERSION)_arm64.deb
DEB_AUDIT_DIR ?= $(BUILD)/deb-audit
DPKG_DEB ?= dpkg-deb
NM ?= nm

# Chain the hooks so parallel make cannot run them out of order.
debuild: pre_debuild
	$(CUSTOM_DEBUILD_ENV) $(DEBUILD) --no-lintian --no-sign -b $(CUSTOM_DEBUILD_ARG) -aarm64

post_debuild: debuild
	@test "$$($(DPKG_DEB) -f "$(DEB_OUTPUT)" Version)" = "$(DEB_VERSION)"
	$(MAKE) deb-audit DEB="$(DEB_OUTPUT)"

pre_debuild: debian

dch: debian/changelog
	gbp dch --ignore-branch --git-author --multimaint-merge --release --spawn-editor=never \
		--git-log='--no-merges --perl-regexp --invert-grep --grep=^(chore:\stemplates\sgenerated)' \
		--dch-opt=--upstream --commit --commit-msg='feat: release %(version)s'

release:
	gh workflow run new_version.yaml --ref "$$(git branch --show-current)" -f release=true

# Validate the files that will actually be installed, not only their build
# inputs. The package remains AArch64-only.
deb-audit:
	@test -n "$(DEB)" || { echo 'usage: make deb-audit DEB=path/to/libva-cedarc_*.deb' >&2; exit 2; }
	@test -f "$(DEB)" || { echo "missing package: $(DEB)" >&2; exit 2; }
	@test "$$($(DPKG_DEB) -f "$(DEB)" Package)" = libva-cedarc
	@test "$$($(DPKG_DEB) -f "$(DEB)" Architecture)" = arm64
	@set -eu; mkdir -p -- "$(DEB_AUDIT_DIR)"; \
		audit=$$(mktemp -d -- "$(DEB_AUDIT_DIR)/package.XXXXXXXX"); \
		trap 'rm -rf -- "$$audit"' EXIT; \
		$(DPKG_DEB) -x "$(DEB)" "$$audit"; \
		root="$$audit/usr/lib/aarch64-linux-gnu"; \
		test "$$($(NM) -D --defined-only "$$root/dri/cedarc_rs_drv_video.so" | awk '{print $$3}')" = __vaDriverInit_1_22; \
		test "$$(find "$$root/dri" -mindepth 1 -maxdepth 1 | wc -l)" -eq 8; \
		for elf in "$$root"/dri/*.so; do \
			test -f "$$elf" && test ! -L "$$elf" || exit 1; \
			test "$$(LC_ALL=C $(READELF) -h "$$elf" | awk '/Machine:/{print $$2}')" = AArch64; \
		done; \
		for codec in h264 jpeg mpeg2 mpeg4 vp8 vp9; do \
			case "$$codec" in \
				h264) plugin=libawh264.so ;; \
				jpeg) plugin=libawmjpeg.so ;; \
				mpeg2) plugin=libawmpeg2.so ;; \
				mpeg4) plugin=libawmpeg4normal.so ;; \
				vp8) plugin=libawvp8.so ;; \
				vp9) plugin=libawvp9HwAL.so ;; \
			esac; \
			"$(PYTHON)" tools/check-cedar-abi.py --readelf "$(READELF)" \
				--sdk "$(CEDAR_LIBRARY_DIR)" --codec "$$codec" --plugin "$$plugin" \
				--soname "libcedarc_va_fbm-$$codec.so" \
				--elf "$$root/dri/libcedarc_va_fbm-$$codec.so"; \
		done; \
		hevc_dir=$$(awk -F '"' '/^#define CC_HEVC_PACKAGED_RUNTIME_DIR /{print $$2}' native/runtime_hevc.h); \
		test -n "$$hevc_dir"; \
		"$(PYTHON)" tools/check-cedar-abi.py --readelf "$(READELF)" \
			--sdk "$$hevc_dir" --codec h265-matched --plugin libawh265.so \
			--soname libcedarc_va_fbm-h265-matched.so --manifest native/runtime_hevc.h \
			--elf "$$root/dri/libcedarc_va_fbm-h265-matched.so"; \
		links="$$audit$$hevc_dir"; \
		test "$$(find "$$links" -mindepth 1 -maxdepth 1 | wc -l)" -eq 9; \
		for name in $$(awk -F '"' '/^[[:space:]]*X/{print $$2}' native/runtime_hevc.h); do \
			test "$$(readlink "$$links/$$name")" = "../../$$name"; \
		done
	@echo 'deb-audit: driver and seven anchors verified'
