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
| `sketch.circle.center` | `center: [x,y]`, `diameter` | `{"created": {"curves": ["c1"], "points": ["c1.center"], ...}, "curves": ["c1"], ...}` |
| `sketch.polygon.circumscribed` | `center`, `diameter` (across flats), `sides: 6`, `angle` (direction of the first side's middle, deg from sketch x; default 90) | `"curves": ["l1".."l6"]`, `"support_circle": "c3"`; `created.curves` also lists the construction circles (`c3`, `c4`) |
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

| `solid.cylinder` | `diameter`, `height`, `base` (centre of the bottom face), `axis: [x,y,z]`, `operation: "join"`/`"cut"`, `targets`, `name` | A cut along the gear's x axis through a hub (curved faces both sides) works; no "planar faces only" error. |
| `solid.extrude` (cut) | `sketch`, `operation: "cut"`, `through_all: true`, `direction: "symmetric"`, `targets`, `name`; or `distance` with `direction: "symmetric"` (total thickness) | A sketch and a feature may share a name (`"g1 Bore"` for both). |

### Centre features (Task 6)

- A join or cut with `targets: [a, b]` works on each listed body it touches and keeps them apart:
  preview herringbone with hub 16 x 6 and bore 8 gives 2 bodies, `g1 Gear` (z 0..5, 6719.381) and
  `g1 Gear Upper` (z 5..16, with the hub, 7624.160); total 14343.541 = 13941.417 + pi*8^2*6 -
  pi*4^2*16. The whole preview `eval` takes about 7 s.
- Timings in `plugin test` (whole case): bore, D, hex or keyway on the default spur 600-1000 ms; hub,
  set screw and nut trap 900 ms; 5 holes or 5 spokes on a 40-tooth gear about 2500 ms.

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

Three other routes tried (Task 6, `solidcraft-cli eval` of `plugin.run` of a kept default helical,
backlash 0, fillet off, then the chamfer steps; chamfer 0.5, tip_r 23.2836, overreach 1). All three
fail with the same SMLib check ("Bad CurveCusp ... Extremely small radius of curvature", 2D
B-spline curves, offset about 2e-5 against tolerance 8.7e-5), so the swept body itself is the
problem, not the tool or the boolean:

| Route | Failing step | Failed tests | Whole eval |
|---|---|---|---|
| 1. Envelope (rectangle r 0..tip_r+1, z -1..11, both outer corners cut on the 45-degree chamfer lines) revolved as a new body, then `solid.combine {operation: "intersect"}` | `solid.combine` | 72 | 48 s |
| 2. The same envelope, `solid.revolve {operation: "intersect", targets: ["g1 Gear"]}` | `solid.revolve` | 72 | 47 s |
| 3. The two chamfer triangles revolved as a new body, then `solid.combine {operation: "cut"}` | `solid.combine` | 32 | 22 s |

Not tried on spur or herringbone, since none works on helical. `build/teeth.rs` is unchanged.

## Components, joints and storage (Task 8)

| Command | Parameters used | Reply |
|---|---|---|
| `component.create` | `name`, `parent: "root"`, `activate: true` | `{"component": 1, "grounded": true, "name": "Spur m2 z20", "occurrence": 2, "parent": 0}`; `grounded` is true only for the design's first part |
| `component.activate.parent` | `{}` | `{"active": 0}` (the root) |
| `occurrence.ground` | `occurrence: "<component>:1"`, `grounded: false` | `{"grounded": false, "occurrence": 2, "transform": [...], "moved": [], "errors": [], "conflicts": []}` |
| `joint.as_built` | `type: "revolute"`, `a: 0` (root), `b: "<component>:1"`, `at: {point, z}`, `name` | `{"joint": 5, "name": "g1 Axis", "dof": [{"occurrence": 2, "dof": 1}, ...], "fixed": [0], ...}` |
| `storage.get` | `{}` in a plugin run; `{"plugin": "gears"}` outside | Empty design: `{"document": null, "format": null, "blobs": [], "name": "", "plugin": "gears", "plugin_version": "", "read_only": false}`. After a run: `"format": 1`. |
| `storage.set` | `document` | Accepted in a preview run too (`plugin.run` with `preview: true`). |
| `view.fit` | `{}` | `{}`; a `plugin.run` reply then carries `"view": {"kind": "fit"}`, also in a preview |

- **`activate: true` works**: with the new component active, a sketch, an extrude and its body
  land in it (`component.list`: `"bodies": ["g1 Gear"], "features": ["g1 Teeth"], "sketches":
  ["g1 Profile"]` on the component, nothing on the root). `build_teeth`/`build_centre` run
  between `begin_component` and `finish_component` unchanged; no `component.move_bodies` needed.
- A new component's placement is named `<component>:1` (`"Spur m2 z20:1"`, `"Spur m2 z20 (g2):1"`).
- A design with plugin data cannot be saved as `.json` ("this design holds plugin files that a
  .json design can't carry: save it as a .sc design"), so a plugin case's `design` holding gears
  data is a `.sc` file (`gears/tests/one-spur.sc`, the design `create-default` leaves with
  `plugin test --out`).

### Preview through `plugin.run`

The plugin test format has no way to ask for a preview (case keys are `entry`, `description`,
`params`, `design`, `file`, `grants`, `expect`). Tried by hand with `solidcraft-cli run
--results --timings` of `plugin.run {path: "gears", approval, entry: "create", preview: true,
params: {"type": "herringbone"}}` (approval from `plugin.inspect {path: "gears"}`), then
`storage.get {plugin: "gears"}` and `component.list {compact: true, bodies: true}`:

- 2 bodies, `g1 Gear` and `g1 Gear Upper`, 6865.617 mm³ each, both in component
  `Herringbone m2 z20 β20`, whose occurrence is not grounded; the joint `g1 Axis` is made.
- The `storage.set` was accepted: `storage.get` gives the g1 record (features `g1 Teeth`,
  `g1 Mirror`, `g1 Bore`; sketches `g1 Profile`, `g1 Path`, `g1 Bore`).
- The reply has `"view": {"kind": "fit"}`. `plugin.run` took 9216 ms, against 3.4-3.6 s for the
  teeth alone (table above): the default 5 mm bore cuts through both twisted halves.

### Sketch solver limit: large tooth counts (Task 8)

`sketch.pattern.circular` of the tooth outline fails above about 4000 unknowns: "the sketch joins
9602 unknowns (point coordinates and radii) in one connected group, more than the 4000 the solver
takes at once; a pattern joins all its copies: make fewer copies, or split them over several
patterns or sketches". The count is teeth x (unknowns per tooth) + 2, and the unknowns per tooth
grow with module (the spline fit tolerance is an absolute 0.001 mm) and with a smaller pressure
angle or a root fillet (`plugin test`, `bore_type: "none"`):

| Teeth | Module | Other | Unknowns | Per tooth |
|---|---|---|---|---|
| 200 | 0.3 | no fillet / fillet | 4002 / 8002 | 20 / 40 |
| 200 | 1 | no fillet / fillet | 5602 / 9602 | 28 / 48 |
| 200 | 5 | no fillet / fillet | 7202 / 13602 | 36 / 68 |
| 200 | 20 | no fillet / fillet | 8802 / 19202 | 44 / 96 |
| 41 | 20 | fillet, pressure angle 14.5 (or addendum 1.3, dedendum 1.6) | 5250 | 128 |
| 41 | 20 | fillet, pressure angle 20 (spur, or helical 45 deg) | 4430 | 108 |
| 42 | 20 | fillet, pressure angle 30 | 4034 | 96 |

Module 20 passes at 30 teeth for pressure angles 14.5, 20 and 30; 41 teeth passes only at 30.
So no single tooth count is the switch for every spec: about 31 teeth is safe for module 20 and
pressure angle 14.5, about 83 for module 1 with a fillet.

The route that avoids the sketch pattern (one closed tooth, its root closed at root_r - 0.5 mm,
on a `solid.cylinder` of the root diameter), tried by script for 200 teeth, module 1, fillet,
width 10:

| Route | Slow step | Run | Result |
|---|---|---|---|
| Tooth `solid.extrude` `operation: "join"` into the cylinder, `solid.pattern.circular {features: ["g1 Teeth"], count: 200}` | pattern 22114 ms | 22.2 s | 1 body, 1202 faces, 313585.809 mm³ |
| Tooth extruded as a new body, `solid.pattern.circular {bodies}` (199 copies `g1 Tooth (2)`..), `solid.combine` join into the cylinder | combine 21886 ms | 21.9 s | the same body |
| Helical: tooth `solid.sweep` (twist 1.96 deg) as a new body, pattern, `solid.combine` | combine 59945 ms | 60.1 s | |

The union of the teeth with the cylinder is the cost (as with the herringbone halves).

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

## Create dialog schema (Task 7)

- With any `x-solidcraft-visible-when` in the schema, SolidCraft checks the input strictly: a key the
  schema does not declare fails with `<Plugin name>: is not an input of this entry` (no key named),
  in `plugin test` cases too. A key kept for the plugin but not drawn (`gear_id`) needs
  `"additionalProperties": true` on the root `input_schema`; `plugin check` is happy either way.
- A hidden field's key is dropped before the plugin runs, also from test cases: a case that sends
  `keyway_width` without `keyway: true` runs with no keyway. Cases must send the controlling fields.
- Dropdown values are exact: `oneOf` constants `M3`/`M4` reject `m3`.
- `plugin check` accepts `unit` as free text (`"module"` on addendum) and lists fields alphabetically,
  not in declared order; the declared order is only used by the dialog.
