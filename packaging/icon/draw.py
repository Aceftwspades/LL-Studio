#!/usr/bin/env python3
"""LL Studio's icon: five layers of wood with a flower cut through each,
smaller and darker from layer to layer.

    python3 draw.py svg DIR     the drawings, one SVG each
    node render.js DIR          those at every size they're used at, as PNGs
    python3 draw.py files DIR   from those, the files the app is built with

There are two shapes: on a tile, as a Mac has them, and the round piece on its
own for Windows and Linux. Each has three drawings, with less in it the
smaller it's shown.
"""

import json
import math
import os
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
TAU = 2 * math.pi
# Half a turn between two of eight petals.
HALF = math.pi / 8

# From the back to the front.
WOOD = ["#6b4326", "#97663a", "#c08d55", "#dfb981", "#f4dfb6"]
# What shows through the middle: the app's own accent.
TEAL = "#0e7480"

# Which drawing is used at which sizes, in pixels.
SIZES = {
    "tile-full": [1024, 512, 256, 128],
    "tile-less": [64],
    "tile-least": [32, 16],
    "round-full": [256],
    "round-less": [64, 48],
    "round-least": [128, 40, 32, 24, 20, 16],
}
# The colour round the round one.
RIM = "#8a5a30"


def num(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def at(angle, r):
    """Clockwise from the top."""
    return r * math.sin(angle), -r * math.cos(angle)


def circle(r, x=0.0, y=0.0):
    a = num(r)
    return (
        f"M{num(x - r)} {num(y)}a{a} {a} 0 1 0 {num(2 * r)} 0"
        f"a{a} {a} 0 1 0 {num(-2 * r)} 0Z"
    )


def flower(notch, tip, side, turn=0.0):
    """Eight pointed petals in one opening: how far out they meet and how far
    their tips are, and the radius of their sides."""
    s = ""
    a = num(side)
    for k in range(8):
        mid = turn + k * TAU / 8
        x0, y0 = at(mid - HALF, notch)
        tx, ty = at(mid, tip)
        x1, y1 = at(mid + HALF, notch)
        if k == 0:
            s += f"M{num(x0)} {num(y0)}"
        s += f"A{a} {a} 0 0 1 {num(tx)} {num(ty)}A{a} {a} 0 0 1 {num(x1)} {num(y1)}"
    return s + "Z"


def blossom(out, lobe):
    """Eight round lobes in one opening."""
    a = num(lobe)
    d = out * math.cos(HALF) + math.sqrt(lobe**2 - (out * math.sin(HALF)) ** 2)
    pts = [at((k - 0.5) * TAU / 8, d) for k in range(8)]
    s = f"M{num(pts[0][0])} {num(pts[0][1])}"
    for k in range(8):
        x, y = pts[(k + 1) % 8]
        s += f"A{a} {a} 0 0 1 {num(x)} {num(y)}"
    return s + "Z"


def leaves(near, far, wide, turn):
    """Eight pointed slots on the spokes."""
    s = ""
    half = (far - near) / 2
    a = num((half**2 + (wide / 2) ** 2) / wide)
    for k in range(8):
        mid = turn + k * TAU / 8
        x0, y0 = at(mid, near)
        x1, y1 = at(mid, far)
        s += (
            f"M{num(x0)} {num(y0)}A{a} {a} 0 0 1 {num(x1)} {num(y1)}"
            f"A{a} {a} 0 0 1 {num(x0)} {num(y0)}Z"
        )
    return s


def dots(out, r):
    return "".join(circle(r, *at(k * TAU / 8, out)) for k in range(8))


def tile(half):
    """A square with a Mac's corners: they bend sooner than an arc and more
    gently, so there's no place where the straight side stops."""
    r = 0.45 * half
    # The top right corner, in its radius from there: left, then down.
    corner = [
        (1.528665, 0.0),
        (1.088493, 0.0),
        (0.868407, 0.0),
        (0.631494, 0.074911),
        (0.372824, 0.169060),
        (0.169060, 0.372824),
        (0.074911, 0.631494),
        (0.0, 0.868407),
        (0.0, 1.088493),
        (0.0, 1.528665),
    ]
    pts = [(half - x * r, y * r - half) for x, y in corner]
    s = ""
    for k in range(4):
        p = [f"{num(x)} {num(y)}" for x, y in pts]
        s += f"{'L' if k else 'M'}{p[0]}C{' '.join(p[1:4])}C{' '.join(p[4:7])}C{' '.join(p[7:])}"
        pts = [(-y, x) for x, y in pts]
    return s + "Z"


def full(q):
    """All five layers, with leaves and dots round the rim."""
    front = flower(210 * q, 304 * q, 235 * q)
    front += leaves(268 * q, 332 * q, 30 * q, HALF) + dots(328 * q, 8.5 * q)
    return under(q) + [(WOOD[4], front)]


def less(q):
    """The five layers, and nothing on the rim."""
    return under(q) + [(WOOD[4], flower(214 * q, 318 * q, 235 * q))]


def under(q):
    return [
        (WOOD[0], flower(40 * q, 72 * q, 52 * q)),
        (WOOD[1], flower(78 * q, 134 * q, 92 * q, HALF)),
        (WOOD[2], flower(122 * q, 196 * q, 140 * q)),
        (WOOD[3], flower(168 * q, 252 * q, 185 * q, HALF)),
    ]


def least(q):
    """Three layers with more between their tones."""
    return [
        ("#7a4a26", blossom(40 * q, 24 * q)),
        ("#c08d55", flower(112 * q, 172 * q, 140 * q, HALF)),
        ("#fbe9c6", flower(196 * q, 300 * q, 235 * q)),
    ]


def drawing(layers, r, on_tile, shadow, grain=0.0, edge=0.0, light=False, rim=None):
    """`shadow`: right, down, how soft and how dark, of a layer on the next."""
    dx, dy, soft, dark = shadow
    o = [
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='-512 -512 1024 1024'>",
        "<defs>",
        "<linearGradient id='ground' x1='0' y1='0' x2='0' y2='1'>"
        "<stop offset='0' stop-color='#1b98a4'/><stop offset='1' stop-color='#06505b'/>"
        "</linearGradient>",
        "<linearGradient id='light' x1='.15' y1='0' x2='.85' y2='1'>"
        "<stop offset='0' stop-color='#fff' stop-opacity='.28'/>"
        "<stop offset='.5' stop-color='#fff' stop-opacity='0'/>"
        "<stop offset='1' stop-color='#5a2f0c' stop-opacity='.22'/></linearGradient>",
        "<filter id='layer' x='-20%' y='-20%' width='140%' height='140%'>"
        f"<feDropShadow dx='{dx}' dy='{dy}' stdDeviation='{soft}' "
        f"flood-color='#1d0e03' flood-opacity='{dark}'/></filter>",
        "<filter id='piece' x='-20%' y='-20%' width='140%' height='140%'>"
        "<feDropShadow dx='6' dy='14' stdDeviation='14' flood-color='#021b20' "
        "flood-opacity='.55'/></filter>",
        "<filter id='tile' x='-20%' y='-20%' width='140%' height='140%'>"
        "<feDropShadow dx='0' dy='12' stdDeviation='14' flood-color='#000' "
        "flood-opacity='.5'/></filter>",
        "<filter id='grain' x='0' y='0' width='100%' height='100%'>"
        "<feTurbulence type='fractalNoise' baseFrequency='0.0035 0.11' numOctaves='3' seed='4'/>"
        "<feColorMatrix values='0 0 0 0 .32  0 0 0 0 .17  0 0 0 0 .05  0 0 0 -2.2 1.35'/>"
        "</filter>",
        f"<clipPath id='disc'><path d='{circle(r)}'/></clipPath>",
        "</defs>",
    ]
    if on_tile:
        o.append(f"<path d='{tile(412)}' fill='url(#ground)' filter='url(#tile)'/>")
        o.append(
            f"<path d='{tile(409)}' fill='none' stroke='#fff' stroke-opacity='.2' stroke-width='5'/>"
        )
    under_it = " filter='url(#piece)'" if on_tile else ""
    o.append(f"<path d='{circle(r)}' fill='{TEAL}'{under_it}/>")
    o.append("<g clip-path='url(#disc)'>")
    for k, (color, holes) in enumerate(layers):
        d = circle(r) + holes
        # Its shadow is a larger disc's, so none falls in from the rim.
        wide = circle(r + 60) + holes
        o.append(
            f"<path d='{wide}' fill-rule='evenodd' fill='{color}' filter='url(#layer)'/>"
        )
        if grain:
            o.append(
                f"<clipPath id='l{k}'><path d='{d}' clip-rule='evenodd'/></clipPath>"
                f"<rect clip-path='url(#l{k})' x='-512' y='-512' width='1024' height='1024' "
                f"filter='url(#grain)' opacity='{grain}'/>"
            )
        if light and k + 1 == len(layers):
            o.append(f"<path d='{d}' fill-rule='evenodd' fill='url(#light)'/>")
        if edge:
            o.append(
                f"<path d='{d}' fill='none' stroke='#4a2a12' stroke-opacity='{edge}' stroke-width='2.5'/>"
            )
    o.append("</g>")
    color, wide, strong = rim or ("#fff3d8", 3, 0.55)
    o.append(
        f"<path d='{circle(r - wide / 2)}' fill='none' stroke='{color}' "
        f"stroke-opacity='{strong}' stroke-width='{wide}'/>"
    )
    o.append("</svg>\n")
    return "\n".join(o)


def drawings():
    # The round ones are this much larger.
    k = 500 / 352
    return {
        "tile-full": drawing(
            full(1.0), 352, True, (9, 15, 11, 0.6), grain=0.3, edge=0.35, light=True
        ),
        "tile-less": drawing(
            less(1.02), 360, True, (9, 15, 11, 0.6), grain=0.15, edge=0.2, light=True
        ),
        "tile-least": drawing(least(1.08), 376, True, (6, 16, 10, 0.6)),
        # Seen on a light taskbar as well as on a dark one.
        "round-full": drawing(
            full(k),
            500,
            False,
            (12, 20, 15, 0.6),
            grain=0.3,
            edge=0.35,
            light=True,
            rim=(RIM, 6, 0.6),
        ),
        "round-less": drawing(
            less(k),
            502,
            False,
            (12, 20, 15, 0.6),
            grain=0.15,
            edge=0.2,
            light=True,
            rim=(RIM, 14, 0.6),
        ),
        "round-least": drawing(least(k), 506, False, (8, 22, 14, 0.6), rim=(RIM, 26, 0.7)),
    }


def png(px, size):
    """What the window shows is shrunk from this one, each colour by itself: a
    clear pixel has the rim's colour, or the edge would come out dark."""
    rim = bytes(int(RIM[i : i + 2], 16) for i in (1, 3, 5)) + b"\0"
    dots = [px[i : i + 4] for i in range(0, len(px), 4)]
    dots = [d if d[3] else rim for d in dots]
    rows = b"".join(b"\0" + b"".join(dots[y * size : (y + 1) * size]) for y in range(size))

    def chunk(kind, data):
        crc = zlib.crc32(kind + data)
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", crc)

    head = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + b"".join(
        chunk(kind, data)
        for kind, data in ((b"IHDR", head), (b"IDAT", zlib.compress(rows, 9)), (b"IEND", b""))
    )


def dib(px, size):
    """A picture as a .ico has the smaller ones: rows from the bottom, blue
    first, then a mask that nobody reads any more."""
    rows = [px[y * size * 4 : (y + 1) * size * 4] for y in range(size)]
    body = b"".join(
        b"".join(bytes((r[i + 2], r[i + 1], r[i], r[i + 3])) for i in range(0, len(r), 4))
        for r in reversed(rows)
    )
    mask = bytes(((size + 31) // 32) * 4 * size)
    head = struct.pack("<IiiHHIIiiII", 40, size, 2 * size, 1, 32, 0, 0, 0, 0, 0, 0)
    return head + body + mask


def ico(images):
    head = struct.pack("<HHH", 0, 1, len(images))
    offset = len(head) + 16 * len(images)
    for size, data in images:
        side = size % 256
        head += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    return head + b"".join(data for _, data in images)


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("svg", "files"):
        sys.exit(__doc__)
    what, folder = sys.argv[1:]
    if what == "svg":
        os.makedirs(folder, exist_ok=True)
        for name, svg in drawings().items():
            with open(os.path.join(folder, f"{name}.svg"), "w", encoding="utf-8") as f:
                f.write(svg)
        with open(os.path.join(folder, "sizes.json"), "w", encoding="utf-8") as f:
            json.dump(SIZES, f)
        return
    of = {}
    for name, sizes in SIZES.items():
        for size in sizes:
            of[name.split("-")[0], size] = os.path.join(folder, f"{name}-{size}")

    def read(shape, size, kind):
        with open(f"{of[shape, size]}.{kind}", "rb") as f:
            return f.read()

    def put(path, data):
        path = os.path.join(REPO, path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)
        print(f"{os.path.relpath(path, REPO)}: {len(data)} bytes")

    # packaging/macos/bundle.sh makes the .icns of these.
    for size in (16, 32, 64, 128, 256, 512, 1024):
        put(f"packaging/macos/icon/{size}.png", read("tile", size, "png"))
    # The exe's own, by crates/ll-app/build.rs. The large one is a PNG.
    images = [(256, read("round", 256, "png"))]
    images += [(size, dib(read("round", size, "rgba"), size)) for size in (64, 48, 40, 32, 24, 20, 16)]
    put("crates/ll-app/assets/icon/ll-studio.ico", ico(images))
    # The window's (crates/ll-app/src/app_icon.rs).
    put("crates/ll-app/assets/icon/window.png", png(read("round", 128, "rgba"), 128))


if __name__ == "__main__":
    main()
