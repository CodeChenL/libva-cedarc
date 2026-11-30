#!/bin/sh
# Exercises actual FFmpeg VA buffer generation without a hardware device.
# --normalize additionally requires pkg-config vpx and checks VP8 reference pixels.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/cedarc-vpx.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
: "${CC:=cc}"
: "${FFMPEG:=ffmpeg}"
: "${PYTHON:=python3}"
sink=${CC_TEST_VA_SINK:?use make rust-check-vpx}
test -r "$sink" || { echo "missing VPx sink library: $sink" >&2; exit 1; }

encode() {
    name=$1 size=$2 codec=$3 profile=$4 format=$5
    shift 5
    "$FFMPEG" -loglevel error -f lavfi -i "testsrc2=size=$size:rate=5" \
        -threads 1 -g 100 -lag-in-frames 0 -frames:v 3 \
        -c:v "$codec" -profile:v "$profile" -pix_fmt "$format" "$@" -f ivf "$tmp/$name.ivf"
}

check() {
    CC_TEST_VPX_IVF="$tmp/$1.ivf" CC_TEST_VPX_VERSION="$2" \
        CC_TEST_VPX_NV12_ONLY="${4:-0}" LD_PRELOAD="$sink" \
        "$FFMPEG" -hide_banner -loglevel error -xerror -hwaccel vaapi -hwaccel_device /dev/null \
        -hwaccel_output_format vaapi -threads 1 -i "$tmp/${3:-$1}.ivf" \
        -map 0:v:0 -c:v wrapped_avframe -f null - 2>"$tmp/log" || { cat "$tmp/log" >&2; exit 1; }
    test "$(grep -c '^VPx syntax check:' "$tmp/log")" -eq 3
    printf '%s: I, P, P (%s)\n' "$1" "${3:-individual IVF packets}"
    grep '^VPx surface check:' "$tmp/log"
}

for v in 0 1 2 3; do
    encode "vp8-v$v" 320x240 libvpx "$v" yuv420p -slices 4
    check "vp8-v$v" "$v"
done
encode vp9-p0 512x128 libvpx-vp9 0 yuv420p -tile-columns 1 -tile-rows 1 -aq-mode 1
encode vp9-p2 320x240 libvpx-vp9 2 yuv420p10le
check vp9-p0 0
check vp9-p2 2
# The same coded P2/10 input, with no P010 surface or image format offered.
check vp9-p2 2 "" 1

# Keep the first packet separate. Put both real P frames into an indexed VP9
# superframe and assert that FFmpeg still sends the same three complete frames.
"$PYTHON" - "$tmp/vp9-p0.ivf" "$tmp/superframe.ivf" <<'PY'
import struct
import sys

header, packets = None, []
with open(sys.argv[1], "rb") as src:
    header = src.read(32)
    for _ in range(3):
        size, ts = struct.unpack("<IQ", src.read(12))
        packets.append((ts, src.read(size)))
with open(sys.argv[2], "wb") as out:
    out.write(header[:24] + struct.pack("<I", 2) + header[28:])
    ts, data = packets[0]
    out.write(struct.pack("<IQ", len(data), ts) + data)
    a, b = packets[1][1], packets[2][1]
    data = a + b + bytes([0xD1]) + len(a).to_bytes(3, "little") + len(b).to_bytes(3, "little") + bytes([0xD1])
    out.write(struct.pack("<IQ", len(data), packets[1][0]) + data)
PY
check vp9-p0 0 superframe

if [ "${1:-}" = --normalize ]; then
    if [ "${VPX_CFLAGS+x}" != x ]; then
        VPX_CFLAGS=$(pkg-config --cflags vpx)
    fi
    if [ "${VPX_LIBS+x}" != x ]; then
        VPX_LIBS=$(pkg-config --libs vpx)
    fi
    "$CC" -std=c11 -O2 -Wall -Wextra -Werror $VPX_CFLAGS \
        "$root/tests/test_vpx_normalize.c" $VPX_LIBS -o "$tmp/normalize"

    # Actual hidden references come from two-pass libvpx encoding.
    encode_altref() {
        pass=$1
        shift
        "$FFMPEG" -loglevel error -f lavfi -i 'testsrc2=size=320x240:rate=24' \
            -frames:v 72 -threads 1 -c:v libvpx -b:v 300k -g 120 \
            -lag-in-frames 16 -auto-alt-ref 1 -pass "$pass" -passlogfile "$tmp/encode" "$@"
    }
    encode_altref 1 -f null -
    encode_altref 2 -f ivf "$tmp/original.ivf"
    # Add nonzero horizontal/vertical *display* scale to the encoded key
    # frame. All coded pixels and all encoder-generated ref events are intact.
    "$PYTHON" - "$tmp/original.ivf" <<'PY'
import sys

with open(sys.argv[1], "r+b") as f:
    f.seek(32 + 12)
    tag = bytearray(f.read(10))
    assert not (tag[0] & 1) and tag[3:6] == b"\x9d\x01\x2a"
    tag[7] = (tag[7] & 63) | (1 << 6)
    tag[9] = (tag[9] & 63) | (3 << 6)
    f.seek(32 + 12)
    f.write(tag)
PY

    CC_TEST_VPX_IVF="$tmp/original.ivf" CC_TEST_VPX_VERSION=0 \
        CC_TEST_VPX_NORMALIZED="$tmp/normalized.ivf" LD_PRELOAD="$sink" \
        "$FFMPEG" -hide_banner -loglevel error -xerror -hwaccel vaapi -hwaccel_device /dev/null \
        -hwaccel_output_format vaapi -threads 1 -i "$tmp/original.ivf" \
        -map 0:v:0 -c:v wrapped_avframe -f null - 2>"$tmp/log" || { cat "$tmp/log" >&2; exit 1; }
    "$tmp/normalize" "$tmp/original.ivf" "$tmp/normalized.ivf"
fi
