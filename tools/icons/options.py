"""Option icons in one colour: the pictures of a dialog's choices (the gear types and the Mate
relations), which SolidCraft draws as a single flat colour at about 22 px. All detail must come
from the shape's outline and from transparent gaps, never from one colour beside another.

Two treatments, both drawn from the plugin's own gears (tools/icons/meshes/):

  A, cut-out solid: today's view of each gear (standing on edge), its faces one colour, with a
     transparent gap where today's picture has a dark outline, and the bore a hole.
  B, true views: each gear in the orthographic view that tells its type: the front view (the
     true tooth outline, the bore a hole) for a spur gear and a ring gear, the rim seen square-on
     for the helical kinds, the worm and the worm wheel (the outer part of every tooth that faces
     the viewer filled, the tooth spaces gaps), the profile of the rack, and each pair as its two
     gears in their real placement, the nearer one parted from the other by a gap.

Each picture is painted into a grid of RES cells per unit of the 64 grid (every shape in order,
its gaps cleared), and the grid's boundary is traced into one path. Standard library only.

Run: python3 tools/icons/icons.py --options A|B [out_dir]   (default target/icons-candidates/<A|B>)"""
import math, os

import icons as I

RES = 4                                 # grid cells per unit of the 64 grid
N = 64 * RES
FIT = 57.0                              # the picture fills 57 of the 64 units, as svg() fits it
INK = I.OUT                             # the one colour (the app paints its own over it)
OPTIONS = ["spur", "helical", "herringbone", "double-helical", "ring", "rack", "worm", "worm-wheel",
           "mesh", "crossed", "shaft", "worm-drive"]


# ---------------------------------------------------------------- the grid

class Grid:
    def __init__(self):
        self.g = bytearray(N * N)

    def poly(self, rings, v=1):
        """Fill rings (grid units) even-odd together: a ring inside another is a hole."""
        edges = [(a, b) for r in rings for a, b in zip(r, r[1:] + r[:1])]
        if not edges:
            return
        lo = max(0, int(min(min(a[1], b[1]) for a, b in edges)))
        hi = min(N - 1, int(max(max(a[1], b[1]) for a, b in edges)) + 1)
        for row in range(lo, hi + 1):
            yc = row + 0.5
            xs = sorted(x1 + (yc - y1) * (x2 - x1) / (y2 - y1)
                        for (x1, y1), (x2, y2) in edges if (y1 <= yc) != (y2 <= yc))
            for a, b in zip(xs[::2], xs[1::2]):
                c0, c1 = max(0, int(math.ceil(a - 0.5))), min(N - 1, int(math.floor(b - 0.5)))
                if c1 >= c0:
                    self.g[row * N + c0:row * N + c1 + 1] = bytes([v]) * (c1 - c0 + 1)

    def line(self, pts, width, v=1, closed=False):
        """A stroke of the width with round joins and ends."""
        h = width / 2
        segs = list(zip(pts, pts[1:] + pts[:1])) if closed else list(zip(pts, pts[1:]))
        for (x1, y1), (x2, y2) in segs:
            dx, dy = x2 - x1, y2 - y1
            l2 = dx * dx + dy * dy or 1e-12
            for row in range(max(0, int(min(y1, y2) - h)), min(N - 1, int(max(y1, y2) + h)) + 1):
                py = row + 0.5
                for col in range(max(0, int(min(x1, x2) - h)), min(N - 1, int(max(x1, x2) + h)) + 1):
                    px = col + 0.5
                    t = max(0.0, min(1.0, ((px - x1) * dx + (py - y1) * dy) / l2))
                    if (px - x1 - t * dx) ** 2 + (py - y1 - t * dy) ** 2 <= h * h:
                        self.g[row * N + col] = v

    def carve(self, other, gap):
        """Clear every cell within gap of a cell of other (the band round the nearer shape)."""
        r = int(math.ceil(gap))
        disc = [(i, j) for i in range(-r, r + 1) for j in range(-r, r + 1) if i * i + j * j <= gap * gap]
        g, o = self.g, other.g
        for c in range(N * N):
            if not o[c]:
                continue
            row, col = divmod(c, N)
            if all(0 < row + a < N - 1 and 0 < col + b < N - 1 and o[(row + a) * N + col + b]
                   for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1))):
                continue                # inside: its disc lies within other's cells
            for i, j in disc:
                rr, cc = row + i, col + j
                if 0 <= rr < N and 0 <= cc < N:
                    g[rr * N + cc] = 0

    def add(self, other):
        for c in range(N * N):
            if other.g[c]:
                self.g[c] = 1


