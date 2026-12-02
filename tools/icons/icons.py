#!/usr/bin/env python3
"""Draws every icon of the Gearwright plugin (gears/icons/*.svg) in one style: SolidCraft's own 3D tool
icons, an isometric view with grey sides, one blue face and a dark outline.

Each icon is a small scene of bodies in world space (+x right-down, +y left-down, +z up; the viewer
is at (1, 1, 1)). A body is a prism: a closed outline in its own plane (u, v) swept along its axis
w. The sides facing the viewer are shaded by their normal (up
lightest, +y mid, the rest dark) and drawn back to front, then the cap facing the viewer. Bodies are
drawn in the order the icon lists them. The scene is fitted to 57 of the 64 units.

The app draws no paint inherited from the <svg> root: every element names its own fill, and its own
stroke when it has an outline. Colours come from the icon palette only.

Run: python3 tools/icons/icons.py [out_dir]   (default gears/icons)
     python3 tools/icons/icons.py --options A|B [out_dir]   (one-colour option icons: options.py)"""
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
        self.rank = None                # a worm's face: its place in the worm's own order


def solid(contours, frame, sections, sides=GREY, caps=(FACE, FACE), fill_of=None, edge=EDGE, bold=BOLD):
    """Faces of a twisted prism. contours: closed outlines in (u, v), outer counter-clockwise,
    holes clockwise. sections: (w, turn) along the axis in increasing w. caps: the fills of the
    end faces at the first and the last section (None: open). fill_of(c, i): the fill of the sides
    on edge i of contour c, or None for the shade of their normal. edge, bold: the outline widths
    of the sides and of a blue end face."""
    faces = []
    along = dot(frame.w, VIEW)                  # how far a section at w lies towards the viewer
    base = dot(frame.o, frame.w)                # where w = 0 lies along the axis line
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
                face.layer = along * (base + (sections[j][0] + sections[j + 1][0]) / 2)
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
            face.layer = along * (base + w) + sign * abs(along) * 1e-3   # just outside the end slab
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
        g.rank = face.rank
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
    return drawn(ordered_faces(faces), project)


def ordered_faces(faces):
    """The faces turned to the viewer, back to front (one axis: slabs, a BSP tree within each)."""
    seen = [f for f in faces if dot(f.n, VIEW) > EPS]
    layers = {}
    for f in seen:
        layers.setdefault(round(f.layer, 6), []).append(f)
    return [g for layer in sorted(layers) for g in bsp_order(layers[layer])]


def bodies_scene(bodies, project):
    """Shapes for solids on different axes: each body ordered on its own axis, then the two
    orders merged so that wherever faces of different bodies overlap on screen the farther is
    drawn first (the depth of their planes at a point of the overlap decides), and faces of one
    body that overlap keep their order. Raises if no such order exists."""
    for faces in bodies:
        mark_lines(faces)
    lists = [ordered_faces(faces) for faces in bodies]
    hulls = {id(f): pieces(f, project) for l in lists for f in l}
    after = {id(f): set() for l in lists for f in l}          # faces that must come after f
    before = {id(f): 0 for l in lists for f in l}
    def must(a, b):
        if id(b) not in after[id(a)]:
            after[id(a)].add(id(b))
            before[id(b)] += 1
    for l in lists:                     # within a body: overlapping faces keep their order
        for k, a in enumerate(l):
            for b in l[k + 1:]:
                if overlap(hulls[id(a)], hulls[id(b)]):
                    must(a, b)
    for i in range(len(lists)):
        for j in range(i + 1, len(lists)):
            for a in lists[i]:
                for b in lists[j]:
                    point = overlap(hulls[id(a)], hulls[id(b)])
                    if point is None:
                        continue
                    if depth_at(a, point) < depth_at(b, point):
                        must(a, b)
                    else:
                        must(b, a)
    faces = {id(f): f for l in lists for f in l}
    rank = {id(f): k for l in lists for k, f in enumerate(l)}
    ready = sorted((k for k in faces if before[k] == 0), key=lambda k: rank[k])
    out = []
    while ready:
        k = ready.pop(0)
        out.append(faces[k])
        for m in after[k]:
            before[m] -= 1
            if before[m] == 0:
                ready.append(m)
        ready.sort(key=lambda k: rank[k])
    if len(out) != len(faces):
        raise ValueError("the bodies' faces overlap in a cycle")
    return drawn(out, project)


