#!/usr/bin/env python3
"""Derive the compact gear data the type icons are drawn from (tools/icons/meshes/<name>.json)
from the plugin's own gears, exported as STL meshes.

The four gears are built headless with the plugin and exported (run from the repository root
after `just build`; module 2, 13 teeth, pressure angle 20, bore 6, no root fillet):

    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\\"path\\": \\"$gears\\"}" | jq -r .approval)
    for spec in 'spur:{"type":"spur","face_width":14}' \\
                'helical:{"type":"helical","face_width":14,"helix_angle":30}' \\
                'herringbone:{"type":"herringbone","face_width":14,"helix_angle":30}' \\
                'double-helical:{"type":"double_helical","face_width":16,"helix_angle":30,"groove_width":3}'; do
        name=${spec%%:*}; p=${spec#*:}
        jq -n --arg path "$gears" --arg approval "$approval" --argjson p "$p" \\
            '{commands: [{command: "plugin.run", params: {path: $path, approval: $approval, entry: "create",
              params: ({module: 2, teeth: 13, bore_diameter: 6, root_fillet: false} + $p)}}]}' > target/meshes/$name.json
        solidcraft-cli run target/meshes/$name.json --quiet --chord 0.15 --out target/meshes/$name.stl
        python3 tools/icons/meshes/derive.py target/meshes/$name.stl tools/icons/meshes/$name.json
    done

The larger spur of the shaft icon, spur-22.json: the same with
'{"type":"spur","teeth":22,"face_width":10}'. The pairs, crossed.json, mesh.json and mate.json,
are a gear and the partner mate places from it, made and exported in one run, with the list
entry giving each gear's placement (axis_now, origin_now: the centre of its lower face):

    create {type: helical, module: 2, teeth: 12, face_width: 12, helix_angle: 45, hand: right,
            bore_diameter: 5, root_fillet: false}
    mate   {gear_id: g1, relation: crossed, size_by: teeth, teeth: 12, helix_angle: 45, hand: right,
            bore_diameter: 5, root_fillet: false, own_face_width: true, face_width: 12}
    list   {}
    -> --pair pair.stl crossed.json "0,0,0;0,0,1" "33.94112549695428,-6,6;0,1,0"

    create {type: spur, module: 2, teeth: 13 (mate: 20), face_width: 8, bore_diameter: 5,
            root_fillet: false}
    mate   {gear_id: g1, relation: meshes, size_by: teeth, teeth: 13 (mate: 11), bore_diameter: 5,
            root_fillet: false}
    list   {}
    -> --pair mesh.stl mesh.json "0,0,0;0,0,1" "26.861437867244884,0,0;0,0,1"
    -> --pair mate.stl mate.json "0,0,0;0,0,1" "31.663272848283963,0,0;0,0,1"

(each as plugin.run steps in one script, run with --results --chord 0.15 --out <name>.stl.)

The worm, worm.json, is the turntable worm made 24 long (module 2, 1 start, pitch diameter 20,
pressure angle 25, the default thread share 0.45 and right hand, bore 6), alone; it turns 1375°
up its length, so its turn is measured at 120 steps:

    create {type: worm, module: 2, starts: 1, worm_diameter: 20, worm_length: 24,
            pressure_angle: 25, bore_diameter: 6}
    -> --steps 120 worm.stl worm.json

The worm wheel, worm-wheel.json, and the worm drive, worm-drive.json, come from one run: the same
worm and the strong wheel of 13 teeth mate makes for it (pressure angle 25 from the worm, 10
wide, bore 6; it builds in about 15 s), placed by mate at a centre distance of 23:

    create {as above}
    mate   {gear_id: g1, relation: worm_drive, teeth: 13, own_face_width: true, face_width: 10,
            bore_diameter: 6}
    list   {}
    -> --sections worm-drive.stl worm-wheel.json "23,-5,12;0,1,0"
    -> --steps 120 --pair worm-drive.stl worm-drive.json "0,0,0;0,0,1" "23,-5,12;0,1,0;sections"

The one-colour option icons (tools/icons/options.py) take some gears of fewer teeth, so that their
teeth and gaps stay apart at 22 px; each is made like the four above (module 2, bore 6, no root
fillet) and derived with --loops (a straight body: all loops of its slice at half height) or as
above:

    ring.json        {type: ring, teeth: 12, face_width: 10, ring_rim: 4}      --loops
    rack.json        {type: rack, teeth: 4, face_width: 10, rack_height: 10}   --loops
    spur-12.json     {type: spur, teeth: 12, face_width: 10}
    spur-10.json     {type: spur, teeth: 10, face_width: 14}
    worm-wheel-12.json: the worm drive's run above with face_width 12 (the widest wheel of 3
                     planes; 13 teeth at 16 wide is refused by SolidCraft's kernel), placed at
                     "23,-6,12;0,1,0", derived with --sections

Every type is a twisted extrusion of one tooth outline (a double helical gear: two rows joined by
a groove cylinder; a worm: one thread), so a gear is kept as: its outline at the bottom (the slice
of the mesh at the lowest height), its bore radius, and the turn of the slice at heights up its
face width (measured from the mesh), plus, for a double helical gear, where its groove is and the
groove's radius. A strong worm wheel is not (its teeth are calculated from the worm and its tooth
tops hollowed), so it is kept by its sections (--sections, or ";sections" after a frame of
--pair): its outline at 9 heights across its width, each as the distance from the axis at the same
32 angles a tooth pitch. Standard library only."""
import cmath, json, math, struct, sys

