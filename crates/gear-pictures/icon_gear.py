#!/usr/bin/env python3
"""Draws gears/icons/gear.svg: a gear in isometric view in the style of SolidCraft's own 3D
tool icons (grey sides, one blue face, dark outline). The gear's axis lies along the
isometric x axis, so its blue face is one of the three isometric planes.
Run: python3 crates/gear-pictures/icon_gear.py [out.svg]"""
import math, sys
Z, RO, RI, RB, T = 10, 27.0, 20.0, 7.0, 13.0   # teeth, tip radius, root radius, bore radius, thickness
OUT, LIGHT, DARK, MID = "#34465b", "#b8c3cf", "#8e9faf", "#e2e8ef"
FACE, HOLE, HOLE_IN = "#b9ddf8", "#236ead", "#328bd3"
C30, S30 = math.cos(math.radians(30)), 0.5

def iso(x, y, z):                       # +x right-down, +y left-down, +z up; the viewer is at (1, 1, 1)
    return ((x - y) * C30, (x + y) * S30 - z)

def ring(r_of):                         # points of a closed curve in the gear's own plane (y, z)
    return r_of

def outline():
    pts, p = [], 2 * math.pi / Z
    for i in range(Z):
        a = i * p
        for da, r in ((-0.30, RI), (-0.17, RO), (0.17, RO), (0.30, RI)):
            pts.append((r * math.cos(a + da * p), r * math.sin(a + da * p)))
    return pts

def circle(r, n=48):
    return [(r * math.cos(2 * math.pi * k / n), r * math.sin(2 * math.pi * k / n)) for k in range(n)]

pts = outline()
n = len(pts)
shapes = []                             # (kind, fill, stroke width, 2D points)
quads = []
for i in range(n):
    (y1, z1), (y2, z2) = pts[i], pts[(i + 1) % n]
    ny, nz = (z2 - z1), -(y2 - y1)      # outward normal in the (y, z) plane (outline runs counter-clockwise)
    if ny + nz <= 1e-9:                 # faces away from the viewer
        continue
    l = math.hypot(ny, nz)
    shade = MID if nz / l > 0.5 else (LIGHT if ny / l > 0.5 else DARK)   # up-facing lightest
    q = [iso(T / 2, y1, z1), iso(T / 2, y2, z2), iso(-T / 2, y2, z2), iso(-T / 2, y1, z1)]
    quads.append(((y1 + y2 + z1 + z2) / 2, shade, q))
for _, shade, q in sorted(quads, key=lambda t: t[0]):
    shapes.append((shade, 1.5, q))
shapes.append((FACE, 2.55, [iso(T / 2, y, z) for y, z in pts]))
bore = [iso(T / 2, y, z) for y, z in circle(RB)]
back = [iso(T / 2 - 4.0, y * 0.72, z * 0.72) for y, z in circle(RB)]

xs = [x for _, _, q in shapes for x, _ in q]; ys = [y for _, _, q in shapes for _, y in q]
s = 57.0 / max(max(xs) - min(xs), max(ys) - min(ys))
ox = 32 - s * (max(xs) + min(xs)) / 2; oy = 32 - s * (max(ys) + min(ys)) / 2
def f(v): return f"{v:.2f}".rstrip("0").rstrip(".")
def path(points): return "M" + "L".join(f"{f(ox + s * x)} {f(oy + s * y)}" for x, y in points) + "Z"

out = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">', "  <title>Gear</title>"]
for fill, w, q in shapes:
    out.append(f'  <path d="{path(q)}" fill="{fill}" stroke="{OUT}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round"/>')
out.append(f'  <path d="{path(bore)}" fill="{HOLE}"/>')
out.append(f'  <path d="{path(back)}" fill="{HOLE_IN}"/>')
out.append(f'  <path d="{path(bore)}" fill="none" stroke="{OUT}" stroke-width="2.55" stroke-linejoin="round" stroke-linecap="round"/>')
out.append("</svg>")
open(sys.argv[1] if len(sys.argv) > 1 else "gears/icons/gear.svg", "w").write("\n".join(out) + "\n")