def pieces(face, project):
    """The face on screen as convex pieces: itself when convex, else (an end face of a gear,
    star-shaped about its centre) the fan of triangles from its centre."""
    pts = [project(*p) for p in face.pts]
    n = len(pts)
    turns = [(pts[(k + 1) % n][0] - pts[k][0]) * (pts[(k + 2) % n][1] - pts[k][1])
             - (pts[(k + 1) % n][1] - pts[k][1]) * (pts[(k + 2) % n][0] - pts[k][0]) for k in range(n)]
    if all(t >= -1e-9 for t in turns) or all(t <= 1e-9 for t in turns):
        return [hull(pts)]
    c = (sum(x for x, _ in pts) / n, sum(y for _, y in pts) / n)
    return [hull([c, pts[k], pts[(k + 1) % n]]) for k in range(n)]


def overlap(a, b):
    """A point where two faces' convex pieces overlap on screen, or None."""
    for pa in a:
        for pb in b:
            if len(pa) < 3 or len(pb) < 3 or apart(pa, pb, 0.0):
                continue
            point = inside_both(pa, pb)
            if point is not None:
                return point
    return None


def inside_both(a, b):
    """A point inside two convex polygons that overlap (the centre of their intersection)."""
    poly = a
    for k in range(len(b)):
        (x1, y1), (x2, y2) = b[k], b[(k + 1) % len(b)]
        side = lambda p: (x2 - x1) * (p[1] - y1) - (y2 - y1) * (p[0] - x1)
        cut = []
        for m in range(len(poly)):
            p, q = poly[m], poly[(m + 1) % len(poly)]
            sp, sq = side(p), side(q)
            if sp >= 0:
                cut.append(p)
            if (sp >= 0) != (sq >= 0):
                t = sp / (sp - sq)
                cut.append((p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])))
        poly = cut
        if len(poly) < 3:
            return None
    area = sum(x1 * y2 - x2 * y1 for (x1, y1), (x2, y2) in zip(poly, poly[1:] + poly[:1])) / 2
    if abs(area) < 1e-6:
        return None
    return (sum(x for x, _ in poly) / len(poly), sum(y for _, y in poly) / len(poly))


def depth_at(face, point):
    """How far towards the viewer the face's plane lies at a point of the screen (view())."""
    sx, sy = point
    x = (2 * sy / 3 - sx / C30) / 2
    y = (2 * sy / 3 + sx / C30) / 2
    p0 = (x, y, -2 * sy / 3)                # on the screen point's line of sight
    return (face.d - dot(face.n, p0)) / dot(face.n, VIEW)


def drawn(ordered, project):
    """The shapes of ordered faces: each filled, then its outlined edges."""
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
GROOVE_FILL = OUT                       # a double helical gear's groove: dark, it reads as a gap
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


AZIMUTH = math.radians(float(os.environ.get("ICON_AZIMUTH", "105")))


def standing(height, centre=(0.0, 0.0, 0.0), azimuth=None):
    """The frame that stands a plugin gear on edge: its axis (the plugin's z) horizontal at the
    azimuth (from +x towards +y), its blue upper face out along it, its first face up; the gear's
    middle at centre. A rotation, so a right hand stays a right hand."""
    a = AZIMUTH if azimuth is None else azimuth
    w = (math.cos(a), math.sin(a), 0.0)
    u = (0.0, 0.0, 1.0)
    v = (math.sin(a), -math.cos(a), 0.0)
    origin = tuple(centre[k] - w[k] * height / 2 for k in range(3))
    return Frame(origin, u, v, w)


def load(name):
    return json.load(open(os.path.join(MESHES, name + ".json")))