def teeth_of(loop):
    """The number of teeth: runs of the outline beyond the middle of its depth."""
    r = [math.hypot(*p) for p in loop]
    mid = (min(r) + max(r)) / 2
    return sum(1 for k in range(len(r)) if r[k] > mid >= r[k - 1])


def triangles(path):
    data = open(path, "rb").read()
    n = struct.unpack_from("<I", data, 80)[0]
    out = []
    for k in range(n):
        v = struct.unpack_from("<12f", data, 84 + 50 * k)
        out.append((v[3:6], v[6:9], v[9:12]))
    return out


def slice_loops(tris, z):
    """The closed loops where the plane at height z cuts the mesh, as (x, y) points. A cut point
    lies on a mesh edge, so the pieces are chained by edge (the edge's two corners), not by the
    point's coordinates."""
    z += 1.37e-4                        # off any height the mesh has vertices at
    vkey = lambda p: (round(p[0], 5), round(p[1], 5), round(p[2], 5))
    point, links = {}, {}
    for tri in (t for lo, hi, t in tris if lo < z < hi):
        ends = []
        for a, b in ((tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])):
            if (a[2] - z) * (b[2] - z) < 0:
                e = frozenset((vkey(a), vkey(b)))
                if e not in point:
                    t = (z - a[2]) / (b[2] - a[2])
                    point[e] = (a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]))
                ends.append(e)
        if len(ends) == 2:
            links.setdefault(ends[0], []).append(ends[1])
            links.setdefault(ends[1], []).append(ends[0])
    loops, seen = [], set()
    for start in links:
        if start in seen:
            continue
        loop, prev, cur = [start], None, start
        seen.add(start)
        while True:
            nxt = [e for e in links[cur] if e != prev and e not in seen]
            if not nxt:
                break
            prev, cur = cur, nxt[0]
            seen.add(cur)
            loop.append(cur)
        loops.append([point[e] for e in loop])
    return [l for l in loops if len(l) > 8]


def area(loop):
    return sum(x1 * y2 - x2 * y1 for (x1, y1), (x2, y2) in zip(loop, loop[1:] + loop[:1])) / 2


def harmonic(loop, teeth):
    """The tooth-count harmonic of the outline, weighted by length: turns by teeth * angle."""
    h = 0
    for (x1, y1), (x2, y2) in zip(loop, loop[1:] + loop[:1]):
        mx, my = (x1 + x2) / 2, (y1 + y2) / 2
        h += math.hypot(x2 - x1, y2 - y1) * math.hypot(mx, my) ** 4 * cmath.exp(1j * teeth * math.atan2(my, mx))
    return h


def main(src, dst, steps=8):
    data = derive(triangles(src), steps)
    data["source"] = src.split("/")[-1]
    json.dump(data, open(dst, "w"), separators=(",", ":"))
    print(dst, len(data["outline"]), "points,", "turn",
          round(math.degrees(data["sections"][-1][1] - data["sections"][0][1]), 2), "deg")


def bodies(tris):
    """The triangles split into the connected bodies they make (by shared corners)."""
    key = lambda p: (round(p[0], 4), round(p[1], 4), round(p[2], 4))
    parent = {}
    def find(k):
        while parent.setdefault(k, k) != k:
            parent[k] = parent[parent[k]]
            k = parent[k]
        return k
    for t in tris:
        a = find(key(t[0]))
        for p in t[1:]:
            parent[find(key(p))] = a
    groups = {}
    for t in tris:
        groups.setdefault(find(key(t[0])), []).append(t)
    return list(groups.values())


