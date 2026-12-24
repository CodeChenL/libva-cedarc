"""Fixture oracle only. Compare compressed payloads from original and rebuilt files."""
import pathlib
import re
import sys


def jpeg_scan(buf):
    assert buf[:2] == b"\xff\xd8"
    i = 2
    markers = set()
    while i + 4 <= len(buf):
        assert buf[i] == 0xFF
        marker = buf[i + 1]
        length = int.from_bytes(buf[i + 2 : i + 4], "big")
        assert length >= 2
        i += 2 + length
        markers.add(marker)
        if marker == 0xDA:
            assert {0xC0, 0xC4, 0xDB} <= markers
            assert buf[-2:] == b"\xff\xd9"
            payload = buf[i:-2]
            if 0xDD in markers:
                assert re.search(b"\xff[\xd0-\xd7]", payload)
            return payload, 0xDD in markers
    raise AssertionError("missing SOS")


def mpeg_slices(buf):
    codes = list(re.finditer(b"\x00\x00\x01(.)", buf, flags=re.DOTALL))
    return [
        buf[m.start() : codes[i + 1].start() if i + 1 < len(codes) else len(buf)]
        for i, m in enumerate(codes)
        if 1 <= m[1][0] <= 0xAF
    ]


def mpeg_gops(buf):
    """Capture only source display indices for the test shim, in decode order."""
    gops = []
    for m in re.finditer(b"\x00\x00\x01(.)", buf, flags=re.DOTALL):
        if m[1] == b"\xb8":
            assert buf[m.end() + 3] & 0x40  # closed_gop
            gops.append([])
        elif m[1] == b"\0":
            assert gops, "picture without a GOP"
            p = int.from_bytes(buf[m.end() : m.end() + 2], "big")
            gops[-1].append(((p >> 3) & 7, p >> 6))
    assert len(gops) >= 2
    assert any(t == 3 for g in gops for t, _ in g)
    assert any(a[1] > b[1] for g in gops for a, b in zip(g, g[1:]))
    for g in gops:
        assert g[0] == (1, 0)
        assert sorted(tr for _, tr in g) == list(range(len(g)))
    return gops


def mpeg_fcodes(buf):
    """Check all four f_code fields for each picture coding extension."""
    return [
        int.from_bytes(buf[m.end() : m.end() + 3], "big") >> 4 & 0xFFFF
        for m in re.finditer(b"\x00\x00\x01\xb5(?=[\x80-\x8f])", buf)
    ]


def repeat_simple_sequence(buf):
    """Replay only the bytes consumed before pictures, up to the final slice."""
    sequence = b""
    parts = []
    start = 0
    for code in re.finditer(b"\x00\x00\x01([\xb3\x00])", buf):
        if code[1] == b"\xb3":
            pos = code.start()
            sequence = buf[pos:pos + 150]
            assert sequence[140:144] == b"\x00\x00\x01\xb5" and sequence[144] >> 4 == 1
            assert buf[pos + 150:pos + 154] == b"\x00\x00\x01\xb8"
        else:
            kind = (buf[code.end() + 1] >> 3) & 7
            assert sequence and kind in (1, 2)
            if kind == 2:
                parts.extend((buf[start:code.start()], sequence))
                start = code.start()
    assert start, "expected a Simple P picture"
    return b"".join(parts) + buf[start:]


def main():
    if sys.argv[1] == "repeat-simple":
        source = pathlib.Path(sys.argv[2]).read_bytes()
        repeated = repeat_simple_sequence(source)
        assert mpeg_slices(source) == mpeg_slices(repeated)
        sys.stdout.buffer.write(repeated)
        return
    if sys.argv[1] == "display-positions":
        order = [p for g in mpeg_gops(pathlib.Path(sys.argv[2]).read_bytes()) for p in g]
        for i, (kind, tr) in enumerate(order, 1):
            print(kind, tr, int(i == len(order)))
        return
    kind, original, rebuilt = sys.argv[1:]
    a, b = (pathlib.Path(name).read_bytes() for name in (original, rebuilt))
    if kind == "jpeg":
        payload, restarted = jpeg_scan(a)
        assert payload and (payload, restarted) == jpeg_scan(b)
        if "restart" in pathlib.Path(original).name:
            assert restarted
        print(f"JPEG: {len(payload)} unchanged entropy bytes")
    else:
        slices = mpeg_slices(a)
        assert slices and slices == mpeg_slices(b)
        print(f"MPEG-2 {kind}: {len(slices)} unchanged slices")
        if kind == "main-b":
            gops = mpeg_gops(a)
            assert gops == mpeg_gops(b)
            types = [t for g in gops for t, _ in g]
            fc_a, fc_b = mpeg_fcodes(a), mpeg_fcodes(b)
            assert len(types) == len(fc_a) == len(fc_b)
            assert all(x == y for t, x, y in zip(types, fc_a, fc_b) if t == 3)
            print(f"MPEG-2 Main: {types.count(3)} B pictures, same GOP order/TR and B f_code")


if __name__ == "__main__":
    main()
