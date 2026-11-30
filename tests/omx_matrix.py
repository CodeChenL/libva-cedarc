#!/usr/bin/env python3
"""A733 HIL runtime only; nothing here builds, discovers or installs plugins.

  python3 tests/omx_matrix.py rows.json --plan-only  # default; no board I/O
  python3 tests/omx_matrix.py rows.tsv --run --log-dir NEW_DIR [--timeout 120]

Manifest: JSON array of objects or headered TSV. For example, one JSON row is
  {"id":"vp8","input":"clip.ivf","decoder":"cedarcqaomxvp8dec",
   "parser":"ivfparse","caps":"video/x-vp8","expected_frames":600}
Optional: demux + demux_pad (e.g. matroskademux + video_0), parser, sha256.
Unavailable rows may have just id + skip_reason. Paths are relative to the
manifest; even absent input files are fine in plan mode. Use immutable local
samples, with expected_frames obtained independently for the selected stream.

Run only when the board is released from HOLD and exclusively reserved. Use
the verified vendor OMX registry/config (inherited from the environment);
the runner never selects a different decoder. fuser is a read-only check
of visible owners, not a system-wide reservation. Stdout is one JSON record
per row; gst-launch logs go to NEW_DIR. FPS uses gst-launch PLAYING-to-EOS
elapsed time with verbose counting enabled; no FPS on incomplete/held rows.
On an explicitly approved run, --allow-ve0-active accepts VE0 active before
and after a row without changing its reported PM state or any other gate.
Output caps are negotiated geometry, not visible crop, buffer layout, pixel
validation, or a DRM consumer comparable to the Rust path.

Timeout and Ctrl-C stop the batch, not gst-launch. The child has its own
session and writes to a disk log; it may outlive the runner and finish on
its own. TIMEOUT/INTERRUPTED with hold=true records PID and log, not cleanup
or a post-run PM/owner check. Do not start another run until the site has
independently verified exit and idle state and released HOLD. A normal
per-row failure can continue only after observed exit and a clean post-check;
any failed or held row makes the batch exit nonzero.
"""

import argparse
import csv
import hashlib
import json
import math
import os
from pathlib import Path
import re
import signal
import stat
import subprocess
import time


FIELDS = set("id input decoder parser demux demux_pad caps expected_frames sha256 skip_reason".split())
PARSERS = set("ivfparse h264parse h265parse h263parse vp8parse vp9parse mpegvideoparse "
              "mpeg4videoparse avsparse jpegparse".split())
DEMUXERS = set("matroskademux qtdemux tsdemux mpegpsdemux avidemux asfdemux oggdemux".split())
DECODER = re.compile(r"(?:cedarcqa)?omx[a-z0-9_]*dec")
CAPS = re.compile(r"(?:video/(?!x-raw\b)[a-z0-9-]+|image/jpeg)"
                  r"(?: *, *[a-z][a-z0-9_-]* *= *(?:\([a-z][a-z0-9_-]*\))?[\w./:+-]+)*",
                  re.ASCII)
C_ENV = dict(os.environ, LC_ALL="C", GST_DEBUG_NO_COLOR="1")

PM = {
    "ve0": Path("/sys/bus/platform/devices/1c0e000.ve/power/runtime_status"),
    "ve2": Path("/sys/bus/platform/devices/1c10000.ve2/power/runtime_status"),
}
IRQ_NAMES = {"ve0": "cedar_dev", "ve2": "cedar_dev_ve2"}
DEVICES = [Path("/dev") / name for name in IRQ_NAMES.values()]
IRQ_FILE = Path("/proc/interrupts")

SINK = "/GstPipeline:pipeline0/GstFakeSink:fakesink0"
SINK_CAPS = SINK + ".GstPad:sink: caps = "
CHAIN = re.compile(re.escape(SINK) + r": last-message = chain +\*+ \(fakesink0:sink\) ")
ELAPSED = re.compile(r"Execution ended after (\d+):([0-5]\d):([0-5]\d)(?:\.(\d{1,9}))?")


