"""Replay the first three A1 Main10 AUs through the real FFmpeg VA path.

The existing capture/sink test libraries intercept the VA buffers that FFmpeg
produces from the local MP4, so no VA trace text is parsed or serialized. The
new capture mode packs each AU with cc_hevc_au_length4() and records the real
POC, slice type and L0/L1. This script checks those records, the original VCL
bytes and the three decoded 10-bit frames.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MEDIA = ROOT / ".qa/hevc-main10-b-a1-10s/media/hevc-a1-10s.mp4"
MEDIA_SHA256 = "262ef2c260bce7095da78027b8fcd9a654df213bd53917a3714b344ad9ec2fdd"
FFMPEG = os.environ.get("FFMPEG", "ffmpeg")
FFPROBE = os.environ.get("FFPROBE", "ffprobe")
EXPECTED = (
    {"poc": 0, "type": 2, "l0": [], "l1": []},
    {"poc": 4, "type": 1, "l0": [0], "l1": []},
    {"poc": 2, "type": 0, "l0": [0], "l1": [4]},
)


def run(command: list[str], env: dict | None = None) -> subprocess.CompletedProcess:
    return subprocess.run(
        command, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
    )


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def source_vcl(media: Path, tmp: Path) -> list[bytes]:
    source = tmp / "source.hevc"
    result = run(
        [
            FFMPEG, "-nostdin", "-hide_banner", "-v", "error", "-i", str(media),
            "-map", "0:v:0", "-c:v", "copy", "-frames:v", "3", "-f", "hevc", str(source),
        ]
    )
    if result.returncode:
        raise SystemExit("cannot extract the first three source AUs")
    probe = json.loads(
        run(
            [
                FFPROBE, "-v", "error", "-select_streams", "v:0",
                "-show_entries", "packet=pos,size", "-of", "json", str(media),
                "-read_intervals", "%+#3",
            ]
        ).stdout
    )["packets"]
    if len(probe) != 3:
        raise SystemExit("source extraction did not produce three AUs")
    spans = []
    with media.open("rb") as file:
        for packet in probe:
            file.seek(int(packet["pos"]))
            data = file.read(int(packet["size"]))
            if data.startswith(b"\x00\x00\x00\x01"):
                nal = data[4:]
            elif data.startswith(b"\x00\x00\x01"):
                nal = data[3:]
            elif len(data) >= 4 and int.from_bytes(data[:4], "big") + 4 == len(data):
                nal = data[4:]
            else:
                raise SystemExit("source AU is neither Annex B nor one AVCC NAL")
            spans.append(nal)
    return spans


def run_capture(capture: Path, sink: Path, tmp: Path) -> tuple[int, str, bytes]:
    packed = tmp / "packed.length4"
    regular = tmp / "regular-file"
    regular.touch()
    env = os.environ.copy()
    env.update(
        {
            "CC_TEST_HEVC_MAIN10": "1",
            "CC_TEST_HEVC_A1_LENGTH4": "1",
            "CC_TEST_HEVC_A1_OUT": str(packed),
            "LD_PRELOAD": f"{capture}:{sink}",
        }
    )
    result = run(
        [
            FFMPEG, "-nostdin", "-hide_banner", "-loglevel", "error", "-xerror",
            "-err_detect", "explode",
            "-threads", "1", "-hwaccel", "vaapi", "-hwaccel_device", str(regular),
            "-hwaccel_output_format", "vaapi", "-f", "hevc", "-i", str(tmp / "source.hevc"),
            "-map", "0:v:0", "-c:v", "wrapped_avframe", "-fps_mode", "passthrough",
            "-f", "null", "-",
        ],
        env,
    )
    text = result.stdout.decode(errors="replace")
    return result.returncode, text, packed.read_bytes() if packed.exists() else b""


def parse_length4(data: bytes) -> list[list[bytes]]:
    nals = []
    offset = 0
    while offset < len(data):
        if offset + 4 > len(data):
            raise SystemExit("truncated packed length prefix")
        length = int.from_bytes(data[offset : offset + 4], "big")
        offset += 4
        if length < 2 or offset + length > len(data):
            raise SystemExit("invalid packed NAL length")
        nals.append(data[offset : offset + length])
        offset += length
    groups = []
    current = []
    for nal in nals:
        current.append(nal)
        if (nal[0] >> 1) & 0x3F <= 31:
            groups.append(current)
            current = []
    if current:
        raise SystemExit("packed stream ends with parameter sets")
    return groups


def metadata(text: str) -> list[dict]:
    result = []
    for line in text.splitlines():
        match = re.search(
            r"HEVC A1: au (\d+) status (-?\d+) POC (-?\d+) type (\d+) "
            r"L0 \[([^\]]*)\] L1 \[([^\]]*)\]",
            line,
        )
        if not match:
            continue
        lists = []
        for value in match.groups()[4:]:
            lists.append([int(item) for item in value.split(",") if item])
        result.append(
            {
                "au": int(match.group(1)),
                "status": int(match.group(2)),
                "poc": int(match.group(3)),
                "type": int(match.group(4)),
                "l0": lists[0],
                "l1": lists[1],
            }
        )
    return result


def header_values(text: str) -> dict[str, int]:
    def one(name: str) -> int:
        values = re.findall(
            r"\b" + re.escape(name) + r"(?:\[\d+\])?\s+(?:[01]+)\s*=\s*(-?\d+)",
            text,
        )
        if not values or len(set(values)) != 1:
            raise SystemExit(f"trace_headers did not expose one {name}: {values}")
        return int(values[0])

    return {
        "tier": one("general_tier_flag"),
        "profile": one("general_profile_idc"),
        "level": one("general_level_idc"),
        "dpb_minus1": one("sps_max_dec_pic_buffering_minus1"),
        "reorder": one("sps_max_num_reorder_pics"),
        "latency_plus1": one("sps_max_latency_increase_plus1"),
    }


def check_headers(packed: Path) -> dict[str, int]:
    result = run(
        [
            FFMPEG, "-nostdin", "-hide_banner", "-v", "info", "-xerror", "-f", "hevc",
            "-i", str(packed), "-c", "copy", "-bsf:v", "trace_headers",
            "-f", "null", "-",
        ]
    )
    text = result.stdout.decode(errors="replace")
    if result.returncode:
        raise SystemExit(f"trace_headers failed:\n{text[-1500:]}")
    values = header_values(text)
    expected = {
        "tier": 1,
        "profile": 2,
        "level": 156,
        "dpb_minus1": 4,
        "reorder": 2,
        "latency_plus1": 0,
    }
    if values != expected:
        raise SystemExit(f"unexpected High/L5.2 depth header: {values}")
    return values


def decode(source: Path, packed: Path) -> list[str]:
    probe = json.loads(
        run(
            [
                FFPROBE, "-v", "error", "-select_streams", "v:0",
                "-show_entries", "stream=width,height,pix_fmt", "-of", "json", str(packed),
            ]
        ).stdout
    )["streams"][0]
    if probe["pix_fmt"] != "yuv420p10le":
        raise SystemExit(f"packed stream is {probe['pix_fmt']}, not Main10")
    size = int(probe["width"]) * int(probe["height"]) * 3
    inputs = (
        ("packed", ["-f", "hevc", "-i", str(packed)]),
        ("source", ["-i", str(source), "-frames:v", "3"]),
    )
    frames = {}
    for name, prefix in inputs:
        result = run(
            [
                FFMPEG, "-nostdin", "-hide_banner", "-v", "error",
                "-xerror", "-err_detect", "explode", *prefix,
                "-map", "0:v:0", "-fps_mode", "passthrough",
                "-pix_fmt", "yuv420p10le", "-f", "rawvideo", "-",
            ]
        )
        if result.returncode or len(result.stdout) != 3 * size:
            raise SystemExit(f"{name} did not decode to three 10-bit frames")
        frames[name] = [
            sha(result.stdout[index * size : (index + 1) * size]) for index in range(3)
        ]
    if frames["packed"] != frames["source"]:
        raise SystemExit(f"pixels/display order differ: {frames}")
    return frames["packed"]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, required=True)
    parser.add_argument("--sink", type=Path, required=True)
    parser.add_argument("--media", type=Path, default=MEDIA)
    parser.add_argument("--out-dir", type=Path)
    parser.add_argument("--expect-red", action="store_true")
    args = parser.parse_args()
    if args.out_dir is None:
        args.out_dir = args.capture.resolve().parent / "hevc-a1"
    with args.media.open("rb") as media:
        if hashlib.file_digest(media, "sha256").hexdigest() != MEDIA_SHA256:
            raise SystemExit("unexpected local A1 media SHA-256")
    args.out_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.out_dir) as temporary:
        tmp = Path(temporary)
        vcl = source_vcl(args.media, tmp)
        code, text, packed = run_capture(args.capture, args.sink, tmp)
        events = metadata(text)
        groups = parse_length4(packed)
        if args.expect_red:
            statuses = [event["status"] for event in events]
            if code == 0 or statuses != [0, 0, -95] or len(groups) != 2:
                raise SystemExit(
                    f"frozen default did not reject AU3 as expected: rc={code}, {statuses}"
                )
            if any(groups[index][-1] != vcl[index] for index in range(2)):
                raise SystemExit("frozen default changed accepted VCL")
            evidence = {
                "mode": "frozen-default",
                "statuses": statuses,
                "events": events,
                "vcl_sha256": [sha(item) for item in vcl],
                "source_media_sha256": MEDIA_SHA256,
                "capture_sha256": sha(args.capture.read_bytes()),
                "sink_sha256": sha(args.sink.read_bytes()),
                "log": text,
            }
            (args.out_dir / "red.json").write_text(json.dumps(evidence, indent=2) + "\n")
            print("AU3 rejected with -95; AU1/AU2 VCL unchanged")
            return 0
        if code or [event["status"] for event in events] != [0, 0, 0]:
            raise SystemExit(f"candidate failed: rc={code}, {events}")
        if len(groups) != 3:
            raise SystemExit(f"candidate produced {len(groups)} AUs")
        for index, (group, event) in enumerate(zip(groups, events), 1):
            expected = EXPECTED[index - 1]
            if (event["poc"], event["type"], event["l0"], event["l1"]) != (
                expected["poc"], expected["type"], expected["l0"], expected["l1"]
            ):
                raise SystemExit(f"AU{index} metadata differs: {event}")
            if event["au"] != index or [(n[0] >> 1) & 63 for n in group[:-1]] != [32, 33, 34]:
                raise SystemExit(f"AU{index} ordering or VPS/SPS/PPS changed")
            if group[-1] != vcl[index - 1]:
                raise SystemExit(f"AU{index} VCL changed")
        packed_stream = tmp / "packed.hevc"
        packed_stream.write_bytes(b"".join(b"\x00\x00\x00\x01" + nal for group in groups for nal in group))
        headers = check_headers(packed_stream)
        frames = decode(tmp / "source.hevc", packed_stream)
        evidence = {
            "mode": "candidate",
            "statuses": [event["status"] for event in events],
            "events": events,
            "vcl_sha256": [sha(item) for item in vcl],
            "source_media_sha256": MEDIA_SHA256,
            "capture_sha256": sha(args.capture.read_bytes()),
            "sink_sha256": sha(args.sink.read_bytes()),
            "headers": headers,
            "packed_frame_sha256": frames,
            "log": text,
        }
        (args.out_dir / "green.json").write_text(json.dumps(evidence, indent=2) + "\n")
        print("I/P/B POC 0/4/2 with L0/L1 verified; VCL unchanged; 3/3 10-bit frames match")
        return 0


if __name__ == "__main__":
    sys.exit(main())