def plugin_gear(data, frame, tol=0.3, most=math.radians(16)):
    """The faces of a plugin gear (data from tools/icons/meshes/<name>.json) in the frame (its
    origin the centre of the gear's lower face, w its axis), and the shapes of its bore."""
    pts = simplified([tuple(p) for p in data["outline"]], tol)
    radii = [math.hypot(*p) for p in pts]
    tip, root = max(radii), min(radii)
    def fill_of(c, i):
        (x1, y1), (x2, y2) = pts[i], pts[(i + 1) % len(pts)]
        r = math.hypot((x1 + x2) / 2, (y1 + y2) / 2)
        return TIP_FILL if r > tip - 0.3 else ROOT_FILL if r < root + 0.3 else FLANK_FILL
    faces = []
    rows = data["rows"]
    for k, (a, b) in enumerate(rows):
        secs = chosen([s for s in data["sections"] if a - 1e-6 <= s[0] <= b + 1e-6], most)
        caps = (None, FACE if k == len(rows) - 1 else GROOVE_FILL)
        faces += solid([pts], frame, [tuple(s) for s in secs], caps=caps, fill_of=fill_of,
                       edge=SIDE_LINE, bold=TOP_LINE)
    if len(rows) == 2:                  # the groove between the rows
        faces += solid([circle(data["groove_radius"], 52)], frame, [(rows[0][1], 0.0), (rows[1][0], 0.0)],
                       caps=(None, None), fill_of=lambda c, i: GROOVE_FILL, edge=SIDE_LINE)
    rb, h = data["bore"], data["height"]
    rim = [view(*frame.world(rb * math.cos(t), rb * math.sin(t), h)) for t in (2 * math.pi * k / 40 for k in range(40))]
    return faces, [(HOLE, None, rim), ("none", TOP_LINE, rim)]


def plugin_icon(title, name):
    data = load(name)
    faces, bore_shapes = plugin_gear(data, standing(data["height"]))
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


def pair_icon(title, name, tol=0.3):
    """A pair of the plugin's gears on parallel axes, one placed by mate (meshes with) from the
    other, from one mesh (tools/icons/meshes/<name>.json): stood up like the type icons and turned
    about their axis so that the partner sits to the right on screen. On parallel axes the slabs
    of both order them together."""
    data = load(name)
    first, second = data["gears"]
    stand = standing(first["height"])
    toward = second["frame"]["origin"]                # the partner's centre, from the first's
    def screen_angle(t):
        c, s_ = math.cos(t), math.sin(t)
        d = tuple(toward[0] * (c * stand.u[k] + s_ * stand.v[k]) + toward[1] * (-s_ * stand.u[k] + c * stand.v[k])
                  for k in range(3))
        sx, sy = view(*d)
        return math.atan2(sy, sx)
    t = min((math.radians(k) for k in range(360)), key=lambda t: abs(screen_angle(t) - math.radians(12)))
    c, s_ = math.cos(t), math.sin(t)
    u = tuple(c * stand.u[k] + s_ * stand.v[k] for k in range(3))
    v = tuple(-s_ * stand.u[k] + c * stand.v[k] for k in range(3))
    place = Frame(stand.o, u, v, stand.w)            # a rotation about the axis: still a true mesh
    faces, bores = [], []
    for g in data["gears"]:
        f = g["frame"]
        frame = Frame(place.world(*f["origin"]), place.vec(*f["u"]), place.vec(*f["v"]), place.vec(*f["w"]))
        body, bore_shapes = plugin_gear(g, frame, tol=tol)
        faces += body
        bores += bore_shapes
    return title, scene(faces, view) + bores, 1


def icon_mesh():
    # the plugin's spur gear (module 2, 13 teeth, 8 wide, bore 5) and its mate partner of 13 teeth
    return pair_icon("Meshes with", "mesh")


def icon_mate():
    # the plugin's spur gear of 20 teeth and its mate partner of 11 teeth (module 2, 8 wide)
    return pair_icon("Mate", "mate")


def icon_crossed():
    # The plugin's crossed pair: a right-hand helical gear (module 2, 12 teeth, helix 45, 12 wide,
    # bore 5) and the partner mate places on crossed axes (the same gear; shaft angle 90), from one
    # mesh (tools/icons/meshes/crossed.json). The pair is turned as one so that the first gear
    # stands like the type icons; the partner then lies above it, its axis across.
    data = load("crossed")
    first = data["gears"][0]
    place = standing(first["height"], centre=(0.0, 0.0, -12.0))     # the plugin's world, stood up
    shapes, bodies = [], []
    for g in data["gears"]:
        f = g["frame"]
        frame = Frame(place.world(*f["origin"]), place.vec(*f["u"]), place.vec(*f["v"]), place.vec(*f["w"]))
        faces, bore_shapes = plugin_gear(g, frame, tol=0.45, most=math.radians(21))   # drawn smaller
        bodies.append(faces)
        shapes += bore_shapes
    drawn_bodies = bodies_scene(bodies, view)
    return "Meshes with, crossed axes", drawn_bodies + shapes, 1


