"""Makes a font's plain digits its tabular (fixed-width) ones.

egui can't switch on OpenType features, and with proportional digits a value
wobbles as it's dragged. This points the character map's 0-9 at the glyphs the
font's own `tnum` feature would use; nothing else changes.

    python3 -I tabular_digits.py IN.ttf OUT.ttf

Python 3 standard library only.
"""

import struct
import sys


def tables(d):
    n = struct.unpack(">H", d[4:6])[0]
    out = {}
    for i in range(n):
        tag, _, off, length = struct.unpack(">4sIII", d[12 + 16 * i : 28 + 16 * i])
        out[tag] = d[off : off + length]
    return out


def read_cmap(t):
    """The characters and glyphs of the font's format 12 subtable."""
    for i in range(struct.unpack(">H", t[2:4])[0]):
        _, _, off = struct.unpack(">HHI", t[4 + 8 * i : 12 + 8 * i])
        if struct.unpack(">H", t[off : off + 2])[0] != 12:
            continue
        groups = struct.unpack(">I", t[off + 12 : off + 16])[0]
        m = {}
        for g in range(groups):
            a, b, gid = struct.unpack(">III", t[off + 16 + 12 * g : off + 28 + 12 * g])
            for k in range(b - a + 1):
                m[a + k] = gid + k
        return m
    raise SystemExit("no format 12 character map")


def tnum(t):
    """The single substitutions of the `tnum` feature."""
    u16 = lambda o: struct.unpack(">H", t[o : o + 2])[0]
    features, lookups = u16(6), u16(8)
    which = set()
    for i in range(u16(features)):
        at = features + 2 + 6 * i
        if t[at : at + 4] == b"tnum":
            f = features + u16(at + 4)
            which |= {u16(f + 4 + 2 * k) for k in range(u16(f + 2))}
    subs = {}
    for w in sorted(which):
        at = lookups + u16(lookups + 2 + 2 * w)
        if u16(at) != 1:
            raise SystemExit("`tnum` isn't a single substitution")
        for k in range(u16(at + 4)):
            s = at + u16(at + 6 + 2 * k)
            c = s + u16(s + 2)
            if u16(c) == 1:
                covered = [u16(c + 4 + 2 * j) for j in range(u16(c + 2))]
            else:
                covered = []
                for j in range(u16(c + 2)):
                    a, b = u16(c + 4 + 6 * j), u16(c + 6 + 6 * j)
                    covered += range(a, b + 1)
            for j, g in enumerate(covered):
                if u16(s) == 1:
                    subs[g] = (g + u16(s + 4)) % 65536
                else:
                    subs[g] = u16(s + 6 + 2 * j)
    return subs


def runs(m):
    """Characters in a row with glyphs in a row: (first, last, glyph)."""
    out = []
    for c in sorted(m):
        if out and c == out[-1][1] + 1 and m[c] == out[-1][2] + c - out[-1][0]:
            out[-1][1] = c
        else:
            out.append([c, c, m[c]])
    return out


def write_cmap(m):
    segs = runs({c: g for c, g in m.items() if c < 0xFFFF}) + [[0xFFFF, 0xFFFF, 0]]
    n = len(segs)
    power = 1
    while power * 2 <= n:
        power *= 2
    body = b"".join(struct.pack(">H", s[1]) for s in segs) + b"\0\0"
    body += b"".join(struct.pack(">H", s[0]) for s in segs)
    body += b"".join(struct.pack(">H", (s[2] - s[0]) % 65536) for s in segs)
    body += b"\0\0" * n
    head = (2 * n, 2 * power, power.bit_length() - 1, 2 * (n - power))
    four = struct.pack(">HHHHHHH", 4, 14 + len(body), 0, *head) + body
    groups = runs(m)
    twelve = struct.pack(">HHIII", 12, 0, 16 + 12 * len(groups), 0, len(groups))
    twelve += b"".join(struct.pack(">III", *g) for g in groups)
    if len(four) > 65535:
        raise SystemExit("the character map is too big for format 4")
    a = 4 + 8 * 4
    b = a + len(four) + (-len(four)) % 4
    index = [(0, 3, a), (0, 4, b), (3, 1, a), (3, 10, b)]
    out = struct.pack(">HH", 0, 4) + b"".join(struct.pack(">HHI", *x) for x in index)
    return (out + four).ljust(b, b"\0") + twelve


def checksum(b):
    b = b + b"\0" * (-len(b) % 4)
    return sum(struct.unpack(">%dI" % (len(b) // 4), b)) % 2**32


def build(sfnt, ts):
    n = len(ts)
    power = 1
    while power * 2 <= n:
        power *= 2
    ts[b"head"] = ts[b"head"][:8] + b"\0\0\0\0" + ts[b"head"][12:]
    head = sfnt + struct.pack(
        ">HHHH", n, 16 * power, power.bit_length() - 1, 16 * (n - power)
    )
    at = 12 + 16 * n
    index, body = b"", b""
    for tag in sorted(ts):
        t = ts[tag]
        index += struct.pack(">4sIII", tag, checksum(t), at + len(body), len(t))
        body += t + b"\0" * (-len(t) % 4)
    d = bytearray(head + index + body)
    for i in range(n):
        tag, _, off, _ = struct.unpack(">4sIII", d[12 + 16 * i : 28 + 16 * i])
        if tag == b"head":
            d[off + 8 : off + 12] = struct.pack(
                ">I", (0xB1B0AFBA - checksum(bytes(d))) % 2**32
            )
    return bytes(d)


def main():
    d = open(sys.argv[1], "rb").read()
    ts = tables(d)
    m = read_cmap(ts[b"cmap"])
    subs = tnum(ts[b"GSUB"])
    for c in range(0x30, 0x3A):
        m[c] = subs.get(m[c], m[c])
    ts[b"cmap"] = write_cmap(m)
    out = build(d[:4], ts)
    if read_cmap(tables(out)[b"cmap"]) != m:
        raise SystemExit("the new character map doesn't read back")
    # Fixed-width indeed: every digit advances the same.
    hmtx = ts[b"hmtx"]
    wide = {struct.unpack(">H", hmtx[4 * m[c] : 4 * m[c] + 2])[0] for c in range(0x30, 0x3A)}
    if len(wide) != 1:
        raise SystemExit(f"the digits aren't one width: {sorted(wide)}")
    open(sys.argv[2], "wb").write(out)
    print(f"{len(out)} bytes, digits {wide.pop()} units wide")


main()
