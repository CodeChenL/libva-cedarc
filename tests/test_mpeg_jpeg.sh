#!/bin/sh
# Usage: sh tests/test_mpeg_jpeg.sh --sink [plain-single-i.m2v]
#    or: sh tests/test_mpeg_jpeg.sh /dev/dri/renderD128
# For a real VA device, build with make rust-test-binaries and set
# CC_TEST_VA_CAPTURE to test_mpeg_va_capture.so.
set -eu
device=${1:?host VA render node with JPEG/MPEG2 VLD required}
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/cedarc-jpeg-mpeg2.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
: "${FFMPEG:=ffmpeg}"
capture=${CC_TEST_VA_CAPTURE:?use make rust-check-mpeg-jpeg or set CC_TEST_VA_CAPTURE}
test -r "$capture" || { echo "missing MPEG/JPEG capture library: $capture" >&2; exit 1; }
if [ "$device" = --sink ]; then
    sink=${CC_TEST_VA_SINK:?use make rust-check-mpeg-jpeg or set CC_TEST_VA_SINK}
    test -r "$sink" || { echo "missing MPEG/JPEG sink library: $sink" >&2; exit 1; }
    capture="$capture:$sink"
    device=/dev/null
fi

ff()
{
    "$FFMPEG" -hide_banner -loglevel error -nostdin -xerror "$@"
}

check()
{
    kind=$1
    source=$2
    out="$tmp/converted.$3"
    rm -f -- "$out"
    CC_TEST_CODEC="$kind" CC_TEST_AU_OUT="$out" CC_TEST_DISPLAY_POSITIONS="$tmp/display" \
        LD_PRELOAD="$capture" \
        ff -hwaccel vaapi -hwaccel_device "$device" -hwaccel_output_format vaapi \
        -i "$source" -map 0:v:0 -c:v wrapped_avframe -f null -
    test -s "$out"
    ff -y -threads 1 -i "$source" -map 0:v:0 -fps_mode passthrough -f framemd5 "$tmp/source.md5"
    ff -y -threads 1 -i "$out" -map 0:v:0 -fps_mode passthrough -f framemd5 "$tmp/converted.md5"
    sed -n 's/^[^#].*, //p' "$tmp/source.md5" > "$tmp/source.hash"
    sed -n 's/^[^#].*, //p' "$tmp/converted.md5" > "$tmp/converted.hash"
    test -s "$tmp/source.hash"
    cmp "$tmp/source.hash" "$tmp/converted.hash"
    python3 "$root/tests/test_mpeg_jpeg_payload.py" "$kind" "$source" "$out"
    printf '%s: %s byte-identical decoded frame(s)\n' \
        "$(basename -- "$source")" "$(wc -l < "$tmp/source.hash")"
}

ff -f lavfi -i testsrc2=size=158x110:rate=25 -frames:v 1 \
    -c:v mjpeg -huffman optimal "$tmp/jpeg-optimal.jpg"
check jpeg "$tmp/jpeg-optimal.jpg" jpg
ff -f lavfi -i testsrc2=size=170x114:rate=25 -frames:v 1 \
    -c:v mjpeg -threads:v 4 -slices 4 -huffman default "$tmp/jpeg-restart.jpg"
check jpeg "$tmp/jpeg-restart.jpg" jpg
ff -f lavfi -i testsrc2=size=160x112:rate=25 -frames:v 12 \
    -c:v mpeg2video -profile:v simple -g 5 -bf 0 -f mpeg2video "$tmp/simple.m2v"
check simple "$tmp/simple.m2v" m2v
python3 "$root/tests/test_mpeg_jpeg_payload.py" repeat-simple "$tmp/converted.m2v" > "$tmp/repeat.m2v"
ff -threads 1 -err_detect explode -i "$tmp/repeat.m2v" -map 0:v:0 -fps_mode passthrough \
    -f framemd5 "$tmp/repeat.md5"
sed -n 's/^[^#].*, //p' "$tmp/repeat.md5" > "$tmp/repeat.hash"
cmp "$tmp/source.hash" "$tmp/repeat.hash"
echo 'MPEG-2 Simple: repeated sequence headers preserve all 12 pictures'
matrix=$(python3 -c 'print(",".join(str(8 + i % 16) for i in range(64)))')
ff -f lavfi -i testsrc2=size=800x592:rate=25 -frames:v 12 \
    -c:v mpeg2video -profile:v main -g 5 -bf 0 -intra_matrix "$matrix" \
    -f mpeg2video "$tmp/main.m2v"
check main "$tmp/main.m2v" m2v
ff -f lavfi -i testsrc2=size=352x256:rate=25 -frames:v 25 \
    -c:v mpeg2video -profile:v main -flags +cgop -sc_threshold 1000000000 \
    -g 9 -bf 2 -b_strategy 0 -f mpeg2video "$tmp/main-closed-b.m2v"
python3 "$root/tests/test_mpeg_jpeg_payload.py" display-positions "$tmp/main-closed-b.m2v" \
    > "$tmp/display"
check main-b "$tmp/main-closed-b.m2v" m2v

if [ "$1" = --sink ]; then
    if [ "$#" -eq 2 ]; then
        cp -- "$2" "$tmp/plain.m2v"
    else
        ff -f lavfi -i testsrc2=size=320x256:rate=25 -frames:v 1 \
            -c:v mpeg2video -profile:v simple -bf 0 -f mpeg2video "$tmp/plain.m2v"
    fi
    cp -- "$tmp/plain.m2v" "$tmp/end.m2v"
    printf '\000\000\001\267' >> "$tmp/end.m2v"
    CC_TEST_MPEG2_EOS=none check simple "$tmp/plain.m2v" m2v
    cp -- "$tmp/converted.m2v" "$tmp/plain.au"
    CC_TEST_MPEG2_EOS=end check simple "$tmp/end.m2v" m2v
    cmp "$tmp/plain.au" "$tmp/converted.m2v"
fi