def icon_shaft():
    # two of the plugin's spur gears (module 2: 22 teeth 10 wide, 13 teeth 14 wide) standing side
    # by side on one shaft, the shaft showing between and beyond them; on one axis, so the slabs
    # of all three order them
    big, small = load("spur-22"), load("spur")
    gap, out = 12.0, 9.0
    hb, hs = big["height"], small["height"]
    centre_b = -(hb + gap + hs) / 2 + hb / 2
    centre_s = centre_b + hb / 2 + gap + hs / 2
    a = AZIMUTH
    axis = (math.cos(a), math.sin(a), 0.0)
    at = lambda c: tuple(axis[k] * c for k in range(3))
    fb, fs = standing(hb, at(centre_b)), standing(hs, at(centre_s))
    faces_b, _ = plugin_gear(big, fb, tol=0.45)
    faces_s, bore_s = plugin_gear(small, fs)
    rod = standing(1.0, at(0.0))                      # its w measured from the middle
    r = big["bore"]
    start, end = centre_b - hb / 2 - 3.0, centre_s + hs / 2 + out
    shaft = solid([circle(r, 32)], Frame(rod.world(0, 0, 0.5), rod.u, rod.v, rod.w),
                  [(start, 0.0), (centre_b - hb / 2, 0.0), (centre_b + hb / 2, 0.0),
                   (centre_s - hs / 2, 0.0), (centre_s + hs / 2, 0.0), (end, 0.0)],
                  caps=(None, WHITE), fill_of=lambda c, i: None, edge=SIDE_LINE)
    return "On the same shaft", scene(faces_b + faces_s + shaft, view), 1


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


# The worm drive: the plugin's turntable worm (module 2, 1 start, pitch diameter 20, pressure angle
# 25, thread share 0.45, right hand, bore 6) made 24 long, and the strong worm wheel mate makes for
# it (13 teeth, 10 wide, bore 6), from tools/icons/meshes/worm.json, worm-wheel.json and
# worm-drive.json (derive.py says how). The worm is a twisted extrusion like the helical gears; the
# wheel is not (its teeth are calculated from the worm, its tops hollowed by the worm's envelope),
# so it is kept as its outline at heights across its width and drawn as the solid through them.


def loft(rings, frame, heights, fill_of, caps=(None, FACE)):
    """Faces of a solid through outlines of one point count at the heights (w) along its axis:
    rings[k] in (u, v), counter-clockwise; fill_of(k, i) the fill of the side between ring k and
    k + 1 on edge i; caps the fills of the end faces (None: open)."""
    faces = []
    along = dot(frame.w, VIEW)
    base = dot(frame.o, frame.w)
    n = len(rings[0])
    world = [[frame.world(a, b, h) for a, b in ring] for ring, h in zip(rings, heights)]
    for j in range(len(rings) - 1):
        for i in range(n):
            k = (i + 1) % n
            q = [world[j + 1][i], world[j + 1][k], world[j][k], world[j][i]]
            (a1, b1), (a2, b2) = rings[j][i], rings[j][k]
            outward = frame.vec(b2 - b1, -(a2 - a1), 0)
            normal = newell(q)
            if dot(normal, outward) < 0:
                q, normal = q[::-1], tuple(-c for c in normal)
            face = Face(q, fill_of(j, i) or shade(normal, GREY), SIDE_LINE, normal)
            face.layer = along * (base + (heights[j] + heights[j + 1]) / 2)
            faces.append(face)
    for ring, h, fill, sign in ((world[0], heights[0], caps[0], -1), (world[-1], heights[-1], caps[1], 1)):
        if fill is None:
            continue
        normal = unit(frame.vec(0, 0, sign))
        poly = ring if dot(newell(ring), normal) > 0 else ring[::-1]
        face = Face(poly, fill, TOP_LINE if fill == FACE else SIDE_LINE, normal)
        face.layer = along * (base + h) + sign * abs(along) * 1e-3
        faces.append(face)
    return faces


def kept_samples(rings, tol, land=0.05):
    """The indices of the points to keep of outlines sampled at the same angles: the first and the
    last point of every tooth's tip land (within land of a ring's tip radius, on any ring), so
    that no tooth is drawn pointed; between them a point is dropped while every outline stays
    within tol without it (Douglas-Peucker on all of them at once)."""
    n = len(rings[0])
    def far(i, j, k):                   # how far point k of the rings lies off the chord i..j
        worst = 0.0
        for r in rings:
            (x1, y1), (x2, y2), (x, y) = r[i % n], r[j % n], r[k % n]
            dx, dy = x2 - x1, y2 - y1
            l = math.hypot(dx, dy) or 1e-9
            worst = max(worst, abs(dy * (x - x1) - dx * (y - y1)) / l)
        return worst
    def dp(i, j):
        if j - i < 2:
            return [i]
        d, k = max((far(i, j, k), k) for k in range(i + 1, j))
        return [i] if d <= tol else dp(i, k) + dp(k, j)
    top = [False] * n                   # on a tip land of any ring
    for r in rings:
        radii = [math.hypot(*p) for p in r]
        top = [t or x >= max(radii) - land for t, x in zip(top, radii)]
    fixed = [k for k in range(n) if top[k] and not (top[k - 1] and top[(k + 1) % n])]   # land ends
    keep = []
    for a, b in zip(fixed, fixed[1:] + [fixed[0] + n]):
        keep += dp(a, b)
    return sorted(set(k % n for k in keep))


