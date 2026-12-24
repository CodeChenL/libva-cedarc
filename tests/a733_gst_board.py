#!/usr/bin/env python3
"""Run the staged A733 GStreamer matrix under the controller's IP lock.

The controller supplies BOOT and the baseline VE0/VE2 IRQ totals, the private
GStreamer environment, and matrix.json, registry.log, media and optional pixel
references in the working directory. Each child writes an individual result
and the batch emits matrix-results.jsonl.
"""

from collections import Counter, defaultdict
from itertools import zip_longest
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import sys
import time

from omx_matrix import board_state, input_hash


LIB = Path("/usr/lib/aarch64-linux-gnu")
VA_FACTORIES = {
    "vah264dec": ("va", "h264", "libawh264.so"),
    "vah265dec": ("va", "h265-matched", "libawh265.so"),
    "vajpegdec": ("va", "jpeg", "libawmjpeg.so"),
    "vampeg2dec": ("va", "mpeg2", "libawmpeg2.so"),
    "vavp8dec": ("va", "vp8", "libawvp8.so"),
    "vavp9dec": ("va", "vp9", "libawvp9HwAL.so"),
    "vaapih263dec": ("vaapi", "h263", "libawmpeg4h263.so"),
    "vaapih264dec": ("vaapi", "h264", "libawh264.so"),
    "vaapih265dec": ("vaapi", "h265-matched", "libawh265.so"),
    "vaapijpegdec": ("vaapi", "jpeg", "libawmjpeg.so"),
    "vaapimpeg2dec": ("vaapi", "mpeg2", "libawmpeg2.so"),
    "vaapimpeg4dec": ("vaapi", "mpeg4", "libawmpeg4normal.so"),
    "vaapivp8dec": ("vaapi", "vp8", "libawvp8.so"),
    "vaapivp9dec": ("vaapi", "vp9", "libawvp9HwAL.so"),
}
CORE_LIBRARIES = {"libVE.so", "libfbm.so"}
VA_VENDOR = CORE_LIBRARIES | {"libvdecoder.so", "libvideoengine.so", "libMemAdapter.so",
                              "libsbm.so", "libcdc_base.so"}
OMX_VENDOR = CORE_LIBRARIES | {"libOmxCore.so", "libOmxVdec.so"}
MEDIA_COMM = re.compile(r"^(gdb|ffmpeg|ffplay|gst-launch|gst-play|stream_decode|"
                        r"native_hevc|native_h264|encode_prime|vlc|mpv)")
WAIT_SECONDS = 40
HOLD = 75


def registry():
    return set(re.findall(r"^[ \t]+((?:omx|va)\w+):", Path("registry.log").read_text(), re.M))


def snapshot(expected_boot):
    try:
        state, problems = board_state(allow_ve0_active=True)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        return {}, [f"board state unavailable: {exc}"]
    try:
        state["boot"] = Path("/proc/sys/kernel/random/boot_id").read_text().strip()
        state["refs"] = int(Path("/sys/module/sunxi_ve/refcnt").read_text())
        comms = subprocess.check_output(["ps", "-eo", "comm="], text=True, timeout=5)
        state["media"] = [comm for line in comms.splitlines() if MEDIA_COMM.match(comm := line.strip())]
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        problems.append(f"board state unavailable: {exc}")
    else:
        if state["boot"] != expected_boot or state["refs"] != 0 or state["media"]:
            problems.append("boot, module reference count or media process changed")
    return state, problems


def child_env(row, trace):
    env = {name: value for name, value in os.environ.items()
           if not name.startswith(("GST_DEBUG", "LIBVA_TRACE"))}
    env.pop("AW_AFBC_MODE", None)
    if row["side"] == "omx" and row.get("afbc"):
        env["AW_AFBC_MODE"] = "1"
    if trace is not None:
        env["LIBVA_TRACE"] = str(trace)
        if row.get("probe_debug") is not None:
            env["GST_DEBUG"] = str(row["probe_debug"])
    return env


