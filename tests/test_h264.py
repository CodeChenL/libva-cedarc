"""Run with python3 tests/test_h264.py [compiler flags]; H264_BBB adds BBB."""

import hashlib
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
FFMPEG = os.environ.get("FFMPEG", "ffmpeg")
# CC_TEST_H264_LENGTH4=1/0 forces the 4-byte length-prefixed AU framing or
# Annex B; unset follows whatever the library chose for this AU.
LENGTH4_MODE = os.environ.get("CC_TEST_H264_LENGTH4")


def ffmpeg(*args, **kw):
    return subprocess.run([FFMPEG, "-hide_banner", *args], check=True, **kw)


def nals(data):
    return [nal.rstrip(b"\0") for nal in re.split(rb"\x00{2,}\x01", data)[1:]]


def length4_units(data):
    units, pos = [], 0
    while pos < len(data):
        size = int.from_bytes(data[pos:pos + 4], "big")
        pos += 4
        if size == 0 or pos + size > len(data):
            raise AssertionError("truncated length-prefixed AU")
        units.append(data[pos:pos + size])
        pos += size
    return units


def uses_length4(data):
    if LENGTH4_MODE in ("0", "1"):
        return LENGTH4_MODE == "1"
    try:
        units = length4_units(data)
    except AssertionError:
        return False
    return bool(units) and all(units)


def au_nals(data):
    """NAL units of a bridge AU, normalised like the Annex-B splitter."""
    if not uses_length4(data):
        return nals(data)
    return [unit.rstrip(b"\0") for unit in length4_units(data)]


def au_annexb(data):
    """The bridge AU as a decodable Annex-B stream."""
    if not uses_length4(data):
        return data
    return b"".join(b"\0\0\0\1" + unit for unit in length4_units(data))


def trace(path):
    log = ffmpeg(
        "-i", path, "-map", "0:v:0", "-c", "copy", "-bsf:v", "trace_headers",
        "-f", "null", "-", stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
        text=True,
    ).stderr
    sets, slices, fields = {}, [], {}
    for line in log.splitlines():
        if not line.startswith("[trace_headers"):
            continue
        body = line.split("] ", 1)[-1]
        if body in ("Sequence Parameter Set", "Picture Parameter Set"):
            fields = sets[body] = {}
        elif body == "Slice Header":
            fields = {}
            slices.append(fields)
        elif match := re.fullmatch(r"(\d+)\s+(\w+)\s+([01]+)\s+=\s+(-?\d+)", body):
            offset, name, bits, value = match.groups()
            fields[name] = int(value)
            if name != "cabac_alignment_one_bit":
                fields["end"] = int(offset) + len(bits)
    return sets["Sequence Parameter Set"], sets["Picture Parameter Set"], slices


