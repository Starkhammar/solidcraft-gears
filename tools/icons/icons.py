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
import json, math, os, sys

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


def rot(points, t):
    if t == 0:
        return points
    c, s = math.cos(t), math.sin(t)
    return [(a * c - b * s, a * s + b * c) for a, b in points]


def shade(n, shades):
    l = math.hypot(*n)
    top, left, rest = shades
    return top if n[2] / l > 0.5 else (left if n[1] / l > 0.5 else rest)


def prism(contours, frame, w0, w1, sides=GREY, cap=FACE, cap_at=None, smooth=()):
    """Shapes of a prism: its visible sides back to front, then its cap.

    contours: closed outlines in (u, v), the outer one counter-clockwise, holes clockwise. The
    contours whose indices are in smooth (circles) draw each run of equally shaded sides as one
    band. cap: the cap's fill, or None for no cap; the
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
            quads.append((depth, fills[run[0]], [iso(*p) for p in q3]))
    shapes = [(fill, EDGE, q) for _, fill, q in sorted(quads, key=lambda t: t[0])]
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


# ---------------------------------------------------------------- true 3D solids
# The helical, herringbone and double helical gears (and the gears that show their teeth slanted)
# are real solids: the outline at several sections along the axis, each turned by the twist there,
# joined by small quads, closed by end faces. Faces turned away from the viewer are left out; the
# rest are put in exact back-to-front order by a BSP tree (a face is split where another face's
# plane cuts it). A face is outlined only along its silhouette and sharp creases: an edge whose
# neighbour is turned away, missing, or meets it at more than CREASE degrees.

VIEW = (1.0, 1.0, 1.0)
CREASE = 24.0
EPS = 1e-6


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def unit(a):
    l = math.sqrt(dot(a, a))
    return (a[0] / l, a[1] / l, a[2] / l)


def newell(pts):
    """The unit normal of a polygon (Newell's method): counter-clockwise seen from its front."""
    n = [0.0, 0.0, 0.0]
    for (x1, y1, z1), (x2, y2, z2) in zip(pts, pts[1:] + pts[:1]):
        n[0] += (y1 - y2) * (z1 + z2)
        n[1] += (z1 - z2) * (x1 + x2)
        n[2] += (x1 - x2) * (y1 + y2)
    return unit(n)


class Face:
    """A planar polygon of a solid: points, fill, outline width, and per edge whether it is
    outlined (edge k runs from point k to k + 1)."""
    def __init__(self, pts, fill, width, normal=None):
        self.pts, self.fill, self.width = pts, fill, width
        self.n = normal or newell(pts)
        self.d = dot(self.n, pts[0])
        self.lines = [False] * len(pts)
        self.layer = 0.0


def solid(contours, frame, sections, sides=GREY, caps=(FACE, FACE), fill_of=None, edge=EDGE, bold=BOLD):
    """Faces of a twisted prism. contours: closed outlines in (u, v), outer counter-clockwise,
    holes clockwise. sections: (w, turn) along the axis in increasing w. caps: the fills of the
    end faces at the first and the last section (None: open). fill_of(c, i): the fill of the sides
    on edge i of contour c, or None for the shade of their normal. edge, bold: the outline widths
    of the sides and of a blue end face."""
    faces = []
    along = dot(frame.w, VIEW)                  # how far a section at w lies towards the viewer
    for pts in contours:
        n = len(pts)
        ring = [[frame.world(*p, w) for p in rot(pts, t)] for w, t in sections]
        for j in range(len(sections) - 1):
            for i in range(n):
                k = (i + 1) % n
                q = [ring[j + 1][i], ring[j + 1][k], ring[j][k], ring[j][i]]
                (a1, b1), (a2, b2) = rot(pts, (sections[j][1] + sections[j + 1][1]) / 2)[i], \
                    rot(pts, (sections[j][1] + sections[j + 1][1]) / 2)[k]
                outward = frame.vec(b2 - b1, -(a2 - a1), 0)
                normal = newell(q)
                if dot(normal, outward) < 0:
                    q, normal = q[::-1], tuple(-c for c in normal)
                fill = (fill_of(contours.index(pts), i) if fill_of else None) or shade(normal, sides)
                face = Face(q, fill, edge, normal)
                face.layer = along * (sections[j][0] + sections[j + 1][0]) / 2
                faces.append(face)
    for (w, t), fill, sign in ((sections[0], caps[0], -1), (sections[-1], caps[1], 1)):
        if fill is None:
            continue
        for c, pts in enumerate(contours):
            if c:                       # a hole in a cap is drawn by the caller (a bore)
                continue
            poly = [frame.world(*p, w) for p in rot(pts, t)]
            normal = unit(frame.vec(0, 0, sign))
            if dot(newell(poly), normal) < 0:
                poly = poly[::-1]
            face = Face(poly, fill, bold if fill == FACE else edge, normal)
            face.layer = along * w + sign * abs(along) * 1e-3   # just outside the end slab
            faces.append(face)
    return faces


def key(p):
    return tuple(round(c, 4) for c in p)


def mark_lines(faces):
    """Mark the edges to outline: silhouette (no neighbour, or one turned away) and creases."""
    owners = {}
    for f in faces:
        for k in range(len(f.pts)):
            a, b = key(f.pts[k]), key(f.pts[(k + 1) % len(f.pts)])
            owners.setdefault(frozenset((a, b)), []).append(f)
    for f in faces:
        for k in range(len(f.pts)):
            a, b = key(f.pts[k]), key(f.pts[(k + 1) % len(f.pts)])
            others = [g for g in owners[frozenset((a, b))] if g is not f]
            if not others:
                f.lines[k] = True
                continue
            g = others[0]
            if dot(g.n, VIEW) <= EPS:
                f.lines[k] = True
            elif math.degrees(math.acos(max(-1.0, min(1.0, dot(f.n, g.n))))) > CREASE:
                f.lines[k] = True


def split(face, n, d):
    """The parts of a face in front of and behind the plane n.p = d (None where there is none)."""
    pts, m = face.pts, len(face.pts)
    side = [dot(n, p) - d for p in pts]
    if all(s >= -EPS for s in side):
        return face, None
    if all(s <= EPS for s in side):
        return None, face
    front, back = [], []
    for k in range(m):
        a, b, sa, sb = pts[k], pts[(k + 1) % m], side[k], side[(k + 1) % m]
        if sa >= -EPS:
            front.append(a)
        if sa <= EPS:
            back.append(a)
        if (sa > EPS and sb < -EPS) or (sa < -EPS and sb > EPS):
            t = sa / (sa - sb)
            c = (a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), a[2] + t * (b[2] - a[2]))
            front.append(c)
            back.append(c)
    parts = []
    for ps in (front, back):
        g = Face(ps, face.fill, face.width, face.n)
        g.lines = edge_flags(face, ps)
        parts.append(g)
    return parts[0], parts[1]


