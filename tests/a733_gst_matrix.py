#!/usr/bin/env python3
"""Plan, run, or report the A733 OMX / GStreamer VA same-source matrix."""

import argparse
from collections import Counter
from fractions import Fraction
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shlex
import socket
from statistics import median
import subprocess
import sys
import tarfile

from omx_matrix import CAPS, DEMUXERS, PARSERS


HERE = Path(__file__).resolve().parent
LOCK_DIR = Path("/tmp/opencode")
DEFAULT_MANIFEST = HERE / "omx-manifests/a733-gst.json"
FILE = re.compile(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*")
CASE = re.compile(r"[a-z0-9][a-z0-9-]*")
SHA256 = re.compile(r"[0-9a-f]{64}")
FACTORY = re.compile(r"(?:omx|va)[a-z0-9_]*dec")
VA_ERROR = re.compile(rb"\b(va(?:CreateConfig|CreateContext|BeginPicture|EndPicture|"
                      rb"CreateImage|DeriveImage)) ret = VA_STATUS_ERROR_([A-Z_0-9]+)")


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def load_manifest(path):
    manifest = json.loads(path.read_text())
    fixtures = manifest["fixtures"]
    seen = set()
    for name, spec in fixtures.items():
        if not FILE.fullmatch(name) or not SHA256.fullmatch(spec["sha256"]):
            raise ValueError(f"invalid fixture name or digest: {name}")
        if (not CAPS.fullmatch(spec["caps"]) or spec.get("parser", "") not in PARSERS | {""}
                or spec.get("demux", "") not in DEMUXERS | {""}):
            raise ValueError(f"invalid compressed stream pipeline: {name}")
        if (type(spec["frames"]) is not int or spec["frames"] <= 0
                or len(spec["size"]) != 2
                or any(type(n) is not int or n <= 0 for n in spec["size"])):
            raise ValueError(f"invalid source dimensions or frame count: {name}")
        if "reference" in spec:
            reference, checksum = spec["reference"]
            if not FILE.fullmatch(reference) or not SHA256.fullmatch(checksum):
                raise ValueError(f"invalid visible pixel reference: {name}")
    for case in manifest["cases"]:
        case_id = case["id"]
        if not CASE.fullmatch(case_id) or case_id in seen:
            raise ValueError(f"invalid or duplicate case: {case_id}")
        seen.add(case_id)
        if case.get("media") not in fixtures and not (not case.get("media") and case.get("blocked")):
            raise ValueError(f"case has no known fixture or reason: {case_id}")
        for key in ("omx", "va", "legacy"):
            if key in case and not FACTORY.fullmatch(case[key]):
                raise ValueError(f"invalid decoder in {case_id}: {case[key]}")
    return manifest


def expand(manifest, selected, pixel_only):
    cases = manifest["cases"]
    unknown = set(selected) - {case["id"] for case in cases}
    if unknown:
        raise ValueError(f"unknown cases: {', '.join(sorted(unknown))}")
    rows = []
    for case in cases:
        case_id = case["id"]
        if selected and case_id not in selected:
            continue
        media = case.get("media")
        fixture = manifest["fixtures"].get(media, {})
        for entry, suffix in (("omx", "omx"), ("va", "va"), ("legacy", "legacy-va")):
            if entry == "legacy" and entry not in case:
                continue
            if pixel_only and (entry != "omx" or "reference" not in fixture
                               or case.get("afbc") or case.get("omx_visible")):
                continue
            side = "omx" if entry == "omx" else "va"
            row = dict(id=f"{case_id}-{suffix}", case=case_id, side=side, decoder=case.get(entry))
            blocked = case.get("blocked") or case.get(f"{entry}_blocked")
            if not row["decoder"] or blocked:
                row["skip_reason"] = blocked or "未指定硬解元素"
            if fixture:
                row.update(media=media, sha256=fixture["sha256"], expected_frames=fixture["frames"],
                           caps=fixture["caps"], parser=fixture.get("parser", ""))
                if fixture.get("demux"):
                    row.update(demux=fixture["demux"], demux_pad="video_0")
                if side == "omx":
                    if case.get("afbc"):
                        row["afbc"] = True
                    if case.get("omx_visible"):
                        row["expected_visible"] = case["omx_visible"]
                elif fixture["caps"] == "video/x-vp9":
                    row.update(parser_chain=["ivfparse", "vp9parse"],
                               caps="video/x-vp9,alignment=(string)frame")
                    if entry == "va":
                        row["probe_debug"] = "va*:4,vp9parse:5"
                if case.get("native_layout") and entry in ("omx", "va"):
                    row["request_video_meta"] = True
                    if entry == "va":
                        row["require_va_memory"] = True
                if pixel_only:
                    row.update(probe_only=True, request_video_meta=True)
            rows.append(row)
    if not rows:
        raise ValueError("no selected paths")
    return rows


def probe_source(path, fixture):
    fields = ("stream=codec_name,profile,level,pix_fmt,width,height,time_base,start_pts,duration_ts,"
              "avg_frame_rate,r_frame_rate:packet=pts,dts,duration,size,pos")
    demux = ["-f", "cavsvideo"] if "packet_rate" in fixture else []
    output = subprocess.check_output([
        "ffprobe", *demux, "-v", "error", "-fflags", "+nofillin", "-select_streams", "v:0",
        "-show_streams", "-show_packets", "-show_entries", fields, "-of", "json", str(path),
    ])
    data = json.loads(output)
    stream, = data["streams"]
    packets = data["packets"]
    if not packets or [stream["width"], stream["height"]] != fixture["size"]:
        raise ValueError("source geometry or packets differ from the manifest")
    # AVI may advertise an empty slot. The manifest's expected_frames remains
    # independent of the number of packets reported by the demuxer.
    if len(packets) < fixture["frames"]:
        raise ValueError("source has fewer packets than the expected output frames")
    time_base = Fraction(stream["time_base"])
    pts = sorted(p["pts"] for p in packets if "pts" in p)
    start = stream.get("start_pts", pts[0] if pts else 0)
    pts_ns = ([int((p - start) * time_base * 10**9) for p in pts]
              if len(pts) == len(packets) else None)
    duration = stream.get("duration_ts", 0) * time_base
    clocks = []
    sizes = []
    if "packet_rate" in fixture:
        # Read the original AVS packets using their file offsets. Their cadence
        # is used for bitrate accounting only, and PTS stays absent.
        rate = fixture["packet_rate"]
        offset = 0
        if Fraction(stream["r_frame_rate"]) != rate:
            raise ValueError("AVS frame rate differs from the manifest")
        for p in packets:
            size = int(p["size"])
            if int(p["pos"]) != offset or size <= 0 or "pts" in p or "dts" in p:
                raise ValueError("AVS packet range or timestamp differs from the manifest")
            sizes.append(size)
            offset += size
        if offset != path.stat().st_size or len(sizes) != fixture["frames"]:
            raise ValueError("AVS packet ranges do not cover the source")
        duration = Fraction(len(sizes), rate)
        clocks = [(Fraction(index, rate), Fraction(1, rate), size)
                  for index, size in enumerate(sizes)]
    else:
        for p in packets:
            time = p.get("dts", p.get("pts"))
            if time is not None:
                clocks.append((time * time_base, p.get("duration", 0) * time_base, int(p["size"])))
        clocks.sort()
        if not duration and clocks:
            duration = max(time + span for time, span, _ in clocks) - clocks[0][0]
    bitrate = None
    if duration > 0 and len(clocks) == len(packets):
        total = limit = peak = 0
        for time, _, size in clocks:
            while limit < len(clocks) and clocks[limit][0] < time + 1:
                total += clocks[limit][2]
                limit += 1
            peak = max(peak, total)
            total -= size
        bitrate = dict(mean_mbps=float(sum(int(p["size"]) for p in packets) * 8 / duration / 10**6),
                       peak_1s_mbps=peak * 8 / 10**6)
    source = dict(stream=stream, packet_count=len(packets), duration_s=float(duration),
                  pts_ns=pts_ns, payload_bitrate=bitrate)
    if sizes:
        source["clock_basis"] = f"AVS picture cadence {fixture['packet_rate']}/1"
    return source, sizes


def prepare(rows, fixtures, directory):
    files, sources, blocked = {}, {}, {}
    for row in rows:
        name = row.get("media")
        if row.get("skip_reason"):
            continue
        path = directory / name
        spec = fixtures[name]
        if name not in sources and name not in blocked:
            try:
                if not path.is_file() or digest(path) != spec["sha256"]:
                    raise ValueError("样片缺失或 SHA-256 不符")
                sources[name] = probe_source(path, spec)
                files[name] = path
            except (OSError, ValueError, subprocess.CalledProcessError) as exc:
                blocked[name] = f"{name}：{exc}"
        if name in blocked:
            row["skip_reason"] = blocked[name]
            continue
        source, sizes = sources[name]
        row["source"] = source
        if sizes:
            row["packet_sizes"] = sizes
        if "reference" in spec and row.get("expected_visible") is None:
            reference, checksum = spec["reference"]
            path = directory / reference
            if path.is_file() and digest(path) == checksum:
                files[reference] = path
                row["reference_sha"] = reference
            elif row.get("probe_only"):
                row["skip_reason"] = f"独立像素参考缺失或 SHA-256 不符：{reference}"
    return files


def result_index(path):
    with tarfile.open(path) as report:
        members = {m.name.removeprefix("./"): m for m in report.getmembers() if m.isfile()}

        def load(name):
            with report.extractfile(members[name]) as file:
                return file.read()

        results = [json.loads(line) for line in load("matrix-results.jsonl").splitlines()]
        manifest = json.loads(load("matrix.json"))
        rows = {row["id"]: row for row in results}
        config = {row["id"]: row for row in manifest}
        if len(results) != len(rows) or len(manifest) != len(config) or rows.keys() != config.keys():
            raise ValueError("board results do not match the staged matrix")
        runtime = load("runtime.log")
        errors = {}
        traces = {trace: key for key, row in rows.items() if row["status"] in ("FAIL", "DIAG")
                  for trace in row.get("probe", {}).get("trace_files", ())}
        # Read in archive order to avoid repeatedly decompressing the saved report.
        for name, member in members.items():
            if name not in traces:
                continue
            counts = errors.setdefault(traces[name], Counter())
            with report.extractfile(member) as file:
                for line in file:
                    match = VA_ERROR.search(line)
                    if match:
                        counts[tuple(word.decode("ascii") for word in match.groups())] += 1
        references = {name: load(name) for name in {r.get("reference_sha") for r in manifest}
                      if name in members}
        return rows, config, runtime, errors, references


def format_input(row):
    source = row.get("source", {})
    frames = row.get("expected_frames")
    if not frames:
        return "—"
    duration, rate = source.get("duration_s"), source.get("payload_bitrate")
    text = f"{frames} 帧"
    if duration:
        text += f" · {duration:g} s"
    if rate:
        text += f"<br>{rate['mean_mbps']:.3f}／{rate['peak_1s_mbps']:.3f} Mbps"
    return text


def md(text):
    return str(text).replace("|", r"\|").replace("\n", " ")


def fps_list(values):
    return "／".join("—" if value is None else f"{value:.3f}" for value in values)


def failure_summary(row, probe, errors):
    reason = str(row.get("reason") or "")
    if row.get("failed_run") not in (None, "probe"):
        detail = reason.split("\n", 1)[0] or row.get("failure_stage", "失败")
        return f"第 {row['failed_run']} 轮计时失败 · {md(detail)}"
    if errors:
        return "<br>".join(f"`{api}` `{error}` ×{count}"
                           for (api, error), count in errors.items())
    link = re.search(r"streaming stopped, reason ([a-z-]+)", reason)
    if link and link[1] in ("not-negotiated", "not-linked"):
        return {"not-negotiated": "caps 协商失败", "not-linked": "输入管线未连通"}[link[1]]
    if row.get("failure_stage") in ("sink-read-probe", "fpsdisplaysink-count"):
        return "完整帧数校验失败"
    if probe.get("eos") and probe.get("rendered") == 0:
        return "自然 EOS，无输出"
    return md(reason.split("\n", 1)[0] or row.get("failure_stage", "失败"))


def format_side(row, config, extra, errors=()):
    if not row:
        return "—"
    factory = row.get("factory") or config.get("decoder")
    parts = [f"`{factory}`"] if factory else []
    status = row["status"]
    if status in ("SKIP", "NOT_RUN", "HOLD"):
        reason = row.get("reason", status)
        if status == "SKIP":
            if row.get("registered") is False:
                parts.append("未注册")
            if reason != "factory not registered":
                parts.append(md(reason))
        else:
            parts.append(f"{status} · {md(reason)}")
        return "<br>".join(parts)
    probe = row.get("probe", {}).get("pipeline", {})
    expected = config.get("expected_frames")
    output = []
    if isinstance(probe.get("rendered"), int):
        prefix = "sink 计数 " if row.get("failure_stage") == "vaEndPicture" else ""
        output.append(f"{prefix}{probe['rendered']}/{expected} 帧")
    if row.get("visible"):
        output.append("×".join(map(str, row["visible"])))
    caps = probe.get("caps") or ""
    if re.search(r"\bafbc=\(int\)1\b", caps):
        output.append("10-bit AFBC" if "10bit=(int)1" in caps else "AFBC")
    elif probe.get("format"):
        output.append(probe["format"])
    if probe.get("eos") and probe.get("rendered"):
        output.append("EOS")
    if output:
        parts.append(" · ".join(output))
    if status == "FAIL":
        submitted = row.get("probe", {}).get("va_end_status")
        if row.get("failure_stage") == "vaEndPicture" and submitted:
            parts.append(f"`vaEndPicture` 成功 {submitted.get('SUCCESS', 0)}/{sum(submitted.values())}")
        parts.append(failure_summary(row, probe, errors))
        return "<br>".join(parts)
    read = probe.get("sink_read_probe") or {}
    byte_count = probe.get("filesink_bytes_at_eos")
    evidence = []
    if byte_count is not None:
        evidence.append(f"写入 {byte_count:,} B")
    if "mapped" in read:
        evidence.append(f"READ {read['mapped']}/{expected}")
    if row.get("pts_match") is True:
        evidence.append("PTS 一致")
    elif expected:
        evidence.append("源 PTS 不全")
    if evidence:
        parts.append(" · ".join(evidence))
    readback = extra or probe
    hashes = readback.get("pixel_probe") or {}
    if hashes.get("ok"):
        source_format = config.get("source", {}).get("stream", {}).get("pix_fmt", "")
        high8 = "10bit=(int)1" in caps or (source_format == "yuv420p10le" and probe.get("format") == "NV12")
        qualifier = "高 8 位像素" if high8 else "可见像素"
        parts.append(f"{qualifier} {hashes['matched_frames']}/{expected}")
    elif hashes.get("hashed_frames"):
        parts.append(f"像素匹配 {hashes['matched_frames']}/{expected}")
    elif byte_count != 0:
        parts.append("可见像素未核验")
    runs = row.get("runs", ())
    values = [run.get("tail_fps") for run in runs]
    if values and None not in values:
        intervals = runs[0]["pipeline"]["tail_intervals"]
        label = "尾速诊断" if status == "DIAG" else "尾速"
        parts.append(f"{label}（末 {intervals} 个间隔）{fps_list(values)} fps"
                     f"（中位／最慢 **{median(values):.3f}／{min(values):.3f}**）")
        return "<br>".join(parts)
    # Old reports have no buffer timestamps. Keep their original units explicit.
    values = [run.get("wall_fps", run.get("diagnostic_wall_fps")) for run in runs]
    if values and None not in values:
        timed = [run["pipeline"].get("filesink_bytes_at_eos") for run in row["runs"]]
        if byte_count == 0 or 0 in timed:
            kind = "零字节计数诊断"
        elif status == "DIAG" and (row.get("timing_diagnostic_reason") or not hashes.get("ok")):
            kind = "表面吞吐诊断" if read.get("mapped") == expected and byte_count else "计数诊断"
        else:
            kind = "历史全程诊断"
        parts.append(f"{kind} {fps_list(values)} fps（中位／最慢 **{median(values):.3f}／{min(values):.3f}**）")
        samples = [run.get("last_fps_signal") for run in row["runs"]]
        marks = [f"{s['avgfps']:.3f} @{s['rendered']}" if s else "—" for s in samples]
        parts.append("末次 `avgfps @帧数` " + ("／".join(marks) if any(samples) else "—"))
    return "<br>".join(parts)


def matching_pixel_trial(main, extra):
    before = main.get("pipeline", {})
    after = extra.get("pipeline", {})
    boot = main.get("before", {}).get("boot")
    return (boot and boot == extra.get("before", {}).get("boot")
            and after.get("eos") and after.get("null_ok") and (after.get("filesink_bytes_at_eos") or 0) > 0
            and all(before.get(field) == after.get(field) for field in
                    ("caps", "first_buffer", "filesink_bytes_at_eos", "factory", "loaded"))
            and (after.get("pixel_probe") or {}).get("ok"))


def render(manifest, report_path, pixel_path=None):
    rows, config, runtime, errors, references = result_index(report_path)
    extras = {key: result["pixel_followup"]["pipeline"] for key, result in rows.items()
              if result.get("pixel_followup_ok")}
    if pixel_path:
        probes, probe_config, probe_runtime, _, probe_references = result_index(pixel_path)
        if probe_runtime != runtime:
            raise ValueError("pixel report used a different runtime")
        for key, result in probes.items():
            if key not in rows:
                continue
            original = rows[key].get("probe", {})
            pixel = result.get("probe", {})
            reference = references.get(config[key].get("reference_sha"))
            if (config[key].get("sha256") == probe_config[key].get("sha256")
                    and reference and reference == probe_references.get(probe_config[key].get("reference_sha"))
                    and matching_pixel_trial(original, pixel)):
                extras[key] = pixel["pipeline"]
    lines = [
        "| 工况 | 官方目标 | 片源与净荷均值／1 秒峰值 | 原装 OMX | GStreamer VA-API |",
        "|---|---|---|---|---|",
    ]
    for case in manifest["cases"]:
        ids = [f"{case['id']}-{suffix}" for suffix in ("omx", "va", "legacy-va")]
        if not any(key in rows for key in ids):
            continue
        source = config.get(ids[0]) or config.get(ids[1]) or config[ids[2]]
        omx = format_side(rows.get(ids[0]), config.get(ids[0], {}), extras.get(ids[0]))
        if not case.get("va") and case.get("va_blocked"):
            va = md(case["va_blocked"])
        else:
            va = format_side(rows.get(ids[1]), config.get(ids[1], {}), extras.get(ids[1]), errors.get(ids[1]))
        if ids[2] in rows:
            va += "<br><br>" + format_side(rows[ids[2]], config[ids[2]], extras.get(ids[2]), errors.get(ids[2]))
        lines.append(f"| {md(case['name'])} | {md(case.get('target', '对照'))} | {format_input(source)} | {omx} | {va} |")
    return "\n".join(lines) + "\n"


def board_command(args):
    options = ["-T", "-oBatchMode=yes", "-oStrictHostKeyChecking=yes",
               "-oConnectTimeout=10", "-oServerAliveInterval=15", "-oServerAliveCountMax=4"]
    if args.ssh_config:
        options += ["-F", str(args.ssh_config.expanduser().resolve(strict=True))]
    if args.host_key_alias:
        options += ["-oHostKeyAlias=" + args.host_key_alias]
    # Resolve aliases locally, then pin SSH and flock to the same IPv4 host.
    config = subprocess.check_output(["ssh", "-G", *options, args.board], text=True)
    hostname = next(line.split()[1] for line in config.splitlines() if line.startswith("hostname "))
    address = socket.gethostbyname(hostname)
    lock = LOCK_DIR / f"remote-{address}"
    command = shlex.join(["/bin/bash", "-c", (HERE / "a733_gst_remote.sh").read_text()])
    return ["flock", "-x", str(lock), "ssh", "-oHostName=" + address,
            *options, args.board, command]


def upload_and_run(args, files, report, log):
    command = board_command(args)
    LOCK_DIR.mkdir(parents=True, exist_ok=True)
    with (report.open("xb") as output, log.open("xb") as diagnostics,
          subprocess.Popen(command, stdin=subprocess.PIPE,
                           stdout=subprocess.PIPE, stderr=diagnostics) as child):
        try:
            if child.stdout.peek(1)[:1] == b"R":
                if child.stdout.readline() != b"READY\n":
                    raise ValueError("unexpected board staging handshake")
                with tarfile.open(fileobj=child.stdin, mode="w|", dereference=True) as upload:
                    for name, path in files.items():
                        if isinstance(path, Path):
                            upload.add(path, arcname=name, recursive=False)
                        else:
                            item = tarfile.TarInfo(name)
                            item.mode = 0o600
                            item.size = len(path)
                            upload.addfile(item, io.BytesIO(path))
        finally:
            try:
                child.stdin.close()
            except BrokenPipeError:
                pass
            while data := child.stdout.read(1024 * 1024):
                output.write(data)
        return child.wait()


def run(args, manifest, rows):
    os.umask(0o077)
    package = None
    if args.deb:
        package = args.deb.expanduser().resolve(strict=True)
        fields = "${Package}\\t${Architecture}\\t${Version}\\n"
        version = subprocess.check_output(["dpkg-deb", "-W", f"--showformat={fields}", str(package)])
        if not version.startswith(b"libva-cedarc\tarm64\t") or not version.strip().split(b"\t")[-1]:
            raise ValueError("expected a libva-cedarc arm64 Debian package")
    out = args.log_dir.expanduser().resolve()
    out.mkdir(parents=True)
    files = prepare(rows, manifest["fixtures"], args.media_dir.expanduser().resolve())
    for filename in ("a733_gst_pipeline.py", "a733_gst_board.py", "omx_matrix.py"):
        files[filename] = HERE / filename
    if args.runtime_sha256:
        files["expected-runtime.sha256"] = args.runtime_sha256
    if package is not None:
        files["driver.deb"] = package
        metadata = out / "driver-package.expected"
        metadata.write_bytes(version)
        files[metadata.name] = metadata
    matrix = out / "matrix.json"
    matrix.write_text(json.dumps(rows, indent=2, ensure_ascii=False) + "\n")
    files[matrix.name] = matrix
    files["payload.sha256"] = "".join(f"{digest(path)}  {name}\n" for name, path in files.items()).encode()
    report, log = out / "report.tar.gz", out / "board.log"
    print(out, flush=True)
    status = upload_and_run(args, files, report, log)
    (out / "ssh.rc").write_text(f"{status}\n")
    try:
        table = render(manifest, report)
    except (OSError, KeyError, tarfile.TarError, ValueError):
        if status == 0:
            raise
    else:
        (out / "comparison.md").write_text(table)
        print(out / "comparison.md")
    return status


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    cli.add_argument("--media-dir", type=Path, default=HERE.parent / "samples/a733")
    cli.add_argument("--case", action="append", default=[], metavar="ID")
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument("--plan-only", action="store_true", help="list cases without SSH")
    mode.add_argument("--check-fixtures", action="store_true", help="verify local input SHA and metadata")
    mode.add_argument("--run", action="store_true")
    mode.add_argument("--report", type=Path, help="render a saved report.tar.gz")
    cli.add_argument("--pixels-report", type=Path, help="merge a saved compatible pixel probe in --report")
    cli.add_argument("--pixel-probes", action="store_true", help="run separate OMX layout/hash probes")
    cli.add_argument("--board", help="authenticated SSH destination")
    cli.add_argument("--ssh-config", type=Path, help="explicit SSH configuration file")
    cli.add_argument("--host-key-alias", help="known_hosts name for the board")
    cli.add_argument("--log-dir", type=Path, help="new output directory")
    cli.add_argument("--runtime-sha256", type=Path, help="optional qualified board file checksums")
    cli.add_argument("--deb", type=Path, help="stage a complete libva-cedarc arm64 package for this run")
    cli.add_argument("--va-memory", choices=("required", "allowed"), default="required",
                     help="VA sink memory path for native_layout cases: 'required' keeps the "
                          "one-native-VAMemory contract (default); 'allowed' drops it so GstVA "
                          "may negotiate another memory type. Different consumption path: "
                          "record separately from the default matrix.")
    cli.add_argument("--va-sink-caps",
                     help="optional explicit caps for a capsfilter on the GstVA decoder output, "
                          "e.g. 'video/x-raw(memory:DMABuf),format=DMA_DRM,drm-format=NV12'")
    args = cli.parse_args()
    if args.deb and not args.run:
        cli.error("--deb requires --run")
    manifest = load_manifest(args.manifest)
    if args.report:
        print(render(manifest, args.report, args.pixels_report), end="")
        return 0
    rows = expand(manifest, args.case, args.pixel_probes)
    if args.va_memory == "allowed" or args.va_sink_caps:
        for row in rows:
            if row.get("side") != "va" or str(row.get("decoder", "")).startswith("vaapi"):
                continue
            if args.va_memory == "allowed":
                row.pop("require_va_memory", None)
            if args.va_sink_caps:
                row["sink_caps"] = args.va_sink_caps
    if not args.run:
        if args.check_fixtures:
            files = prepare(rows, manifest["fixtures"], args.media_dir.expanduser().resolve())
        for row in rows:
            print(row["id"], row.get("decoder") or "—", row.get("media") or "—", row.get("sha256", ""),
                  row.get("skip_reason", ""), sep="\t")
        if args.check_fixtures:
            fixtures = manifest["fixtures"]
            media = {row["media"] for row in rows if "media" in row}
            references = {fixtures[name]["reference"][0] for name in media if "reference" in fixtures[name]}
            if missing := (media | references) - files.keys():
                print(f"缺失或不匹配的样片或参考：{', '.join(sorted(missing))}", file=sys.stderr)
                return 1
        return 0
    if not args.board or not args.log_dir or args.board.startswith("-"):
        cli.error("--run requires --board and --log-dir")
    return run(args, manifest, rows)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError, tarfile.TarError) as exc:
        sys.exit(str(exc))
