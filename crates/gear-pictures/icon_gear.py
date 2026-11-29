#!/usr/bin/env python3
"""Draws gears/icons/gear.svg: a tilted gear in the style of SolidCraft's own 3D tool
icons (grey sides, one blue face, dark outline). Run: python3 crates/gear-pictures/icon_gear.py"""
import math, sys
Z, RO, RI, RB = 10, 27.0, 20.5, 7.5      # teeth, tip radius, root radius, bore radius
K, T = 0.56, 11.0                         # vertical squash of the face, thickness in px
CX, CY = 32.0, 24.5
OUT, LIGHT, DARK, MID = "#34465b", "#b8c3cf", "#8e9faf", "#e2e8ef"
FACE, HOLE, HOLE_IN = "#b9ddf8", "#236ead", "#328bd3"

def outline():
    pts = []
    p = 2 * math.pi / Z
    for i in range(Z):
        a = i * p + math.radians(90)
        for da, r in ((-0.30, RI), (-0.17, RO), (0.17, RO), (0.30, RI)):
            pts.append((r * math.cos(a + da * p * 1.0), r * math.sin(a + da * p * 1.0)))
    return pts

def proj(x, y, dz=0.0):
    return (CX + x, CY + y * K + dz)

def f(v): return f"{v:.2f}".rstrip("0").rstrip(".")
def path(points, close=True): return "M" + "L".join(f"{f(x)} {f(y)}" for x, y in points) + ("Z" if close else "")

pts = outline()
n = len(pts)
out = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">', "  <title>Gear</title>"]
quads = []
for i in range(n):
    (x1, y1), (x2, y2) = pts[i], pts[(i + 1) % n]
    nx, ny = (y2 - y1), -(x2 - x1)          # outward normal (outline runs counter-clockwise in y-down)
    if ny <= 0:                              # faces away from the viewer: hidden behind the face
        continue
    shade = DARK if nx > 0.25 * math.hypot(nx, ny) else (LIGHT if nx < -0.25 * math.hypot(nx, ny) else MID)
    q = [proj(x1, y1), proj(x2, y2), proj(x2, y2, T), proj(x1, y1, T)]
    quads.append(((y1 + y2) / 2, shade, q))
for _, shade, q in sorted(quads, key=lambda t: t[0]):
    out.append(f'  <path d="{path(q)}" fill="{shade}" stroke="{OUT}" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round"/>')
top = [proj(x, y) for x, y in pts]
out.append(f'  <path d="{path(top)}" fill="{FACE}" stroke="{OUT}" stroke-width="2.55" stroke-linejoin="round" stroke-linecap="round"/>')
rx, ry = RB, RB * K
out.append(f'  <path d="M{f(CX-rx)} {f(CY)}A{f(rx)} {f(ry)} 0 1 0 {f(CX+rx)} {f(CY)}A{f(rx)} {f(ry)} 0 1 0 {f(CX-rx)} {f(CY)}Z" fill="{HOLE}"/>')
ix, iy = rx * 0.74, ry * 0.62
out.append(f'  <path d="M{f(CX-ix)} {f(CY+1.6)}A{f(ix)} {f(iy)} 0 1 0 {f(CX+ix)} {f(CY+1.6)}A{f(ix)} {f(iy)} 0 1 0 {f(CX-ix)} {f(CY+1.6)}Z" fill="{HOLE_IN}"/>')
out.append(f'  <path d="M{f(CX-rx)} {f(CY)}A{f(rx)} {f(ry)} 0 1 0 {f(CX+rx)} {f(CY)}A{f(rx)} {f(ry)} 0 1 0 {f(CX-rx)} {f(CY)}Z" fill="none" stroke="{OUT}" stroke-width="2.55" stroke-linejoin="round" stroke-linecap="round"/>')
out.append("</svg>")
open(sys.argv[1] if len(sys.argv) > 1 else "gears/icons/gear.svg", "w").write("\n".join(out) + "\n")