def edge_flags(face, ps):
    """Outline flags for a part of a face: an edge of the part keeps the flag of the face's edge
    it lies on; an edge along a cut is not outlined."""
    flags = []
    m = len(face.pts)
    for k in range(len(ps)):
        a, b = ps[k], ps[(k + 1) % len(ps)]
        flag = False
        for e in range(m):
            p, q = face.pts[e], face.pts[(e + 1) % m]
            if on_segment(a, p, q) and on_segment(b, p, q):
                flag = face.lines[e]
                break
        flags.append(flag)
    return flags


def on_segment(x, p, q):
    pq, px = sub(q, p), sub(x, p)
    l2 = dot(pq, pq)
    if l2 < 1e-12:
        return False
    t = dot(px, pq) / l2
    if t < -1e-6 or t > 1 + 1e-6:
        return False
    c = (p[0] + t * pq[0] - x[0], p[1] + t * pq[1] - x[1], p[2] + t * pq[2] - x[2])
    return dot(c, c) < 1e-8


def straddles(face, n, d):
    side = [dot(n, p) - d for p in face.pts]
    return min(side) < -EPS and max(side) > EPS


def bsp_order(faces):
    """The faces back to front for a viewer far along VIEW."""
    if not faces:
        return []
    def cuts(r):                        # how many faces the plane of r would split
        return sum(1 for f in faces if f is not r and straddles(f, r.n, r.d))
    root = min(faces, key=cuts)
    rest = [f for f in faces if f is not root]
    here, front, back = [root], [], []
    for f in rest:
        if abs(dot(f.n, root.n)) > 1 - 1e-9 and abs(dot(root.n, f.pts[0]) - root.d) < EPS:
            here.append(f)
            continue
        a, b = split(f, root.n, root.d)
        if a is not None:
            front.append(a)
        if b is not None:
            back.append(b)
    if dot(root.n, VIEW) > 0:
        return bsp_order(back) + here + bsp_order(front)
    return bsp_order(front) + here + bsp_order(back)


