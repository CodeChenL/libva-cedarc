#!/usr/bin/env python3
"""Measure video packet payload bitrate for a continuous CFR fixture."""

import argparse
from fractions import Fraction
from itertools import accumulate
import json
import subprocess


def measure(probe):
    stream, = probe["streams"]
    time_base = Fraction(stream["time_base"])
    packets = [
        (int(str(p["pts"])), int(str(p["duration"])), int(str(p["size"])))
        for p in probe["packets"]
    ]
    if not packets:
        raise ValueError("no video packets")
    start, step, _ = packets[0]
    if time_base <= 0 or step <= 0:
        raise ValueError("nonpositive time base or packet duration")
    for i, (pts, duration, size) in enumerate(packets):
        if pts != start + i * step:
            raise ValueError(f"packet {i}: non-contiguous PTS")
        if duration != step or size <= 0:
            raise ValueError(f"packet {i}: non-CFR duration or invalid size")
    per_second = 1 / (step * time_base)
    if per_second.denominator != 1 or per_second > len(packets):
        raise ValueError("need an integral packet count per second and one complete window")

    n = int(per_second)
    offsets = list(accumulate((size for _, _, size in packets), initial=0))
    window_sizes = [end - start for start, end in zip(offsets, offsets[n:])]
    peak = max(window_sizes)
    duration = len(packets) * step * time_base
    return {
        "definition": "ffprobe video packet.size payload, excluding container overhead; "
        "peak over complete 1-second windows stepped by one packet PTS; Mbps = 10^6 bits/s",
        "packet_count": len(packets),
        "time_base": str(time_base),
        "duration_seconds": float(duration),
        "payload_bytes": offsets[-1],
        "average_mbps": float(8 * offsets[-1] / (duration * 10**6)),
        "peak_1s_window_start_pts": packets[window_sizes.index(peak)][0],
        "peak_1s_payload_bytes": peak,
        "peak_1s_mbps": 8 * peak / 10**6,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("video")
    parser.add_argument("--ffprobe", default="ffprobe")
    args = parser.parse_args()
    try:
        probe = subprocess.check_output([
            args.ffprobe, "-v", "error", "-select_streams", "v:0", "-show_packets",
            "-show_entries", "stream=time_base:packet=pts,duration,size", "-of", "json",
            "-i", args.video,
        ])
        result = measure(json.loads(probe))
    except (OSError, subprocess.CalledProcessError, KeyError, ValueError, ZeroDivisionError) as e:
        parser.exit(1, f"{parser.prog}: invalid packet timeline or ffprobe failure: {e}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
