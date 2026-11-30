#!/usr/bin/env python3
"""Draws every icon of the Gears plugin (gears/icons/*.svg) in one style: SolidCraft's own 3D tool
icons, an isometric view with grey sides, one blue face and a dark outline.

Each icon is a small scene of bodies in world space (+x right-down, +y left-down, +z up; the viewer
is at (1, 1, 1)). A body is a prism: a closed outline in its own plane (u, v) swept along its axis
w. The sides facing the viewer are shaded by their normal (up
lightest, +y mid, the rest dark) and drawn back to front, then the cap facing the viewer. Bodies are
drawn in the order the icon lists them. The scene is fitted to 57 of the 64 units.

The app draws no paint inherited from the <svg> root: every element names its own fill, and its own
stroke when it has an outline. Colours come from the icon palette only.

Run: python3 tools/icons/icons.py [out_dir]   (default gears/icons)"""
import math, os, sys

OUT, LIGHT, DARK, MID = "#34465b", "#b8c3cf", "#8e9faf", "#e2e8ef"
FACE, HOLE, HOLE_IN, WHITE = "#b9ddf8", "#236ead", "#328bd3", "#ffffff"
GREY = (MID, LIGHT, DARK)               # side shades: up-facing, +y-facing, the rest
C30, S30 = math.cos(math.radians(30)), 0.5
EDGE, BOLD = 1.5, 2.55                  # outline widths: side quads, faces

def iso(x, y, z):                       # +x right-down, +y left-down, +z up; the viewer is at (1, 1, 1)
    return ((x - y) * C30, (x + y) * S30 - z)


class Frame:
    """A body's own axes in world space: u, v span its outline's plane, w is its axis."""
    def __init__(self, origin=(0.0, 0.0, 0.0), u=(0, 1, 0), v=(0, 0, 1), w=(1, 0, 0)):
        self.o, self.u, self.v, self.w = origin, u, v, w

    def world(self, a, b, c):
        return tuple(self.o[i] + a * self.u[i] + b * self.v[i] + c * self.w[i] for i in range(3))

    def vec(self, a, b, c):
        return tuple(a * self.u[i] + b * self.v[i] + c * self.w[i] for i in range(3))

    def at(self, a, b, c):
        return iso(*self.world(a, b, c))


AXIS_X = Frame()                                         # blue face to the right-front
AXIS_Z = Frame(u=(1, 0, 0), v=(0, 1, 0), w=(0, 0, 1))    # blue face on top


def moved(frame, origin):
    return Frame(origin, frame.u, frame.v, frame.w)


def shade(n, shades):
    l = math.hypot(*n)
    top, left, rest = shades
    return top if n[2] / l > 0.5 else (left if n[1] / l > 0.5 else rest)


def prism(contours, frame, w0, w1, sides=GREY, cap=FACE, cap_at=None, smooth=(), marks=None):
    """Shapes of a prism: its visible sides back to front, then its cap.

    contours: closed outlines in (u, v), the outer one counter-clockwise, holes clockwise. The
    contours whose indices are in smooth (circles) draw each run of equally shaded sides as one
    band. marks(i): polygons drawn over the side from point i to i + 1 of the first contour, as
    (fill, [(u, v, w) points]), drawn right after that side. cap: the cap's fill, or None for no cap; the
    cap is drawn at w1 (cap_at overrides) when w points at the viewer, else at w0."""
    quads = []
    for c, pts in enumerate(contours):
        n = len(pts)
        seen = []
        for i in range(n):
            (a1, b1), (a2, b2) = pts[i], pts[(i + 1) % n]
            na, nb = (b2 - b1), -(a2 - a1)              # outward normal in (u, v) for a ccw outline
            normal = frame.vec(na, nb, 0)
            if sum(normal) > 1e-9:                      # faces the viewer
                seen.append((i, shade(normal, sides)))
        fills = dict(seen)
        runs = [[i] for i, _ in seen]
        if c in smooth and seen:                        # join neighbours of one shade into bands
            runs = []
            for i, fill in seen:
                if runs and runs[-1][-1] == i - 1 and fills[runs[-1][-1]] == fill:
                    runs[-1].append(i)
                else:
                    runs.append([i])
            if len(runs) > 1 and runs[0][0] == 0 and runs[-1][-1] == n - 1 and fills[0] == fills[n - 1]:
                runs[0] = runs.pop() + runs[0]
        for run in runs:
            ends = run + [(run[-1] + 1) % n]
            q3 = [frame.world(*pts[i], w1) for i in ends] + [frame.world(*pts[i], w0) for i in ends[::-1]]
            depth = sum(sum(p) for p in q3) / len(q3)
            lines = [(fill, EDGE, [frame.at(*p) for p in poly]) for fill, poly in marks(run[0])] if marks and c == 0 else []
            quads.append((depth, fills[run[0]], [iso(*p) for p in q3], lines))
    shapes = []
    for _, fill, q, lines in sorted(quads, key=lambda t: t[0]):
        shapes += [(fill, EDGE, q)] + lines
    if cap is not None:
        toward = sum(frame.w) > 0
        w = cap_at if cap_at is not None else (w1 if toward else w0)
        shapes.append((cap, BOLD, [[frame.at(a, b, w) for a, b in pts] for pts in contours]))
    return shapes


