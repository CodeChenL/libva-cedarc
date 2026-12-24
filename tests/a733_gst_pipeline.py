"""Run one explicit OMX or VA decoder through fpsdisplaysink and filesink.

The controller supplies a local input path (a %03d.avs pattern for staged
packets) and owns the wall-clock deadline. Only a probe run reads buffers.
"""

import argparse
from contextlib import ExitStack
import ctypes as C
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import time


DISCARD = "/dev/null"
FPS_INTERVAL_MS = 500
VENDOR_LIBRARY = re.compile(
    r"lib(?:gstomx(?:-allwinner)?|Omx[\w-]*|aw[\w-]+|cedar[cv]?[\w-]*|"
    r"vdecoder|vdecVcs|videoengine|MemAdapter|VE|fbm|sbm|cdc_base)\.so(?:\.[0-9]+)*"
)
VA_LIBRARY = re.compile(
    r"(?:libgstva(?:api)?|libva(?:-drm|-x11|-wayland)?|"
    r"libcedarc_va_fbm[\w-]*|[\w-]+_drv_video)\.so(?:\.[0-9]+)*"
)


def library_name(path):
    return Path(path.removesuffix(" (deleted)")).name


def snapshot_libraries(result):
    paths = set()
    for line in Path("/proc/self/maps").read_text(errors="surrogateescape").splitlines():
        fields = line.split(maxsplit=5)
        if len(fields) == 6 and fields[5].startswith("/"):
            path = fields[5]
            name = library_name(path)
            if VENDOR_LIBRARY.fullmatch(name) or VA_LIBRARY.fullmatch(name):
                paths.add(path)
    result["loaded"] = sorted(paths)
    result["vendor_libraries"] = [p for p in result["loaded"]
                                  if VENDOR_LIBRARY.fullmatch(library_name(p))]
    result["va_driver_libraries"] = [p for p in result["loaded"]
                                     if "_drv_video.so" in library_name(p)]
    result["fbm_anchor_libraries"] = [p for p in result["loaded"]
                                      if library_name(p).startswith("libcedarc_va_fbm")]


def pipeline_string(row):
    def name(field):
        value = row[field]
        if not isinstance(value, str) or not re.fullmatch(r"[\w-]+", value, re.ASCII):
            raise ValueError(f"invalid GStreamer name in {field}")
        return value

    if "packet_sizes" in row:
        sizes = row["packet_sizes"]
        if (not isinstance(sizes, list) or not sizes or len(sizes) != row["expected_frames"]
                or any(type(size) is not int or size <= 0 for size in sizes)):
            raise ValueError("invalid packet_sizes for expected frame count")
        if Path(row["input"]).name != "%03d.avs":
            raise ValueError("packet_sizes requires an input path ending in %03d.avs")
        chain = [f"multifilesrc name=source start-index=0 stop-index={len(sizes) - 1}"]
    else:
        chain = ["filesrc name=source"]
    if row.get("demux"):
        demux = f"{name('demux')} name=demux"
        if row.get("demux_pad"):
            demux += f" demux.{name('demux_pad')}"
        chain.append(demux)
    if "parser_chain" in row:
        if row["parser_chain"] != ["ivfparse", "vp9parse"]:
            raise ValueError("unsupported parser_chain")
        chain.extend(row["parser_chain"])
    elif row["parser"]:
        chain.append(name("parser"))
    chain.extend(("capsfilter name=compressed", f"{name('decoder')} name=decoder"))
    if row.get("sink_caps"):
        chain.append("capsfilter name=sinkcaps")
    chain.append("fpsdisplaysink name=measure text-overlay=false sync=false "
                 f"signal-fps-measurements=true fps-update-interval={FPS_INTERVAL_MS}")
    return " ! ".join(chain)


class CropMeta(C.Structure):
    # PyGI exposes the base GstMeta. Read the public GstVideoCropMeta fields.
    _fields_ = [
        ("flags", C.c_uint), ("info", C.c_void_p), ("x", C.c_uint), ("y", C.c_uint),
        ("width", C.c_uint), ("height", C.c_uint),
    ]


def read_crop(buffer, video):
    meta = buffer.get_meta(video.video_crop_meta_api_get_type())
    if meta is None:
        return None
    crop = CropMeta.from_address(hash(meta))
    if crop.info != hash(meta.info):
        raise ValueError("GstMeta pointer identity mismatch")
    return crop.x, crop.y, crop.width, crop.height


