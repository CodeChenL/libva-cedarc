#!/usr/bin/env python3
"""Compare privately captured Cedar JPEG bytes to the exact FFmpeg VA request."""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path


def need(condition, reason):
    if not condition:
        raise ValueError(reason)


def markers(data):
    need(data[:2] == b"\xff\xd8", "missing SOI")
    cursor, qtables, htables = 2, {}, {}
    sof = sos = None
    trace = [("SOI", 0)]
    while cursor < len(data):
        off = cursor
        need(data[cursor] == 0xff, f"expected marker at {off}")
        while cursor < len(data) and data[cursor] == 0xff:
            cursor += 1
        need(cursor + 3 <= len(data), f"truncated marker at {off}")
        marker = data[cursor]
        n = int.from_bytes(data[cursor + 1:cursor + 3], "big")
        end = cursor + 1 + n
        need(2 <= n and end <= len(data), f"bad marker length at {off}")
        p = data[cursor + 3:end]
        trace.append((f"FF{marker:02X}", off))
        cursor = end
        if marker == 0xdb:
            need(len(p) and len(p) % 65 == 0, f"non-8-bit or truncated DQT at {off}")
            for i in range(0, len(p), 65):
                t = p[i]
                need(t <= 3 and t not in qtables and 0 not in p[i + 1:i + 65],
                     f"invalid or repeated DQT {t} at {off}")
                qtables[t] = p[i + 1:i + 65]
        elif marker == 0xc4:
            i = 0
            while i < len(p):
                need(i + 17 <= len(p), f"truncated DHT at {off}")
                ac, t = p[i] >> 4, p[i] & 15
                codes = sum(p[i + 1:i + 17])
                stop = i + 17 + codes
                need(ac <= 1 and t <= 3 and (ac, t) not in htables
                     and 0 < codes <= (162 if ac else 12) and stop <= len(p),
                     f"invalid or repeated DHT {ac}/{t} at {off}")
                htables[ac, t] = p[i + 1:stop]
                i = stop
            need(i > 0, f"empty DHT at {off}")
        elif marker == 0xc0:
            need(sof is None and len(p) >= 6 and len(p) == 6 + 3 * p[5],
                 f"invalid or repeated SOF0 at {off}")
            sof = (int.from_bytes(p[3:5], "big"), int.from_bytes(p[1:3], "big"),
                   p[0], [tuple(p[i:i + 3]) for i in range(6, len(p), 3)])
        elif marker == 0xda:
            need(sof is not None and len(p) >= 4 and len(p) == 4 + 2 * p[0],
                 f"invalid SOS at {off}")
            sos = ([(p[i], p[i + 1] >> 4, p[i + 1] & 15)
                    for i in range(1, len(p) - 3, 2)], tuple(p[-3:]))
            need(data[cursor:-2] and data[-2:] == b"\xff\xd9", "missing entropy or final EOI")
            need(re.search(b"\xff(?!\x00)", data[cursor:-2]) is None,
                 "unexpected in-scan marker (requires one scan, no restart)")
            trace.append(("EOI", len(data) - 2))
            break
        elif marker != 0xfe and not 0xe0 <= marker <= 0xef:
            raise ValueError(f"unsupported marker FF{marker:02X} at {off}")
    need(sof is not None and sos is not None, "missing baseline SOF0 or SOS")
    return sof, sos, qtables, htables, trace


def read_request(path):
    rows = {}
    for line in path.read_text().splitlines():
        tag, *fields = line.split("\t")
        rows.setdefault(tag, []).append(fields)
    return rows


def run(command):
    p = subprocess.run(command, capture_output=True, text=True, timeout=30)
    need(p.returncode == 0 and not p.stderr.strip(),
         f"{command[0]} rc={p.returncode}: {p.stderr.strip()}")
    return p.stdout


def compare(rows, table, expected, errors):
    for key in sorted(expected.keys() | rows.keys()):
        want, got = expected.get(key), rows.get(key)
        if want is None or got is None:
            errors.append(f"{table} {key}: {'unexpected' if want is None else 'missing'}")
        elif want != got:
            diffs = [(i, a, b) for i, (a, b) in enumerate(zip(want, got)) if a != b]
            errors.append(f"{table} {key}: expected/actual lengths {len(want)}/{len(got)}; "
                          f"(index, expected, actual) first mismatches: {diffs[:12]}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path, help="directory with request.tsv and cedar.raw.jpg")
    args = parser.parse_args()
    rows = read_request(args.capture / "request.tsv")
    raw = args.capture / "cedar.raw.jpg"
    errors = []
    # Decode independently even when marker comparison or VA acceptance fails.
    try:
        stream = json.loads(run(["ffprobe", "-v", "error", "-f", "mjpeg", "-count_frames",
                                 "-show_entries", "stream=codec_name,profile,width,height,pix_fmt,nb_read_frames",
                                 "-of", "json", str(raw)]))["streams"]
        print("ffprobe:", stream)
        frames = run(["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "warning", "-xerror",
                      "-hwaccel", "none", "-err_detect", "explode", "-f", "mjpeg", "-c:v",
                      "mjpeg", "-i", str(raw), "-map", "0:v:0", "-f", "framehash", "-"])
        need(sum(not line.startswith("#") for line in frames.splitlines()) == 1,
             "strict software decode did not return exactly one frame")
        need(len(stream) == 1 and stream[0]["codec_name"] == "mjpeg"
             and stream[0]["profile"] == "Baseline" and stream[0]["nb_read_frames"] == "1",
             "ffprobe did not report one baseline MJPEG frame")
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        errors.append(str(exc))

    try:
        need(0 < raw.stat().st_size <= 16 * 1024 * 1024, "invalid capture size")
        sof, sos, qtables, htables, trace = markers(raw.read_bytes())
        print("markers:", trace)
        print("SOF0:", sof, "SOS:", sos)
        (w, h, quality, depth, components, scans, flags), = [
            tuple(map(int, row)) for row in rows["PIC"]]
        print(f"VA picture: {w}x{h} depth={depth} components={components} scans={scans} "
              f"flags={flags:#x} quality={quality}; Cedar config={rows.get('CEDAR')}")
        want_comp = [tuple(map(int, row)) for row in rows["COMP"]]
        want_sof = (w, h, depth, [(cid, 0x22 if i == 0 else 0x11, t)
                                 for i, (cid, t) in enumerate(want_comp)])
        want_sos = ([tuple(map(int, row)) for row in rows["SEL"]], (0, 63, 0))
        if sof != want_sof:
            errors.append(f"SOF0/NV12 4:2:0 mismatch: expected {want_sof}, actual {sof}")
        if sos != want_sos:
            errors.append(f"SOS mismatch: expected {want_sos}, actual {sos}")
        if rows.get("SLICE") != [["0", "3"]]:
            errors.append(f"unexpected VA scan request: {rows.get('SLICE')}")
        compare(qtables, "DQT", {int(t): bytes.fromhex(v) for t, v in rows["DQT"]}, errors)
        compare(htables, "DHT", {(int(ac), int(t)): bytes.fromhex(v)
                                 for ac, t, v in rows["DHT"]}, errors)
    except (ValueError, KeyError, OSError) as exc:
        errors.append(str(exc))
    if rows.get("VA_VALIDATE") != [["0"]]:
        errors.append(f"VA validation did not succeed: {rows.get('VA_VALIDATE')}")
    if errors:
        for error in errors:
            print(f"FAIL: {error}", file=sys.stderr)
        return 1
    print("PASS: one matching, strictly decodable baseline JPEG; VA packet accepted")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError) as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        sys.exit(1)
