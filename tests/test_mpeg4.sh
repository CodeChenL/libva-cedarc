#!/bin/sh
# FFmpeg 7 Linux VA test; no actual libva device or hardware decode.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/cedarc-mpeg4.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
: "${FFMPEG:=ffmpeg}"
sink=${CC_TEST_VA_SINK:?use make rust-check-mpeg4}
test -r "$sink" || { echo "missing MPEG-4 sink library: $sink" >&2; exit 1; }

ff()
{
    "$FFMPEG" -hide_banner -loglevel error -nostdin -xerror "$@"
}

encode()
{
    rate=$1 count=$2 file=$3
    shift 3
    ff -f lavfi -i "testsrc2=size=176x144:rate=$rate" -frames:v "$count" \
        -c:v mpeg4 -profile:v 0 -threads:v 1 -g 6 -bf 0 -q:v 4 "$@" -f m4v "$file"
}

capture()
{
    CC_TEST_MPEG4_OUTPUT="$tmp/rebuilt.m4v" CC_TEST_MPEG4_TRACE="$tmp/submitted" \
        LD_PRELOAD="$sink" ff -threads 1 -hwaccel vaapi \
        -hwaccel_device /dev/null -hwaccel_output_format vaapi -i "$1" \
        -map 0:v:0 -c:v wrapped_avframe -f null -
}

check()
{
    capture "$1"
    ff -y -threads 1 -err_detect explode -i "$1" -map 0:v:0 \
        -fps_mode passthrough -f framemd5 "$tmp/source.md5"
    ff -y -threads 1 -err_detect explode -i "$tmp/rebuilt.m4v" -map 0:v:0 \
        -fps_mode passthrough -f framemd5 "$tmp/rebuilt.md5"
    sed -n 's/^[^#].*, //p' "$tmp/source.md5" > "$tmp/source.hashes"
    sed -n 's/^[^#].*, //p' "$tmp/rebuilt.md5" > "$tmp/rebuilt.hashes"
    test "$(wc -l < "$tmp/source.hashes")" -eq "$2"
    cmp "$tmp/source.hashes" "$tmp/rebuilt.hashes"
    python3 "$root/tests/test_mpeg4_payload.py" "$1" "$tmp/rebuilt.m4v" "$tmp/submitted" "$2"
    printf '%s: %s matching decoded frames\n' "$(basename -- "$1")" "$2"
}

encode 25 29 "$tmp/ip.m4v" -flags -mv4
check "$tmp/ip.m4v" 29
encode 30000/1001 13 "$tmp/ip-4mv.m4v" -flags +mv4
"$FFMPEG" -hide_banner -loglevel debug -xerror -threads 1 -debug mb_type \
    -i "$tmp/ip-4mv.m4v" -f null - 2>"$tmp/mb"
grep -Fq '>+' "$tmp/mb"
check "$tmp/ip-4mv.m4v" 13
encode 25 4 "$tmp/resync.m4v" -ps 350
if CC_TEST_MPEG4_EXPECT_RESYNC=1 capture "$tmp/resync.m4v" 2>"$tmp/rejected"; then
    echo "expected resync fixture to fail" >&2
    exit 1
fi
grep -F 'rejected actual resync-enabled VA submission' "$tmp/rejected"