def traced(grid, tol=0.7):
    """The boundary of the filled cells as closed rings (grid units), material on one side, so a
    path of them filled nonzero is the grid; each ring simplified within tol."""
    g = grid.g
    full = lambda r, c: 0 <= r < N and 0 <= c < N and g[r * N + c]
    out = {}
    for c in range(N * N):
        if not g[c]:
            continue
        r, k = divmod(c, N)
        if not full(r - 1, k):
            out.setdefault((k + 1, r), []).append((k, r))
        if not full(r, k - 1):
            out.setdefault((k, r), []).append((k, r + 1))
        if not full(r + 1, k):
            out.setdefault((k, r + 1), []).append((k + 1, r + 1))
        if not full(r, k + 1):
            out.setdefault((k + 1, r + 1), []).append((k + 1, r))
    rings = []
    while out:
        start = next(iter(out))
        ring, p = [start], start
        while True:
            nxt = out[p].pop()
            if not out[p]:
                del out[p]
            if nxt == start:
                break
            ring.append(nxt)
            p = nxt
        ring = [q for i, q in enumerate(ring)            # drop the points in the middle of a run
                if (ring[i - 1][0] - q[0]) * (ring[(i + 1) % len(ring)][1] - q[1])
                != (ring[i - 1][1] - q[1]) * (ring[(i + 1) % len(ring)][0] - q[0])]
        if len(ring) >= 3:
            s = I.simplified(ring, tol) if len(ring) > 4 else ring
            if len(s) >= 3 and abs(area(s)) > 4.0:       # specks under a quarter unit square go
                rings.append(s)
    return rings


def area(r):
    return sum(x1 * y2 - x2 * y1 for (x1, y1), (x2, y2) in zip(r, r[1:] + r[:1])) / 2


def svg_of(title, rings):
    f = lambda v: f"{v / RES:.1f}".rstrip("0").rstrip(".")
    d = "".join("M" + "L".join(f"{f(x)} {f(y)}" for x, y in r) + "Z" for r in rings)
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">\n'
            f"  <title>{title}</title>\n  <path d=\"{d}\" fill=\"{INK}\"/>\n</svg>\n")


def fitting(points, flip=False):
    """The map from picture coordinates into grid cells: the points fitted to FIT of 64 units,
    centred; flip: the picture's y runs up (the svg's runs down)."""
    xs = [x for x, _ in points]
    ys = [(-y if flip else y) for _, y in points]
    s = FIT / max(max(xs) - min(xs), max(ys) - min(ys)) * RES
    cx, cy = (max(xs) + min(xs)) / 2, (max(ys) + min(ys)) / 2
    return lambda x, y: (N / 2 + s * (x - cx), N / 2 + s * ((-y if flip else y) - cy)), s


# ---------------------------------------------------------------- A: cut-out solid

GAP = {I.SIDE_LINE: 2.2, I.TOP_LINE: 2.6, I.EDGE: 2.2, I.BOLD: 2.6}   # units of the 64 grid
VOID = (I.HOLE, I.HOLE_IN, I.OUT)       # fills that read as a hole or a groove


