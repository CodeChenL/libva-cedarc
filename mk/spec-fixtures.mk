# Offline test material, not a prerequisite of either driver build.
SPEC_FIXTURE_DIR ?= $(BUILD)/spec-fixtures
FFPROBE ?= ffprobe
spec_vp8 = $(SPEC_FIXTURE_DIR)/vp8-v0-1920x1080p60.ivf
omx_vp8 = $(SPEC_FIXTURE_DIR)/vp8-v0-1920x1080p60-omx-near40m.ivf
vp8_testsrc = testsrc2=size=1920x1080:rate=60
vp8_encode = -frames:v 600 -pix_fmt yuv420p -c:v libvpx -profile:v 0 \
	-deadline realtime -lag-in-frames 0 -auto-alt-ref 0 -g 120

.PHONY: spec-vp8-fixture omx-vp8-fixture
spec-vp8-fixture: $(spec_vp8) $(spec_vp8).sha256
omx-vp8-fixture: $(omx_vp8) $(omx_vp8).sha256 $(omx_vp8).bitrate.json

$(spec_vp8): mk/spec-fixtures.mk
	@mkdir -p "$(@D)"
	$(FFMPEG) -hide_banner -loglevel error -nostdin -y -f lavfi \
		-i '$(vp8_testsrc)' $(vp8_encode) -cpu-used 4 -threads 4 -b:v 8M -f ivf "$@"

# Pin libvpx VP8 to its fastest realtime setting for repeatable output.
$(omx_vp8): mk/spec-fixtures.mk
	@mkdir -p "$(@D)"
	$(FFMPEG) -hide_banner -loglevel error -nostdin -y -filter_threads 4 -f lavfi \
		-i '$(vp8_testsrc),noise=all_seed=144:alls=24:allf=t+u' $(vp8_encode) -an \
		-cpu-used 16 -threads 12 -b:v 38500k -minrate 38500k -maxrate 38500k \
		-bufsize 7700k -max-intra-rate 300 -drop-threshold 0 -f ivf "$@"

$(spec_vp8).sha256.framehash $(omx_vp8).sha256.framehash: %.sha256.framehash: % mk/spec-fixtures.mk
	$(FFMPEG) -hide_banner -loglevel error -nostdin -y -hwaccel none \
		-threads 1 -err_detect explode -xerror -c:v vp8 -i "$<" \
		-map 0:v:0 -fps_mode passthrough -pix_fmt nv12 -c:v rawvideo -threads 1 \
		-f framehash -hash sha256 "$@"

$(spec_vp8).sha256 $(omx_vp8).sha256: %.sha256: %.sha256.framehash
	@awk -F ', *' '!/^#/ {print $$NF}' "$<" > "$@"
	@test "$$(wc -l < "$@")" -eq 600

$(omx_vp8).bitrate.json: $(omx_vp8) tools/codec-bitrate.py
	$(PYTHON) tools/codec-bitrate.py --ffprobe "$(FFPROBE)" "$<" > "$@"