def scene(faces, project=None):
    """Shapes for the svg writer: the visible faces in order, each filled, then its outlined edges.

    All faces belong to solids on one axis. A face's layer is the slab between two sections (or
    an end face just outside it), measured towards the viewer: slabs are parted by planes across
    the axis, so they are drawn in layer order, and only the faces within a slab need the BSP tree."""
    mark_lines(faces)
    seen = [f for f in faces if dot(f.n, VIEW) > EPS]
    layers = {}
    for f in seen:
        layers.setdefault(round(f.layer, 6), []).append(f)
    ordered = [g for layer in sorted(layers) for g in bsp_order(layers[layer])]
    shapes = []
    for f in ordered:
        pts = [(project or iso)(*p) for p in f.pts]
        if all(f.lines):
            shapes.append((f.fill, f.width, pts, "outlined"))
            continue
        # a hairline of the face's own colour hides the seams with its neighbours (its own outlined
        # edges are drawn after it)
        shapes.append((f.fill, None, pts, "seam"))
        runs, m = [], len(pts)
        start = next((k for k in range(m) if not f.lines[k - 1]), None)
        if start is None:
            continue
        for k in list(range(start, m)) + list(range(0, start)):
            if f.lines[k]:
                if runs and runs[-1][-1] == pts[k]:
                    runs[-1].append(pts[(k + 1) % m])
                else:
                    runs.append([pts[k], pts[(k + 1) % m]])
        for r in runs:
            shapes.append(("none", f.width, r, "open"))
    return compacted(shapes)


def hull(pts):
    """The convex hull of points, counter-clockwise (monotone chain)."""
    pts = sorted(set(pts))
    if len(pts) < 3:
        return pts
    def half(seq):
        h = []
        for p in seq:
            while len(h) >= 2 and (h[-1][0] - h[-2][0]) * (p[1] - h[-2][1]) - (h[-1][1] - h[-2][1]) * (p[0] - h[-2][0]) <= 0:
                h.pop()
            h.append(p)
        return h
    lower, upper = half(pts), half(pts[::-1])
    return lower[:-1] + upper[:-1]


def apart(a, b, margin):
    """Whether two convex hulls lie more than margin apart (a separating axis exists)."""
    for poly in (a, b):
        n = len(poly)
        for k in range(n if n > 2 else 1):
            (x1, y1), (x2, y2) = poly[k], poly[(k + 1) % n]
            axes = [(y2 - y1, x1 - x2)] + ([(x2 - x1, y2 - y1)] if n == 2 else [])
            for ax, ay in axes:
                l = math.hypot(ax, ay)
                if l < 1e-12:
                    continue
                pa = [(x * ax + y * ay) / l for x, y in a]
                pb = [(x * ax + y * ay) / l for x, y in b]
                if min(pb) - max(pa) > margin or min(pa) - max(pb) > margin:
                    return True
    return False


