#!/usr/bin/env python3
"""Write per-frame visible-pixel hashes from a software decode.

The digest matches tests/a733_gst_pipeline.py::visible_hash: SHA-256 over the
visible Y rows (row-major, no padding) followed by the visible chroma rows in
interleaved U,V order. Keep OMX-derived MJPEG and MPEG-4 references separate.
Software IDCT rounding may differ even with the same plane order and range.

Usage: make_visible_reference.py <media> <new.sha256> [width height]
"""
import hashlib
import json
import subprocess
import sys


def main():
    if len(sys.argv) not in (3, 5):
        raise SystemExit(__doc__)
    media, out = sys.argv[1:3]
    probe = subprocess.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=codec_name,width,height,pix_fmt", "-of", "json", media,
    ])
    stream, = json.loads(probe)["streams"]
    if stream["codec_name"] in ("mjpeg", "mpeg4"):
        print("Software hashes may differ from the hardware reference. "
              "Keep the original matrix reference.", file=sys.stderr)
    width, height = stream["width"], stream["height"]
    if min(width, height) <= 0 or (width | height) & 1:
        raise SystemExit("expected an even NV12 image size")
    if len(sys.argv) == 5 and (width, height) != tuple(map(int, sys.argv[3:])):
        raise SystemExit(f"unexpected visible size {width}x{height}")
    if stream["pix_fmt"] not in ("yuv420p", "yuvj420p", "yuv420p10le", "p010le", "nv12"):
        raise SystemExit(f"unsupported reference format: {stream['pix_fmt']}")
    ten_bit = stream["pix_fmt"] in ("yuv420p10le", "p010le")
    frame_bytes = width * height * 3 // 2 * (2 if ten_bit else 1)
    command = [
        "ffmpeg", "-v", "error", "-xerror", "-nostdin", "-i", media,
        "-map", "0:v:0", "-fps_mode", "passthrough",
    ]
    if stream["pix_fmt"] == "yuvj420p":
        command.extend(["-vf", "scale=in_range=full:out_range=full"])
    command.extend(["-pix_fmt", "p010le" if ten_bit else "nv12", "-f", "rawvideo", "-"])
    digests = []
    with subprocess.Popen(command, stdout=subprocess.PIPE) as proc:
        while frame := proc.stdout.read(frame_bytes):
            if len(frame) != frame_bytes:
                raise SystemExit("truncated raw frame")
            # P010LE stores each 10-bit sample in bits 15..6. Taking the high
            # byte gives sample >> 2 with no rounding or dithering.
            visible = frame[1::2] if ten_bit else frame
            digests.append(hashlib.sha256(visible).hexdigest())
    if proc.returncode != 0 or not digests:
        raise SystemExit(f"decode failed for {media}")
    try:
        with open(out, "x") as handle:
            handle.write("\n".join(digests) + "\n")
    except FileExistsError:
        raise SystemExit(f"refusing to overwrite {out}") from None
    print(f"{media}: {len(digests)} frames {width}x{height} -> {out}")


if __name__ == "__main__":
    main()
