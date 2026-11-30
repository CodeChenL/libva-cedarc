"""Independent fixture reader; does not feed any stream data to the packer."""
from pathlib import Path
import re
import sys


class Bits:
    def __init__(self, data):
        self.bits = "".join(f"{b:08b}" for b in data)
        self.pos = 0

    def take(self, n):
        end = self.pos + n
        assert end <= len(self.bits)
        value = int(self.bits[self.pos : end], 2) if n else 0
        self.pos = end
        return value

    def marker(self):
        assert self.take(1) == 1


def resolution(bits):
    bits.take(1)  # random_accessible_vol
    assert bits.take(8) == 1  # Simple Object Type
    if bits.take(1):
        assert bits.take(4) == 1
        bits.take(3)
    assert bits.take(4) == 1  # fixture uses square pixels
    if bits.take(1):
        assert bits.take(2) == 1
        bits.take(1)  # low_delay
        assert bits.take(1) == 0  # no VBV
    assert bits.take(2) == 0  # rectangular
    bits.marker()
    return bits.take(16)


def pictures(path):
    raw = Path(path).read_bytes()
    codes = list(re.finditer(rb"\x00\x00\x01(.)", raw, re.S))
    clock = seconds = 0
    for i, start in enumerate(codes):
        end = codes[i + 1].start() if i + 1 < len(codes) else len(raw)
        data = raw[start.end() : end]
        code = start[1][0]
        if code == 0x20:
            clock = resolution(Bits(data))
        elif code == 0xB6:
            assert clock
            bits = Bits(data)
            kind = bits.take(2)
            assert kind in (0, 1)
            while bits.take(1):
                seconds += 1
            bits.marker()
            tick = bits.take(max(1, (clock - 1).bit_length()))
            assert tick < clock
            bits.marker()
            bits.marker()  # vop_coded
            rounding = bits.take(1) if kind else 0
            dc_threshold = bits.take(3)
            quant = bits.take(5)
            fcode = bits.take(3) if kind else 0
            size, phase = len(data) - bits.pos // 8, bits.pos % 8
            yield (
                (kind, phase, quant, size, data[-1]),
                (rounding, dc_threshold, fcode, bits.bits[bits.pos :]),
                (clock, seconds * clock + tick),
            )


def main():
    a, b = (list(pictures(path)) for path in sys.argv[1:3])
    trace = [(*map(int, v[:-1]), int(v[-1], 16))
             for v in (line.split() for line in Path(sys.argv[3]).read_text().splitlines())]
    assert len(a) == len(b) == len(trace) == int(sys.argv[4])
    assert sum(x[0][0] for x in a) > 1 and any(not x[0][0] for x in a)
    for (src, payload_a, ta), (dst, payload_b, tb), va in zip(a, b, trace):
        assert src == dst == (va[0], *va[2:])
        assert payload_a == payload_b
        assert tb[0] == 25
    ticks = [x[2][1] for x in b]
    assert all(x < y for x, y in zip(ticks, ticks[1:]))
    if a[0][2][0] != 25:
        assert any(x[2] != y[2] for x, y in zip(a, b))
    print(f"{len(a)} VOPs: unchanged macroblocks/stuffing, "
          f"VA bit phases {sorted(set(x[0][1] for x in a))}, "
          f"source/rebuilt clocks {a[0][2][0]} Hz / 25 Hz")


if __name__ == "__main__":
    main()
