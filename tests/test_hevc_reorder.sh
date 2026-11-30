#!/bin/sh
# No host VA driver: FFmpeg hands long-format parameters to an in-process sink.
set -eu
tmp=$(mktemp -d "${TMPDIR:-/tmp}/cedarc-hevc-reorder.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
: "${FFMPEG:=ffmpeg}"
capture=${CC_TEST_VA_CAPTURE:?use make rust-check-hevc}
sink=${CC_TEST_VA_SINK:?use make rust-check-hevc}
test -r "$capture" && test -r "$sink" || { echo "missing HEVC test library" >&2; exit 1; }

ff()
{
    "$FFMPEG" -hide_banner -loglevel error -nostdin -xerror "$@"
}

ff -f lavfi -i 'testsrc2=size=96x64:rate=12' -frames:v 24 \
    -c:v libx265 -preset fast -pix_fmt yuv420p -profile:v main \
    -x265-params 'log-level=error:pools=none:frame-threads=1:bframes=2:b-adapt=0:b-pyramid=0:weightp=0:weightb=0:keyint=12:min-keyint=12:scenecut=0:open-gop=0:repeat-headers=1' \
    -f hevc "$tmp/source.hevc"

: > "$tmp/regular-file"
CC_TEST_HEVC_OUT="$tmp/rebuilt.hevc" CC_TEST_HEVC_B_TRACE="$tmp/b-ref-poc" \
    LD_PRELOAD="$capture:$sink" ff -threads 1 -hwaccel vaapi \
    -hwaccel_device "$tmp/regular-file" -hwaccel_output_format vaapi \
    -i "$tmp/source.hevc" -map 0:v:0 -c:v wrapped_avframe -fps_mode passthrough -f null -
test -s "$tmp/b-ref-poc"
awk '($2 >= $1 || $3 <= $1) { exit 1 }' "$tmp/b-ref-poc"

for stream in source rebuilt; do
    ff -hwaccel none -threads 1 -err_detect explode -i "$tmp/$stream.hevc" \
        -map 0:v:0 -fps_mode passthrough -f framemd5 "$tmp/$stream.md5"
    sed -n 's/^[^#].*, //p' "$tmp/$stream.md5" > "$tmp/$stream.hashes"
done
test "$(wc -l < "$tmp/source.hashes")" -eq 24
# Ensure every frame is distinguishable, making the hash comparison order-sensitive.
test "$(sort -u "$tmp/source.hashes" | wc -l)" -eq 24
cmp "$tmp/source.hashes" "$tmp/rebuilt.hashes"

python3 - "$tmp/source.hevc" "$tmp/rebuilt.hevc" <<'PY'
import re
import sys
from pathlib import Path

def vcl(path):
    units = re.split(rb"\x00{2,}\x01", Path(path).read_bytes())[1:]
    return [u for u in units if u[0] >> 1 <= 31]

src, rebuilt = (vcl(p) for p in sys.argv[1:])
assert len(src) == 24 and src == rebuilt, "VCL EBSP changed"
PY
printf '24 frames match in display order; VCL EBSP unchanged; %s B reference checks\n' \
    "$(wc -l < "$tmp/b-ref-poc")"