def va_fixture(sps, pps, slices, spans, suffix=""):
    # Match FFmpeg vaapi_h264.c, including I slice-type normalization and
    # unsigned bitfield truncation of (log2_max_poc_lsb - 4) for POC type 2.
    seq = dict(chroma_format_idc=1, MinLumaBiPredSize8x8=int(sps["level_idc"] >= 31))
    seq["gaps_in_frame_num_value_allowed_flag"] = sps["gaps_in_frame_num_allowed_flag"]
    for key in ("frame_mbs_only_flag", "direct_8x8_inference_flag",
                "log2_max_frame_num_minus4", "pic_order_cnt_type"):
        seq[key] = sps[key]
    seq["log2_max_pic_order_cnt_lsb_minus4"] = sps.get("log2_max_pic_order_cnt_lsb_minus4", 12)
    pic = dict(picture_width_in_mbs_minus1=sps["pic_width_in_mbs_minus1"],
               picture_height_in_mbs_minus1=sps["pic_height_in_map_units_minus1"],
               num_ref_frames=sps["max_num_ref_frames"],
               frame_num=slices[0]["frame_num"],
               second_chroma_qp_index_offset=pps.get("second_chroma_qp_index_offset",
                                                      pps["chroma_qp_index_offset"]))
    for key in ("pic_init_qp_minus26", "pic_init_qs_minus26", "chroma_qp_index_offset"):
        pic[key] = pps[key]
    flags = dict(reference_pic_flag=int(slices[0]["nal_ref_idc"] != 0),
                 pic_order_present_flag=pps["bottom_field_pic_order_in_frame_present_flag"],
                 transform_8x8_mode_flag=pps.get("transform_8x8_mode_flag", 0))
    for key in ("entropy_coding_mode_flag", "weighted_pred_flag", "weighted_bipred_idc",
                "deblocking_filter_control_present_flag", "constrained_intra_pred_flag",
                "redundant_pic_cnt_present_flag"):
        flags[key] = pps[key]

    def init(fields):
        return ", ".join(f".{key} = {value}" for key, value in fields.items())

    refs = ", ".join("{ .flags = VA_PICTURE_H264_INVALID }" for _ in range(16))
    rows = [
        f"static VAPictureParameterBufferH264 pic{suffix} = {{",
        init(pic) + ",",
        ".CurrPic = { .flags = VA_PICTURE_H264_SHORT_TERM_REFERENCE },",
        ".ReferenceFrames = { " + refs + " },",
        ".seq_fields.bits = { " + init(seq) + " },",
        ".pic_fields.bits = { " + init(flags) + " },",
        "};",
        f"static struct cc_slice slices{suffix}[] = {{",
    ]
    for i, (s, span) in enumerate(zip(slices, spans, strict=True)):
        p = dict(slice_data_size=len(span), slice_data_offset=i * 7,
                 slice_data_bit_offset=s["end"], slice_type=s["slice_type"] % 5)
        for key in ("first_mb_in_slice", "slice_qp_delta", "disable_deblocking_filter_idc",
                    "slice_alpha_c0_offset_div2", "slice_beta_offset_div2", "cabac_init_idc",
                    "direct_spatial_mv_pred_flag"):
            p[key] = s.get(key, 0)
        for i in range(2 if p["slice_type"] == 1 else int(p["slice_type"] == 0)):
            count = f"num_ref_idx_l{i}"
            p[count + "_active_minus1"] = s.get(count + "_active_minus1",
                                                pps[count + "_default_active_minus1"])
        rows.append("{ .param = { " + init(p) + " } },")
    return "\n".join(rows) + "\n};\n"


def run_bridge(base, spans, header, profile=None):
    (base / "test_h264_params.h").write_text(header)
    binary = base / "test_h264"
    subprocess.run([
        *shlex.split(os.environ.get("CC", "cc")), "-std=c11", "-Wall", "-Wextra", "-Werror",
        "-I", str(ROOT / "native"), "-I", str(base), *shlex.split(os.environ.get("VA_CFLAGS", "")),
        *sys.argv[1:], *([f"-DINTER_PROFILE=VAProfileH264{profile}"] if profile else []),
        str(ROOT / "tests/test_h264.c"), os.environ["CC_TEST_H264_LIB"], "-o", binary,
    ], check=True)
    env = dict(os.environ)
    if LENGTH4_MODE in ("0", "1"):
        env["LIBVA_CEDARC_H264_IP_LENGTH4"] = LENGTH4_MODE
    return subprocess.run([binary], input=b"".join(spans), stdout=subprocess.PIPE,
                          check=True, env=env).stdout


