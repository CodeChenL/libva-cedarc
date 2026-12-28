CC ?= cc
.DEFAULT_GOAL := all
.DELETE_ON_ERROR:
HOSTCC ?= cc
BUILD ?= build
PKG_CONFIG ?= pkg-config
VA_CFLAGS ?= $(shell $(PKG_CONFIG) --cflags libva libdrm)
CEDAR_CFLAGS ?= -isystem "$(CEDAR_INCLUDE_DIR)"
CEDAR_LIBS ?= -L"$(CEDAR_LIBRARY_DIR)" -Wl,-rpath-link,"$(CEDAR_LIBRARY_DIR)" \
	-lvdecoder -lvideoengine -lMemAdapter -lVE -lcdc_base -lpthread -ldl
ENCODER_LIBS ?= -lvencoder
ANCHOR_CODECS ?= h264 h265 jpeg mpeg2 mpeg4 vp8 vp9
CEDAR_INCLUDE_DIR ?= /usr/include
CEDAR_LIBRARY_DIR ?= /usr/lib/aarch64-linux-gnu

# The C-reference driver and C anchors are archival, not build targets.
.PHONY: all test check-offline
all: rust

test: check-offline
check-offline: rust-check

$(BUILD):
	mkdir -p "$@"

# Skip compiler-dependent rules only when all requested goals are setup steps.
ifneq ($(filter-out ci-sdk devcontainer_setup,$(or $(MAKECMDGOALS),$(.DEFAULT_GOAL))),)
include mk/va-abi.mk
include mk/cedar-encoder-abi.mk
include mk/cedar-decoder-abi.mk
include mk/driver.mk
include mk/anchors.mk
include mk/check-codecs.mk
include mk/spec-fixtures.mk
endif
include mk/debian.mk