def plugin_wheel(data, frame, tol=0.3):
    """The faces of a plugin worm wheel (data from tools/icons/meshes/, kept by its sections) in
    the frame (its origin the centre of the wheel's lower face, w its axis), and its bore."""
    n = data["samples"]
    angles = [2 * math.pi * j / n for j in range(n)]
    heights = [h for h, _ in data["sections"]]
    full = [[(r * math.cos(t), r * math.sin(t)) for r, t in zip(radii, angles)] for _, radii in data["sections"]]
    keep = kept_samples(full, tol)
    rings = [[ring[k] for k in keep] for ring in full]
    def fill_of(j, i):
        r = [math.hypot(*rings[j + d][(i + e) % len(keep)]) for d in (0, 1) for e in (0, 1)]
        tip = min(max(math.hypot(*p) for p in rings[j + d]) for d in (0, 1))
        root = max(min(math.hypot(*p) for p in rings[j + d]) for d in (0, 1))
        m = sum(r) / 4
        return TIP_FILL if m > tip - 0.3 else ROOT_FILL if m < root + 0.3 else FLANK_FILL
    faces = loft(rings, frame, heights, fill_of)
    rb, h = data["bore"], data["height"]
    rim = [view(*frame.world(rb * math.cos(t), rb * math.sin(t), h)) for t in (2 * math.pi * k / 40 for k in range(40))]
    return faces, [(HOLE, None, rim), ("none", TOP_LINE, rim)]


def regrouped(shapes, room=2.0):
    """The shapes as few paths, reordered: a shape must stay after every earlier shape it touches
    on screen (their convex hulls lie within room pixels of the 64-pixel icon, scaled as svg()
    scales them: room for both their outlines), and among the shapes free to come next the
    one of the style just drawn is taken first; then each run of one style is one path. Outline
pieces shorter than a pixel are left out. Otherwise the picture
    is the same, as only shapes that touch depend on their order. (compacted() only moves a shape
    back to the last path of its style; this also moves shapes forward.)"""
    flat = []
    for fill, w, pts, kind in shapes:
        for ring in (pts if pts and isinstance(pts[0], list) else [pts]):
            flat.append((fill, w, ring, kind))
    xs = [x for _, _, r, _ in flat for x, _ in r]
    ys = [y for _, _, r, _ in flat for _, y in r]
    px = max(max(xs) - min(xs), max(ys) - min(ys)) / 57.0       # one pixel of the icon
    margin = room * px
    # an outline piece shorter than a pixel is a crease flicker (a bead of round caps), not an edge
    flat = [e for e in flat if e[3] != "open" or sum(math.dist(a, b) for a, b in zip(e[2], e[2][1:])) >= px]
    hulls = [hull(r) for _, _, r, _ in flat]
    boxes = [(min(x for x, _ in r) - margin, min(y for _, y in r) - margin,
              max(x for x, _ in r) + margin, max(y for _, y in r) + margin) for _, _, r, _ in flat]
    n = len(flat)
    after, before = [[] for _ in range(n)], [0] * n
    for i in range(n):
        bi = boxes[i]
        for j in range(i + 1, n):
            bj = boxes[j]
            if bi[0] > bj[2] or bj[0] > bi[2] or bi[1] > bj[3] or bj[1] > bi[3]:
                continue
            if not apart(hulls[i], hulls[j], margin):
                after[i].append(j)
                before[j] += 1
    ready = [i for i in range(n) if before[i] == 0]
    out, style = [], None
    while ready:
        same = [i for i in ready if flat[i][0:2] + flat[i][3:] == style]
        i = min(same or ready)
        ready.remove(i)
        fill, w, ring, kind = flat[i]
        if (fill, w, kind) == style:
            out[-1][2].append(ring)
        else:
            out.append([fill, w, [ring], kind])
            style = (fill, w, kind)
        for j in after[i]:
            before[j] -= 1
            if before[j] == 0:
                ready.append(j)
    return [tuple(e) for e in out]