def launch(row, run, previous, boot):
    before, hold = snapshot(boot)
    if previous != before.get("irq"):
        hold.append("IRQ drift before launch")
    trial = dict(run=run, before=before, hold=hold)
    if hold:
        return dict(trial, failure_stage="admission")

    probe = run in ("probe", "pixels")
    stem = f'{row["id"]}-{run}'
    result = Path(f"{stem}.json")
    trace = Path.cwd() / f"{stem}.trace" if probe and row["side"] == "va" else None
    if trace is not None:
        trial["trace_prefix"] = trace.name
    spec = f"{stem}-row.json" if run == "pixels" else f'{row["id"]}-row.json'
    argv = [sys.executable, "-B", "-u", "a733_gst_pipeline.py", spec,
            str(result), "--probe" if probe else "--timed"]
    trial.update(argv=argv, rc=None, wait_exceeded_40s=False, interrupted=False, pipeline={})
    print(f'{row["id"]} {run} start', flush=True)
    try:
        with Path(f"{stem}.log").open("xb") as log:
            started = time.monotonic_ns()
            trial["started_ns"] = started
            process = subprocess.Popen(argv, env=child_env(row, trace), stdin=subprocess.DEVNULL,
                                       stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
            trial["pid"] = process.pid
            try:
                trial["rc"] = process.wait(timeout=WAIT_SECONDS)
            except (subprocess.TimeoutExpired, KeyboardInterrupt) as exc:
                trial["wait_exceeded_40s"] = isinstance(exc, subprocess.TimeoutExpired)
                trial["interrupted"] = isinstance(exc, KeyboardInterrupt)
                print(f"Waiting for GStreamer PID {process.pid} to exit", flush=True)
                while trial["rc"] is None:
                    try:
                        trial["rc"] = process.wait()
                    except KeyboardInterrupt:
                        trial["interrupted"] = True
            trial["elapsed_ns"] = time.monotonic_ns() - started
    except OSError as exc:
        trial.update(failure_stage="process", error=str(exc))

    after, hold = snapshot(boot)
    irqs = after.get("irq")
    delta = {ve: irqs[ve] - previous[ve] for ve in previous} if irqs is not None else {}
    trial.update(after=after, hold=hold, irq_delta=delta)
    if not delta or delta["ve0"] < 0 or delta["ve2"] != 0:
        hold.append("unexpected VE0/VE2 IRQ state")
    if trial["interrupted"] or (trial["rc"] is not None and trial["rc"] < 0):
        hold.append("GStreamer process interrupted or signaled")
    if "pid" in trial:
        if trial["rc"] is None:
            hold.append("GStreamer process exit unconfirmed")
        try:
            pipeline = json.loads(result.read_text())
            if (not isinstance(pipeline, dict) or type(pipeline.get("eos")) is not bool
                    or type(pipeline.get("null_ok")) is not bool):
                raise ValueError("pipeline result lacks EOS/NULL status")
            trial["pipeline"] = pipeline
        except (OSError, ValueError) as exc:
            trial.update(failure_stage="result", error=str(exc))
            hold.append("pipeline teardown evidence unavailable")
    pipe = trial["pipeline"]
    if not pipe.get("null_ok") and (delta.get("ve0", 0) > 0 or pipe.get("eos")
                                    or pipe.get("factory") or pipe.get("failure_stage") == "null"):
        hold.append("decoder teardown did not reach NULL")
    if trace is not None:
        trial["trace_files"] = sorted(p.name for p in trace.parent.glob(f"{trace.name}*")
                                      if p.is_file() and p.stat().st_size > 0)
        end_status = Counter()
        for name in trial["trace_files"]:
            with Path(name).open("rb") as file:
                for line in file:
                    match = re.search(rb"\bvaEndPicture ret = VA_STATUS_(\w+)", line)
                    if match:
                        end_status[match[1].decode("ascii")] += 1
        trial["va_end_status"] = end_status
    if hold:
        trial["failure_stage"] = "cleanup"
    return trial


def stack_failure(row, pipe, probe):
    loaded_names = pipe.get("loaded") or []
    if any(name.endswith(" (deleted)") for name in loaded_names):
        return "process mapped a deleted library"
    loaded = {Path(name).resolve() for name in loaded_names}
    factory = row["decoder"]
    if row["side"] == "omx":
        plugin, required = "omx", OMX_VENDOR
        if not any(path.parent == LIB and path.name.startswith("libaw") for path in loaded):
            return "system OMX codec libraries not mapped"
    else:
        if factory not in VA_FACTORIES:
            return f"no CedarC VA runtime identity check for {factory}"
        plugin, codec, vendor = VA_FACTORIES[factory]
        required = VA_VENDOR | {vendor}
        if codec == "h265-matched":
            required.add("libvdecVcs.so")
        driver_dir = Path(os.environ.get("LIBVA_DRIVERS_PATH", str(LIB / "dri")))
        driver = (driver_dir / "cedarc_rs_drv_video.so").resolve()
        if {path for path in loaded if "_drv_video.so" in path.name} != {driver}:
            return f"CedarC VA driver mapping not established: {driver}"
        anchor = (driver_dir / f"libcedarc_va_fbm-{codec}.so").resolve()
        if anchor not in loaded:
            return f"VLD anchor not mapped: {anchor}"

    plugin_name = f"libgst{plugin}.so"
    expected_plugin = (LIB / "gstreamer-1.0" / plugin_name).resolve()
    filename = pipe.get("plugin_filename")
    if not filename or Path(filename).resolve() != expected_plugin or expected_plugin not in loaded:
        return f"gst-{plugin} factory {factory} did not load from {expected_plugin}"
    missing = sorted(name for name in required if (LIB / name).resolve() not in loaded)
    if missing:
        return f"system vendor libraries not mapped: {', '.join(missing)}"
    if probe is not None and loaded != {Path(path).resolve() for path in probe["loaded"]}:
        return "runtime library mappings differ from probe"
    return None


def failure(row, trial, probe=None):
    if trial.get("error"):
        return trial["failure_stage"], trial["error"]
    if trial["wait_exceeded_40s"]:
        return "deadline", f"GStreamer exceeded {WAIT_SECONDS} seconds before natural exit"
    rejected = {status: count for status, count in trial.get("va_end_status", {}).items()
                if status != "SUCCESS"}
    if rejected:
        return "vaEndPicture", f"failed VA decode submissions: {rejected}"
    pipe = trial["pipeline"]
    expected = row["expected_frames"]
    if trial["rc"] != 0 or not pipe.get("eos") or not pipe.get("null_ok"):
        return (pipe.get("failure_stage") or "eos-null",
                pipe.get("error") or f'process/EOS/NULL status {trial["rc"]}')
    count, dropped = pipe.get("rendered"), pipe.get("dropped")
    if count != expected or dropped != 0:
        return "fpsdisplaysink-count", f"rendered {count}/{expected}, dropped {dropped}"
    stats = pipe.get("filesink_stats") or {}
    if stats.get("rendered") != expected or stats.get("dropped") != 0:
        return "filesink-count", f"filesink counts {stats}"
    delta = trial["irq_delta"]
    if delta["ve0"] <= 0 or delta["ve2"] != 0:
        return "irq", f"invalid VE0/VE2 delta: {delta}"
    if pipe.get("factory") != row["decoder"]:
        return "runtime-identity", f'expected factory {row["decoder"]}, found {pipe.get("factory")}'
    if not pipe.get("caps") or (probe is not None and pipe["caps"] != probe["caps"]):
        return "caps", "missing output caps or caps differ from probe"
    if probe is None:
        first = pipe.get("first_buffer") or {}
        if pipe.get("probe_buffers") != expected or not first.get("memories"):
            return "buffer-probe", "probe did not observe every frame and the first GstMemory"
        if row["side"] == "va" and not trial.get("trace_files"):
            return "va-trace", "no libva text trace was written"
        if row.get("require_va_memory"):
            memories = first["memories"]
            if len(memories) != 1 or memories[0]["allocator_mem_type"] != "VAMemory":
                return "allocation", "expected one native VAMemory at the sink"
    if row.get("request_video_meta") and (problem := allocation_problem(pipe)):
        return "allocation", problem
    try:
        reason = stack_failure(row, pipe, probe)
    except OSError as exc:
        reason = str(exc)
    return ("runtime-identity", reason) if reason else None


def check_pts(wanted, seen, expected):
    if not wanted or all(ref is None for ref in wanted):
        return None, None
    if len(wanted) != expected or len(seen) != expected:
        return False, f"display PTS count {len(seen)}, source count {len(wanted)}, expected {expected}"
    for frame, (ref, actual) in enumerate(zip(wanted, seen), start=1):
        if ref is not None and (type(actual) is not int or abs(actual - ref) > 2):
            return False, f"frame {frame} display PTS {actual} ns, expected {ref} ns"
    return (None if None in wanted else True), None


def is_afbc(row, pipe):
    return row.get("afbc") or re.search(r",\s*afbc=\(int\)1(?:,|$)", pipe["caps"])


def allocation_problem(pipe):
    allocation = pipe.get("video_meta_allocation")
    if not isinstance(allocation, dict):
        return "missing VideoMeta allocation probe result"
    if errors := allocation.get("errors"):
        return f"VideoMeta allocation request failed: {', '.join(errors)}"
    queries = allocation.get("queries")
    if type(queries) is not int or queries <= 0 or allocation.get("meta_present") != queries:
        return "VideoMeta allocation request was not confirmed"
    return None


def qualify(row, report):
    trial = report["probe"]
    pipe = trial["pipeline"]
    source = row["source"]
    expected = row["expected_frames"]
    report["pts_match"], pts_problem = check_pts(source.get("pts_ns"), pipe.get("pts_ns") or [],
                                                 expected)
    dims = [source["stream"][key] for key in ("width", "height")]
    visible = pipe.get("visible")
    geometry = row.get("expected_visible", dims)
    report.update(visible=visible, full_visible_size=visible == dims, expected_visible=geometry)
    if problem := failure(row, trial):
        return problem
    if visible != geometry:
        return "visible-size", f"visible output {visible} differs from {geometry}"
    if pts_problem is not None:
        return "pts", pts_problem
    if report["pts_match"] is None:
        report["limitations"] = ["complete source display PTS unavailable"]

    sink = pipe.get("sink_read_probe") or {}
    frames, mapped, failed, size = (sink.get(key) for key in ("frames", "mapped", "failed", "bytes"))
    if (any(type(value) is not int or value < 0 for value in (frames, mapped, failed, size))
            or frames != expected or mapped + failed != frames or (mapped == 0 and size != 0)):
        return "sink-read", "inconsistent or missing full-stream sink map counts"
    pixels = pipe.get("pixel_probe") or {}
    if row.get("reference_sha"):
        report["pixel_ok"] = pixels.get("ok") is True
    if mapped != expected or not size:
        report["diagnostic_reason"] = sink.get("reason") or (
            f"sink mapped {mapped}/{frames} frames, read {size} bytes, {failed} map failures")
    elif type(position := pipe.get("filesink_bytes_at_eos")) is not int or position <= 0:
        report["diagnostic_reason"] = f"filesink BYTES position at EOS is {position}"
    elif size != position:
        report["diagnostic_reason"] = f"sink READ {size} bytes differs from filesink EOS {position} bytes"
    elif is_afbc(row, pipe):
        report["diagnostic_reason"] = "negotiated AFBC output has no validated linear visible pixels"
    elif report.get("pixel_ok") is False:
        report["diagnostic_reason"] = pixels.get("error") or (
            f'{pixels.get("matched_frames", 0)}/{expected} visible pixel hashes match the reference')
    elif str(sink.get("status", "")).upper() in ("DIAG", "FAIL"):
        report["diagnostic_reason"] = sink.get("reason") or "visible pixels were not established"
    elif not row.get("reference_sha"):
        report.setdefault("limitations", []).append("independent visible-pixel reference unavailable")
    return None


def needs_pixel_followup(row, pipe):
    if not row.get("reference_sha") or row.get("request_video_meta") or is_afbc(row, pipe):
        return False
    sink = pipe["sink_read_probe"]
    position = pipe.get("filesink_bytes_at_eos")
    return (type(position) is int and position > 0 and sink["bytes"] == position
            and sink["mapped"] == row["expected_frames"] and sink["failed"] == 0
            and str(sink.get("status", "")).upper() not in ("DIAG", "FAIL")
            and any("video_meta" in frame and frame["video_meta"] is None
                    for frame in pipe.get("sink_read_frames", ())))


def pixel_followup_failure(row, primary, trial):
    checked = {"probe": trial}
    if problem := qualify(row, checked):
        return problem
    original, observed = primary["pipeline"], trial["pipeline"]
    for field in ("caps", "first_buffer", "filesink_bytes_at_eos", "factory"):
        if observed.get(field) != original.get(field):
            return "comparability", f"{field} differs from the main probe"
    if set(observed["loaded"]) != set(original["loaded"]):
        return "comparability", "runtime library mappings differ from the main probe"
    boot = primary["before"].get("boot")
    if not boot or any(run[point].get("boot") != boot for run in (primary, trial)
                       for point in ("before", "after")):
        return "comparability", "board boot differs from the main probe"
    _, pts_problem = check_pts(original.get("pts_ns"), observed.get("pts_ns") or [],
                               row["expected_frames"])
    if pts_problem:
        return "pts", f"{pts_problem} from the main probe"
    if reason := checked.get("diagnostic_reason"):
        return "pixels", reason
    return None


def run_pixel_followup(row, report, irqs, boot):
    case = row["id"]
    report["pixel_followup_ok"] = False
    try:
        spec = json.loads(Path(f"{case}-row.json").read_text())
        spec.update(request_video_meta=True, probe_only=True)
        with Path(f"{case}-pixels-row.json").open("x") as file:
            json.dump(spec, file, ensure_ascii=False)
            file.write("\n")
    except (OSError, ValueError) as exc:
        report.update(pixel_followup_failure_stage="input", pixel_followup_reason=str(exc))
        return irqs

    trial = launch(spec, "pixels", irqs, boot)
    report["pixel_followup"] = trial
    if trial["hold"]:
        report.update(hold_details(trial))
        return irqs
    if problem := pixel_followup_failure(spec, report["probe"], trial):
        stage, reason = problem
        report.update(pixel_followup_failure_stage=stage, pixel_followup_reason=reason)
    else:
        report["pixel_followup_ok"] = True
    return trial["after"]["irq"]


def stage_access_units(row, path):
    sizes = row["packet_sizes"]
    if (not isinstance(sizes, list) or not sizes or len(sizes) != row["expected_frames"]
            or any(type(size) is not int or size <= 0 for size in sizes)):
        raise ValueError("invalid packet_sizes for expected frame count")
    directory = Path.cwd() / f'{row["id"]}-au'
    directory.mkdir(mode=0o700)
    with path.open("rb") as source:
        for index, size in enumerate(sizes):
            data = source.read(size)
            if len(data) != size:
                raise ValueError(f"AVS packet {index} has {len(data)}/{size} bytes")
            (directory / f"{index:03d}.avs").write_bytes(data)
        if source.read(1):
            raise ValueError("AVS input has trailing bytes after the declared packets")
    return directory / "%03d.avs"


def prepare(row, registered, checked):
    if row.get("skip_reason"):
        return dict(status="SKIP", reason=row["skip_reason"])
    if not registered:
        return dict(status="SKIP", failure_stage="registry", reason="factory not registered")
    if row["side"] == "va" and row["decoder"] not in VA_FACTORIES:
        return dict(status="SKIP", failure_stage="registry",
                    reason="no CedarC VA runtime identity check for this factory")
    try:
        name = row.get("media")
        if not isinstance(name, str) or name in ("", ".", "..") or Path(name).name != name:
            raise ValueError("expected a staged media basename")
        path = Path.cwd() / name
        if path not in checked:
            checked[path] = input_hash(path)
        if checked[path] != row["sha256"]:
            raise ValueError("input SHA mismatch")
        if "packet_sizes" in row:
            path = stage_access_units(row, path)
        spec = Path(f'{row["id"]}-row.json')
        with spec.open("x") as file:
            json.dump(dict(row, input=str(path)), file, ensure_ascii=False)
            file.write("\n")
    except (OSError, ValueError) as exc:
        return dict(status="FAIL", failure_stage="input", reason=str(exc))
    return None


def hold_details(trial):
    return dict(status="HOLD", failed_run=trial["run"], failure_stage=trial["failure_stage"],
                reason=trial["hold"])


def score(row, report, trial):
    probe = report["probe"]["pipeline"]
    if problem := failure(row, trial, probe):
        stage, reason = problem
        trial.update(status="FAIL", failure_stage=stage, reason=reason)
        return
    pipe = trial["pipeline"]
    intervals = min(300, row["expected_frames"] // 2)
    if (not intervals or pipe.get("tail_intervals") != intervals
            or pipe.get("timed_buffers") != row["expected_frames"] or pipe.get("tail_ns", 0) <= 0):
        trial.update(status="FAIL", failure_stage="timing", reason="incomplete filesink tail window")
        return
    trial["tail_fps"] = intervals * 1e9 / pipe["tail_ns"]
    trial["last_fps_signal"] = pipe.get("last_signal")
    expected_bytes = probe.get("filesink_bytes_at_eos")
    read = probe["sink_read_probe"]
    timed_bytes = pipe.get("filesink_bytes_at_eos")
    if (type(expected_bytes) is int and expected_bytes > 0 and read["bytes"] == expected_bytes
            and read["mapped"] == row["expected_frames"] and read["failed"] == 0
            and (type(timed_bytes) is not int or timed_bytes != expected_bytes)):
        reason = (f'run {trial["run"]} filesink EOS BYTES is {timed_bytes}, '
                  f'expected {expected_bytes} from the main probe')
        trial["diagnostic_reason"] = reason
        report.setdefault("timing_diagnostic_reason", reason)
        report.setdefault("diagnostic_reason", reason)
        for prior in report["runs"]:
            if prior["status"] == "MEASURED":
                prior.update(status="DIAG")
    trial["status"] = "DIAG" if report.get("diagnostic_reason") else "MEASURED"


def finish(report):
    runs = report["runs"]
    if report.get("status") == "HOLD":
        return
    if failed := next((trial for trial in runs if trial["status"] == "FAIL"), None):
        report.update(status="FAIL", failed_run=failed["run"], failure_stage=failed["failure_stage"],
                      reason=failed["reason"])
    elif len(runs) != 3:
        report.update(status="NOT_RUN", reason="batch on HOLD")
    else:
        scores = [trial["tail_fps"] for trial in runs]
        report.update(status="MEASURED", median_tail_fps=statistics.median(scores),
                      min_tail_fps=min(scores))
        if report.get("diagnostic_reason"):
            report.update(status="DIAG", reason=report["diagnostic_reason"])


def run_batch(rows, registered, irqs, boot, emit):
    cases = defaultdict(list)
    for row in rows:
        cases[row["case"]].append(row)
    checked = {}
    held = False
    for case_rows in cases.values():
        eligible = defaultdict(lambda: {"omx": [], "va": []})
        for row in case_rows:
            factory = row.get("decoder")
            report = dict(id=row["id"], case=row["case"], side=row["side"], factory=factory,
                          registered=factory in registered if factory else None,
                          sha256=row.get("sha256"), runs=[])
            if held:
                emit(dict(report, status="NOT_RUN", reason="batch on HOLD"))
                continue
            if outcome := prepare(row, report["registered"], checked):
                emit(dict(report, **outcome))
                continue
            trial = launch(row, "probe", irqs, boot)
            report["probe"] = trial
            if trial["hold"]:
                emit(dict(report, **hold_details(trial)))
                held = True
                continue
            irqs = trial["after"]["irq"]
            if problem := qualify(row, report):
                stage, reason = problem
                emit(dict(report, status="FAIL", failed_run="probe", failure_stage=stage, reason=reason))
                continue
            if row.get("probe_only") is True:
                emit(dict(report, status="PROBED"))
                continue
            eligible[(row["sha256"], row["expected_frames"])][row["side"]].append((row, report))

        for sides in eligible.values():
            pairs = list(zip_longest(sides["omx"], sides["va"]))
            for omx, va in pairs:
                for number, order in enumerate(((omx, va), (va, omx), (omx, va)), start=1):
                    for item in order:
                        if held or item is None:
                            continue
                        row, report = item
                        trial = launch(row, str(number), irqs, boot)
                        if trial["hold"]:
                            trial["status"] = "HOLD"
                            report.update(hold_details(trial))
                            held = True
                        else:
                            irqs = trial["after"]["irq"]
                            score(row, report, trial)
                        report["runs"].append(trial)
            for pair in pairs:
                for item in pair:
                    if item is None:
                        continue
                    row, report = item
                    finish(report)
                    if not held and needs_pixel_followup(row, report["probe"]["pipeline"]):
                        irqs = run_pixel_followup(row, report, irqs, boot)
                        held = report["status"] == "HOLD"
                    emit(report)
    if held:
        return HOLD
    state, problems = snapshot(boot)
    if irqs != state.get("irq"):
        problems.append("IRQ drift after the last trial")
    final = dict(state=state, expected_irq=irqs, hold=problems)
    Path("board-final.json").write_text(json.dumps(final, ensure_ascii=False) + "\n")
    if problems:
        print(json.dumps(final, ensure_ascii=False), flush=True)
    return HOLD if problems else 0


def main(argv):
    if len(argv) != 2:
        raise SystemExit("usage: a733_gst_board.py BOOT 'VE0 VE2'")
    boot, counts = argv
    if not boot or not re.fullmatch(r"[0-9]+ [0-9]+", counts):
        raise SystemExit("expected boot ID and two nonnegative VE0/VE2 IRQ counts")
    irqs = dict(zip(("ve0", "ve2"), map(int, counts.split()), strict=True))
    rows = json.loads(Path("matrix.json").read_text())
    registered = registry()
    with Path("matrix-results.jsonl").open("x") as log:
        def emit(report):
            print(json.dumps(report, ensure_ascii=False), file=log, flush=True)
            print(json.dumps({k: v for k, v in report.items()
                              if k not in ("probe", "runs", "pixel_followup")},
                             ensure_ascii=False), flush=True)

        return run_batch(rows, registered, irqs, boot, emit)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