def bore(frame, w, r, depth=4.0):
    """A round hole in a cap at w: the hole, its far wall seen inside, its rim."""
    rim = [frame.at(a, b, w) for a, b in circle(r)]
    inner = [frame.at(a * 0.72, b * 0.72, w - depth) for a, b in circle(r)]
    return [(HOLE, None, rim), (HOLE_IN, None, inner), ("none", BOLD, rim)]


def circle(r, n=48):
    return [(r * math.cos(2 * math.pi * k / n), r * math.sin(2 * math.pi * k / n)) for k in range(n)]


def gear_outline(z, ro, ri, phase=0.0, tip=0.17, root=0.30):
    """A spur gear's outline, counter-clockwise: z trapezoid teeth, tip ro, root ri; a tooth's
    centre at the angle phase, its tip and root half widths in pitches. Point 4k + 1 to 4k + 2 is
    the top of tooth k."""
    pts, p = [], 2 * math.pi / z
    for i in range(z):
        a = i * p + phase
        for da, r in ((-root, ri), (-tip, ro), (tip, ro), (root, ri)):
            pts.append((r * math.cos(a + da * p), r * math.sin(a + da * p)))
    return pts


def ring_inner(z, ri, rt, phase=0.0):
    """The toothed hole of a ring gear, clockwise: z teeth pointing in, root ri, tip rt."""
    pts, p = [], 2 * math.pi / z
    for i in range(z):
        a = i * p + phase
        for da, r in ((-0.30, ri), (-0.17, rt), (0.17, rt), (0.30, ri)):
            pts.append((r * math.cos(a + da * p), r * math.sin(a + da * p)))
    return pts[::-1]


def gear(frame, z=10, ro=27.0, ri=20.0, t=13.0, rb=7.0, phase=0.0):
    """A gear on its axis w, centred at the frame's origin, blue face at +t/2, with a bore."""
    pts = gear_outline(z, ro, ri, phase)
    return prism([pts], frame, -t / 2, t / 2) + (bore(frame, t / 2, rb) if rb else [])


def cone(base, frame, w0, w1, shades):
    """The visible faces of a pyramid from a base outline at w0 to a point on the axis at w1."""
    apex, foot = frame.world(0.0, 0.0, w1), frame.world(0.0, 0.0, w0)
    faces = []
    n = len(base)
    for i in range(n):
        p1, p2 = frame.world(*base[i], w0), frame.world(*base[(i + 1) % n], w0)
        e1 = [p2[k] - p1[k] for k in range(3)]
        e2 = [apex[k] - p1[k] for k in range(3)]
        normal = (e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0])
        out = [(p1[k] + p2[k]) / 2 - foot[k] for k in range(3)]
        if sum(normal[k] * out[k] for k in range(3)) < 0:   # point it away from the axis
            normal = tuple(-c for c in normal)
        if sum(normal) <= 1e-9:
            continue
        depth = sum(p1) + sum(p2) + sum(apex)
        faces.append((depth, shade(normal, shades), [iso(*p) for p in (p1, p2, apex)]))
    return [(fill, EDGE, q) for _, fill, q in sorted(faces, key=lambda t: t[0])]


