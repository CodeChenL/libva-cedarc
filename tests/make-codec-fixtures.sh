#!/bin/sh
# On a host with FFmpeg (with libvpx) and Python 3:
#   sh tests/make-codec-fixtures.sh .qa/ve0-fixtures
# Then on the test target:
#   stream_decode rendernode fixture 0 actual.sha256
#   cmp fixture.sha256 actual.sha256
# Use CC_TEST_NO_READBACK=1 and output "-" for the import-only run.
set -eu
out=${1:?usage: sh tests/make-codec-fixtures.sh output-directory}
: "${FFMPEG:=ffmpeg}" "${PYTHON:=python3}"
mkdir -p -- "$out"

ff()
{
    "$FFMPEG" -hide_banner -loglevel error -nostdin -xerror -y "$@"
}

reference()
{
    decoder=$1 file=$2 count=$3
    shift 3
    ff -hwaccel none -threads 1 -err_detect explode -c:v "$decoder" -i "$file" \
        -map 0:v:0 -filter_threads 1 -fps_mode passthrough -c:v rawvideo -threads:v 1 \
        "$@" -f framehash -hash sha256 "$file.framehash"
    awk -F ', *' '!/^#/ {print $NF}' "$file.framehash" > "$file.sha256"
    test "$(wc -l < "$file.sha256")" -eq "$count"
}

# The Matroska TrackEntry identifies MPEG-2 without requiring decoder probes.
# 320x256 has 16 natural macroblock-row slices; no interlacing or B pictures.
ff -f lavfi -i testsrc2=size=320x256:rate=25 -frames:v 6 \
    -c:v mpeg2video -profile:v simple -pix_fmt yuv420p \
    -g 12 -bf 0 -threads:v 1 -q:v 4 "$out/mpeg2-ip.mkv"
reference mpeg2video "$out/mpeg2-ip.mkv" 6 -pix_fmt nv12
# Single I isolates the current small-picture MPEG-2 Simple hardware path.
ff -i "$out/mpeg2-ip.mkv" -map 0:v:0 -frames:v 1 \
    -c:v copy "$out/mpeg2-i.mkv"
reference mpeg2video "$out/mpeg2-i.mkv" 1 -pix_fmt nv12

# Simple Profile at QCIF, one I followed by five P pictures. No packet-size
# split (-ps 0), so the VOL disables resync markers; no 4MV or B pictures.
ff -f lavfi -i testsrc2=size=176x144:rate=25 -frames:v 6 \
    -c:v mpeg4 -profile:v 0 -pix_fmt yuv420p -threads:v 1 \
    -g 6 -bf 0 -flags -mv4 -q:v 4 -ps 0 -f m4v "$out/mpeg4-simple-ip.m4v"
reference mpeg4 "$out/mpeg4-simple-ip.m4v" 6 -pix_fmt nv12
# Same stream with its VOL in real MP4 extradata, for the two probe paths.
ff -framerate 25 -i "$out/mpeg4-simple-ip.m4v" -map 0:v:0 \
    -c:v copy -bsf:v extract_extradata=remove=1 "$out/mpeg4-simple-ip.mp4"
reference mpeg4 "$out/mpeg4-simple-ip.mp4" 6 -pix_fmt nv12
cmp "$out/mpeg4-simple-ip.m4v.sha256" "$out/mpeg4-simple-ip.mp4.sha256"

# A standalone SOF0 JPEG. The reference interleaves U/V without rescaling
# JPEG sample codes; its full range is part of the comparison contract.
ff -f lavfi -i testsrc2=size=320x256:rate=25 -frames:v 1 \
    -vf scale=in_range=limited:out_range=full,format=yuvj420p \
    -c:v mjpeg -threads:v 1 -q:v 4 -f image2 -update 1 "$out/jpeg-420-full.jpg"
reference mjpeg "$out/jpeg-420-full.jpg" 1 \
    -vf scale=in_range=full:out_range=full,format=nv12 -color_range pc

# No encoder lookahead, no alternate refs, one visible picture per IVF packet.
ff -f lavfi -i testsrc2=size=320x240:rate=25 -frames:v 6 \
    -c:v libvpx-vp9 -profile:v 0 -pix_fmt yuv420p -g 12 \
    -lag-in-frames 0 -auto-alt-ref 0 -threads:v 1 -deadline good -cpu-used 2 \
    -f ivf "$out/vp9-p0-ip.ivf"
"$PYTHON" - "$out/vp9-p0-ip.ivf" <<'PY'
from pathlib import Path
import struct
import sys

ivf = Path(sys.argv[1]).read_bytes()
if ivf[:4] != b"DKIF" or ivf[8:12] != b"VP90":
    sys.exit("not a VP9 IVF file")
pos = 32
for i in range(6):
    size, _ = struct.unpack_from("<IQ", ivf, pos)
    pkt = ivf[pos + 12:pos + 12 + size]
    if not pkt or len(pkt) != size or pkt[0] & 0xF8 != 0x80:
        sys.exit("missing packet or unexpected VP9 profile/show_existing_frame")
    if not pkt[0] & 2 or bool(pkt[0] & 4) != (i != 0):
        sys.exit("expected one visible VP9 keyframe followed by five inter frames")
    marker = pkt[-1]
    index_size = 2 + ((marker & 7) + 1) * (((marker >> 3) & 3) + 1)
    if marker & 0xE0 == 0xC0 and size >= index_size and pkt[-index_size] == marker:
        sys.exit("unexpected VP9 superframe index")
    pos += 12 + size
if pos != len(ivf):
    sys.exit("unexpected trailing data")
PY
reference vp9 "$out/vp9-p0-ip.ivf" 6 -pix_fmt nv12

printf '%s\n' "Fixtures and native software NV12 SHA-256 references: $out"
printf '%s\n' 'jpeg-420-full.jpg.sha256 uses full-range JPEG sample codes (no range conversion).'