def in_frame(parts, origin, axis):
    """The body nearest the origin, in the frame of origin and axis (w), and that frame."""
    w = unit3(axis)
    ref = (1.0, 0.0, 0.0) if abs(w[0]) < 0.9 else (0.0, 1.0, 0.0)
    u = unit3(cross(ref, w))
    u = unit3(cross(w, cross(u, w)))
    v = cross(w, u)
    body = min(parts, key=lambda b: min(dist3(p, origin) for t in b for p in t))
    local = [tuple(tuple(dot3(sub3(p, origin), e) for e in (u, v, w)) for p in t) for t in body]
    frame = {"origin": [round(c, 4) for c in origin], "u": [round(c, 6) for c in u],
             "v": [round(c, 6) for c in v], "w": [round(c, 6) for c in w]}
    return local, frame


def pair(src, dst, frames, steps=8):
    """Two gears in one mesh (a gear and its partner placed by mate): each body in its own frame
    (origin: the centre of its lower face, axis: its axis, as the list entry gives them), derived
    as one gear (a worm wheel: by its sections) and kept with that frame."""
    out = []
    parts = bodies(triangles(src))
    for origin, axis, mode in frames:
        local, frame = in_frame(parts, origin, axis)
        data = sectioned(local) if mode == "sections" else derive(local, steps)
        data["frame"] = frame
        out.append(data)
    json.dump({"source": src.split("/")[-1], "gears": out}, open(dst, "w"), separators=(",", ":"))
    print(dst, [len(g.get("outline", g.get("sections"))) for g in out], "points or sections")


def ray(loop, t):
    """How far from the axis the ray at the angle t leaves the outline (its farthest crossing)."""
    c, s = math.cos(t), math.sin(t)
    far = 0.0
    for (x1, y1), (x2, y2) in zip(loop, loop[1:] + loop[:1]):
        dx, dy = x2 - x1, y2 - y1
        den = c * dy - s * dx
        if abs(den) < 1e-12:
            continue
        r = (x1 * dy - y1 * dx) / den           # along the ray
        k = (x1 * s - y1 * c) / den             # along the edge
        if r > 0 and -1e-9 <= k <= 1 + 1e-9:
            far = max(far, r)
    return far


def sectioned(raw, count=9, per_tooth=32):
    """A body that is not a twisted extrusion (a worm wheel, its tooth tops hollowed and its teeth
    calculated from the worm) kept as its outline at count heights across its width, each as the
    distance from the axis at the same per_tooth angles a tooth pitch (from +u, anticlockwise)."""
    tris = [(min(p[2] for p in t), max(p[2] for p in t), t) for t in raw]
    zs = [z for lo, hi, _ in tris for z in (lo, hi)]
    z0, z1 = min(zs), max(zs)
    eps = 1e-3
    outer = lambda z: max(slice_loops(tris, z), key=lambda l: abs(area(l)))
    teeth = teeth_of(outer(z0 + eps))
    n = teeth * per_tooth
    sections = []
    for k in range(count):
        z = z0 + eps + (z1 - z0 - 2 * eps) * k / (count - 1)
        loop = outer(z)
        sections.append([round(z - z0, 4), [round(ray(loop, 2 * math.pi * j / n), 3) for j in range(n)]])
    inner = min(slice_loops(tris, z0 + eps), key=lambda l: abs(area(l)))
    return {"teeth": teeth, "samples": n,
            "bore": round(sum(math.hypot(*p) for p in inner) / len(inner), 3),
            "height": round(z1 - z0, 4), "sections": sections}


def sections_main(src, dst, origin, axis):
    local, frame = in_frame(bodies(triangles(src)), origin, axis)
    data = sectioned(local)
    data["source"] = src.split("/")[-1]
    json.dump(data, open(dst, "w"), separators=(",", ":"))
    print(dst, len(data["sections"]), "sections of", data["samples"], "points")


def sub3(a, b):
    return tuple(a[k] - b[k] for k in range(3))


def dot3(a, b):
    return sum(a[k] * b[k] for k in range(3))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit3(a):
    l = math.sqrt(dot3(a, a))
    return tuple(c / l for c in a)


def dist3(a, b):
    return math.sqrt(dot3(sub3(a, b), sub3(a, b)))