def check(base, poc):
    original, rebuilt = base / "original.h264", base / "rebuilt.h264"
    # x264 uses POC 0 when B-frames are enabled. Encode only its first IDR,
    # disable the other Main tools, and mark that AU as Constrained Baseline.
    params = ("keyint=1:sps-id=5:chroma-qp-offset=4:constrained-intra=1" if poc == 2
              else "keyint=5:sps-id=31:chroma-qp-offset=-6:cabac=0:8x8dct=0:weightp=0:weightb=0")
    ffmpeg("-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=128x96:rate=1",
           "-frames:v", "1", "-c:v", "libx264", "-pix_fmt", "yuv420p",
           "-profile:v", "baseline" if poc == 2 else "main", "-bf", "0" if poc == 2 else "1",
           "-x264-params", params + ":slices=3:deblock=-2,1",
           "-f", "h264", original)
    if poc == 0:
        units = nals(original.read_bytes())
        units = [nal[:1] + b"\x42\xc0" + nal[3:] if nal[0] & 31 == 7 else nal for nal in units]
        original.write_bytes(b"".join(b"\0\0\0\1" + nal for nal in units))
    sps, pps, slices = trace(original)
    raw = [nal for nal in nals(original.read_bytes()) if nal[0] & 31 == 5]
    assert len(raw) == 3 and sps["pic_order_cnt_type"] == poc
    assert sps["profile_idc"] == 66 and sps["constraint_set1_flag"] == 1
    assert pps["pic_parameter_set_id"] != 0 and pps["chroma_qp_index_offset"] != 0
    assert all(s["slice_type"] % 5 == 2 for s in slices)
    spans = [raw[0], b"\0\0\1" + raw[1], b"\0\0\0\1" + raw[2] + b"\0\0"]
    au = run_bridge(base, spans, va_fixture(sps, pps, slices, spans))
    rebuilt.write_bytes(au_annexb(au))
    rebuilt_nals = au_nals(au)
    assert [nal[0] & 31 for nal in rebuilt_nals] == [7, 8, 5, 5, 5]
    assert rebuilt_nals[2:] == raw
    rebuilt_sps, rebuilt_pps, _ = trace(rebuilt)
    for key in ("profile_idc", "constraint_set1_flag", "log2_max_frame_num_minus4",
                "pic_order_cnt_type", "log2_max_pic_order_cnt_lsb_minus4", "max_num_ref_frames",
                "pic_width_in_mbs_minus1", "pic_height_in_map_units_minus1",
                "frame_mbs_only_flag", "direct_8x8_inference_flag"):
        assert rebuilt_sps.get(key) == sps.get(key), key
    for key in ("pic_parameter_set_id", "bottom_field_pic_order_in_frame_present_flag",
                "pic_init_qp_minus26", "pic_init_qs_minus26", "chroma_qp_index_offset",
                "constrained_intra_pred_flag", "deblocking_filter_control_present_flag"):
        assert rebuilt_pps[key] == pps[key], key
    decoded = [
        ffmpeg("-v", "error", "-xerror", "-err_detect", "explode", "-i", path,
               "-pix_fmt", "yuv420p", "-f", "rawvideo", "-", stdout=subprocess.PIPE).stdout
        for path in (original, rebuilt)
    ]
    assert len(decoded[0]) == 128 * 96 * 3 // 2
    assert decoded[0] == decoded[1], f"decoded pixels differ for POC {poc}"
    framing = " (length4 framing)" if uses_length4(au) else ""
    print(f"POC {poc}: 3 byte-identical slice NALs{framing}, "
          f"pixel SHA256 {hashlib.sha256(decoded[0]).hexdigest()}")


def check_inter(base, original, matrix4, matrix8, poc_type=0, profile="High", cabac=True):
    sps, pps, slices = trace(original)
    raw = [nal for nal in nals(original.read_bytes()) if nal[0] & 31 in (1, 5)]
    assert len(raw) == len(slices)
    profile_idc = {"High": 100, "Main": 77, "Baseline": 66, "ConstrainedBaseline": 66}[profile]
    assert sps["profile_idc"] == profile_idc and pps["entropy_coding_mode_flag"] == int(cabac)
    assert sps["pic_order_cnt_type"] == poc_type
    assert {s["slice_type"] % 5 for s in slices} == ({0, 2} if poc_type == 2 else {0, 1, 2})

    def matrix(size, row, count):
        return f".ScalingList{size}x{size} = {{" + ", ".join(
            "{" + ", ".join(map(str, row)) + "}" for _ in range(count)) + "}"

    header = ["static const VAIQMatrixBufferH264 iq = {",
              matrix(4, matrix4, 6) + ",", matrix(8, matrix8, 2), "};"]
    row = "static struct fixture { VAPictureParameterBufferH264 *pic; struct cc_slice *slices; size_t n; } fixtures[] = {"
    rows, spans = [], []
    starts = [i for i, s in enumerate(slices) if s["first_mb_in_slice"] == 0] + [len(slices)]
    for i, (lo, hi) in enumerate(zip(starts, starts[1:])):
        batch = [b"\0\0\0\1" + nal if j % 2 else nal for j, nal in enumerate(raw[lo:hi])]
        header.append(va_fixture(sps, pps, slices[lo:hi], batch, str(i)))
        rows.append(f"{{ &pic{i}, slices{i}, {hi - lo} }},")
        spans.extend(batch)
    au = run_bridge(base, spans, "\n".join(header + [row, *rows, "};"]), profile=profile)
    assert [nal for nal in au_nals(au) if nal[0] & 31 in (1, 5)] == raw
    rebuilt = base / "rebuilt-inter.h264"
    rebuilt.write_bytes(au_annexb(au))
    if profile != "High":
        rebuilt_sps, rebuilt_pps, _ = trace(rebuilt)
        assert rebuilt_sps["profile_idc"] == profile_idc and "chroma_format_idc" not in rebuilt_sps
        if profile_idc == 66:
            assert rebuilt_sps["constraint_set0_flag"] == 1
            assert rebuilt_sps["constraint_set1_flag"] == (profile == "ConstrainedBaseline")
        assert rebuilt_pps["entropy_coding_mode_flag"] == int(cabac)
        assert "transform_8x8_mode_flag" not in rebuilt_pps

    # Compare display-order pixel checksums, with original signalled ROI
    # applied only externally on the un-cropped rebuilt coded picture.
    w = 16 * (sps["pic_width_in_mbs_minus1"] + 1)
    h = 16 * (sps["pic_height_in_map_units_minus1"] + 1)
    offsets = [2 * sps.get("frame_crop_" + edge + "_offset", 0)
               for edge in ("left", "right", "top", "bottom")]
    left, right, top, bottom = offsets
    crop = f"crop={w - left - right}:{h - top - bottom}:{left}:{top}"
    hashes = []
    for path, vf in ((original, "null"), (rebuilt, crop)):
        digest = ffmpeg("-v", "error", "-xerror", "-err_detect", "explode", "-i", path,
                        "-vf", vf, "-fps_mode", "passthrough", "-f", "framehash", "-",
                        stdout=subprocess.PIPE, text=True).stdout
        hashes.append([line.rsplit(",", 1)[1].strip() for line in digest.splitlines()
                       if not line.startswith("#")])
    assert len(hashes[0]) == len(starts) - 1
    assert hashes[0] == hashes[1], (
        f"decoded {profile} frame hashes differ: {original}, {list(map(len, hashes))} frames, "
        f"equal ignoring order: {sorted(hashes[0]) == sorted(hashes[1])}"
    )
    print(f"{profile} {original.name}, POC {poc_type}: {len(raw)} byte-identical VCL NALs, "
          f"{len(hashes[0])} display-order frame hashes match ({w}x{h} coded)")