def cut_out(title, shapes):
    """Today's picture of a gear as one colour: faces filled, every outline a transparent gap."""
    rings_of = lambda pts: pts if pts and isinstance(pts[0], list) else [pts]
    every = [p for s in shapes if s[0] != "none" for r in rings_of(s[2]) for p in r]
    to, _ = fitting(every)
    grid = Grid()
    for shape in shapes:
        fill, w, pts = shape[:3]
        kind = shape[3] if len(shape) > 3 else None
        rings = [[to(*p) for p in r] for r in rings_of(pts)]
        if fill != "none":
            v = 0 if fill in VOID else 1
            if kind == "evenodd":
                grid.poly(rings, v)
            else:
                for r in rings:
                    grid.poly([r], v)
        if w and kind != "seam":
            for r in rings:
                grid.line(r, GAP.get(w, 3.0) * RES, 0, closed=kind != "open")
    return svg_of(title, traced(grid))


def straight(data, frame):
    """The faces of a plugin ring gear or rack (tools/icons/meshes/ring.json, rack.json: its loops
    at half height, the body straight) in the frame, without the end face that faces the viewer
    (a cap with a hole is drawn by the caller)."""
    loops = [[tuple(p) for p in l] for l in data["loops"]]
    loops = [I.simplified(l, 0.3) for l in loops]
    loops = [I.ccw(l) if k == 0 else I.ccw(l)[::-1] for k, l in enumerate(loops)]
    return loops, I.solid(loops, frame, [(0.0, 0.0), (data["height"], 0.0)], caps=(None, None),
                          fill_of=lambda c, i: None, edge=I.SIDE_LINE)


def ring_a():
    data = I.load("ring")
    frame = I.standing(data["height"])
    loops, faces = straight(data, frame)
    cap = [[I.view(*frame.world(*p, data["height"])) for p in l] for l in loops]
    return "Ring gear", I.scene(faces, I.view) + [(I.FACE, I.TOP_LINE, cap, "evenodd")]


def rack_a():
    data = I.load("rack")
    xs = [p[0] for l in data["loops"] for p in l]
    mid = (max(xs) + min(xs)) / 2
    turned = dict(data, loops=[[[y, x - mid] for x, y in l] for l in data["loops"]])  # teeth up
    frame = I.standing(data["height"])
    loops, faces = straight(turned, frame)
    cap = [[I.view(*frame.world(*p, data["height"])) for p in l] for l in loops]
    return "Rack", I.scene(faces, I.view) + [(I.FACE, I.TOP_LINE, cap, "evenodd")]


def option_a(name):
    title, shapes = {"ring": ring_a, "rack": rack_a}.get(name, lambda: I.ICONS[name]()[:2])()
    return cut_out(title, shapes)


# ---------------------------------------------------------------- B: true views

class Camera:
    """An orthographic view along d (from the viewer into the picture) with up as up."""
    def __init__(self, d, up):
        self.d = I.unit(d)
        self.up = I.unit(up)
        self.right = I.unit((self.d[1] * self.up[2] - self.d[2] * self.up[1],
                             self.d[2] * self.up[0] - self.d[0] * self.up[2],
                             self.d[0] * self.up[1] - self.d[1] * self.up[0]))

    def __call__(self, p):
        return (I.dot(p, self.right), I.dot(p, self.up))


class Picture:
    """Layers of shapes in picture coordinates (y up): each layer is painted into its own grid
    (polygons, strokes, holes), then laid over the picture with a gap cleared round it when it
    stands in front of what is already there."""
    def __init__(self):
        self.layers = []

    def layer(self, gap=0.0):
        self.layers.append((gap, []))

    def poly(self, rings, v=1):
        self.layers[-1][1].append(("poly", rings, v))

    def stroke(self, pts, width, v=1):
        self.layers[-1][1].append(("line", pts, width, v))

    def svg(self, title):
        every = [p for _, ops in self.layers for op in ops for p in
                 (op[1] if op[0] == "line" else [q for r in op[1] for q in r])]
        to, s = fitting(every, flip=True)
        out = Grid()
        for gap, ops in self.layers:
            g = Grid()
            for op in ops:
                if op[0] == "poly":
                    g.poly([[to(*p) for p in r] for r in op[1]], op[2])
                else:
                    g.line([to(*p) for p in op[1]], max(op[2] * s, 1.2), op[3])
            if gap:
                out.carve(g, gap * RES)
            out.add(g)
        return svg_of(title, traced(out))


