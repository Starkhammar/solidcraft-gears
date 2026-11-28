# Plugin world

The plugin is built against WIT world `command-plugin` (package `craft:plugin@0.2.0`). That world
imports `forms`, so no other world is needed: `WasmHost::open_form` calls `forms::open`.

# Commands the gears plugin uses

Verified with `solidcraft-cli` 0.51.2 (`run --results`, `eval`, `plugin test`). Only the keys the
plugin reads, or that a test asserts, are listed; replies hold more.

## Sketch commands

| Command | Parameters used | Reply |
|---|---|---|
| `sketch.create` | `plane: {origin, x_dir, y_dir}`, `name` | `{"sketch": 1, "name": "...", "frame": "world", "created": {...}, ...}` |
| `sketch.spline.fit_tolerance` | `points: [[x,y],...]`, `tolerance: 0.001` | `{"curve": "s1", "created": {"curves": ["s1"], ...}, "deviation": ..., "sketch": {"dof", "solved"}}` |
| `sketch.arc.center_point` | `center`, `start`, `end` (counter-clockwise from start to end) | `{"created": {"curves": ["a1"], ...}, "sketch": {...}}` |
| `sketch.line` | `points: [[x,y],...]` (a polyline: n points make n-1 lines) | `{"created": {"curves": ["l1", ...], ...}, "curves": [...], "sketch": {...}}` |
| `sketch.pattern.circular` | `entities: [ids]`, `center: [0,0]`, `count` (original included) | `{"pattern": "pat1", "center": "p4", "created": {"curves": [copies, e.g. "s2","a2","l2",...]}}` |
| `sketch.finish` | `{}` | `{"profiles": 1, "sketch": 1}` |

- Curve ids are counted per sketch and per kind (`s`, `a`, `l`); read them from `created.curves`.
- A new end point that lands exactly on an existing point is joined to it (default `connect: true`),
  so a closed outline needs bit-equal junctions.
- Explicit plane: sketch x runs along `x_dir`, y along `y_dir`, the normal (positive extrude
  direction) is `x_dir × y_dir`.

## Feature commands

All feature replies: `{"feature": 3, "name": "...", "bodies": [...], "created_bodies": [...],
"changed_bodies": [...], "removed_bodies": [...], "ms": ..., "warning": null}`.

| Command | Parameters used | Notes |
|---|---|---|
| `solid.extrude` | `sketch`, `distance`, `operation: "new"`, `name`, `body_name` | Extrudes along the sketch normal. |
| `solid.sweep` | `sketch`, `path_sketch`, `path: [line id]`, `twist: "<deg> deg"`, `operation: "new"`, `name`, `body_name` | **Positive `twist` turns the profile counter-clockwise seen from the path's end** (from +Z for a path along +Z): a 2 x 2 square at x 10..12 swept 10 mm up +Z with `twist: "90 deg"` ends at y 10..12, x -1..1 (bbox min [-1,-1,0], max [12.04,12.04,10]). `build_teeth` therefore passes `CylDims::twist_rad` unchanged. |
| `solid.mirror` | `bodies: [name]`, `plane: {origin, normal}`, `combine: true`, `name` | With `combine: true` the copy joins its original, which keeps its name (`changed_bodies: [name]`, no new body). Without it the copy is `"<name> (2)"`. |
| `solid.revolve` | `sketch`, `axis: {origin: [x,y,z], dir: [x,y,z]}`, `operation: "cut"`, `targets: [name]`, `name` | `axis` also takes a sketch line id, `{sketch, curve}`, `"x"`/`"y"` (sketch axes), `"X"`/`"Y"`/`"Z"` (world axes, through the origin) or a construction axis. Default angle 360 deg. All profiles of the sketch are revolved (two triangles cut both chamfers in one feature). |

### Timing (default 20-tooth gear, module 2, width 10)

| Feature | ms |
|---|---|
| Profile sketch with pattern | 25-65 |
| Spur extrude | 150-170 |
| Helical sweep | ~1000 |
| Herringbone half sweep | ~1000 |
| Herringbone `solid.mirror` with `combine: true` | **~17000** |
| `solid.mirror` without `combine` (two bodies) | ~1800 |
| `solid.combine` join of the two halves | ~16700 |