def check_high_generated(base, bframes):
    original = base / "custom-matrix.h264"
    matrix4 = [17 + (i % 7) for i in range(16)]
    matrix8 = [11 + (i % 13) for i in range(64)]
    params = f"keyint=30:bframes={bframes}:scenecut=0:slices=3:sps-id=4:weightp=2:ref=4"
    params += ":cqm4=" + ",".join(map(str, matrix4))
    params += ":cqm8=" + ",".join(map(str, matrix8))
    ffmpeg("-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=128x96:rate=8",
           "-frames:v", "9", "-c:v", "libx264", "-pix_fmt", "yuv420p",
           "-profile:v", "high", "-x264-params", params, "-f", "h264", original)
    check_inter(base, original, matrix4, matrix8, poc_type=0 if bframes else 2)


def check_main_generated(base, bframes, cabac):
    original = base / ("cabac.h264" if cabac else "cavlc.h264")
    params = f"keyint=30:bframes={bframes}:cabac={int(cabac)}:scenecut=0:slices=3:sps-id=3"
    ffmpeg("-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=128x96:rate=8",
           "-frames:v", "9", "-c:v", "libx264", "-pix_fmt", "yuv420p",
           "-profile:v", "main", "-x264-params", params, "-f", "h264", original)
    check_inter(base, original, [16] * 16, [16] * 64, poc_type=0 if bframes else 2,
                profile="Main", cabac=cabac)


def check_baseline_ip(base):
    original = base / "constrained-baseline-ip.h264"
    ffmpeg("-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=128x96:rate=8",
           "-frames:v", "9", "-c:v", "libx264", "-pix_fmt", "yuv420p",
           "-profile:v", "baseline", "-x264-params",
           "keyint=30:bframes=0:scenecut=0:slices=3:sps-id=3", "-f", "h264", original)
    sps, _, _ = trace(original)
    assert sps["constraint_set0_flag"] == 1 and sps["constraint_set1_flag"] == 1
    for profile in ("ConstrainedBaseline", "Baseline"):
        check_inter(base, original, [16] * 16, [16] * 64, poc_type=2,
                    profile=profile, cabac=False)


if __name__ == "__main__":
    if not os.environ.get("CC_TEST_H264_LIB"):
        raise SystemExit("use make rust-check-h264 (or set CC_TEST_H264_LIB)")
    with tempfile.TemporaryDirectory(prefix="test-h264-") as directory:
        for poc_type in (2, 0):
            check(Path(directory), poc_type)
        for bframes in (0, 2):
            check_high_generated(Path(directory), bframes)
        for bframes, cabac in ((2, False), (2, True), (0, True)):
            check_main_generated(Path(directory), bframes, cabac)
        check_baseline_ip(Path(directory))
        if bbb := os.environ.get("H264_BBB"):
            check_inter(Path(directory), Path(bbb), [16] * 16, [16] * 64)
