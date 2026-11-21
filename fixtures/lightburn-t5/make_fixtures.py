#!/usr/bin/env python3
"""Writes the M0 T5 LightBurn import fixtures (run from this folder).

Same shapes three ways (SVG arcs, cubic Béziers, polylines) so LightBurn's
import of each can be compared, plus a layer/order sheet. Coordinates are mm,
written with 3 decimals (1 µm), LF line endings, paths only.
"""
import math

W, H = 120, 80
HEAD = ('<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}mm" height="{H}mm" viewBox="0 0 {W} {H}">\n')
TAIL = '</svg>\n'
RED = '#FF0000'  # LightBurn layer 02 (cut)
K = 4 * (math.sqrt(2) - 1) / 3  # cubic circle constant

def f(v):
    s = f"{v:.3f}".rstrip('0').rstrip('.')
    return '0' if s in ('-0', '') else s

def path(d, colour=RED, fill='none'):
    return f'  <path d="{d}" fill="{fill}" stroke="{colour}" stroke-width="0.1"/>\n'

# Shapes: circle Ø50 at (35,40); rounded rect 40x30 r=5 at (70..110, 25..55)
CX, CY, R = 35.0, 40.0, 25.0
X0, Y0, X1, Y1, RR = 70.0, 25.0, 110.0, 55.0, 5.0

def circle_arcs():
    return (f"M{f(CX+R)},{f(CY)} A{f(R)},{f(R)} 0 0 1 {f(CX-R)},{f(CY)} "
            f"A{f(R)},{f(R)} 0 0 1 {f(CX+R)},{f(CY)} Z")

def rrect_arcs():
    return (f"M{f(X0+RR)},{f(Y0)} H{f(X1-RR)} A{f(RR)},{f(RR)} 0 0 1 {f(X1)},{f(Y0+RR)} "
            f"V{f(Y1-RR)} A{f(RR)},{f(RR)} 0 0 1 {f(X1-RR)},{f(Y1)} H{f(X0+RR)} "
            f"A{f(RR)},{f(RR)} 0 0 1 {f(X0)},{f(Y1-RR)} V{f(Y0+RR)} A{f(RR)},{f(RR)} 0 0 1 {f(X0+RR)},{f(Y0)} Z")

def quarter(cx, cy, r, a0):
    """Cubic for the quarter arc from angle a0 to a0+90° (y down, clockwise on screen)."""
    p0 = (cx + r*math.cos(a0), cy + r*math.sin(a0))
    a1 = a0 + math.pi/2
    p3 = (cx + r*math.cos(a1), cy + r*math.sin(a1))
    t0 = (-math.sin(a0), math.cos(a0)); t1 = (-math.sin(a1), math.cos(a1))
    p1 = (p0[0] + K*r*t0[0], p0[1] + K*r*t0[1]); p2 = (p3[0] - K*r*t1[0], p3[1] - K*r*t1[1])
    return p0, f"C{f(p1[0])},{f(p1[1])} {f(p2[0])},{f(p2[1])} {f(p3[0])},{f(p3[1])}"

def circle_cubics():
    p0, _ = quarter(CX, CY, R, 0)
    segs = [quarter(CX, CY, R, i*math.pi/2)[1] for i in range(4)]
    return f"M{f(p0[0])},{f(p0[1])} " + " ".join(segs) + " Z"

def rrect_cubics():
    c = [(X1-RR, Y0+RR, -math.pi/2), (X1-RR, Y1-RR, 0), (X0+RR, Y1-RR, math.pi/2), (X0+RR, Y0+RR, math.pi)]
    d = f"M{f(X0+RR)},{f(Y0)} H{f(X1-RR)} {quarter(*c[0][:2], RR, c[0][2])[1]} V{f(Y1-RR)} "
    d += f"{quarter(*c[1][:2], RR, c[1][2])[1]} H{f(X0+RR)} {quarter(*c[2][:2], RR, c[2][2])[1]} V{f(Y0+RR)} "
    d += f"{quarter(*c[3][:2], RR, c[3][2])[1]} Z"
    return d

def arc_points(cx, cy, r, a0, a1, tol=0.03):
    step = 2*math.acos(1 - tol/r)
    n = max(1, math.ceil(abs(a1-a0)/step))
    return [(cx + r*math.cos(a0 + (a1-a0)*i/n), cy + r*math.sin(a0 + (a1-a0)*i/n)) for i in range(n+1)]

def poly(points):
    return "M" + " L".join(f"{f(x)},{f(y)}" for x, y in points) + " Z"

def circle_poly():
    return poly(arc_points(CX, CY, R, 0, 2*math.pi)[:-1])

def rrect_poly():
    pts = []
    for cx, cy, a0 in [(X1-RR, Y0+RR, -math.pi/2), (X1-RR, Y1-RR, 0), (X0+RR, Y1-RR, math.pi/2), (X0+RR, Y0+RR, math.pi)]:
        pts += arc_points(cx, cy, RR, a0, a0 + math.pi/2)
    return poly(pts)

def write(name, body):
    with open(name, 'w', newline='\n') as fh:
        fh.write(HEAD + body + TAIL)

write('t5-arcs.svg', path(circle_arcs()) + path(rrect_arcs()))
write('t5-cubics.svg', path(circle_cubics()) + path(rrect_cubics()))
write('t5-polylines.svg', path(circle_poly()) + path(rrect_poly()))

# Layers and order: numbered squares in file order 1..4 on colours 00 (filled, engrave), 01, 02, 03,
# laid out right-to-left so file order differs from any spatial optimisation.
layers = [('#000000', 'fill'), ('#0000FF', 'none'), ('#FF0000', 'none'), ('#00E000', 'none')]
body = ''
for i, (colour, fill) in enumerate(layers):
    x = 95 - i*25
    sq = f"M{f(x)},30 H{f(x+20)} V50 H{f(x)} Z"
    body += path(sq, colour, colour if fill == 'fill' else 'none')
write('t5-layers-order.svg', body)
print('wrote 4 fixtures')