def ccw(pts):
    """The outline counter-clockwise in its own (u, v)."""
    area = sum(a1 * b2 - a2 * b1 for (a1, b1), (a2, b2) in zip(pts, pts[1:] + pts[:1]))
    return pts if area > 0 else pts[::-1]


# ---------------------------------------------------------------- the icons

def icon_gear():
    return "Gear", gear(AXIS_X)


# The gear types share one body: 6 big teeth on a thick gear. A helical gear is told by a dark
# stripe across each tooth top along the tooth line, not by a twisted body: an icon is a sign, and
# the straight body keeps its sides in a plain back-to-front order.
TYPE = dict(z=6, ro=27.0, ri=17.0, tip=0.21, root=0.33)
STRIPE = 0.34                           # a stripe's width, as a share of the tooth top


def typed_gear(frame, w0, w1, marks=None, cap=FACE, groove=0.0):
    """The type icons' gear from w0 to w1, marks(p1, p2) on each tooth top, and a dark groove of
    that width round the middle of every side."""
    pts = gear_outline(TYPE["z"], TYPE["ro"], TYPE["ri"], tip=TYPE["tip"], root=TYPE["root"])
    wm, g = (w0 + w1) / 2, groove / 2
    def on_top(i):                      # point 4k + 1 to 4k + 2 is the top of tooth k
        p1, p2 = pts[i], pts[(i + 1) % len(pts)]
        band = [(HOLE, [(*p1, wm + g), (*p2, wm + g), (*p2, wm - g), (*p1, wm - g)])] if groove else []
        return (marks(p1, p2) if marks and i % 4 == 1 else []) + band
    return prism([pts], frame, w0, w1, marks=on_top, cap=cap)


def stripe(p1, p2, s0, wa, s1, wb):
    """A dark stripe across a tooth top from p1 to p2: its centre line runs from the share s0 of
    the top at wa to s1 at wb."""
    at = lambda s, w: (p1[0] + s * (p2[0] - p1[0]), p1[1] + s * (p2[1] - p1[1]), w)
    h = STRIPE / 2
    clamp = lambda s: min(1.0, max(0.0, s))
    return (OUT, [at(clamp(s0 - h), wa), at(clamp(s0 + h), wa), at(clamp(s1 + h), wb), at(clamp(s1 - h), wb)])


def right(w0, w1):
    """A right-hand tooth line from w1 to w0: on screen it runs clockwise of the axis on the
    visible side, as a right-hand thread rises to the right with its axis upright (the manual's
    Helix angle and hand)."""
    return lambda p1, p2: [stripe(p1, p2, STRIPE / 2, w1, 1 - STRIPE / 2, w0)]


def left(w0, w1):
    return lambda p1, p2: [stripe(p1, p2, 1 - STRIPE / 2, w1, STRIPE / 2, w0)]


def chevron(w0, w1):
    """A V: a right-hand line in the front half meeting a left-hand line in the back half."""
    wm = (w0 + w1) / 2
    return lambda p1, p2: right(wm, w1)(p1, p2) + left(w0, wm)(p1, p2)


def icon_spur():
    t = 20.0
    return "Spur gear", typed_gear(AXIS_X, -t / 2, t / 2) + bore(AXIS_X, t / 2, 6.0)


def icon_helical():
    t = 30.0
    return "Helical gear", typed_gear(AXIS_X, -t / 2, t / 2, right(-t / 2, t / 2)) + bore(AXIS_X, t / 2, 6.0)


def icon_herringbone():
    t = 32.0
    return "Herringbone gear", typed_gear(AXIS_X, -t / 2, t / 2, chevron(-t / 2, t / 2)) + bore(AXIS_X, t / 2, 6.0)


def icon_double_helical():
    # the herringbone's V split by a dark groove round the middle
    t, gap = 34.0, 7.0
    marks = lambda p1, p2: right(gap / 2, t / 2)(p1, p2) + left(-t / 2, -gap / 2)(p1, p2)
    return "Double helical gear", typed_gear(AXIS_X, -t / 2, t / 2, marks, groove=gap) + bore(AXIS_X, t / 2, 6.0)


def icon_ring():
    outer = circle(28.0, 64)
    inner = ring_inner(10, 21.5, 15.5)
    return "Ring gear", prism([outer, inner], AXIS_X, -6.5, 6.5, smooth=(0,))


