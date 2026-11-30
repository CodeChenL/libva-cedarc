"""Capture actual FFmpeg VA MPEG-2 submissions, then verify reconstructed ES.

After make rust-check-mpeg-jpeg, run from the repository root:
  python3 tests/test_mpeg2_1080p.py build/rust-check .qa/mpeg2-run INPUT 180
Pass --device /dev/dri/renderD128 to use a host VA driver instead of the sink.
Pass --legacy to reproduce the closed-only packer's rejection of the open GOP.
The work directory and failed capture/decodes are kept for diagnosis.
"""

import argparse
import os
from pathlib import Path
import re
import shlex
import subprocess


START = re.compile(rb"\x00\x00\x01(.)", re.DOTALL)


def inspect(path):
    data = path.read_bytes()
    codes = list(START.finditer(data))
    gops, seqs, ext, slices = [], [], [], []
    for i, m in enumerate(codes):
        code, off = m[1][0], m.end()
        if code == 0xB3:
            w_h = int.from_bytes(data[off:off + 3], "big")
            seqs.append(w_h)
        elif code == 0xB8:
            gops.append((bool(data[off + 3] & 0x40), []))
        elif code == 0:
            word = int.from_bytes(data[off:off + 2], "big")
            gops[-1][1].append(((word >> 3) & 7, word >> 6))
        elif code == 0xB5 and data[off] >> 4 == 1:
            # id(4), Main@HL(8), progressive_sequence(1), chroma_format(2)
            assert int.from_bytes(data[off:off + 2], "big") >> 1 == 0xA25
        elif code == 0xB5 and data[off] >> 4 == 8:
            # Include all four f_codes through composite_display_flag.
            ext.append(int.from_bytes(data[off:off + 5], "big") >> 6)
        elif 1 <= code <= 0xAF:
            # Compare offsets to the same final slice byte, ignoring any
            # optional sequence_end_code which has its own start code.
            end = codes[i + 1].start() if i + 1 < len(codes) else len(data)
            slices.append(data[m.start():end])
    assert seqs and set(seqs) == {(1920 << 12) | 1080}
    assert all(sorted(tr for _, tr in pics) == list(range(len(pics))) for _, pics in gops)
    assert all(closed == (pics[0] == (1, 0)) for closed, pics in gops)
    order = [pic for _, pics in gops for pic in pics]
    assert len(ext) == len(order) and slices
    return gops, order, ext, slices


def checked(cmd, **kwargs):
    print("+", shlex.join(map(str, cmd)), flush=True)
    subprocess.run(cmd, check=True, **kwargs)


def framehash(ff, source, output):
    checked(ff + ["-y", "-threads", "1", "-i", source, "-map", "0:v:0",
                  "-fps_mode", "passthrough", "-f", "framemd5", output])
    return [line.rsplit(",", 1)[1].strip() for line in output.read_text().splitlines()
            if line and not line.startswith("#")]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("work", type=Path)
    parser.add_argument("input", type=Path)
    parser.add_argument("frames", type=int)
    parser.add_argument("--device")
    parser.add_argument("--legacy", action="store_true")
    args = parser.parse_args()
    ff = [os.environ.get("FFMPEG", "ffmpeg"), "-hide_banner", "-loglevel", "error",
          "-nostdin", "-xerror"]
    args.work.mkdir(parents=True, exist_ok=True)
    source, rebuilt, side = (args.work / name for name in
                             ("source.m2v", "rebuilt.m2v", "display.txt"))
    checked(ff + ["-y", "-i", args.input, "-map", "0:v:0", "-c", "copy",
                  "-f", "mpeg2video", source])
    gops, order, ext, slices = inspect(source)
    assert len(order) == args.frames and {t for t, _ in order} == {1, 2, 3}
    assert any(not closed for closed, _ in gops)
    side.write_text("".join(f"{t} {tr} {int(i == len(order))}\n"
                            for i, (t, tr) in enumerate(order, 1)))

    build = args.build.resolve(strict=True)
    preload = [build / "test_mpeg_va_capture.so"]
    if not args.device:
        preload.append(build / "test_mpeg2_va_sink.so")
    if not args.legacy:
        adapter = args.work / "test_mpeg2_open_gop.so"
        root = Path(__file__).resolve().parents[1]
        checked([os.environ.get("CC", "cc"), "-std=gnu11", "-Wall", "-Wextra", "-Werror",
                 *shlex.split(os.environ.get("VA_CFLAGS", "")), "-I", root / "native",
                 "-shared", "-fPIC", "-Wl,-z,defs", "-o", adapter,
                 root / "tests/test_mpeg2_open_gop.c", build / "libcodecs.so"])
        preload.insert(0, adapter.resolve())
    env = dict(os.environ, LD_PRELOAD=":".join(map(str, preload)), CC_TEST_CODEC="main-b",
               CC_TEST_DISPLAY_POSITIONS=str(side), CC_TEST_AU_OUT=str(rebuilt))
    checked(ff + ["-hwaccel", "vaapi", "-hwaccel_device", args.device or "/dev/null",
                  "-hwaccel_output_format", "vaapi", "-i", args.input, "-map", "0:v:0",
                  "-c:v", "wrapped_avframe", "-f", "null", "-"], env=env)
    orig = framehash(ff, args.input, args.work / "source.md5")
    got = framehash(ff, rebuilt, args.work / "rebuilt.md5")
    assert len(orig) == args.frames == len(got) and orig == got
    assert (gops, order, ext, slices) == inspect(rebuilt)
    print(f"{len(orig)} display frames and {len(slices)} slices identical; "
          f"{sum(not closed for closed, _ in gops)} open GOPs; same TR and picture coding ext")


if __name__ == "__main__":
    main()
