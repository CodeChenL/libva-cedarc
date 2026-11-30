"""Generate H.263 vectors and compare reconstruction with software decoding."""

import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


FFMPEG = os.environ.get("FFMPEG", "ffmpeg")


def ffmpeg(*args, **kwargs):
    return subprocess.run([FFMPEG, "-v", "error", "-nostdin", *args], check=True, **kwargs)


def packets(path):
    # Byte-aligned PSC + first two TR bits; nonzero GOB numbers cannot match.
    source = path.read_bytes()
    starts = [m.start() for m in re.finditer(rb"\x00\x00[\x80-\x83]", source)]
    assert starts and starts[0] == 0
    return [source[a:b] for a, b in zip(starts, starts[1:] + [len(source)])]


def parameters(packet):
    head = int.from_bytes(packet[:6], "big")
    return (head >> 9) & 1, head & 31, (head >> 18) & 255


def pack(exe, packet, w, h, tr, reject=0):
    inter, q, _ = parameters(packet)
    return subprocess.run(
        [exe, *map(str, (w, h, inter, q, tr, len(packet), reject))],
        input=packet, stdout=subprocess.PIPE, check=True,
    ).stdout


def hashes(path):
    log = ffmpeg("-xerror", "-err_detect", "explode", "-f", "h263",
                 "-i", path, "-pix_fmt", "yuv420p", "-fps_mode", "passthrough",
                 "-f", "framehash", "-", stdout=subprocess.PIPE, text=True).stdout
    return [line.rsplit(",", 1)[1].strip() for line in log.splitlines() if not line.startswith("#")]


def generate(exe, root, w, h, ps):
    original = root / "src.h263"
    ffmpeg("-y", "-f", "lavfi", "-i", f"testsrc2=size={w}x{h}:rate=30000/1001",
           "-frames:v", "8", "-c:v", "h263", "-pix_fmt", "yuv420p",
           "-q:v", "5", "-g", "5", "-ps", str(ps), "-f", "h263", original)
    frames = packets(original)
    assert [parameters(frame)[0] for frame in frames] == [0, 1, 1, 1, 1, 0, 1, 1]

    def gob_count(packet):
        payload = "".join(f"{byte:08b}" for byte in packet)[50:]
        return sum(0 < int(m[1], 2) < h // 16
                   for m in re.finditer(r"0{16}1([01]{5})", payload))

    gobs = sum(gob_count(frame) for frame in frames)
    assert bool(gobs) == bool(ps)
    out = []
    for frame in frames:
        tr = parameters(frame)[2]
        assert pack(exe, frame, w, h, tr) == frame
        # Change the clock origin (including wrap), not the tick rate.
        changed = pack(exe, frame, w, h, (tr + 253) % 256)
        assert parameters(changed)[2] == (tr + 253) % 256 and changed[6:] == frame[6:]
        out.append(changed)
    rebuilt = root / "rebuilt.h263"
    rebuilt.write_bytes(b"".join(out))
    reference = hashes(original)
    assert len(reference) == 8 and hashes(rebuilt) == reference
    print(f"{w}x{h}: 8 I/P pictures match in display order; payloads unchanged ({gobs} GOB headers)")
    return frames


def ambiguity(exe, root, intra):
    # Two inter MBs with no residual (COD=0, MCBPC=1, CBPY=11), then
    # skip the rest. At MB 1 x predicts +31 from MB 0; MVD +1 decodes
    # to -32 without Annex D and +32 with it. Both vectors stay in frame.
    bits = ("0111" + f"{3:012b}" + "01" +
            "0111" + "010" + "1" + "1" * (11 * 9 - 2))
    tr, quant = 1, 5
    header = f"{0x20:022b}{tr:08b}10000" + "010" + "10000" + f"{quant:05b}" + "00"
    words = (header + bits).ljust((len(header + bits) + 7) // 8 * 8, "0")
    restricted = bytes(int(words[i:i + 8], 2) for i in range(0, len(words), 8))
    annex_d = bytearray(restricted)
    annex_d[4] ^= 1  # PTYPE UMV at bit 39, before the submitted slice.
    assert parameters(restricted) == parameters(annex_d) and restricted[6:] == annex_d[6:]
    assert pack(exe, restricted, 176, 144, tr) == restricted
    pack(exe, annex_d, 176, 144, tr, reject=1)
    results = []
    for name, frame in (("ordinary", restricted), ("annex-d", annex_d)):
        path = root / (name + ".h263")
        path.write_bytes(intra + frame)
        results.append(hashes(path))
    a, b = results
    assert len(a) == len(b) == 2 and a[0] == b[0] and a[1] != b[1]
    print(f"VA ambiguity: same span/parameters; P hashes {a[1]} (UMV=0), {b[1]} (UMV=1)")


if __name__ == "__main__":
    prebuilt = os.environ.get("CC_TEST_H263_EXE")
    if not prebuilt:
        raise SystemExit("use make rust-check-h263 (or set CC_TEST_H263_EXE)")
    exe = Path(prebuilt)
    with tempfile.TemporaryDirectory(prefix="test-h263-") as temp:
        directory = Path(temp)
        qcif = generate(exe, directory, 176, 144, 0)
        generate(exe, directory, 352, 288, 160)
        for case in range(2, 8):
            pack(exe, qcif[1], 176, 144, 1, reject=case)
        for bit in (40, 41, 42, 48, 49):  # SAC, AP, PB, CPM, PEI
            frame = bytearray(qcif[1])
            frame[bit // 8] ^= 1 << (7 - bit % 8)
            pack(exe, frame, 176, 144, 1, reject=1)
        plus = bytearray(qcif[1])
        plus[4] |= 0x1c  # Source format 7 selects PLUSPTYPE.
        pack(exe, plus, 176, 144, 1, reject=1)
        ambiguity(exe, directory, qcif[0])