def compacted(shapes, margin=0.8):
    """The shapes as few paths: a shape joins the last path of its style (fill, outline width,
    kind) when it can be moved back to it past only shapes it does not touch on screen (their
    convex hulls lie more than margin apart, room for the strokes); the picture is the same, as
    only overlapping shapes depend on their order."""
    out = []                            # [fill, width, rings, kind, hulls]
    for fill, w, pts, kind in shapes:
        h = hull(pts)
        for e in reversed(out):
            if e[:2] == [fill, w] and e[3] == kind:
                e[2].append(pts)
                e[4].append(h)
                break
            if any(not apart(g, h, margin) for g in e[4]):
                out.append([fill, w, [pts], kind, [h]])
                break
        else:
            out.append([fill, w, [pts], kind, [h]])
    return [tuple(e[:4]) for e in out]


# ---------------------------------------------------------------- the icons

def icon_gear():
    return "Gear", gear(AXIS_X)


# The four gear types are the plugin's own gears: module 2, 13 teeth, pressure angle 20, bore 6,
# no root fillet; spur and helical 14 wide, herringbone 14 wide, double helical 16 wide with a 3 mm
# groove; helix angle 30, right hand (the default). Each was built headless by the plugin, exported
# as a mesh and reduced to its tooth outline, its bore and the turn of its section up the face width
# (tools/icons/meshes/derive.py says how); here it is rebuilt as a solid from that and drawn lying
# flat, seen as SolidCraft's isometric view shows it. That view is not mirrored (iso() above is:
# +x runs right-down there), so a right-hand gear shows its near teeth leaning as in SolidCraft.

MESHES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "meshes")
TIP_FILL, FLANK_FILL, ROOT_FILL = MID, LIGHT, DARK
SIDE_LINE, TOP_LINE = 1.3, 1.8


def view(x, y, z):
    """SolidCraft's isometric view from (1, 1, 1) with +z up: +x runs left-down, +y right-down."""
    return ((y - x) * C30, (x + y) * S30 - z)


def simplified(pts, tol):
    """The closed outline with points dropped while it stays within tol (Douglas-Peucker)."""
    def dp(seq):
        if len(seq) < 3:
            return seq
        (x1, y1), (x2, y2) = seq[0], seq[-1]
        dx, dy = x2 - x1, y2 - y1
        l = math.hypot(dx, dy) or 1e-9
        far, k = max((abs(dy * (x - x1) - dx * (y - y1)) / l, k) for k, (x, y) in enumerate(seq))
        if far <= tol:
            return [seq[0], seq[-1]]
        return dp(seq[:k + 1])[:-1] + dp(seq[k:])
    pts = [p for k, p in enumerate(pts) if math.dist(p, pts[k - 1]) > 1e-4]
    start = max(range(len(pts)), key=lambda k: math.hypot(*pts[k]))   # a tip corner: kept
    ring = pts[start:] + pts[:start]
    half = max(range(len(ring)), key=lambda k: math.dist(ring[k], ring[0]))   # kept too
    return dp(ring[:half + 1])[:-1] + dp(ring[half:] + [ring[0]])[:-1]


def chosen(secs, most=math.radians(16)):
    """Of the measured sections (height, turn) of one row: its ends, the heights where the turn
    changes direction (a herringbone's apex), and enough between them that no slab turns more
    than most (a slab's sides then stay nearly flat)."""
    keep = [secs[0]]
    for k in range(1, len(secs) - 1):
        before, after = secs[k][1] - secs[k - 1][1], secs[k + 1][1] - secs[k][1]
        kink = before * after < 0 and min(abs(before), abs(after)) > math.radians(0.5)
        if kink or abs(secs[k + 1][1] - keep[-1][1]) > most:
            keep.append(secs[k])
    return keep + [secs[-1]]