def unsplit_order(faces, project):
    """The faces back to front without cutting any: wherever two overlap on screen, the one whose
    plane lies farther at a point of the overlap first; None if that leaves a cycle."""
    hulls = [pieces(f, project) for f in faces]
    boxes = [(min(x for h in hs for x, _ in h), min(y for h in hs for _, y in h),
              max(x for h in hs for x, _ in h), max(y for h in hs for _, y in h)) for hs in hulls]
    n = len(faces)
    after, before = [[] for _ in range(n)], [0] * n
    for i in range(n):
        for j in range(i + 1, n):
            a, b = boxes[i], boxes[j]
            if a[0] > b[2] or b[0] > a[2] or a[1] > b[3] or b[1] > a[3]:
                continue
            point = overlap(hulls[i], hulls[j])
            if point is None:
                continue
            first, then = (i, j) if depth_at(faces[i], point) < depth_at(faces[j], point) else (j, i)
            after[first].append(then)
            before[then] += 1
    ready = [i for i in range(n) if before[i] == 0]
    out = []
    while ready:
        i = ready.pop()
        out.append(faces[i])
        for j in after[i]:
            before[j] -= 1
            if before[j] == 0:
                ready.append(j)
    return out if len(out) == n else None


def slab_order(faces, project):
    """The faces back to front, slab by slab (faces of solids on one axis, or pieces cut to the
    slabs), each slab without cutting its faces where that leaves no cycle, else by a BSP tree."""
    layers = {}
    for f in faces:
        layers.setdefault(round(f.layer, 6), []).append(f)
    out = []
    for layer in sorted(layers):
        out += unsplit_order(layers[layer], project) or bsp_order(layers[layer])
    return out


def culled(ordered, project, fine=8):
    """The ordered faces without those that end up wholly covered: the faces are painted back to
    front into a grid of fine cells per pixel of the 64-pixel icon (scaled as svg() scales them);
    a face is kept if a cell inside it, or within half its outline width of its edges, shows it
    or a face drawn before it. Nothing that shows is lost; the file is much smaller."""
    proj = [[project(*p) for p in f.pts] for f in ordered]
    xs = [x for ps in proj for x, _ in ps]
    ys = [y for ps in proj for _, y in ps]
    s = 57.0 / max(max(xs) - min(xs), max(ys) - min(ys)) * fine
    x0, y0 = min(xs) - 4.0 * fine / s, min(ys) - 4.0 * fine / s
    proj = [[((x - x0) * s, (y - y0) * s) for x, y in ps] for ps in proj]
    size = int(max(max(xs) - x0, max(ys) - y0) * s) + 8 * fine
    grid = [-1] * (size * size)
    def spans(ps):
        """The cells inside a polygon, row by row (cell centres; even-odd)."""
        lo, hi = max(0, int(min(y for _, y in ps))), min(size - 1, int(max(y for _, y in ps)) + 1)
        edges = list(zip(ps, ps[1:] + ps[:1]))
        for row in range(lo, hi + 1):
            yc = row + 0.5
            cross = sorted(x1 + (yc - y1) * (x2 - x1) / (y2 - y1)
                           for (x1, y1), (x2, y2) in edges if (y1 <= yc) != (y2 <= yc))
            for a, b in zip(cross[::2], cross[1::2]):
                for col in range(max(0, int(math.ceil(a - 0.5))), min(size - 1, int(math.floor(b - 0.5))) + 1):
                    yield row * size + col
    for k, ps in enumerate(proj):
        for cell in spans(ps):
            grid[cell] = k
    keep = []
    for k, (f, ps) in enumerate(zip(ordered, proj)):
        if any(grid[c] <= k for c in spans(ps)):
            keep.append(f)
            continue
        half = (f.width / 2 if any(f.lines) else 0.25) * fine
        seen = False
        for (x1, y1), (x2, y2) in zip(ps, ps[1:] + ps[:1]):
            dx, dy = x2 - x1, y2 - y1
            l2 = dx * dx + dy * dy or 1e-12
            for row in range(max(0, int(min(y1, y2) - half)), min(size - 1, int(max(y1, y2) + half)) + 1):
                for col in range(max(0, int(min(x1, x2) - half)), min(size - 1, int(max(x1, x2) + half)) + 1):
                    px, py = col + 0.5, row + 0.5
                    t = max(0.0, min(1.0, ((px - x1) * dx + (py - y1) * dy) / l2))
                    if (px - x1 - t * dx) ** 2 + (py - y1 - t * dy) ** 2 <= half * half and grid[row * size + col] <= k:
                        seen = True
                        break
                if seen:
                    break
            if seen:
                break
        if seen:
            keep.append(f)
    return keep