def icon_rack():
    length, base, tooth, pitch, n = 56.0, 9.0, 8.0, 11.0, 5
    top = []                            # (u, v): u along the rack (world +y), v up
    for i in range(n):
        c = -length / 2 + pitch / 2 + i * pitch
        top += [(c - 0.32 * pitch, base), (c - 0.17 * pitch, base + tooth),
                (c + 0.17 * pitch, base + tooth), (c + 0.32 * pitch, base)]
    outline = [(-length / 2, 0.0), (length / 2, 0.0), (length / 2, base)] + top[::-1] + [(-length / 2, base)]
    return "Rack", prism([ccw(outline)], AXIS_X, -6.5, 6.5)


def pair(r1, z1, r2, z2, t=12.0, rb1=5.0, rb2=4.0):
    """Two gears on parallel axes (x), side by side on the screen, teeth interleaved."""
    d = r1 + r2                                       # pitch radii touch
    dirn = (-1 / math.sqrt(1.25), -0.5 / math.sqrt(1.25))   # (y, z) that runs to the right on screen
    c2 = (dirn[0] * d, dirn[1] * d)
    toward = math.atan2(dirn[1], dirn[0])
    g1 = gear(AXIS_X, z=z1, ro=r1 + 3.5, ri=r1 - 3.5, t=t, rb=rb1, phase=toward)
    g2 = gear(moved(AXIS_X, (0.0, c2[0], c2[1])), z=z2, ro=r2 + 3.5, ri=r2 - 3.5, t=t, rb=rb2,
              phase=toward + math.pi + math.pi / z2)
    # the nearer one (larger y + z) last
    return (g1 + g2) if (c2[0] + c2[1]) > 0 else (g2 + g1)


def icon_mesh():
    return "Meshes with", pair(20.0, 9, 20.0, 9)


def icon_mate():
    return "Mate", pair(24.0, 11, 13.0, 6, rb2=3.5)


def icon_crossed():
    # one gear standing (axis x, blue face right-front), its partner lying flat (axis z, blue face
    # up) to its upper right: their axes cross at right angles, the line between them along y
    ra, rb = 18.0, 13.0
    d = ra + rb
    standing = gear(AXIS_X, z=9, ro=ra + 3.5, ri=ra - 3.5, t=11.0, rb=5.0, phase=math.pi)
    lying = gear(moved(AXIS_Z, (0.0, -d, 0.0)), z=7, ro=rb + 3.5, ri=rb - 3.5, t=9.0, rb=4.0,
                 phase=math.pi / 2 + math.pi / 7)
    return "Meshes with, crossed axes", lying + standing


def icon_shaft():
    # two gears lying flat, stacked on one upright shaft that shows between and above them
    shaft = lambda w0, w1, cap: prism([circle(4.5, 32)], AXIS_Z, w0, w1, cap=cap, smooth=(0,))
    big = gear(moved(AXIS_Z, (0.0, 0.0, -11.0)), z=10, ro=26.0, ri=20.0, t=7.0, rb=0)
    small = gear(moved(AXIS_Z, (0.0, 0.0, 11.0)), z=7, ro=15.0, ri=10.5, t=7.0, rb=0)
    return "On the same shaft", big + shaft(-7.5, 7.5, None) + small + shaft(14.5, 26.0, WHITE)


def icon_edit():
    t = 12.0
    g = gear(AXIS_X, z=8, ro=24.0, ri=17.0, t=t, rb=5.0)
    # a pencil lying on the blue face, from the upper right down to its tip at the lower left
    y, z = 1 / C30, 0.5 / C30 - 1.0                   # (0, y, z) runs to the lower left on screen
    w = (0.0, y / math.hypot(y, z), z / math.hypot(y, z))
    frame = Frame((t / 2 + 4.5, -7.0, -5.0), (1.0, 0.0, 0.0), (0.0, -w[2], w[1]), w)
    half = 4.5
    sq = [(-half, -half), (half, -half), (half, half), (-half, half)]
    end = prism([sq], frame, -36.0, -28.0, sides=(MID, LIGHT, DARK), cap=MID, cap_at=-36.0)
    body = prism([sq], frame, -28.0, 12.0, sides=(FACE, HOLE_IN, HOLE), cap=None)
    lead = 0.4
    tip = cone(sq, frame, 12.0, 26.0, (WHITE, WHITE, LIGHT))
    tip += cone([(a * lead, b * lead) for a, b in sq], frame, 26.0 - 14.0 * lead, 26.0, (OUT, OUT, OUT))
    return "Edit", g + end + body + tip


