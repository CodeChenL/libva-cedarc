#!/usr/bin/env python3
"""Measure the final 300 output intervals of live FFmpeg -progress pipe:1."""

import argparse
import sys
import time


def measure(lines, expected):
    if expected <= 300:
        raise ValueError("need more than 300 frames to exclude startup")
    frame = start = stop = None
    previous = 0
    ended = False
    for line in lines:
        key, _, value = line.strip().partition("=")
        if key == "frame":
            if ended or frame is not None:
                raise ValueError("unexpected frame outside a progress record")
            frame = int(value)
        elif key in ("drop_frames", "dup_frames") and int(value):
            raise ValueError("FFmpeg dropped or duplicated frames")
        elif key == "progress":
            if ended or value not in ("continue", "end") or frame is None or frame < previous:
                raise ValueError("invalid progress sequence")
            # FFmpeg may repeat a count, including at EOS. Time its first arrival.
            if frame != previous:
                if frame == expected - 300:
                    start = time.monotonic_ns()
                elif frame == expected:
                    stop = time.monotonic_ns()
            previous, frame = frame, None
            ended = value == "end"
    if not ended or previous != expected:
        raise ValueError(f"missing EOF or wrong frame count ({previous}/{expected})")
    if start is None or stop is None or stop <= start:
        raise ValueError("missing exact tail window, reduce -stats_period")
    return 300 * 1_000_000_000 / (stop - start)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frames", type=int, help="expected full-stream output frame count")
    args = parser.parse_args()
    try:
        fps = measure(sys.stdin, args.frames)
    except ValueError as exc:
        parser.error(str(exc))
    print(f"frames={args.frames} tail_fps={fps:.3f}")