def threaded_scene(main, frame, heights, other, project):
    """Shapes of two solids on different axes that reach into each other (a worm in its wheel's
    tooth spaces). The faces of the other that overlap the main solid on screen are cut by the
    planes of the main solid's sections where it overlaps a face of the main solid within their
    reach along its axis, so that every piece lies in one slab of the main solid or beyond its
    ends; the slabs are drawn back to front, each without cutting where that leaves no cycle, else
    by a BSP tree. The faces of the other that need no cut are kept whole and merged in: against
    the main solid by the planes that part them, among the other's faces by its own order (where
    the two orders disagree on its slightly twisted faces, the slabs' order wins). Wholly covered
    faces are left out."""
    mark_lines(main)
    mark_lines(other)
    w = frame.w
    along = dot(w, VIEW)
    planes = [dot(frame.o, w) + h for h in heights]
    regions = [[] for _ in range(len(planes) + 1)]       # region k: between planes k - 1 and k
    caps = {}
    mains = [f for f in main if dot(f.n, VIEW) > EPS]
    for f in mains:
        if abs(abs(dot(f.n, w)) - 1) < 1e-9:              # an end face, on plane 0 or the last
            at = dot(f.n, f.pts[0]) * dot(f.n, w)
            caps.setdefault(min(range(len(planes)), key=lambda k: abs(planes[k] - at)), []).append(f)
            continue
        mid = sum(dot(p, w) for p in f.pts) / len(f.pts)
        regions[sum(1 for d in planes if d < mid)].append(f)
    hulls = {}
    def hull_of(f):
        if id(f) not in hulls:
            hulls[id(f)] = pieces(f, project)
        return hulls[id(f)]
    def box(f):
        ps = [project(*p) for p in f.pts]
        return (min(x for x, _ in ps), min(y for _, y in ps), max(x for x, _ in ps), max(y for _, y in ps))
    boxes = {}
    def touch(a, b):
        for f in (a, b):
            if id(f) not in boxes:
                boxes[id(f)] = box(f)
        p, q = boxes[id(a)], boxes[id(b)]
        if p[0] > q[2] or q[0] > p[2] or p[1] > q[3] or q[1] > p[3]:
            return False
        return overlap(hull_of(a), hull_of(b)) is not None
    span = lambda f: (min(dot(p, w) for p in f.pts), max(dot(p, w) for p in f.pts))
    whole = []
    for r, f in enumerate(slab_order([f for f in other if dot(f.n, VIEW) > EPS], project)):
        f.rank = r
        lo, hi = span(f)
        if not any(span(g)[0] < hi - EPS and span(g)[1] > lo + EPS and touch(f, g) for g in mains):
            whole.append(f)             # every main face it overlaps lies wholly beyond it
            continue
        rest = f
        for k, d in enumerate(planes):                  # the part below plane k goes to region k
            below, rest = split(rest, tuple(-c for c in w), -d)
            if below is not None:
                regions[k].append(below)
            if rest is None:
                break
        if rest is not None:
            regions[-1].append(rest)
    ordered = []
    order = range(len(regions)) if along > 0 else range(len(regions) - 1, -1, -1)
    for k in order:
        if along <= 0 and k in caps:
            ordered += caps[k]
        ordered += unsplit_order(regions[k], project) or bsp_order(regions[k])
        if along > 0 and k in caps:
            ordered += caps[k]
    # merge the whole faces in: against the main solid by the planes that part them, among the
    # other's faces by its own order; the main solid's faces and the pieces keep the slabs' order
    at = {id(f): k for k, f in enumerate(ordered)}
    after = {id(f): [] for f in ordered + whole}
    for i, a in enumerate(ordered):
        for b in ordered[i + 1:]:
            if touch(a, b):
                after[id(a)].append(b)
    parted, own = [], []
    for i, f in enumerate(whole):
        hi = span(f)[1]
        for g in ordered + whole[i + 1:]:
            if not touch(f, g):
                continue
            if g.rank is None:          # a face of the main solid, wholly beyond f
                nearer = (span(g)[0] >= hi - EPS) == (along > 0)
                parted.append((f, g) if nearer else (g, f))
            elif g.rank != f.rank:
                own.append((f, g) if f.rank < g.rank else (g, f))
    def reaches(a, b):
        seen, todo = set(), [a]
        while todo:
            f = todo.pop()
            if f is b:
                return True
            for g in after[id(f)]:
                if id(g) not in seen:
                    seen.add(id(g))
                    todo.append(g)
        return False
    for a, b in parted + own:           # where the twisted faces' orders disagree, the slabs win
        if not reaches(b, a):
            after[id(a)].append(b)
    items = ordered + whole
    before = {id(f): 0 for f in items}
    for f in items:
        for g in after[id(f)]:
            before[id(g)] += 1
    key = {id(f): (f.rank if f.rank is not None else -1, at.get(id(f), -1)) for f in items}
    ready = sorted((f for f in items if before[id(f)] == 0), key=lambda f: key[id(f)])
    out = []
    while ready:
        f = ready.pop(0)
        out.append(f)
        for g in after[id(f)]:
            before[id(g)] -= 1
            if before[id(g)] == 0:
                ready.append(g)
        ready.sort(key=lambda f: key[id(f)])
    return regrouped(drawn(culled(out, project), project))