def check_crop_abi(gst, video):
    buffer = gst.Buffer.new()
    meta = buffer.add_meta(video.video_crop_meta_get_info(), None)
    if meta is None:
        raise ValueError("could not attach test GstVideoCropMeta")
    crop = CropMeta.from_address(hash(meta))
    crop.x, crop.y, crop.width, crop.height = (3, 5, 127, 55)
    if read_crop(buffer, video) != (3, 5, 127, 55):
        raise ValueError("GstVideoCropMeta ABI round trip failed")


def describe_memory(buffer, allocators):
    memories = []
    for index in range(buffer.n_memory()):
        memory = buffer.peek_memory(index)
        size, offset, maxsize = memory.get_sizes()
        dmabuf = allocators.is_dmabuf_memory(memory)
        object_size = os.fstat(allocators.dmabuf_memory_get_fd(memory)).st_size if dmabuf else None
        allocator = memory.allocator
        memories.append(dict(dmabuf=dmabuf, size=size, offset=offset, maxsize=maxsize,
                             object_size=object_size,
                             allocator_mem_type=allocator.mem_type if allocator is not None else None))
    return dict(n_memory=len(memories), buffer_bytes=buffer.get_size(), memories=memories)


def describe_layout(pad, buffer, frame, video):
    caps = pad.get_current_caps()
    frame["caps"] = caps.to_string() if caps is not None else None
    meta = video.buffer_get_video_meta(buffer)
    layout = None
    if meta is not None:
        layout = dict(format=video.VideoFormat.to_string(meta.format),
                      size=(meta.width, meta.height), flags=int(meta.flags), n_planes=meta.n_planes,
                      offsets=list(meta.offset[:meta.n_planes]), strides=list(meta.stride[:meta.n_planes]))
    frame["video_meta"] = layout
    if caps is None or not caps.is_fixed():
        raise ValueError("no fixed filesink caps")
    features = caps.get_features(0)
    frame["caps_features"] = features.to_string()
    spec = caps.get_structure(0)
    fmt = spec.get_string("format")
    width, height = spec.get_value("width"), spec.get_value("height")
    afbc, ten_bit = spec.get_value("afbc"), spec.get_value("10bit")
    drm_format = spec.get_string("drm-format")
    frame.update(caps_format=fmt, caps_size=(width, height), afbc=afbc,
                 ten_bit=ten_bit, drm_format=drm_format)
    if afbc == 1:
        frame["layout"] = "afbc"
        raise ValueError("AFBC pixels are unknown")
    if fmt == "DMA_DRM" and drm_format in ("NV12", "YV12") and features.contains("memory:DMABuf"):
        fmt = drm_format  # A bare fourcc declares DRM_FORMAT_MOD_LINEAR.
    elif fmt == "DMA_DRM" or spec.has_field("drm-format"):
        raise ValueError("unknown or non-linear DRM layout")
    if spec.has_field("modifier") or afbc not in (None, 0):
        raise ValueError("unknown layout modifier")
    if layout is None:
        raise ValueError("missing GstVideoMeta; actual pitch and plane offsets are unknown")
    planes = 2 if fmt == "NV12" else 3
    if (spec.get_name() != "video/x-raw" or fmt not in ("NV12", "YV12")
            or spec.get_string("interlace-mode") not in (None, "progressive")
            or layout["format"] != fmt or layout["flags"] or layout["n_planes"] != planes):
        raise ValueError("GstVideoMeta does not declare supported linear NV12 or YV12")
    if ten_bit == 1:
        # Only the verified stock UHD split-10 layout is understood. The
        # actual high-eight-bit plane offsets and pitches still come from meta.
        y_size = 3840 * 2176
        memories = frame["memories"]
        if (fmt != "YV12" or not features.contains("memory:DMABuf")
                or (width, height) != (3840, 2176) or layout["size"] != (width, height)
                or frame["crop"] is None or frame["crop"][2:] != (3840, 2160)
                or layout["offsets"] != [0, y_size, y_size * 5 // 4]
                or layout["strides"] != [3840, 1920, 1920] or len(memories) != 1
                or not memories[0]["dmabuf"] or memories[0]["offset"] != 0
                or not (frame["buffer_bytes"] == memories[0]["size"] == memories[0]["maxsize"]
                        == memories[0]["object_size"] == y_size * 15 // 8)):
            raise ValueError("10bit caps do not match the verified stock split-10 layout")
        frame["layout"] = "split10-yv12-high8"
    elif ten_bit in (None, 0):
        frame["layout"] = "linear-" + fmt.lower()
    else:
        raise ValueError("unknown 10bit caps field")
    return fmt


def visible_hash(frame, fmt, views, expected_size):
    layout = frame["video_meta"]
    crop = frame["crop"]
    if crop is None:
        if frame["caps_size"] != layout["size"]:
            raise ValueError("caps and GstVideoMeta disagree on size without GstVideoCropMeta")
        x, y = 0, 0
        width, height = frame["caps_size"]
    else:
        x, y, width, height = crop
    frame.update(visible_size=(width, height),
                 visible_source="GstVideoCropMeta" if crop is not None else "caps")
    if expected_size is not None and (width, height) != expected_size:
        raise ValueError(f"visible size {(width, height)} differs from source {expected_size}")
    if (min(width, height) <= 0 or min(x, y) < 0 or any(v % 2 for v in (x, y, width, height))
            or x + width > min(layout["size"][0], frame["caps_size"][0])
            or y + height > min(layout["size"][1], frame["caps_size"][1])):
        raise ValueError("visible rectangle is outside the declared 4:2:0 layout")

    def view_for_span(start, end):
        base = 0
        for memory, data in zip(frame["memories"], views, strict=True):
            if base <= start < end <= base + len(data):
                physical_end = memory["offset"] + end - base
                if (physical_end > memory["maxsize"] or
                        (memory["dmabuf"] and physical_end > (memory["object_size"] or 0))):
                    raise ValueError("plane span exceeds object bounds")
                return data, start - base
            base += len(data)
        raise ValueError("plane span is not within one mapped GstMemory")

    shapes = [(x, y, width, height)]
    if fmt == "NV12":
        shapes.append((x, y // 2, width, height // 2))
    else:
        shapes.extend([(x // 2, y // 2, width // 2, height // 2)] * 2)
    planes, spans = [], []
    for offset, stride, shape in zip(layout["offsets"], layout["strides"], shapes, strict=True):
        left, top, columns, rows = shape
        if offset < 0 or stride < left + columns:
            raise ValueError("invalid plane offset or pitch")
        start = offset + top * stride + left
        end = start + (rows - 1) * stride + columns
        if any(start < prev_end and prev_start < end for prev_start, prev_end in spans):
            raise ValueError("visible plane ranges overlap")
        spans.append((start, end))
        data, begin = view_for_span(start, end)
        planes.append((data, begin, stride, columns, rows))

    digest = hashlib.sha256()

    def hash_plane(plane):
        data, begin, stride, columns, rows = plane
        for start in range(begin, begin + rows * stride, stride):
            digest.update(data[start:start + columns])

    hash_plane(planes[0])
    if fmt == "NV12":
        hash_plane(planes[1])
    else:
        v, v_begin, v_stride, columns, rows = planes[1]
        u, u_begin, u_stride, _, _ = planes[2]
        uv = bytearray(width)
        for row in range(rows):
            start = u_begin + row * u_stride
            uv[::2] = u[start:start + columns]
            start = v_begin + row * v_stride
            uv[1::2] = v[start:start + columns]
            digest.update(uv)
    return digest.hexdigest()


def map_frame(gst, buffer, frame, pixel, expected_size, fmt):
    def unmap(memory, info, index):
        if memory.unmap(info) is False:
            raise ValueError(f"GstMemory {index} unmap failed")

    if not buffer.n_memory() or buffer.get_size() <= 0:
        raise ValueError("empty GstBuffer")
    # GstBuffer.map can merge blocks. Map the exact GstMemory seen by filesink.
    with ExitStack() as maps:
        views = []
        for index in range(buffer.n_memory()):
            memory = buffer.peek_memory(index)
            mapped, info = memory.map(gst.MapFlags.READ)
            if not mapped:
                raise ValueError(f"GstMemory {index} map(READ) failed")
            maps.callback(unmap, memory, info, index)
            data = maps.enter_context(memoryview(info.data))
            if len(data) != memory.get_sizes()[0] or not data:
                raise ValueError(f"GstMemory {index} returned an empty or short READ map")
            frame["mapped_bytes"] += len(data)
            views.append(data)
        if frame["mapped_bytes"] != buffer.get_size():
            raise ValueError("READ map bytes differ from GstBuffer size")
        if pixel is not None and "error" not in pixel:
            try:
                return visible_hash(frame, fmt, views, expected_size)
            except (IndexError, TypeError, ValueError) as exc:
                pixel["error"] = str(exc)
    return None


def add_read_probe(gst, sink_pad, result, errors, references, expected_size):
    from gi.repository import GstAllocators, GstVideo

    check_crop_abi(gst, GstVideo)
    summary = result["sink_read_probe"]
    frames = result["sink_read_frames"]
    pixels = result.get("pixel_probe")
    bad_flags = gst.BufferFlags.CORRUPTED | gst.BufferFlags.GAP | gst.BufferFlags.DECODE_ONLY
    segment = None

    def observe(pad, info):
        nonlocal segment
        if info.type & gst.PadProbeType.EVENT_DOWNSTREAM:
            try:
                event = info.get_event()
                if event.type == gst.EventType.SEGMENT:
                    segment = event.parse_segment().copy()
            except Exception as exc:
                errors.append(f"filesink probe reading segment: {exc}")
            return gst.PadProbeReturn.OK

        index = len(frames)
        frame = dict(index=index, map_ok=False, mapped_bytes=0, layout="unknown")
        frames.append(frame)
        summary["frames"] += 1
        result["probe_buffers"] += 1
        pixel = None
        if pixels is not None:
            pixel = dict(index=index, map_ok=False, sha256=None, ref_match=None)
            pixels["frames"].append(pixel)
        try:
            buffer = info.get_buffer()
            pts = buffer.pts
            stream_pts = gst.CLOCK_TIME_NONE
            if (pts != gst.CLOCK_TIME_NONE and segment is not None
                    and segment.format == gst.Format.TIME):
                stream_pts = segment.to_stream_time(gst.Format.TIME, pts)
            result["raw_pts_ns"].append(None if pts == gst.CLOCK_TIME_NONE else pts)
            result["pts_ns"].append(None if stream_pts == gst.CLOCK_TIME_NONE else stream_pts)
            frame["crop"] = read_crop(buffer, GstVideo)
            result["crop_rects"].append(frame["crop"])
            memory = describe_memory(buffer, GstAllocators)
            frame.update(memory)
            if index == 0:
                result["first_buffer"] = memory
            frame["bad_flags"] = int(buffer.get_flags() & bad_flags)
        except Exception as exc:
            errors.append(f"filesink probe at buffer {index}: {exc or type(exc).__name__}")
            summary["failed"] += 1
            frame["error"] = str(exc) or type(exc).__name__
            if pixel is not None:
                pixel["error"] = frame["error"]
            return gst.PadProbeReturn.OK

        fmt = None
        try:
            fmt = describe_layout(pad, buffer, frame, GstVideo)
        except Exception as exc:
            frame["layout_limit"] = str(exc) or type(exc).__name__
        if pixel is not None:
            if frame["bad_flags"]:
                pixel["error"] = "GstBuffer carries CORRUPTED, GAP or DECODE_ONLY"
            elif "layout_limit" in frame:
                pixel["error"] = frame["layout_limit"]
        try:
            digest = map_frame(gst, buffer, frame, pixel, expected_size, fmt)
        except Exception as exc:
            # A sink can count rendered frames even when READ fails. Preserve
            # this independently of bus, count and teardown status.
            frame["error"] = str(exc) or type(exc).__name__
            summary["failed"] += 1
            if pixel is not None:
                pixel["error"] = frame["error"]
        else:
            frame["map_ok"] = True
            summary["mapped"] += 1
            summary["bytes"] += frame["mapped_bytes"]
            if pixel is not None:
                pixel.update(map_ok=True, sha256=digest)
                if digest is not None and references is not None and index < len(references):
                    pixel["ref_match"] = digest == references[index]
        return gst.PadProbeReturn.OK

    mask = gst.PadProbeType.BUFFER | gst.PadProbeType.EVENT_DOWNSTREAM
    if not sink_pad.add_probe(mask, observe):
        raise RuntimeError("could not attach filesink probe")


def add_video_meta_probe(gst, pad, allocation):
    # PyGI's boxed get_query adds a reference. Borrow the query through the
    # public C ABI so ALLOCATION stays writable for the VideoMeta proposal.
    lib = C.CDLL("libgstreamer-1.0.so.0")
    video = C.CDLL("libgstvideo-1.0.so.0")
    ptr, uint, boolean, gtype = C.c_void_p, C.c_uint, C.c_int, C.c_size_t
    callback = C.CFUNCTYPE(C.c_int, ptr, ptr, ptr)
    for fn, args, ret in (
        (video.gst_video_meta_api_get_type, [], gtype),
        (lib.gst_pad_add_probe, [ptr, uint, callback, ptr, ptr], C.c_ulong),
        (lib.gst_pad_probe_info_get_query, [ptr], ptr),
        (lib.gst_query_get_structure, [ptr], ptr),
        (lib.gst_structure_has_name, [ptr, C.c_char_p], boolean),
        (lib.gst_mini_object_is_writable, [ptr], boolean),
        (lib.gst_query_add_allocation_meta, [ptr, gtype, ptr], None),
        (lib.gst_query_find_allocation_meta, [ptr, gtype, ptr], boolean),
    ):
        fn.argtypes, fn.restype = args, ret
    api = video.gst_video_meta_api_get_type()

    @callback
    def propose(_pad, info, _data):
        try:
            query = lib.gst_pad_probe_info_get_query(info)
            structure = lib.gst_query_get_structure(query) if query else None
            if structure and lib.gst_structure_has_name(structure, b"GstQueryAllocation"):
                allocation["queries"] += 1
                if not lib.gst_mini_object_is_writable(query):
                    raise ValueError("ALLOCATION query is not writable")
                already_present = lib.gst_query_find_allocation_meta(query, api, None)
                if not already_present:
                    lib.gst_query_add_allocation_meta(query, api, None)
                if not lib.gst_query_find_allocation_meta(query, api, None):
                    raise ValueError("VideoMeta allocation request did not stick")
                allocation["added"] += int(not already_present)
                allocation["meta_present"] += 1
                return int(gst.PadProbeReturn.HANDLED)
        except Exception as exc:
            allocation["errors"].append(str(exc) or type(exc).__name__)
        return int(gst.PadProbeReturn.OK)

    mask = gst.PadProbeType.QUERY_DOWNSTREAM | gst.PadProbeType.PUSH
    probe_id = lib.gst_pad_add_probe(hash(pad), int(mask), propose, None, None)
    if not probe_id:
        raise RuntimeError("failed to attach VideoMeta allocation probe")
    return probe_id, propose  # Keep the C callback alive until probe removal.


def read_reference(path, expected):
    hashes = Path(path).read_text(encoding="ascii").splitlines()
    for number, value in enumerate(hashes, 1):
        if not re.fullmatch(r"[0-9a-fA-F]{64}", value):
            raise ValueError(f"invalid SHA-256 on reference line {number}")
    if len(hashes) != expected:
        raise ValueError(f"expected {expected} reference hashes, found {len(hashes)}")
    return [value.lower() for value in hashes]


def finish_probe(result, errors):
    expected = result["expected_frames"]
    read = result["sink_read_probe"]
    if result["eos"]:
        if (expected <= 0 or read["frames"] != expected or result["probe_buffers"] != expected):
            errors.append(f'filesink READ probe observed {read["frames"]}/{expected} expected buffers')
        stats = result["filesink_stats"] or {}
        if (stats.get("rendered") != expected or stats.get("dropped") != 0
                or result["rendered"] != expected or result["dropped"] != 0):
            errors.append(f"filesink READ probe frame counters disagree with {expected} expected buffers")
    pixels = result.get("pixel_probe")
    if pixels is not None:
        frames = pixels["frames"]
        pixels.update(observed_frames=len(frames),
                      map_ok=sum(f["map_ok"] is True for f in frames),
                      map_failed=sum(f["map_ok"] is False for f in frames),
                      map_skipped=sum(f["map_ok"] is None for f in frames),
                      hashed_frames=sum(f["sha256"] is not None for f in frames),
                      matched_frames=sum(f["ref_match"] is True for f in frames),
                      mismatched_frames=sum(f["ref_match"] is False for f in frames))
        pixels["ok"] = (result["eos"] and result["null_ok"] and not errors and not pixels.get("error")
                        and expected > 0 and len(frames) == pixels["matched_frames"] == expected)


def filesink_stats(sink):
    stats = sink.get_property("stats")
    rendered = stats.get_value("rendered")
    dropped = stats.get_value("dropped")
    return dict(rendered=rendered, dropped=dropped, buffers=rendered + dropped,
                average_rate=stats.get_value("average-rate"))


def frame_counts(measure):
    rendered = measure.get_property("frames-rendered")
    dropped = measure.get_property("frames-dropped")
    return dict(rendered=rendered, dropped=dropped, buffers=rendered + dropped)


def verify_sink(measure, sink):
    if (measure.get_property("video-sink") != sink or sink.get_parent() != measure
            or sink.get_factory().get_name() != "filesink" or sink.get_property("location") != DISCARD
            or sink.get_property("sync") or measure.get_property("sync")
            or measure.get_property("text-overlay") or not measure.get_property("signal-fps-measurements")
            or measure.get_property("fps-update-interval") != FPS_INTERVAL_MS):
        raise RuntimeError("unexpected fpsdisplaysink/filesink configuration")


def snapshot_sink(gst, measure, sink, pad, result):
    result.update(frame_counts(measure))
    if pad is None:
        return
    result["filesink_stats"] = filesink_stats(sink)
    caps = pad.get_current_caps()
    if caps is not None:
        result["caps"] = caps.to_string()
        if caps.is_fixed():
            spec = caps.get_structure(0)
            width, height = spec.get_value("width"), spec.get_value("height")
            result.update(format=spec.get_string("format"), width=width, height=height,
                          allocated=(width, height) if width and height else None,
                          dmabuf_caps=caps.get_features(0).contains("memory:DMABuf"))
    if result["eos"]:
        # The pipeline or upstream pad can report compressed input bytes.
        # Query filesink itself. Zero is a valid answer distinct from None.
        query = gst.Query.new_position(gst.Format.BYTES)
        if pad.query(query):
            fmt, position = query.parse_position()
            if fmt == gst.Format.BYTES and position >= 0:
                result["filesink_bytes_at_eos"] = position
        verify_sink(measure, sink)
        if caps is None or not caps.is_fixed():
            raise ValueError("expected fixed filesink caps at EOS")
    if result["mode"] == "probe" and caps is not None and caps.is_fixed():
        sizes = set()
        for frame in result["sink_read_frames"]:
            if "crop" not in frame:
                continue
            crop = frame["crop"]
            if crop is None:
                sizes.add((width, height))
                continue
            # Crop bounds come from each buffer's negotiated caps, even when
            # GstVideoMeta is missing and the pixel layout cannot be checked.
            caps_width, caps_height = frame.get("caps_size", (None, None))
            x, y, crop_width, crop_height = crop
            if (not caps_width or not caps_height or min(x, y) < 0
                    or min(crop_width, crop_height) <= 0
                    or x + crop_width > caps_width or y + crop_height > caps_height):
                raise ValueError(f"GstVideoCropMeta {crop} is outside caps {(caps_width, caps_height)}")
            sizes.add((crop_width, crop_height))
        if len(sizes) == 1:
            size = sizes.pop()
            if all(size):
                result["visible"] = size


def bus_error(message):
    error, debug = message.parse_error()
    return f"{message.src.get_path_string()}: {error}" + (f"\n{debug}" if debug else "")


def add_tail_probe(gst, pad, result):
    # Observe the same downstream pad as the pixel probe, without mapping
    # any memory or including startup, EOS and teardown in the interval.
    expected = result["expected_frames"]
    intervals = min(300, expected // 2)
    result.update(timed_buffers=0, tail_intervals=intervals)
    start = None

    def observe_buffer(_pad, _info):
        nonlocal start
        result["timed_buffers"] += 1
        count = result["timed_buffers"]
        if count == expected - intervals:
            start = time.monotonic_ns()
        elif count == expected and start is not None:
            result["tail_ns"] = time.monotonic_ns() - start
        return gst.PadProbeReturn.OK

    if not pad.add_probe(gst.PadProbeType.BUFFER, observe_buffer):
        raise RuntimeError("could not attach filesink tail probe")


def observe(row, result, errors):
    probe = result["mode"] == "probe"
    allocation = result.get("video_meta_allocation")
    references = None
    reference_path = row.get("reference_sha")
    if probe and (reference_path is not None or allocation is not None):
        pixels = result["pixel_probe"] = dict(reference_sha=reference_path, frames=[])
        if reference_path is not None:
            try:
                references = read_reference(reference_path, row["expected_frames"])
            except (OSError, TypeError, ValueError) as exc:
                pixels["error"] = str(exc)

    import gi

    gi.require_version("Gst", "1.0")
    if probe:
        gi.require_version("GstVideo", "1.0")
        gi.require_version("GstAllocators", "1.0")
    from gi.repository import Gst

    Gst.init([Path(__file__).name, "--gst-disable-segtrap"])
    compressed_caps = Gst.Caps.from_string(row["caps"])
    if compressed_caps is None:
        raise ValueError("invalid compressed input caps")
    pipe = Gst.parse_launch_full(pipeline_string(row), None, Gst.ParseFlags.FATAL_ERRORS)
    measure = sink = pad = bus = allocation_probe = None
    try:
        pipe.get_by_name("source").set_property("location", row["input"])
        pipe.get_by_name("compressed").set_property("caps", compressed_caps)
        if row.get("sink_caps"):
            sink_caps = Gst.Caps.from_string(row["sink_caps"])
            if sink_caps is None:
                raise ValueError("invalid sink caps")
            pipe.get_by_name("sinkcaps").set_property("caps", sink_caps)
        decoder = pipe.get_by_name("decoder").get_factory()
        plugin = decoder.get_plugin()
        result.update(factory=decoder.get_name(),
                      plugin_filename=plugin.get_filename() if plugin is not None else None)
        measure = pipe.get_by_name("measure")
        sink = Gst.ElementFactory.make("filesink", None)
        if sink is None:
            raise RuntimeError("GStreamer filesink is unavailable")
        sink.set_property("location", DISCARD)
        sink.set_property("sync", False)
        measure.set_property("video-sink", sink)
        verify_sink(measure, sink)
        pad = sink.get_static_pad("sink")
        result.update(filesink_factory=sink.get_factory().get_name(), filesink_sync=False,
                      fps_update_interval_ms=measure.get_property("fps-update-interval"))

        def on_fps(element, fps, droprate, avgfps):
            try:
                # The triggering buffer has yet to reach filesink.
                result["signals"].append(dict(fps=fps, droprate=droprate, avgfps=avgfps,
                                              **frame_counts(element), filesink_stats=filesink_stats(sink)))
            except Exception as exc:
                errors.append(f"fps-measurements: {exc or type(exc).__name__}")

        measure.connect("fps-measurements", on_fps)
        if probe:
            stream = ((row.get("source") or {}).get("stream") or {})
            size = stream.get("width"), stream.get("height")
            expected_size = size if all(type(dim) is int and dim > 0 for dim in size) else None
            add_read_probe(Gst, pad, result, errors, references, expected_size)
        else:
            add_tail_probe(Gst, pad, result)
        if allocation is not None:
            try:
                allocation_probe = add_video_meta_probe(Gst, pad, allocation)
            except Exception as exc:
                allocation["errors"].append(str(exc) or type(exc).__name__)

        bus = pipe.get_bus()
        if pipe.set_state(Gst.State.PLAYING) == Gst.StateChangeReturn.FAILURE:
            message = bus.pop_filtered(Gst.MessageType.ERROR)
            raise RuntimeError(f"PLAYING failed: {bus_error(message) if message else 'no bus diagnostic'}")
        message = bus.timed_pop_filtered(Gst.CLOCK_TIME_NONE, Gst.MessageType.ERROR | Gst.MessageType.EOS)
        if message is None:
            raise RuntimeError("GStreamer bus stopped before EOS")
        if message.type == Gst.MessageType.ERROR:
            raise RuntimeError(f"GStreamer bus error: {bus_error(message)}")
        result["eos"] = True
    except (Exception, KeyboardInterrupt) as exc:
        errors.append(str(exc) or type(exc).__name__)
    finally:
        try:
            try:
                if measure is not None:
                    snapshot_sink(Gst, measure, sink, pad, result)
            except (Exception, KeyboardInterrupt) as exc:
                errors.append(f"terminal snapshot: {exc or type(exc).__name__}")
            try:
                snapshot_libraries(result)
            except (OSError, KeyboardInterrupt) as exc:
                errors.append(f"/proc/self/maps: {exc or type(exc).__name__}")
            if bus is not None:
                while (message := bus.pop_filtered(Gst.MessageType.ERROR)) is not None:
                    errors.append(f"GStreamer bus error: {bus_error(message)}")
        finally:
            try:
                transition = pipe.set_state(Gst.State.NULL)
                status, current, _ = pipe.get_state(5 * Gst.SECOND)
                result["null_ok"] = (transition != Gst.StateChangeReturn.FAILURE
                                     and status == Gst.StateChangeReturn.SUCCESS
                                     and current == Gst.State.NULL)
                if not result["null_ok"]:
                    errors.append(f"NULL transition not confirmed: {transition}, {status}, {current}")
            except (Exception, KeyboardInterrupt) as exc:
                errors.append(f"NULL transition: {exc or type(exc).__name__}")
            if allocation_probe is not None:
                try:
                    pad.remove_probe(allocation_probe[0])
                except (Exception, KeyboardInterrupt) as exc:
                    allocation["errors"].append(str(exc) or type(exc).__name__)


def failure_stage(result, errors):
    stages = (
        ("PLAYING failed", "playing"), ("GStreamer bus", "stream"),
        ("filesink probe", "buffer-probe"), ("fps-measurements", "fps-signal"),
        (("terminal snapshot", "/proc/self/maps"), "terminal-snapshot"),
        ("NULL transition", "null"), ("filesink READ probe", "sink-read-probe"),
    )
    for prefix, stage in stages:
        if any(error.startswith(prefix) for error in errors):
            return stage
    return None if not errors and result["eos"] and result["null_ok"] else "pipeline-setup"


def main(argv):
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("row_spec", type=Path)
    cli.add_argument("result", type=Path)
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--probe", dest="mode", action="store_const", const="probe")
    mode.add_argument("--timed", dest="mode", action="store_const", const="timed")
    args = cli.parse_args(argv)

    result = dict(id=None, side=None, mode=args.mode, expected_frames=None, rendered=None,
                  dropped=None, buffers=None, eos=False, null_ok=False, caps=None, allocated=None,
                  signals=[], last_signal=None, filesink_stats=None, filesink_bytes_at_eos=None,
                  loaded=[], vendor_libraries=[], va_driver_libraries=[], fbm_anchor_libraries=[],
                  factory=None, plugin_filename=None)
    if args.mode == "probe":
        result.update(probe_buffers=0, visible=None, pts_ns=[], raw_pts_ns=[], crop_rects=[],
                      first_buffer=None, sink_read_probe=dict(frames=0, mapped=0, failed=0, bytes=0),
                      sink_read_frames=[])
    errors = []
    try:
        row = json.loads(args.row_spec.read_text())
        result.update(id=row["id"], side=row["side"], expected_frames=row["expected_frames"])
        if row["side"] not in ("omx", "va"):
            raise ValueError("side must be omx or va")
        if type(row["expected_frames"]) is not int or row["expected_frames"] <= 0:
            raise ValueError("expected_frames must be a positive integer")
        if not Path(row["input"]).is_absolute():
            raise ValueError("row input must be an absolute local path")
        if row.get("request_video_meta") is True:
            result["video_meta_allocation"] = dict(queries=0, added=0, meta_present=0, errors=[])
        observe(row, result, errors)
    except (Exception, KeyboardInterrupt) as exc:
        errors.append(str(exc) or type(exc).__name__)
    if args.mode == "probe":
        finish_probe(result, errors)
    if result["signals"]:
        result["last_signal"] = result["signals"][-1]
    result["failure_stage"] = failure_stage(result, errors)
    result["error"] = "\n".join(dict.fromkeys(errors)) or None
    result["rc"] = 0 if not errors and result["eos"] and result["null_ok"] else 75
    args.result.write_text(json.dumps(result, indent=2) + "\n")
    return result["rc"]


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