def icon_list():
    g = gear(moved(AXIS_X, (0.0, 15.0, 0.0)), z=7, ro=12.0, ri=8.5, t=6.0, rb=3.5)
    bars = []
    for z in (14.0, 0.0, -14.0):                      # three rows beside it, in the plane of its face
        bars += prism([[(-38.0, z - 3.0), (-3.0, z - 3.0), (-3.0, z + 3.0), (-38.0, z + 3.0)]], AXIS_X, -3.0, 3.0)
    return "List", g + bars


def icon_manual():
    # an open book lying flat, its spine along world x, each half rising slightly from the spine
    W, L, T, lift = 22.0, 30.0, 4.0, math.radians(16)
    shapes = []
    for side in (+1, -1):                             # +1: the left half (+y), -1: the right half
        u = (0.0, side * math.cos(lift), math.sin(lift))   # across the page, away from the spine
        v = (0.0, -side * math.sin(lift), math.cos(lift))  # the page's normal, up
        frame = Frame((0.0, 0.0, 0.0), u, v, (1.0, 0.0, 0.0))
        cover = [(0.0, -1.5), (W + 1.5, -1.5), (W + 1.5, 0.0), (0.0, 0.0)]
        pages = [(0.0, 0.0), (W, 0.0), (W, T), (0.0, T)]
        shapes += prism([ccw(cover)], frame, -L / 2 - 1.5, L / 2 + 1.5, sides=(HOLE_IN, HOLE_IN, HOLE), cap=HOLE)
        shapes += prism([ccw(pages)], frame, -L / 2, L / 2, sides=(WHITE, MID, LIGHT), cap=MID)
        if side == 1:                                 # lines of text on the left page
            for k in range(4):
                c = -L / 2 + 6.0 + k * 6.0
                shapes.append(("none", EDGE, [frame.at(4.0, T, c), frame.at(W - 4.0, T, c)]))
        else:                                         # the gear's outline on the right page
            g = gear_outline(8, 9.0, 6.5)
            shapes.append((FACE, EDGE, [frame.at(W / 2 + a, T, b) for a, b in g]))
    return "Manual", shapes


ICONS = {"gear": icon_gear, "spur": icon_spur, "helical": icon_helical, "herringbone": icon_herringbone,
         "double-helical": icon_double_helical, "ring": icon_ring, "rack": icon_rack, "mesh": icon_mesh,
         "crossed": icon_crossed, "shaft": icon_shaft, "mate": icon_mate, "edit": icon_edit,
         "list": icon_list, "manual": icon_manual}


# ---------------------------------------------------------------- the SVG

def f(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


def svg(title, shapes):
    def rings(pts):
        return pts if pts and isinstance(pts[0], list) else [pts]
    every = [p for fill, w, pts in shapes if fill != "none" for r in rings(pts) for p in r]
    xs, ys = [x for x, _ in every], [y for _, y in every]
    s = 57.0 / max(max(xs) - min(xs), max(ys) - min(ys))
    ox, oy = 32 - s * (max(xs) + min(xs)) / 2, 32 - s * (max(ys) + min(ys)) / 2
    def path(pts):
        return "".join("M" + "L".join(f"{f(ox + s * x)} {f(oy + s * y)}" for x, y in r) + "Z" for r in rings(pts))
    out = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">', f"  <title>{title}</title>"]
    for fill, w, pts in shapes:
        if w is None:
            out.append(f'  <path d="{path(pts)}" fill="{fill}"/>')
        else:
            out.append(f'  <path d="{path(pts)}" fill="{fill}" stroke="{OUT}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round"/>')
    out.append("</svg>")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    out_dir = sys.argv[1] if len(sys.argv) > 1 else "gears/icons"
    os.makedirs(out_dir, exist_ok=True)
    for name, draw in ICONS.items():
        with open(os.path.join(out_dir, name + ".svg"), "w") as fh:
            fh.write(svg(*draw()))