def plugin_gear(name, tol=0.3):
    """The faces of a plugin gear (tools/icons/meshes/<name>.json), centred on the origin, and
    its bore radius and top height."""
    data = json.load(open(os.path.join(MESHES, name + ".json")))
    pts = simplified([tuple(p) for p in data["outline"]], tol)
    radii = [math.hypot(*p) for p in pts]
    tip, root = max(radii), min(radii)
    def fill_of(c, i):
        (x1, y1), (x2, y2) = pts[i], pts[(i + 1) % len(pts)]
        r = math.hypot((x1 + x2) / 2, (y1 + y2) / 2)
        return TIP_FILL if r > tip - 0.3 else ROOT_FILL if r < root + 0.3 else FLANK_FILL
    h = data["height"]
    frame = Frame((0.0, 0.0, -h / 2), (1, 0, 0), (0, 1, 0), (0, 0, 1))
    faces = []
    rows = data["rows"]
    for k, (a, b) in enumerate(rows):
        secs = [s for s in data["sections"] if a - 1e-6 <= s[0] <= b + 1e-6]
        secs = chosen(secs)
        caps = (None, FACE if k == len(rows) - 1 else ROOT_FILL)
        faces += solid([pts], frame, [tuple(s) for s in secs], caps=caps, fill_of=fill_of,
                       edge=SIDE_LINE, bold=TOP_LINE)
    if len(rows) == 2:                  # the groove between the rows
        faces += solid([circle(data["groove_radius"], 52)], frame, [(rows[0][1], 0.0), (rows[1][0], 0.0)],
                       caps=(None, None), fill_of=lambda c, i: ROOT_FILL, edge=SIDE_LINE)
    return faces, data["bore"], h / 2


def plugin_icon(title, name):
    faces, rb, top = plugin_gear(name)
    rim = [view(rb * math.cos(a), rb * math.sin(a), top) for a in (2 * math.pi * k / 40 for k in range(40))]
    bore_shapes = [(HOLE, None, rim), ("none", TOP_LINE, rim)]
    return title, scene(faces, view) + bore_shapes, 1


def icon_spur():
    return plugin_icon("Spur gear", "spur")


def icon_helical():
    return plugin_icon("Helical gear", "helical")


def icon_herringbone():
    return plugin_icon("Herringbone gear", "herringbone")


def icon_double_helical():
    return plugin_icon("Double helical gear", "double-helical")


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

def svg(title, shapes, digits=2):
    """The icon: shapes are (fill, outline width or None, points) closed; (fill, None, rings,
    "seam") faces of a 3D solid without outline; ("none", width, rings, "open") open lines.
    Points are (x, y), or a list of rings."""
    def f(v):
        return f"{v:.{digits}f}".rstrip("0").rstrip(".")
    def rings(pts):
        return pts if pts and isinstance(pts[0], list) else [pts]
    every = [p for shape in shapes if shape[0] != "none" for r in rings(shape[2]) for p in r]
    xs, ys = [x for x, _ in every], [y for _, y in every]
    s = 57.0 / max(max(xs) - min(xs), max(ys) - min(ys))
    ox, oy = 32 - s * (max(xs) + min(xs)) / 2, 32 - s * (max(ys) + min(ys)) / 2
    def path(pts, close=True):
        z = "Z" if close else ""
        return "".join("M" + "L".join(f"{f(ox + s * x)} {f(oy + s * y)}" for x, y in r) + z for r in rings(pts))
    out = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">', f"  <title>{title}</title>"]
    for shape in shapes:
        fill, w, pts = shape[:3]
        tag = shape[3] if len(shape) > 3 else None
        d = path(pts, close=tag != "open")
        if tag == "seam":                   # a 3D face without outline: a hairline of its own colour
            out.append(f'  <path d="{d}" fill="{fill}" stroke="{fill}" stroke-width="0.5" stroke-linejoin="round"/>')  # hides the seams
        elif w is None:
            out.append(f'  <path d="{d}" fill="{fill}"/>')
        elif tag == "open":
            out.append(f'  <path d="{d}" fill="none" stroke="{OUT}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round"/>')
        else:
            out.append(f'  <path d="{d}" fill="{fill}" stroke="{OUT}" stroke-width="{w}" stroke-linejoin="round" stroke-linecap="round"/>')
    out.append("</svg>")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    out_dir = sys.argv[1] if len(sys.argv) > 1 else "gears/icons"
    os.makedirs(out_dir, exist_ok=True)
    for name, draw in ICONS.items():
        with open(os.path.join(out_dir, name + ".svg"), "w") as fh:
            fh.write(svg(*draw()))