The union of the two twisted halves is what costs the time, not the mirror. Host work does not
count toward the plugin's guest deadline, so the run still succeeds.

### Routes to one herringbone body (default gear, backlash 0, no fillet; `run --timings`)

| Route | Last step ms | Run total ms | Bodies | Volume mm³ |
|---|---|---|---|---|
| Half sweep, `solid.mirror {bodies, combine: true}` (kept) | 17042-17696 | ~19000 | 1 | 13941.417 |
| a. Half sweep, then a second `solid.sweep` with `operation: "join"`, `targets: ["g1 Gear"]`, from a copy of the profile on a plane at mid-width turned by the half twist (`x_dir` = (cos h, sin h, 0)), with `twist: "-4.899078 deg"` | 17370 | 18905 | 1 | 13941.417 |
| a'. The same second sweep with `operation: "new"` | 1363 | 2919 | 2 | 13941.417 |
| b. `solid.mirror {features: ["g1 Teeth"], combine: true}` | 3147 | 4801 | **2** (combine does not join a feature mirror) | 13941.417 |
| `solid.mirror {bodies, combine: false}` | 1787 | ~3300 | 2 | 13941.417 |
| `solid.mirror` (no combine), then `solid.combine` join | 16721 (combine) | ~20000 | 1 | 13941.417 |

Every route that ends in one body pays for the same union of two twisted halves sharing a 122-face
mid-plane face (about 17 s). No `solid.*` command makes the body without it: a sweep's twist is
linear along its path, and a loft or rails cannot give the exact helix from planar sketches. The
plugin keeps mirror + combine for a kept run and leaves the halves apart in preview
(`combine: false`, `body_name: "<id> Gear Upper"`; the reply's `created_bodies` names the copy).

### Whole `plugin.run` of `create` (`preview` as `plugin.run` sets it)

| Gear | preview: true | preview: false |
|---|---|---|
| Herringbone | 3384-3608 ms (2 bodies) | 20094 ms (1 body) |
| Helical | 1566 ms | 1568 ms |
| Spur, chamfer 0.5 | 453 ms (no chamfer) | 1255 ms |

A script tries the preview path with `plugin.inspect {path: "gears"}` (gives `approval`), then
`plugin.run {path: "gears", approval, entry: "create", preview: true, params}`.

### Known failure: tooth chamfer on a swept body

`solid.revolve` with `operation: "cut"` (the tooth chamfer) fails on a helical or herringbone body
made by `solid.sweep`: "SMLib boolean: SMLib's check refuses the result: 64 failed tests:
SmBSplineCurve::Test #13 Bad CurveCusp ... Extremely small radius of curvature". On a spur body
(extrude) it works.

## Measurement (`inspect.measure`, `solidcraft-cli eval`)

`{"body_count", "total": {"volume_mm3", "area_mm2", "faces", "edges", "vertices", "mass_g",
"open_bodies_skipped"}, "bodies": [{"name", "volume_mm3", "area_mm2", "bbox": {"min": [x,y,z],
"max": [x,y,z]}, "center_of_mass", "faces", "edges", "vertices", "closed", ...}], "sketches",
"timeline", "params"}`. There is no total bbox: a bounding box is per body, `bodies[i].bbox`.

## Plugin test cases

- `expect.model` takes the measurement above, so a bbox is asserted as
  `"bodies": [{"name": "g1 Gear", "bbox": {"min": [...], "max": [...]}}]` (an array needs every
  body; each object only the keys listed). A wrong value fails with, e.g.,
  `model.bodies[0].bbox.max[2] is 10.000000000000002, and the test expects 11`.
- A case's top-level keys are `entry`, `description`, `params`, `design`, `file`, `grants`,
  `expect`; anything else (such as `note`) is refused. Notes go in `description`.
- There is no range assertion: only a value with `expect.tolerance`.
