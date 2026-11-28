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