def polar(outline, n=1440):
    """The outline's distance from the axis at n angles round it (its farthest crossing)."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("derive", os.path.join(I.MESHES, "derive.py"))
    derive = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(derive)
    return [derive.ray(outline, 2 * math.pi * k / n) for k in range(n)]


def twisted(data):
    """R(φ, w): how far a twisted extrusion (data: outline, sections of turn, rows) reaches from its
    axis at the angle φ and the height w, 0 outside its rows (a double helical gear's groove)."""
    table = polar([tuple(p) for p in data["outline"]])
    n = len(table)
    secs = data["sections"]
    rows = data["rows"]
    def turn(w):
        for (w1, t1), (w2, t2) in zip(secs, secs[1:]):
            if w1 <= w <= w2 and w2 > w1:
                return t1 + (t2 - t1) * (w - w1) / (w2 - w1)
        return secs[0][1] if w < secs[0][0] else secs[-1][1]
    def R(phi, w):
        if not any(a <= w <= b for a, b in rows):
            return 0.0
        k = (phi - turn(w)) / (2 * math.pi) * n
        i = int(math.floor(k))
        f = k - i
        return table[i % n] * (1 - f) + table[(i + 1) % n] * f
    radii = table
    return R, min(radii), max(radii), data["height"]


def sectioned(data):
    """R(φ, w) of a worm wheel kept by its sections."""
    n = data["samples"]
    secs = data["sections"]
    def at(radii, phi):
        k = phi / (2 * math.pi) * n
        i = int(math.floor(k))
        f = k - i
        return radii[i % n] * (1 - f) + radii[(i + 1) % n] * f
    def R(phi, w):
        for (w1, r1), (w2, r2) in zip(secs, secs[1:]):
            if w1 - 1e-9 <= w <= w2 + 1e-9:
                f = (w - w1) / (w2 - w1)
                return at(r1, phi) * (1 - f) + at(r2, phi) * f
        return 0.0
    mid = secs[len(secs) // 2][1]
    return R, min(mid), max(r for _, rs in secs for r in rs), data["height"]


def rim(pic, frame, gear, cam, share=0.5, step=None):
    """The rim of a gear seen from the side: of every tooth on the side towards the viewer, its
    outer part (from share of its depth out to its tip) filled; the tooth spaces stay gaps. Drawn
    as radial strokes at fine steps of angle and height."""
    R, root, tip, height = gear
    cut = root + share * (tip - root)
    step = step or tip / 300
    nw = max(2, int(height / step))
    nphi = int(2 * math.pi * tip / step)
    toward = tuple(-c for c in cam.d)
    for j in range(nw + 1):
        w = height * j / nw
        for k in range(nphi):
            phi = 2 * math.pi * k / nphi
            c, s = math.cos(phi), math.sin(phi)
            radial = tuple(c * frame.u[i] + s * frame.v[i] for i in range(3))
            if I.dot(radial, toward) <= 0.05:
                continue
            r = R(phi, w)
            if r < cut:
                continue
            a = frame.world(c * cut, s * cut, w)
            b = frame.world(c * r, s * r, w)
            pic.stroke([cam(a), cam(b)], step * 1.6)


def face(pic, frame, outline, w, cam, bore=0.0):
    """A gear seen along its axis: its outline at w, the bore a hole."""
    pic.poly([[cam(frame.world(a, b, w)) for a, b in outline]])
    if bore:
        pic.poly([[cam(frame.world(bore * math.cos(t), bore * math.sin(t), w))
                   for t in (2 * math.pi * k / 48 for k in range(48))]], 0)


def frame_of(f, place=None):
    if place is None:
        return I.Frame(tuple(f["origin"]), tuple(f["u"]), tuple(f["v"]), tuple(f["w"]))
    return I.Frame(place.world(*f["origin"]), place.vec(*f["u"]), place.vec(*f["v"]), place.vec(*f["w"]))


FRONT = Camera((0.0, 0.0, -1.0), (0.0, 1.0, 0.0))           # looking down the plugin's z
SIDE_FRAME = I.Frame((0.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (1.0, 0.0, 0.0))  # axis along x


def outline_of(data, tol=0.15):
    return I.ccw(I.simplified([tuple(p) for p in data["outline"]], tol))


def option_b(name):
    pic = Picture()
    pic.layer()
    if name == "spur":
        d = I.load("spur")
        face(pic, I.Frame((0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)), outline_of(d), d["height"], FRONT, d["bore"])
        return pic.svg("Spur gear")
    if name == "ring":
        d = I.load("ring")
        pic.poly([[tuple(p) for p in l] for l in d["loops"]])
        return pic.svg("Ring gear")
    if name == "rack":
        d = I.load("rack")
        pic.poly([[tuple(p) for p in l] for l in d["loops"]])
        return pic.svg("Rack")
    if name in ("helical", "herringbone", "double-helical", "worm"):
        d = I.load(name)
        rim(pic, SIDE_FRAME, twisted(d), FRONT)
        return pic.svg({"helical": "Helical gear", "herringbone": "Herringbone gear",
                        "double-helical": "Double helical gear", "worm": "Worm"}[name])
    if name == "worm-wheel":
        # the wheel of 12 wide (the widest of 3 planes) for the 13 teeth: its hollowed tops show
        rim(pic, SIDE_FRAME, sectioned(I.load("worm-wheel-12")), FRONT)
        return pic.svg("Worm wheel")
    if name == "mesh":
        d = I.load("mesh")
        for k, g in enumerate(d["gears"]):
            if k:
                pic.layer(GAP_B)
            face(pic, frame_of(g["frame"]), outline_of(g), g["height"], FRONT, g["bore"])
        return pic.svg("Meshes with")
    if name == "crossed":
        d = I.load("crossed")
        first, second = d["gears"]
        face(pic, frame_of(first["frame"]), outline_of(first), first["height"], FRONT, first["bore"])
        pic.layer(GAP_B)
        rim(pic, frame_of(second["frame"]), twisted(second), FRONT)
        return pic.svg("Meshes with, crossed axes")
    if name == "shaft":
        big, small = I.load("spur-12"), I.load("spur-10")   # fewer teeth than A's: bolder
        gap, out = 12.0, 9.0
        hb, hs = big["height"], small["height"]
        rim(pic, I.Frame((0, 0, 0), *SIDE_FRAME_AXES), twisted(big), FRONT)
        rim(pic, I.Frame((hb + gap, 0, 0), *SIDE_FRAME_AXES), twisted(small), FRONT)
        r = big["bore"]
        x0, x1 = -3.0, hb + gap + hs + out
        pic.poly([[(x0, -r), (x1, -r), (x1, r), (x0, r)]])
        return pic.svg("On the same shaft")
    if name == "worm-drive":
        d = I.load("worm-drive")
        worm, wheel = d["gears"]
        cam = Camera((0.0, -1.0, 0.0), (1.0, 0.0, 0.0))     # along the wheel's axis, the wheel up
        wf = frame_of(wheel["frame"])
        secs = wheel["sections"]
        n = wheel["samples"]
        front = [(r * math.cos(2 * math.pi * j / n), r * math.sin(2 * math.pi * j / n))
                 for j, r in enumerate(secs[-1][1])]
        face(pic, wf, I.simplified(front, 0.15), secs[-1][0], cam, wheel["bore"])
        pic.layer(GAP_B)
        rim(pic, frame_of(worm["frame"]), twisted(worm), cam)
        return pic.svg("Worm drive")
    raise KeyError(name)


GAP_B = 3.0                             # units of the 64 grid between a pair's two gears
SIDE_FRAME_AXES = ((0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (1.0, 0.0, 0.0))


def write(treatment, out_dir):
    os.makedirs(out_dir, exist_ok=True)
    draw = option_a if treatment == "A" else option_b
    for name in OPTIONS:
        with open(os.path.join(out_dir, name + ".svg"), "w") as fh:
            fh.write(draw(name))