def read_rows(path):
    if not path.is_file():
        raise ValueError("manifest must be a local regular file")
    with path.open(encoding="utf-8", newline="") as src:
        if path.suffix.lower() == ".tsv":
            table = csv.DictReader(src, delimiter="\t", restval="")
            header = table.fieldnames or []
            if len(header) != len(set(header)) or set(header) - FIELDS or "id" not in header:
                raise ValueError("invalid TSV header")
            rows = list(table)
        elif path.suffix.lower() == ".json":
            rows = json.load(src)
        else:
            raise ValueError("expected .json or .tsv manifest")
    if not isinstance(rows, list) or not rows:
        raise ValueError("expected a nonempty array/table of rows")

    result, seen = [], set()
    for index, row in enumerate(rows, 1):
        try:
            row = prepare_row(row, path.parent)
            if row["id"] in seen:
                raise ValueError("duplicate id")
        except ValueError as exc:
            raise ValueError(f"manifest row {index}: {exc}") from exc
        seen.add(row["id"])
        result.append(row)
    return result


def prepare_row(raw, base):
    if not isinstance(raw, dict) or raw.keys() - FIELDS:
        raise ValueError("unknown fields or row is not an object")
    row = {}
    for key, value in raw.items():
        if value is None or value == "":
            continue
        if not isinstance(value, str) and not (key == "expected_frames" and type(value) is int):
            raise ValueError(f"invalid {key} value")
        row[key] = value.strip() if isinstance(value, str) and key != "input" else value
    if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]{0,79}", row.get("id", "")):
        raise ValueError("invalid or missing id")
    if row.get("skip_reason"):
        return row
    if not DECODER.fullmatch(row.get("decoder", "")):
        raise ValueError("requires an explicit OMX decoder factory")
    if row.get("parser", "") not in PARSERS | {""}:
        raise ValueError("unsupported explicit parser factory")
    demux, pad = row.get("demux", ""), row.get("demux_pad", "")
    if (demux and demux not in DEMUXERS) or bool(demux) != bool(pad) or (
        pad and not re.fullmatch(r"[a-zA-Z][a-zA-Z0-9_]*", pad)
    ):
        raise ValueError("requires an allowed demuxer and an explicit source pad together")
    if not CAPS.fullmatch(row.get("caps", "")):
        raise ValueError("requires simple, explicit encoded-video input caps")
    count = str(row.get("expected_frames", ""))
    if not re.fullmatch(r"[1-9][0-9]*", count):
        raise ValueError("expected_frames must be a positive integer")
    row["expected_frames"] = int(count)
    if "sha256" in row and not re.fullmatch(r"[0-9a-fA-F]{64}", row["sha256"]):
        raise ValueError("invalid expected sha256")

    if not row.get("input"):
        raise ValueError("missing input")
    # gst-launch joins argv and parses it again. Quote location, but disallow
    # quotes, escapes and controls in it rather than accepting pipeline syntax.
    location = str(base / row["input"])
    if not re.fullmatch(r'[^"\\\x00-\x1f\x7f]+', location):
        raise ValueError("unsupported characters in input path")
    row["input"] = location
    argv = ["gst-launch-1.0", "-v", "filesrc", f'location="{location}"']
    if demux:
        argv += ["!", demux, "name=matrix_demux", f"matrix_demux.{pad}"]
    if row.get("parser"):
        argv += ["!", row["parser"]]
    row["argv"] = argv + ["!", row["caps"], "!", row["decoder"], "!",
                         "fakesink", "name=fakesink0", "sync=false", "silent=false",
                         "enable-last-sample=false"]
    return row


