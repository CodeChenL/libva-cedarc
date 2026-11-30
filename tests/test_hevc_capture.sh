#!/bin/sh
# Local VA-capable host only; no Cedar target or drivers from this repo.
# Run make rust-test-binaries and set CC_TEST_VA_CAPTURE to test_hevc_capture.so.
# Usage: sh tests/test_hevc_capture.sh /dev/dri/renderD128 file.hevc [...]
set -eu
test "$#" -ge 2
device=$1
shift
tmp=$(mktemp -d "${TMPDIR:-/tmp}/cedarc-hevc.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
: "${FFMPEG:=ffmpeg}"
capture=${CC_TEST_VA_CAPTURE:?use make rust-test-binaries and set CC_TEST_VA_CAPTURE}
test -r "$capture" || { echo "missing HEVC capture library: $capture" >&2; exit 1; }
for stream do
    CC_TEST_HEVC_OUT="$tmp/converted.hevc" LD_PRELOAD="$capture" \
        "$FFMPEG" -hide_banner -loglevel error -xerror -hwaccel vaapi \
        -hwaccel_device "$device" -hwaccel_output_format vaapi -i "$stream" \
        -map 0:v:0 -c:v wrapped_avframe -f null -
    "$FFMPEG" -hide_banner -loglevel error -xerror -i "$stream" \
        -map 0:v:0 -f framemd5 "$tmp/original.md5"
    "$FFMPEG" -hide_banner -loglevel error -xerror -i "$tmp/converted.hevc" \
        -map 0:v:0 -f framemd5 "$tmp/converted.md5"
    sed -n 's/^[^#].*, //p' "$tmp/original.md5" > "$tmp/original.hashes"
    sed -n 's/^[^#].*, //p' "$tmp/converted.md5" > "$tmp/converted.hashes"
    test -s "$tmp/converted.hashes"
    cmp "$tmp/original.hashes" "$tmp/converted.hashes"
    printf '%s: %s matching frames\n' "$stream" "$(wc -l < "$tmp/converted.hashes")"
    rm -- "$tmp/original.md5" "$tmp/converted.md5" "$tmp/converted.hevc"
done