def derive(raw, steps=8):
    tris = [(min(p[2] for p in t), max(p[2] for p in t), t) for t in raw]
    zs = [z for lo, hi, _ in tris for z in (lo, hi)]
    z0, z1 = min(zs), max(zs)
    eps = 1e-3
    def outer(z):
        return max(slice_loops(tris, z), key=lambda l: abs(area(l)))
    def rmax(z):
        return max(math.hypot(*p) for p in outer(z))
    tip = rmax(z0 + eps)
    # a groove: heights where the outline is a plain circle well inside the tips
    grid = [z0 + eps + (z1 - z0 - 2 * eps) * k / 160 for k in range(161)]
    inside = [z for z in grid if rmax(z) < tip - 1.0]
    groove = (min(inside), max(inside)) if inside else None
    rows = [(z0, z1)] if not groove else [(z0, groove[0]), (groove[1], z1)]
    base = outer(z0 + eps)
    if area(base) < 0:
        base = base[::-1]
    teeth = teeth_of(base)
    h0 = harmonic(base, teeth)
    sections, last = [], 0.0
    for a, b in rows:
        for k in range(steps + 1):      # 8 steps a row, ample for the gears; a worm turns
            z = a + eps + (b - a - 2 * eps) * k / steps   # further and needs more
            h = harmonic(outer(z), teeth)
            t = cmath.phase(h / h0) / teeth
            pitch = 2 * math.pi / teeth
            while t - last > pitch / 2:
                t -= pitch
            while t - last < -pitch / 2:
                t += pitch
            sections.append([round(z - z0, 4), round(t, 5)])
            last = t
    inner = min(slice_loops(tris, z0 + eps), key=lambda l: abs(area(l)))
    data = {
        "outline": [[round(x, 3), round(y, 3)] for x, y in base],
        "bore": round(sum(math.hypot(*p) for p in inner) / len(inner), 3),
        "height": round(z1 - z0, 4),
        "rows": [[round(a - z0, 4), round(b - z0, 4)] for a, b in rows],
        "sections": sections,
    }
    if groove:
        g = outer((groove[0] + groove[1]) / 2)
        data["groove_radius"] = round(sum(math.hypot(*p) for p in g) / len(g), 3)
    return data


def loops_main(src, dst):
    """A body with straight sides (a ring gear, a straight rack): every loop of its slice at half
    its height (a ring: the rim's circle and the toothed hole; a rack: its profile), and the
    height. A loop is kept counter-clockwise when it bounds material from outside, clockwise when
    it is a hole."""
    raw = triangles(src)
    tris = [(min(p[2] for p in t), max(p[2] for p in t), t) for t in raw]
    zs = [z for lo, hi, _ in tris for z in (lo, hi)]
    z0, z1 = min(zs), max(zs)
    loops = sorted(slice_loops(tris, (z0 + z1) / 2), key=lambda l: -abs(area(l)))
    out = []
    for k, l in enumerate(loops):
        if (area(l) > 0) != (k == 0):
            l = l[::-1]
        out.append([[round(x, 3), round(y, 3)] for x, y in l])
    data = {"loops": out, "height": round(z1 - z0, 4), "source": src.split("/")[-1]}
    json.dump(data, open(dst, "w"), separators=(",", ":"))
    print(dst, [len(l) for l in out], "points")


def frame_arg(f):
    """"ox,oy,oz;ax,ay,az" with an optional ";sections": origin, axis, mode."""
    parts = f.split(";")
    origin, axis = (tuple(float(c) for c in p.split(",")) for p in parts[:2])
    return origin, axis, parts[2] if len(parts) > 2 else "twist"


if __name__ == "__main__":
    args = sys.argv[1:]
    steps = 8
    if "--steps" in args:               # --steps N: N steps up the face width (default 8)
        k = args.index("--steps")
        steps = int(args[k + 1])
        del args[k:k + 2]
    if args[0] == "--pair":             # --pair SRC DST "ox,oy,oz;ax,ay,az[;sections]" (twice)
        pair(args[1], args[2], [frame_arg(f) for f in args[3:5]], steps)
    elif args[0] == "--loops":          # --loops SRC DST
        loops_main(args[1], args[2])
    elif args[0] == "--sections":       # --sections SRC DST "ox,oy,oz;ax,ay,az"
        origin, axis, _ = frame_arg(args[3])
        sections_main(args[1], args[2], origin, axis)
    else:
        main(args[0], args[1], steps)