def input_hash(path):
    if not path.is_file():
        raise ValueError("input must be a local regular file")
    digest = hashlib.sha256()
    with path.open("rb") as src:
        for chunk in iter(lambda: src.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def irq_counts(text):
    header, _, body = text.partition("\n")
    cpus = len(re.findall(r"\bCPU\d+\b", header))
    if not cpus:
        raise ValueError("missing interrupt CPU columns")
    lines = [line.split() for line in body.splitlines()]
    counts = {}
    for ve, name in IRQ_NAMES.items():
        matches = [fields for fields in lines if fields[-1:] == [name]]
        if len(matches) != 1 or len(matches[0]) < cpus + 2 or not re.fullmatch(r"\d+:", matches[0][0]):
            raise ValueError(f"expected exactly one IRQ line for {name}")
        counters = matches[0][1:1 + cpus]
        if not all(counter.isdecimal() for counter in counters):
            raise ValueError(f"invalid IRQ counters for {name}")
        counts[ve] = sum(map(int, counters))
    return counts


def board_state(allow_ve0_active=False):
    """Only read sysfs/procfs and query fuser; do not open a VE device here."""
    state, problems = {}, []
    state["pm"] = pm = {}
    for ve, path in PM.items():
        try:
            pm[ve] = path.read_text().strip()
            if ve == "ve0" and pm[ve] == "active" and allow_ve0_active:
                state["allowed_ve0_active"] = True
            elif pm[ve] != "suspended":
                problems.append(f"{ve} PM is {pm[ve]!r}, expected suspended")
        except OSError as exc:
            problems.append(f"{ve} PM unreadable: {exc}")
    try:
        for path in DEVICES:
            if not stat.S_ISCHR(path.stat().st_mode):
                raise ValueError(f"{path} is not a character device")
        owners = subprocess.run(["fuser", *map(str, DEVICES)], env=C_ENV,
                                capture_output=True, text=True, errors="replace", timeout=5)
        state["fuser"] = {"returncode": owners.returncode, "pids": owners.stdout.split(),
                          "stderr": owners.stderr.strip()}
        # psmisc fuser: 1 with no output = no visible holders.
        if owners.returncode == 0:
            problems.append("VE device occupied")
        elif owners.returncode != 1 or owners.stdout.strip() or owners.stderr.strip():
            problems.append("VE occupancy check inconclusive")
    except (OSError, ValueError, subprocess.TimeoutExpired) as exc:
        problems.append(f"VE occupancy check failed: {exc}")
    try:
        state["irq"] = irq_counts(IRQ_FILE.read_text())
    except (OSError, ValueError) as exc:
        problems.append(f"IRQ counters unavailable: {exc}")
    return state, problems


def parse_log(lines):
    buffers, eos, elapsed, raw_caps, gst_error = 0, False, None, None, None
    for line in lines:
        line = line.strip()
        if CHAIN.match(line):
            buffers += 1
        elif line.startswith(SINK_CAPS):
            raw_caps = line[len(SINK_CAPS):]
        elif line == 'Got EOS from element "pipeline0".':
            eos = True
        elif match := ELAPSED.fullmatch(line):
            hours, minutes, seconds, fraction = match.groups()
            elapsed = int(hours) * 3600 + int(minutes) * 60 + int(seconds) + float("0." + (fraction or "0"))
        elif line.startswith(("ERROR: ", "WARNING: erroneous pipeline:")):
            gst_error = line
    dmabuf = raw_caps is not None and raw_caps.partition(",")[0] == "video/x-raw(memory:DMABuf)"
    fields = dict(re.findall(r",\s*(format|width|height|drm-format)=\((?:int|string)\)([^,;\s]+)",
                            raw_caps or ""))
    return {
        "buffers": buffers, "eos": eos, "elapsed_seconds": elapsed, "gst_error": gst_error,
        "output": {
            "caps": raw_caps, "dmabuf": dmabuf, "format": fields.get("format"),
            "drm_format": fields.get("drm-format"),
            **{key: int(fields[key]) if fields.get(key, "").isdigit() else None
               for key in ("width", "height")},
        },
    }


def launch(result, log, timeout, interrupted):
    start = time.monotonic()
    with log.open("xb") as out:
        if interrupted():
            return "INTERRUPTED"
        child = subprocess.Popen(result["argv"], stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT,
                                 env=C_ENV, start_new_session=True)
        result.update(pid=child.pid, returncode=None, post_run_idle_verified=False)
    # No Popen context manager or unbounded wait: at the deadline the child
    # retains its own log FD, and we do not signal it or check PM while it runs.
    while not interrupted():
        left = start + timeout - time.monotonic()
        if left <= 0:
            break
        try:
            result["returncode"] = child.wait(timeout=min(left, 0.1))
            break
        except subprocess.TimeoutExpired:
            continue
    result["wall_seconds"] = time.monotonic() - start
    if interrupted():
        return "INTERRUPTED"
    if result["returncode"] is None:
        return "TIMEOUT"
    return None


def hold(result, status, reasons):
    result.update(status=status, hold=True, reasons=reasons)
    return "SKIP_HOLD"


def run_row(result, log_dir, timeout, interrupted, allow_ve0_active):
    path = Path(result["input"])
    result["input_sha256"] = input_hash(path)
    if "sha256" in result and result["input_sha256"] != result["sha256"].lower():
        raise ValueError("input SHA-256 mismatch")
    result["before"], problems = board_state(allow_ve0_active)
    if problems:
        return hold(result, "SKIP_HOLD", problems)

    log = log_dir / (result["id"] + ".log")
    result["log"] = str(log)
    stop = launch(result, log, timeout, interrupted)
    if stop:
        reason = ("child not signalled; post-run idle not verified"
                  if "pid" in result else "interrupted before launch")
        return hold(result, stop, [reason])
    rc = result["returncode"]
    if rc < 0:
        return hold(result, "HOLD", [f"child exited by signal {-rc}; post-run idle not verified"])

    result["after"], problems = board_state(allow_ve0_active)
    before, after = result["before"]["irq"], result["after"].get("irq")
    delta = {ve: after[ve] - before[ve] for ve in before} if after is not None else None
    result["irq_delta"] = delta
    if problems:
        return hold(result, "HOLD", problems)
    if delta["ve0"] < 0 or delta["ve2"] != 0:
        return hold(result, "HOLD", ["IRQ counter reset or off-path VE2 activity"])
    result["post_run_idle_verified"] = True
    with log.open(encoding="utf-8", errors="replace") as src:
        result.update(parse_log(src))

    output = result["output"]
    failures = []
    if rc != 0 or result["gst_error"] or not result["eos"] or not result["elapsed_seconds"]:
        failures.append("missing clean natural EOS/elapsed time")
    if result["buffers"] != result["expected_frames"]:
        failures.append("fakesink chain count differs from expected_frames")
    if not (output["dmabuf"] and output["format"] and output["width"] and output["height"]) or (
        output["format"] == "DMA_DRM" and not output["drm_format"]
    ):
        failures.append("final sink caps do not establish DMABuf format and geometry")
    if delta["ve0"] == 0:
        failures.append("expected positive VE0 IRQ delta")
    if failures:
        result.update(status="FAIL", reasons=failures)
    else:
        result.update(status="OK", fps=result["buffers"] / result["elapsed_seconds"])


def run_matrix(rows, log_dir, timeout, interrupted, allow_ve0_active):
    remaining, blocker, failed = None, None, False
    for row in rows:
        result = dict(row)
        if remaining:
            result.update(status=remaining, reasons=[f"batch stopped at {blocker}"])
        elif interrupted():
            remaining = hold(result, "INTERRUPTED", ["interrupted before launch"])
        elif row.get("skip_reason"):
            result["status"] = "SKIP_INPUT"
        else:
            try:
                remaining = run_row(result, log_dir, timeout, interrupted, allow_ve0_active)
            except (OSError, ValueError) as exc:
                if "pid" in result and not result["post_run_idle_verified"]:
                    remaining = hold(result, "HOLD", [str(exc)])
                else:
                    result.update(status="FAIL", reasons=[str(exc)])
                    remaining = "NOT_RUN"
        if blocker is None and remaining:
            blocker = row["id"]
        failed |= result["status"] == "FAIL"
        print(json.dumps(result), flush=True)
    return int(failed or remaining is not None or interrupted())


def main():
    cli = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    cli.add_argument("manifest", type=Path)
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument("--plan-only", dest="run", action="store_false", help="print all rows without board I/O (default)")
    mode.add_argument("--run", action="store_true", help="run locally on the exclusive, released A733 board")
    cli.set_defaults(run=False)
    cli.add_argument("--log-dir", type=Path, help="new directory for per-row logs (required for --run)")
    cli.add_argument("--allow-ve0-active", action="store_true",
                     help="accept and report VE0 active without relaxing any other pre/post gate")
    cli.add_argument("--timeout", type=float, default=120,
                     help="seconds to wait, including teardown; expiry leaves the child alone and holds the batch")
    args = cli.parse_args()
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        cli.error("--timeout must be finite and positive")
    if args.run and args.log_dir is None:
        cli.error("--run requires --log-dir")
    try:
        rows = read_rows(args.manifest.absolute())
        if args.run:
            args.log_dir.mkdir(mode=0o700)
    except (OSError, ValueError, csv.Error) as exc:
        cli.error(str(exc))
    if args.run:
        interrupted = False

        def note_interrupt(_signum, _frame):
            nonlocal interrupted
            interrupted = True

        # Latch SIGINT rather than throwing KeyboardInterrupt during Popen:
        # once spawned, even a child interrupted at startup can be identified.
        old_handler = signal.signal(signal.SIGINT, note_interrupt)
        try:
            return run_matrix(rows, args.log_dir.absolute(), args.timeout, lambda: interrupted,
                              args.allow_ve0_active)
        finally:
            signal.signal(signal.SIGINT, old_handler)
    for row in rows:
        print(json.dumps(dict(row, status="SKIP_INPUT" if row.get("skip_reason") else "PLAN")))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