def culled_scene(faces, project):
    """scene() without the faces that end up wholly covered."""
    mark_lines(faces)
    seen = [f for f in faces if dot(f.n, VIEW) > EPS]
    return regrouped(drawn(culled(slab_order(seen, project), project), project))


def icon_worm():
    data = load("worm")
    faces, bore_shapes = plugin_gear(data, standing(data["height"]), tol=0.45, most=math.radians(36))
    # the bore is painted last: its end face is the nearest face of the worm
    return "Worm", culled_scene(faces, view) + bore_shapes, 1


def icon_worm_wheel():
    data = load("worm-wheel")
    faces, bore_shapes = plugin_wheel(data, standing(data["height"]), tol=0.5)
    # the bore is painted last: its front face is the nearest face of the wheel
    return "Worm wheel", culled_scene(faces, view) + bore_shapes, 1


def icon_worm_drive():
    # the worm stood up like the type icons, its wheel where mate placed it (above it, on edge)
    data = load("worm-drive")
    worm, wheel = data["gears"]
    place = standing(worm["height"])
    frames = []
    for g in data["gears"]:
        f = g["frame"]
        frames.append(Frame(place.world(*f["origin"]), place.vec(*f["u"]), place.vec(*f["v"]), place.vec(*f["w"])))
    # drawn smaller than alone, so coarser: the wheel through every other section
    worm_faces, worm_bore = plugin_gear(worm, frames[0], tol=1.0, most=math.radians(36))
    wheel = dict(wheel, sections=wheel["sections"][::2])
    wheel_faces, wheel_bore = plugin_wheel(wheel, frames[1], tol=1.0)
    heights = [h for h, _ in wheel["sections"]]
    # the bores are painted last, over everything: in this view nothing lies in front of either
    # (the wheel's is on its front face, the worm's on its near end face, clear of the wheel)
    return "Worm drive", threaded_scene(wheel_faces, frames[1], heights, worm_faces, view) + worm_bore + wheel_bore, 1


ICONS = {"gear": icon_gear, "spur": icon_spur, "helical": icon_helical, "herringbone": icon_herringbone,
         "double-helical": icon_double_helical, "ring": icon_ring, "rack": icon_rack, "mesh": icon_mesh,
         "crossed": icon_crossed, "shaft": icon_shaft, "mate": icon_mate, "edit": icon_edit,
         "list": icon_list, "manual": icon_manual, "worm": icon_worm, "worm-wheel": icon_worm_wheel,
         "worm-drive": icon_worm_drive}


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
    if sys.argv[1:2] == ["--options"]:  # --options A|B [out_dir]: the one-colour option icons
        sys.modules.setdefault("icons", sys.modules[__name__])
        import options
        treatment = sys.argv[2]
        options.write(treatment, sys.argv[3] if len(sys.argv) > 3 else f"target/icons-candidates/{treatment}")
        sys.exit(0)
    out_dir = sys.argv[1] if len(sys.argv) > 1 else "gears/icons"
    os.makedirs(out_dir, exist_ok=True)
    for name, draw in ICONS.items():
        with open(os.path.join(out_dir, name + ".svg"), "w") as fh:
            fh.write(svg(*draw()))
