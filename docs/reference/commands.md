# Plugin world

The plugin is built against WIT world `command-plugin` (package `craft:plugin@0.2.0`). That world
imports `forms`, so no other world is needed: `WasmHost::open_form` calls `forms::open`.

# Commands the gears plugin uses

Verified with `solidcraft-cli` 0.51.2 (`run --results`, `eval`, `plugin test`). Only the keys the
plugin reads, or that a test asserts, are listed; replies hold more. Stage 2b Task 10 (Gears 0.3.0)
ran on `solidcraft-cli` and the app 0.52.0: every plugin case, `just stage1-check`, `just
ring-hand-check`, `just fuel-check` and `just mesh-check` passed there with the values recorded
below, so nothing recorded here was found changed in 0.52.0; facts first found in Task 10 are
marked as such. `just mesh-check` on 0.52.0 (Task 10, 2026-11-30, run alone, 27 min 50 s):
all 39 scripts pass (31 clear, 8 touching with shared volume 0), all 11 controls collide, none
UNFINISHED.

## Sketch commands

| Command | Parameters used | Reply |
|---|---|---|
| `sketch.create` | `plane: {origin, x_dir, y_dir}`, `name` | `{"sketch": 1, "name": "...", "frame": "world", "created": {...}, ...}` |
| `sketch.spline.fit_tolerance` | `points: [[x,y],...]`, `tolerance: 0.001` | `{"curve": "s1", "created": {"curves": ["s1"], ...}, "deviation": ..., "sketch": {"dof", "solved"}}` |
| `sketch.spline.fit_point` | `points: [[x,y],...]` (a natural cubic through every point; the strong worm wheel's flanks) | `{"created": {"curves": ["s1"], "points": ["p1", ...], ...}, "curves": [...], "sketch": {...}}` (0.53.0; no `curve` key) |
| `sketch.arc.center_point` | `center`, `start`, `end` (counter-clockwise from start to end) | `{"created": {"curves": ["a1"], ...}, "sketch": {...}}` |
| `sketch.line` | `points: [[x,y],...]` (a polyline: n points make n-1 lines) | `{"created": {"curves": ["l1", ...], ...}, "curves": [...], "sketch": {...}}` |
| `sketch.circle.center` | `center: [x,y]`, `diameter` | `{"created": {"curves": ["c1"], "points": ["c1.center"], ...}, "curves": ["c1"], ...}` |
| `sketch.polygon.circumscribed` | `center`, `diameter` (across flats), `sides: 6`, `angle` (direction of the first side's middle, deg from sketch x; default 90) | `"curves": ["l1".."l6"]`, `"support_circle": "c3"`; `created.curves` also lists the construction circles (`c3`, `c4`) |
| `sketch.move` | `entities`, `angle` (deg), `center: [0,0]`, `copy: true` | `{"created": {"curves": [copies, in the order of entities]}}`; plain copies, no pattern constraints |
| `sketch.pattern.circular` | `entities: [ids]`, `center: [0,0]`, `count` (original included) | `{"pattern": "pat1", "center": "p4", "created": {"curves": [copies, e.g. "s2","a2","l2",...]}}` |
| `sketch.finish` | `{}` | `{"profiles": 1, "sketch": 1}` |

- Curve ids are counted per sketch and per kind (`s`, `a`, `l`); read them from `created.curves`.
- A new end point that lands exactly on an existing point is joined to it (default `connect: true`),
  so a closed outline needs bit-equal junctions.
- Explicit plane: sketch x runs along `x_dir`, y along `y_dir`, the normal (positive extrude
  direction) is `x_dir × y_dir`.
- `sketch.text` (0.52.0, `run --timings`, the manual's pages): its cost grows with the text the
  sketch already holds. A four-line explanation (about 340 characters, height 5) as one text took
  1.4 s alone in a sketch and 2.0 to 2.5 s after nine short labels; after it, a 24-character line
  took 0.7 s and short labels 0.4 to 0.7 s each. The same four lines, each in a sketch of its own,
  took 0.14 to 0.30 s a line. So the manual puts each line of its explanation in its own sketch.

## Feature commands

All feature replies: `{"feature": 3, "name": "...", "bodies": [...], "created_bodies": [...],
"changed_bodies": [...], "removed_bodies": [...], "ms": ..., "warning": null}`.

| Command | Parameters used | Notes |
|---|---|---|
| `solid.extrude` | `sketch`, `distance`, `operation: "new"`, `name`, `body_name` | Extrudes along the sketch normal. |
| `solid.sweep` | `sketch`, `path_sketch`, `path: [line id]`, `twist: "<deg> deg"`, `operation: "new"`, `name`, `body_name` | **Positive `twist` turns the profile counter-clockwise seen from the path's end** (from +Z for a path along +Z): a 2 x 2 square at x 10..12 swept 10 mm up +Z with `twist: "90 deg"` ends at y 10..12, x -1..1 (bbox min [-1,-1,0], max [12.04,12.04,10]). `build_teeth` therefore passes `CylDims::row_twist_rad` (the twist of the one row it sweeps) unchanged. |
| `solid.mirror` | `bodies: [name]`, `plane: {origin, normal}`, `combine: true`, `name` | With `combine: true` the copy joins its original, which keeps its name (`changed_bodies: [name]`, no new body). Without it the copy is `"<name> (2)"`. |
| `solid.revolve` | `sketch`, `axis: {origin: [x,y,z], dir: [x,y,z]}`, `operation: "cut"`, `targets: [name]`, `name` | `axis` also takes a sketch line id, `{sketch, curve}`, `"x"`/`"y"` (sketch axes), `"X"`/`"Y"`/`"Z"` (world axes, through the origin) or a construction axis. Default angle 360 deg. All profiles of the sketch are revolved (two triangles cut both chamfers in one feature). |
| `solid.cylinder` | `diameter`, `height`, `base` (centre of the bottom face), `axis: [x,y,z]`, `operation: "join"`/`"cut"`, `targets`, `name` | A cut along the gear's x axis through a hub (curved faces both sides) works; no "planar faces only" error. |
| `solid.extrude` (cut) | `sketch`, `operation: "cut"`, `through_all: true`, `direction: "symmetric"`, `targets`, `name`; or `distance` with `direction: "symmetric"` (total thickness) | A sketch and a feature may share a name (`"g1 Bore"` for both). |

### Centre features (bore, hub, set screw, pockets)

- A join or cut with `targets: [a, b]` works on each listed body it touches and keeps them apart
  when the tool touches one of them (a join tool touching both unites them: route b of the double
  helical routes below):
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

### Routes to one double helical body (default gear: rows 3.5, groove 3; `run --results --timings`)

Tried on 2026-11-29 with the plugin of the commit before double helical gears: `plugin.run` of a
helical gear 3.5 wide (`bore_type: "none"`, otherwise dialog defaults: backlash 0.1, root fillet),
which is exactly the lower row (sweep 3.5 mm, twist 3.429354 deg), then `component.activate` of
its component and the steps below (groove: `solid.cylinder {diameter: 2 root_r = 37.567112, base:
[0, 0, 3.5], axis: [0, 0, 1], operation: "join", targets}`; mirror plane `{origin: [0, 0, 5],
normal: [0, 0, 1]}`). Step times are `--timings` (the feature's own `ms` is 0.3-0.6 s less).

| Route | Steps after the sweep, ms | Sum | Bodies | Volume mm³ |
|---|---|---|---|---|
| a. Groove (height 3) join, `solid.mirror {features: ["g1 Teeth"], combine: true}` | 937 + 4627 | 5564 | **2** (`Body1`: a feature mirror is a new body, `combine` does not join it) | 8205.531 + 4880.262 |
| b. `solid.mirror {bodies, combine: false}`, then groove (height 3) join with `targets: ["g1 Gear", "g1 Gear (2)"]` | 2367 + 3469; 2352 + 3514 | 5836, 5866 | 1 (the join removes `g1 Gear (2)`: a join tool touching two targets unites them) | 13085.792 |
| b'. The same with `body_name: "g1 Gear Upper"` on the mirror | 2311 + 3454; 2378 + 3569 | 5765, 5947 | 1 | 13085.792 |
| **c. Half the groove (height 1.5) join, `solid.mirror {bodies, combine: true}`** (kept) | 903 + 4569; 921 + 4640 | **5472, 5561** | 1 | 13085.792 |
| d. Groove (height 3) join, `solid.mirror {bodies, combine: true}` (the copy's groove overlaps the original's) | 909 + 5763 | 6672 | 1 | 13085.792 |
| p. `solid.mirror {bodies, combine: false}`, then groove (height 3) join with `targets: ["g1 Gear"]` | 2344 + 927 | 3271 | 2 | 8205.531 + 4880.262 |

Volume: 2 x 4880.262 (one row, measured) + pi x 18.783556^2 x 3 = 13085.792. 363 faces: 2 x 160
side faces, 2 end faces, 20 tooth ends on each side of the groove (the root arcs lie on the groove
cylinder, so each shoulder is 20 separate faces) and the groove face.

The union of the two flat half-groove discs is not what costs the time: `--profile` of a kept
run shows the mirror's `SmBrep::Transform` of the twisted row at about 2.7 s and its boolean at
about 1.4 s (`solid.mirror` without `combine` alone takes 2.3-2.4 s). `build_teeth` uses route c
(sweep, half groove, the herringbone mirror); a preview mirrors with `combine: false` and
`body_name: "<id> Gear Upper"`, as for herringbone (each body then carries half the groove).

| Default double helical (`type: "double_helical"`, dialog defaults, 5 mm bore) | `plugin.run` ms |
|---|---|
| kept (1 body, 12873.420 mm³, 364 faces) | 10345, 10366, 10468 |
| preview (`g1 Gear` and `g1 Gear Upper`, 6436.710 mm³ each) | 9144, 9241 |
| kept, `bore_type: "none"` (13085.792 mm³) | 9412 |
| preview, `bore_type: "none"` | 7523 |
| same session: helical kept / preview, default | 3516 / 3521 |
| same session: herringbone kept / preview, default | 22585 / 6471 |

A kept run takes more than the brief's 5 s, so the preview leaves the rows apart; it saves only the
union (about 1.4 s), and its bore then cuts two bodies.

### Whole `plugin.run` of `create` (`preview` as `plugin.run` sets it)

| Gear | preview: true | preview: false |
|---|---|---|
| Herringbone | 3384-3608 ms (2 bodies) | 20094 ms (1 body) |
| Double helical (2026-11-29, see above) | 9144-9241 ms (2 bodies) | 10345-10468 ms (1 body) |
| Helical | 1566 ms | 1568 ms |
| Spur, chamfer 0.5 | 453 ms (no chamfer) | 1255 ms |

A script tries the preview path with `plugin.inspect {path: "gears"}` (gives `approval`), then
`plugin.run {path: "gears", approval, entry: "create", preview: true, params}`.

### Known failure: tooth chamfer on a swept body

`solid.revolve` with `operation: "cut"` (the tooth chamfer) fails on a helical or herringbone body
made by `solid.sweep`: "SMLib boolean: SMLib's check refuses the result: 64 failed tests:
SmBSplineCurve::Test #13 Bad CurveCusp ... Extremely small radius of curvature". On a spur body
(extrude) it works.

Three other routes tried (while building the centre features, `solidcraft-cli eval` of `plugin.run` of a kept default helical,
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

## Components, joints and storage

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
- A new component's placement is named `<component>:1` (`"Spur m2 z20:1"`, `"Spur m2 z20 (g2):1"`)
  when no other component has its name (see the next point).
- **Numeric component ids (V5).** `component.activate` and `component.rename` also take a numeric
  component id: `{"component": 6}` → `{"active": 6}`; rename → `{"component": 6, "name": "P2
  renamed"}`. With two components named `Spur m2 z20`, `component.activate {"component": "Spur m2
  z20"}` fails: "ambiguous component `Spur m2 z20`; matching IDs: 1, 8; use a numeric component
  ID". The second one's placement is `Spur m2 z20:2`. Ids survive a `.sc` save and reopen
  (`one-spur.sc`: component 1, occurrence 2, joint `g1 Axis` id 7). So the plugin stores each
  gear's placement id (`occurrence_id`, from `component.create`'s `occurrence`), finds its
  component by that placement, activates and renames it by name unless another component shares
  the name (then by its id), and names a new gear's component `<name> (<id>)`, also for g1, when
  the design already has a component of that name. Records saved by stage 1 (no `occurrence_id`)
  are found by name, or among same-named components by one of their features. Case
  `edit-rebuild-beside-same-named` (design `same-named-spur.sc`: `one-spur.sc` plus an empty user
  component `Spur m2 z20`, id 8, placement 9 `Spur m2 z20:2`; stage 1 failed it with the error
  above).
- **`component.list {}` (V6)** lists each component with its `id`, and each occurrence as
  `{"component", "grounded", "id", "name", "parent", "transform"}` (identity transforms included);
  `compact: true` leaves identity transforms out. The root is listed too (id 0, named after the
  design).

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

### Sketch solver limit: large tooth counts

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
Module 1 with a fillet also fails at 80 teeth (4482 unknowns, 56 per tooth: the count per tooth
changes with the tooth shape too). No tooth count is the switch for every spec.

### The outline by plain copies (what `build_teeth` does)

`sketch.move {entities, angle, center: [0, 0], copy: true}` copies curves without pattern
constraints. `build_teeth` draws one tooth and doubles it (1, 2, 4, ... teeth, each copy turned
by the teeth drawn so far x 360/z), then adds the rest one binary digit at a time from the first
2^j teeth: floor(log2 z) + popcount(z) - 1 copies, at most 2 floor(log2 z), 15 for z <= 400
(383 teeth), 9 for 200. The copies' curve ids come in `created.curves`, in the order of
`entities`. The ends of the copies meet their neighbours' to a few ulps, and the profile closes
(`sketch.solve`: `"profiles": 1`). It is the only route, at every tooth count: at 20 teeth it is
as fast as the pattern, with the same body.

| Gear (script: sketch, `sketch.solve`, extrude 10) | Copies | `sketch.solve` dof | Profiles | Run | Volume |
|---|---|---|---|---|---|
| 20 teeth, module 1 | 5 | | 1 | 517 ms (pattern route 575 ms) | 3054.756 (pattern route 3054.756), 162 faces |
| 80 teeth, module 1 (pattern route fails) | 7 | | 1 | 2310 ms | 50020.988, 482 faces |
| 200 teeth, module 1 | 9 | 9196 | 1 | 10144 ms: copies 100-2272 ms each, extrude 2338-4358 | 313585.809, 1202 faces (same as the cylinder + `solid.pattern.circular` route) |
| 40 teeth, module 20, pressure angle 14.5 | 6 | 5036 | 1 | | |
| 400 teeth, module 1 / module 0.3 | 10 | 15196 | 1 | | |
| 400 teeth, module 1 / 5, pressure angle 14.5 | 10 | 18396 / 24796 | 1 | | |
| 200 teeth, module 20, pressure angle 14.5 | 9 | 18796 | 1 | | |
| 300 teeth, module 20 (root r 2975) | 11 | 28196 | 1 | | |
| 400 teeth, module 20, pressure angle 14.5 | 10 | 37596 | **0** | | |

`dof` is not the pattern's "unknowns": 200 teeth at module 1 has dof 9196 but 9602 unknowns.

`plugin test` of the whole `create` (default bore and fillet unless stated): 200 teeth module 1
15.0-15.2 s; 40 teeth module 20 pressure angle 14.5, no bore, 2.4-3.0 s.

**Known limit: very large gears.** 350 teeth module 20 pressure angle 14.5 (root r about 3475),
400 teeth module 20 (pressure angle 14.5 or 20) fail with `solid.extrude failed: g1 Profile has
no closed profiles`. A circle of diameter 8400 extrudes, so size alone is not the cause. The
ends of copies meet to 2e-13 at r 199, 2.3e-12 at r 1975 and 4.5e-12 at r 2975 (`2975` closes),
which points at an absolute tolerance for closing a profile of about 5e-12 mm. No sketch command
welds near points in one call (`sketch.constraint.coincident` takes one pair). Gears up to a
root radius of 2975 mm are verified to close. `GearSpec::validate` refuses a tip
diameter above 2000 mm (field `module`), well inside that.

### Rejected: one tooth body on a root cylinder

One closed tooth (root closed at root_r - 0.5 mm) on a `solid.cylinder` of the root diameter, then
`solid.pattern.circular`, tried by script for 200 teeth, module 1, fillet, width 10:

| Route | Slow step | Run | Result |
|---|---|---|---|
| Tooth `solid.extrude` `operation: "join"` into the cylinder, `solid.pattern.circular {features: ["g1 Teeth"], count: 200}` | pattern 22114 ms | 22.2 s | 1 body, 1202 faces, 313585.809 mm³ |
| Tooth extruded as a new body, `solid.pattern.circular {bodies}` (199 copies `g1 Tooth (2)`..), `solid.combine` join into the cylinder | combine 21886 ms | 21.9 s | the same body |
| Helical: tooth `solid.sweep` (twist 1.96 deg) as a new body, pattern, `solid.combine` | combine 59945 ms | 60.1 s | |

The union of the teeth with the cylinder is the cost.

## Ring gears (stage 2b)

Verified for stage 2b Task 3 (`solidcraft-cli` 0.51.2, `run --results --timings` of scratch
scripts outside the repository, and `plugin.run` of the built plugin).

- **One sketch, two loops, one body.** A sketch holding `sketch.circle.center {center: [0, 0],
  diameter: 135}` and `sketch.polygon.circumscribed {center: [0, 0], diameter: 100, sides: 6}`:
  `sketch.finish` gives `profiles: 2`; `solid.extrude {distance: 10}` makes one body, the region
  between the loops (56536.275 mm³ = 10 x (pi 67.5² - 8660.254), bbox ±67.5), and the same
  sketch swept 10 mm with `twist: "30 deg"` one body of the same volume (56536.275; its bbox
  ±90.787 is not tight). So `build_teeth` sketches a ring as its virtual gear's outline
  (`tooth_segments(&cyl_dims(&ring_virtual(spec)), z, false)`, copied round by doubling) plus the
  rim circle (`sketch.circle.center`, diameter 2 `ring_outer_radius`), and extrudes it (straight),
  sweeps it with the virtual gear's row twist (helical) or sweeps half and mirrors it
  (herringbone), exactly as that family's wheel. The fallback (a rim cylinder cut by the teeth)
  was not needed.
- **The plan's verified behaviour** (stage 2b Appendix A, `solidcraft-cli` 0.51.2, rings sketched
  by hand with the builders' outline): V-R6, one sketch of the virtual z60 tooth copied by 8
  `sketch.move` copies plus the rim circle (diameter 135), gives `profiles: 2` and one extruded
  body of 29564.177 mm³ (calculated 29563.997), 243 faces, in 958 ms; the helical sweep (twist
  3.266052 deg) one body of 31325.126 mm³ (calculated 31324.944) in 3.7 s, its bbox ±74.58 not
  tight (the rim is 71.35); the herringbone route (half sweep 1.633026 deg, `solid.mirror
  {combine: true}`) one body of 31325.126 mm³, the mirror 12.4 s. V-R7, on real solids: spur z20
  (defaults) at the origin, ring z60 at (40, 0, 0) at phase 0, `joint.gear {ra: 20, rb: 60,
  internal: true}` (`ratio` +0.333333), study of g1 0 to 18 deg: `clear: false` with one collision
  of `volume_mm3: 0.0`, depth 0.0896 mm at every step (78 s); the ring turned ±0.03 deg (inside
  its ±0.048 deg backlash window): volume 0, depth 0.119; ±0.1 deg: 1.314 mm³, depth 0.188; half a
  ring pitch (3 deg): 289.79 mm³, depth 2.32 (30 s); helical R z20 in an R ring z60 at 42.567111:
  volume 0, depth 0.072; in an L ring: depth 2.28, volume not measured.
- **Built rings** (`plugin.run` of `create`, rim 5, dialog defaults; `plugin.run` ms, then
  `inspect.measure`; Task 3's build, flanks fitted to 0.001 mm: with today's 0.0015 module fit the
  straight z60 measures 29564.081 mm³ and 17695.115 mm², the helical 31325.139 and 18773.778, m1
  z400 the same 78601.117):

  | Ring | Run | Volume (calculated) | Area (calculated) | Faces |
  |---|---|---|---|---|
  | straight m2 z60 | 1663 (kept) | 29564.177 (29563.997) | 17695.112 (17695.083) | 243 |
  | helical R β20 m2 z60 | 6137 (kept) | 31325.126 (31324.944) | 18773.762 (18773.731) | 244 |
  | helical L β20 m2 z60 | 6181 (kept) | 31325.126 | 18773.762 | 244 |
  | herringbone R β20 m2 z60 | 19944 (kept, one body), 10856 (preview, two bodies of 15662.563) | 31325.126 (31324.944) | | 486 |
  | straight m1 z400 (10 copies) | 15280 (kept), 15357 (preview) | 78601.117 (78592.798, 1.06e-4) | | 1603 |
  | straight m1 z383 (15 copies, the most) | 25704 (kept), 25697 (preview) | 75314.242 | | 1535 |
  | helical R β20 m1 z400 | 31809 (kept) | 83586.389 | | 1604 |
  | herringbone R β20 m1 z400 | 108413 (kept, one body), 55283 (preview, two of 41793.194) | 83586.389 | | 3206 |

  The area is 2 x the annulus + width x (arcs + involute flanks x sqrt(1 + k² b²) + 2 pi R_o), k
  the twist per mm, b the base radius (r dr/ds = b on an involute): a missing twist gives 18448.014
  for the helical ring. A left- and a right-hand ring measure the same in every value (the outline
  is symmetric under a turn of one pitch), so the hand is shown only by the probe below. At m1
  z400 the measured volume is 8.3 mm³ above the calculated one; a spur m1 z400 without fillet
  measures 8.4 mm³ below its own (1255398.662 against 1255407.039), so it is the outline at that
  size, not the ring (case `ring-400-teeth` takes a tolerance of 2e-4). Host time does not count
  toward the guest deadline; the teeth are 18 host calls at m1 z400 and at most 27 for any ring
  (herringbone z383: 15 copies), the whole `create` of that ring 37 (fake host count).
- **Space 0 and the twist, on real bodies** (`plugin.run` of `create {type: "ring", form, teeth:
  60, ring_rim: 5, helix_angle: 20, hand: "right"}`, then two thin boxes as new bodies,
  `solid.box {length: 15, width: 6, height: 0.01, corner: [55, -3, z]}` at z 0.001 (`Low`) and
  9.989 (`High`), and `inspect.interference {bodies: ["g1 Gear", "Low", "High"]}` after each
  `joint.drive` of `g1 Axis`; half a pitch is 3 deg). The box covers radius 55..70 across one
  pitch; a space centred on +x leaves less ring in it than a tooth does:

  | Ring, `g1 Axis` | `Low`: centre y, volume mm³ | `High`: centre y, volume mm³ |
  |---|---|---|
  | straight, 0 | 0.0000, 0.43869 (a space centred on +x) | 0.0000, 0.43869 |
  | straight, 3 | 0.0000, 0.45250 (a tooth centred on +x) | 0.0000, 0.45250 |
  | straight, 1 | -0.3079, 0.43916 | -0.3079, 0.43916 |
  | helical R, 0 | -0.0009, 0.34993 (a space on +x) | +0.1244, 0.38172 (a tooth at +0.27 deg) |
  | helical R, 3 | +0.0009, 0.38190 (a tooth on +x) | -0.1179, 0.34993 (a space at +0.27 deg) |
  | helical R, 1 | -0.4177, 0.35283 | +0.4633, 0.36700 |

  So a fresh ring has its space 0 (its virtual gear's tooth 0) centred on its frame's +x at the
  lower face, a positive joint value turns it counter-clockwise seen from +axis (at 1 deg the space
  is at +1 deg and the ring left in the box lies at y < 0), and a right-hand ring's spaces turn
  counter-clockwise going up: the twist over the width is 3.266 deg, so at the top the space is at
  +3.266 deg and the nearest tooth at +0.266 deg, where `High`'s ring lies at y > 0 (a left hand
  would put it at y < 0). This is the convention the internal phase rests on.
- **Overlap warnings** (stage 2b Task 7, `bounds.rs`): every gear has bounds in its frame, a
  shape across its axis and a height along it from its lower face: a wheel the disc of its tip
  circle (face width + hub high), a ring the annulus from its tooth tips to its outside radius, a
  rack the strip x 0..L, y (ha m − H)..ha m (its lower section; a helical rack's teeth lean along
  x by its shear). `shapes_overlap` compares them on parallel axes (spans along the axis, then
  the shapes in the plane: discs and annuli by their radii, a strip against a round shape by its
  nearest point and farthest corner, two strips by separating axes) and by bounding spheres on
  other axes. Two wheels are judged exactly as the earlier bounding cylinders were.
- **Large rings: the flank fit** (stage 2b Task 3 found the failure, Task 4 the remedy). With the
  wheels' spline fit (`sketch.spline.fit_tolerance {tolerance: 0.001}`) a valid straight ring
  with rim 5 fails at these sizes: `solid.extrude failed: ... SMLib extrude: SMLib's check refuses
  the result: 2 failed tests: SmTrimmingTools::Test #3 Loop Orientation: Face Loop has bad
  orientation` (Task 3, `plugin.run`):

  | Module | Built | Fails |
  |---|---|---|
  | 0.5 | z400 | |
  | 1 | z60, z399, z400 | |
  | 1.25 | z384, z400 | |
  | 1.5 | z383 | z400 |
  | 2 | z60, z100, z200, z300, z350, z383, z384 | z390, z399, z400 |
  | 3 | z300 | z400 |
  | 4 | z250, z383 | z400 |
  | 5 | | z390 (Task 4) |

  Task 3 tried at m2 z400, all failing: the rim circle drawn before the teeth; the rim as two
  arcs; a sweep with twist 0.000001 deg; the teeth copied by halving; a rim `solid.cylinder` cut
  by the virtual outline ("portable B-rep: a closed shell bounds two regions and encloses one");
  the outline body cut from the cylinder by `solid.combine`. Task 4's time-boxed experiment
  (`run --results`: `plugin.run` of the 0.2.0-stage build for rim and width, otherwise the exact
  command list `build_teeth` sends, from a native dump, with one change; straight unless stated):

  | Size | Change | Result |
  |---|---|---|
  | m2 z400 | rim 8 / rim 20 | fails (same error), 19 s each |
  | m2 z400 | face width 5 / 20 | fails (same error) |
  | m2 z400 | extrude `profiles: [{point: [405, 0]}]` (between the loops), with and without `exact_regions: true` | fails (same error) |
  | m2 z400 | flank fit 0.0001 (deviation 0.000045) | fails |
  | m2 z400 | flank fit 0.001 (default: 5 spline points, deviation 0.00026) | fails |
  | m2 z400 | flank fit 0.003, 0.005, 0.01 (3 spline points, deviation 0.0016) | **builds**, 186499.731 mm³ |
  | m2 z390 / z395 / z399 / z385 / z384 | fit 0.01 or 0.003 | builds |
  | m1.25 / m1.5 / m3 / m4 z400 | fit 0.0015 module (0.001875 / 0.00225 / 0.0045 / 0.006) | builds (deviation 0.0010 / 0.0012 / 0.0024 / 0.0032) |
  | m5 z390 | fit 0.001 / 0.0075 | fails / builds (deviation 0.0041) |
  | helical m2 z400 (sweep) | fit 0.001 / 0.003 | fails (`SMLib sweep`, same check) / builds, 198375.967 mm³ |
  | m0.5, m1 z400; m2 z60, z100, z200, z300, z350; m4 z383; m20 z95 | fit 0.0015 module (m20: 0.0075 and 0.03) | builds; m1 z400 78601.117 as with 0.001; m2 z60 29564.081 (calculated 29563.997); m20 z95 deviation 0.0071 at 0.0075 |

  Only the fit decides it: the tight fit's 5-point flank splines make the kernel's planar face
  fail at these sizes, the 3-point ones never did. So `build_teeth` fits a ring's flanks to
  0.0015 module, at least 0.001 and at most 0.0075 mm (`ring_spline_tolerance`; wheels keep
  0.001, which never failed): the deviation stays under 0.0008 module (0.007 mm at the cap),
  far inside the 0.05 mm each side of a ring's backlash. Case `ring-m2-400-teeth` pins it. The fitted
  flanks are not on the exact outline the mesh mathematics (`internal_mesh_gap`) checks: they
  come out very slightly fuller, so at a very small backlash and a large module a ring's solid can
  meet its pinion by a few microns where the mathematics says clear. `create` (and a rebuild)
  therefore warns `ring_fit` when a ring's backlash is below four times its fit tolerance (module
  2: 0.012 mm, the default 0.1 is far above; module 20, cap 0.0075 mm: 0.03 mm), naming the
  tolerance and the backlash to use. The fit is not tightened: the tight fit is what the kernel
  refuses. Should
  the kernel still refuse a ring (or any gear), the failure is reported in the user's words
  (Racks, "A solid the kernel refuses").
- **Hand, pinned** (`just ring-hand-check`, run by `just test`; scripts in `gears/tests/hand/`):
  a right- and a left-hand helical ring z60 (rim 5), each with the thin box `High` of the probe
  above at z 9.989, and `inspect.interference {bodies: ["g1 Gear", "High"]}`: the overlap's centre
  lies at y +0.124371 for the right hand and -0.124371 for the left hand; the recipe fails if the
  sign is not +/- respectively.
- **Face counts** (cases): a straight ring z60 has 243 faces (60 x 4 side faces, the rim, the 2
  ends), a helical one 244 (the swept rim is 2 faces), a kept herringbone one 486 (2 x 242 + 2
  ends), which tells a herringbone ring from a single sweep of the same volume and area.

### Mating rings and pinions (stage 2b Task 7)

`mate` with `relation: "meshes"` makes a ring gear around a picked spur, helical or herringbone
pinion (`type: "ring"`, its rim `ring_rim`, 5 mm by default), or a pinion inside a picked ring
(`type` same or the ring's family). Placement, with the picked gear's stationary reference and
its turn ψ (as the parallel relation): n = the position direction at `angle` θ; the partner's
origin is the picked origin + a_w n + ((w_picked − w_partner)/2) z (mid-planes aligned: the
helical phase is worked out there); its face is turned by `internal_phase(pinion, ring, ψ, θ)`
(ring partner) or `pinion_phase_in_ring(ring, pinion, ψ, θ)` (pinion partner) about its axis,
measured in the picked reference. `joint.gear {a: <picked axis joint>, b: <partner's>, ra:
<picked teeth>, rb: <partner teeth>, internal: true}`: a pinion and its ring turn the same way.
The link kind is `internal`; `check_links` keeps it while a gear coupling joins the two joints.
The reply gives `centre_distance`, `ratio` (partner teeth / picked teeth), the working pressure
angle, the contact ratio, `phase` (deg) and `dims` (a ring's with `outside_diameter`). A ring
partner gets no centre features whatever `bore_type` says (the mate dialog hides the centre,
body, oversize and fillet fields for type ring or rack); a pinion for a picked ring with
`bore_type` same gets none (the ring has none).

Refusals come before anything is built and name a shown field: the ring's tooth count on
`teeth` (or `ratio` when sizing by ratio: "ratio 1.4 gives 28 teeth: ..."), `ring_rim`, `type`
(a double helical pinion; a ring asked for a picked ring: "a ring gear meshes with a pinion
inside it: choose its type or same"), `relation` (crossed axes with a ring or rack picked or
asked for: "a ring gear or a rack meshes only on a parallel axis"); on the same shaft a picked
ring is refused on the pick field (Racks, "Nothing on a ring's or a rack's axis") and type ring
on `type`. The backlash, which both gears take from the picked one, is refused on `gear`/`gear_id`
("gear g1's backlash of 0 mm is too small for a ring pair (...): give gear g1 more backlash with
Edit Gear").

**The work of the check, bounded** (stage 2b Task 7; limits raised in the stage 2b math fix
round). The internal 2D check (`check_internal`) counts its work (outline points made, segments
looked at and placed, pairs of segments compared; natively about 175 thousand a millisecond) and
stops at `CHECK_WORK` (52 million): such a pair is refused on `teeth` ("a 398-tooth pinion this
close in size to a 400-tooth ring takes longer to check than a plugin run may: use a ring with
more teeth or a pinion with fewer"). A refusal's search for the smallest ring (one tooth at a
time for 8 counts, then doubling and bisection) may spend `REFUSAL_WORK` (36 million) with the
refusing check; past it the refusal says only "this ring is too small for this pinion: use a
ring with more teeth". The plugin's `fuel` is 2e10 (`gears/plugin.json`; SolidCraft's default
ceiling is 1e11, plugins-guide "Limits", so no user action is needed); Task 7 had 5e9 with
limits of 13 and 9 million, and the limits were raised four times with the fuel, keeping its
margin. Measured through the plugin (`plugin test` of the cases in a scratch copy of the
package with a lower `fuel` or `deadline_ms`; the CLI reports only each case's wall time, which
is mostly SolidCraft building, so guest time is bounded by lowering the deadline, which counts
guest compute only):

| Case | Work | Passes with | Runs out at |
|---|---|---|---|
| `mate-ring-too-close-to-check` (helical m1 z398 at 25 deg, helix 20, addendum 0.5, with a z400 ring: needs 372 million; stops at the limit) | 52 million | 2e10 | 1e10 |
| `mate-pinion-395-in-400-pa25` (accepted; refused as too long to check before the limits were raised) | 46.7 million | 2e10 | 1e10 |
| `mate-ring-391-on-386-pa25` (m1 z386 at 25 deg in z391, accepted) | 43.6 million | 2e10 | 1e10 |
| `mate-ring-387-gives-up-naming` (m1 z386 at 25 deg in z387, refused; the search would need 46.2 million and gives up) | 36 million | 1e10 | 5e9 |
| `mate-ring-301-names-308` (m1 z300 in z301, refused, names 308; gave up at the old limit) | 9.5 million | 5e9 | |
| `mate-400-on-400` (external m1 z400 with z400, accepted; no work count) | | 5e9 | |
| `mate-pinion-392-in-400` (accepted, the largest pinion at 20 deg) | 8.8 million | 3.5e9 (Task 7) | |
| `mate-ring-on-300` (m1 z300 in z400, accepted; the 400-tooth ring built) | 2.4 million | 4.81e8 (Task 10) | 4.53e8 (Task 10) |

Run times (`plugin test`, wall time of the whole case, mostly SolidCraft building the bodies):
`mate-ring-on-300` 17.6 to 19.8 s (the ring m1 z400 takes about 15 s to build; its 2D check
about 10 ms natively), `mate-pinion-392-in-400` 64.6 to 74.7 s (the m1 z392 pinion with its
fillet), `mate-ring` 2.1 to 3.1 s, `mate-ring-helical` 8.9 to 16.1 s, `mate-ring-herringbone`
23.7 s (one kept union).

The `mate-ring-on-300` row was re-measured in Task 10 (bisecting the fuel, `plugin test` of the
case alone): it passes with 4.81e8 and runs out at 4.53e8, about 190 to 200 fuel a unit of its 2.4
million with the ring's outline and build included, in line with the units below. Task 7 had
recorded 5e8 and 2.5e8 with that build, a bracket that cannot hold at 219 to 240 fuel a unit; the
older figure is replaced.

Re-measured in math fix round 5 by lowering the fuel until the run runs out: the limit case
passes with 1.156e10 and runs out at 1.125e10, so an internal unit costs 219 fuel and the
plugin's 2e10 leaves a margin of 1.73; the accepted `mate-pinion-395-in-400-pa25` (46.7 million,
the pinion built) passes with 1.133e10 and runs out at 1.109e10, 240 fuel a unit, so a unit's
cost varies with the pair by a tenth at least ("The fuel of a run", under Racks). Guest time, with `fuel` 2e10: every case passes
with `deadline_ms` 1000; at 400 the four heaviest ring cases (the limit case, z395 in z400, z391 on
z386, the z387 refusal) run out and `mate-400-on-400` and `mate-ring-301-names-308` pass. So the
heaviest run takes 0.4 to 1 s of guest compute, far inside `deadline_ms` 5000, which stays.

Accepted pairs of a few teeth' difference at several hundred teeth can need more than the fuel
(natively: m1 z395 in z400 at 25 deg 47 million, 257 ms, now within it; z398 in z400 at 25 deg,
helix 20, addendum 0.5: 372 million, 1.9 s), which is why the check itself is bounded.

**On real solids** (`just mesh-check`, scripts `gears/tests/mesh/ring*.json`; study of one picked
pitch, 19 samples). Decision 14 (V-R7) says SolidCraft reports every ring pair `clear: false`
with `volume_mm3: 0`; checked first, it is not always so: the `ring` pair (spur z20, dialog
defaults, ring z50 at 30 deg, phase 3.6) is `clear: true` (3.96 s), while the module 5 pair
(`ring-module-5`, spur m5 z20 without bore, ring z50 rim 10 at 30 deg, phase 3.6) is `clear:
false` with one collision of `volume_mm3: 0.0`, depth 0.0552 mm, at steps 0-7 and 17-18 (40.5 s):
touching contact, no shared volume, with the ring's looser flank fit at that module (0.0075 mm).
`ring-half-pitch` (the `ring` pair with g2 turned 3.6 deg, half its pitch, and linked again)
collides at all 19 samples, 306.45 mm³, depth 2.255 mm. The volume rule is also sensitive at a
large module, whose backlash window is narrow (about ±0.023 deg at m5 z50):
`control/ring-module-5-past-backlash` (`ring-module-5` with g2 turned a further 0.1 deg and linked
again) reports `clear: false` with 11.32 mm³, depth 0.2625 mm, at all 19 samples (24.8 s). So
`mesh-check` passes a script whose results are all clear, or complete (not truncated) with
collisions of volume exactly 0. A control passes only when some result is `clear: false` with a
collision of a measured volume above 0 or, when SolidCraft could not measure the volume (`null`),
of a depth above 0.5 mm: touching contact is at most about 0.09 mm deep (the ring scripts below),
the controls' collisions 0.26 mm with a volume, 1.89 mm or more without one.

`just mesh-check` (2026-11-29, the plugin of this task; dialog defaults unless stated):

| Script | Pair | Centre distance | Phase (deg) | Result |
|---|---|---|---|---|
| `ring` | spur z20 + ring z50 at 30 deg | 30 | 3.6 | clear |
| `ring-picked` | ring z60 driven to 2 deg + pinion z20 at 70 deg (study of `g1 Axis` 2 -> 8; phase 3ψ − 2θ = −134 → 10; −2 deg would give 16: 3 deg, half the ring's pitch, would give 13 either way) | 40 | 10 | volume 0, depth 0.0896 |
| `ring-x-turned` | spur z20 on axis X at (50, 10, 0), driven to 7 deg, + ring z50 at 90 deg (centre (50, 10, 30)) | 30 | 6.4 | clear |
| `ring-helical` | helical R z18 Auto driven to 11 deg + ring R z45 | 28.7328 | 0.4 | volume 0, depth 0.0776 |
| `ring-helical-wide` | helical R z20 (10 wide) driven to 4 deg + ring R z60 16 wide at 200 deg (mid-planes aligned) | 42.567111 | 1.686851 | volume 0, depth 0.0422 |
| `ring-herringbone-kept` | herringbone z20 driven to 7 deg + herringbone ring z60, both kept | 42.567111 | 2.333333 | volume 0, depth 0.0766 |
| `ring-shifted` | spur z12 Auto + ring z40 (standard distance 28) | 27.339115 | 0 | volume 0, depth 0.0141 |
| `ring-module-5` | spur m5 z20 (no bore) + ring z50 rim 10 at 30 deg | 75 | 3.6 | volume 0, depth 0.0552 |
| `control/ring-half-pitch` | `ring`, g2 turned 3.6 deg and linked again | | | 306.45 mm³, depth 2.255, all 19 samples |
| `control/ring-module-5-past-backlash` | `ring-module-5`, g2 turned 0.1 deg past its phase and linked again | | | 11.32 mm³, depth 0.2625, all 19 samples |
| `control/ring-wrong-hand` | helical R z20 + a left-hand ring z60 at 42.567111, turned 3.266052 deg (its mid-plane phase), linked | | | collides at all 19 samples, depth 1.891 mm, `volume_mm3: null` (not measured) |

## Racks (stage 2b)

Verified for stage 2b Task 4 (`solidcraft-cli` 0.51.2, `run --results` of scratch scripts outside
the repository and `plugin.run` of the built plugin; V-R1 and V-R4 of the plan's appendix hold).

- **The slider** (`joint.as_built {type: "slider", a: 0, b: "<component>:1", at: {point, z}, name:
  "<id> Slide"}`): reply `{"joint": 4, "name": "g1 Slide", "dof": [{"occurrence": 0, "dof": 0},
  {"occurrence": 2, "dof": 1}], "errors": [], "conflicts": [], "fixed": [0]}`, the same keys as a
  revolute's. `joint.list` gives it as `{"id", "name", "type": "slider", "a": 0, "b": 2, "frame_a":
  {"origin", "z"}, "frame_b", "flip", "offset", "offset_xy", "suppressed", "visible", "values":
  [{"name": "distance", "unit": "mm", "value": 0.0, "limits": null, "dynamics": null}]}` (a
  revolute's value is `{"name": "angle", "unit": "deg"}`). Without `at` a slider runs along +Z
  through the origin; an unknown `type` is refused ("`type` must be rigid, revolute, slider,
  cylindrical, ..."). `joint.drive {joint: "g1 Slide", value: 7}` replies `values: [{name:
  "distance", unit: "mm", value: 7.0}]`, `moved: true`, and `component.list` then gives the
  placement the translation along `at.z` (a slider along +Y driven to 7: `[0, 7, 0]`). The fake
  test host lists a slider with `type: "slider"` as SolidCraft does and refuses an unknown type;
  the plugin reads only the reply's `name` and `joint.list`'s `id`, `name`, `type`, `a`, `b`.
- **The rack's conventions, on built bodies** (`plugin.run` of `create {type: "rack", form:
  "straight", teeth: 10, rack_height: 12}`, `gears/tests/make/rack-base.json`, then
  `rack-moved.json`: `joint.drive g1 Slide 7`). A rack is built in its frame (`Frame::new` of its
  `pos_*` and `axis`): it lies along the frame's +x from the origin, its teeth towards +y (tips at
  y = ha m = 2, roots at -2.5, back at ha m - H = -10), its width along +z; `axis` therefore names
  its width direction, as it names a gear's axis (case `rack-on-x`: axis X puts the length along
  +Y, the tips towards +Z). Its slider `<id> Slide` runs along the frame's +x through its origin.
  After the drive to 7, `component.list` gives `Rack m2 z10:1` the transform `[[1, 0, 0, 0], [0,
  1, 0, 0], [0, 0, 1, 0], [7, 0, 0, 1]]`: a positive slider value moves the rack +x. Tooth space 0
  at x = 0: two thin boxes 1 x 1.9 x 0.01 at y 0..1.9 (between the pitch line and the tips), z
  0.001, then `inspect.interference {bodies: ["g1 Gear", "Space0", "Tooth0"]}` on the moved
  rack: the box at x 7..8 (over space 0, now at x 7) touches nothing, the box at x 9.64..10.64
  (over tooth 0, centred at 7 + p/2 = 10.141593) overlaps it fully (0.019 mm³). A helical rack's
  section is the lower one moved along x by `rack_shear` going up: case `rack-helical-left`
  (left hand) has its bbox x 0..70.503963 and centre of mass x 35.251982 (+half the shear), case
  `rack-helical-right` x -3.639702..66.864261 and 31.612280: a left-hand rack's teeth move +x
  going up, a right-hand rack's -x. With a pinion of the opposite hand the tooth lines agree (a
  right-hand pinion's bottom tooth moves +x going up; V-R5: the left rack under a right pinion is
  clear, the right one collides; mated pairs: Task 8's scripts). This is what `gear-math` assumes.
- **The plan's rack bodies** (Appendix A V-R4, 0.51.2, by hand): one `sketch.line` of the 45-point
  closed outline of a z10 rack (height 12) gives `profiles: 1` and, extruded 10, 6185.499 mm³ with
  an exact bbox; a helical left rack swept along the path `sketch.line [[0, 0], [3.639702, 10]]` on
  `plane {x_dir: X, y_dir: Z}` with `solid.sweep {orientation: "parallel"}` gives 6583.9145 mm³,
  centre of mass x 35.251982 (half the slant past the straight one), bbox x 0..70.503964 exact;
  805 points (module 2 z200) extrude to 123709.980 mm³ (the outline area × 10) in 704 ms.
- **Built racks** (`plugin.run` of `create`, height 12, width 10, dialog defaults; `run
  --timings`, then `inspect.measure`). One `sketch.line` of the whole outline (4 points per tooth
  + 5: 805 points at 200 teeth, the most) and one extrude or sweep, whatever the tooth count: the
  teeth take 4 host calls straight and 7 helical. No point limit was met at 805 points.

  | Rack | `plugin.run` ms (kept / preview) | Volume mm³ |
  |---|---|---|
  | straight m2 z10 (case `rack-teeth`) | about 80 (case) | 6185.499 (calculated 6185.499) |
  | helical L β20 m2 z10 (case `rack-helical-left`) | about 150 (case) | 6583.915 |
  | straight m1 z200 (case `rack-200-teeth`) | 785 / 775 | 68514.107 (calculated 68514.107) |
  | helical L β20 m1 z200 | 1659 / 1665 | 72925.629 |
  | straight m3 z200 (1885 mm long) | 772 / 771 | 165587.618 |
  | helical L β20 m2.9 z200 (1939 mm) | 1498 | 172437.797 |
  | helical L β20 m3 z200 | refused: "teeth: the rack is longer than 2000 mm" | |

  A rack makes no slow step, so a preview builds the same body.
- **Rebuild of a slid rack** (case `edit-rack-slid` on `rack-moved.sc`): `create {gear_id: "g1",
  type: "rack", teeth: 14}` rebuilds it where its slider put it (bbox x 7..94.964594), keeps
  `g1 Slide` and renames the component `Rack m2 z14`.
- **Overlap warnings**: a rack is bounded by its strip (Ring gears, "Overlap warnings").
- **A solid the kernel refuses** (the extrude, sweep or mirror that makes any gear's solid) is
  reported as `gear <id>: SolidCraft could not build the solid of this ring gear (<z> teeth, module
  <m>, outside diameter <d> mm), so nothing was changed. If it is a large gear, a slightly
  different tooth count or a smaller module may build. SolidCraft said: <its message>` (a rack:
  `this rack (... length <L> mm)`; a wheel: `this spur gear (... tip diameter <d> mm)`). The
  wording does not say the size is the cause: the same command also fails for other reasons. A
  failed command discards the whole run (plugin-runtime.md), so nothing was changed.
- **A rack keeps its slider, a wheel or ring its revolute.** A rebuild keeps the gear's joint, so
  `create` with `gear_id` refuses a type change to or from a rack (field `type`: "a rack slides
  on a slider joint and every other gear turns on a revolute joint, ... create a new gear
  instead"), linked or not, before anything is deleted (cases `edit-spur-to-rack`,
  `edit-rack-to-spur`). A gear on a shaft (locked, the base of a shaft, or with a shaft link)
  may not change to or from a ring (field `type`).
- **Nothing on a ring's or a rack's axis.** `mate` with `relation: "same_shaft"` refuses a picked
  ring or rack before anything is built, on `gear` or `gear_id` ("... cannot carry a second gear
  on its axis: pick a wheel"), whatever `type` is asked for (a spur stacked on a rack's slider
  would slide with it), and refuses `type: "ring"` or `"rack"` for the stacked gear (field `type`).
- **The slider on a non-default axis, on a real run** (case `list-rack-x-slid`, design
  `rack-x-slid.sc`: a rack on axis X at pos_x 5, `joint.drive g1 Slide 7`): the body's bbox is
  x 5..15, y 7..69.831853, z -10..2, rack-on-x's moved +7 along Y, its frame's x; `list` gives
  `origin_now` (5, 7, 0), `axis_now` (1, 0, 0). Axis Y off the origin: case `rack-on-y` (length
  along +Z, tips towards +X).

### Mating racks and pinions (stage 2b Task 8)

**`joint.rack_pinion`, verified again** (2026-11-29, `run --results`, components P and Q on
revolute joints `p Axis` at the origin and `q Axis` at (50, 0, 0) about +Z, R on the slider `r
Slide` at (20, 0, 0) along +Y; scratch script outside the repository):

| Call | Reply |
|---|---|
| `{a: "p Axis", b: "r Slide", radius: 20}` | `{"link": 0, "ratio": 0.3490658503988659, "dof", "errors": [], "conflicts": [], "fixed": [0]}` (mm per degree, r π/180) |
| `joint.list` then | link `{"a": 10, "b": 11, "coupling": {"radius": 20.0, "type": "rack_pinion"}, "ia": 0, "ib": 0, "offset": 0.0, "ratio": 0.349066, "unit": "mm"}` |
| `joint.drive p Axis 10` | `R:1`'s transform translation (0, 3.490659, 0): a positive pinion turn moves the slider along its +z |
| `{a: "r Slide", b: "q Axis", radius: 20}` | `ratio` 2.864788975654116 (degrees per mm, 180/(π r)); `joint.list` `unit: "deg"`; `joint.drive r Slide 5` turned `q Axis` to +14.3239448783 |
| `{a: "p Axis", b: "q Axis", radius: 20}` | refused: "invalid parameters for `joint.rack_pinion`: couple a joint that turns (revolute) with one that slides (slider)" |
| `{a: "p Axis", b: "Nothing", radius: 20}` | refused: "... no joint `Nothing`" |
| `{a: "r Slide", b: "r Slide", radius: 20}` | refused: "... couple two different joints" |
| `{a: "p Axis", b: "r Slide"}` (no radius) | refused: "... `radius` must be a length (mm or an expression) or a round face ({circle: [x, y, z]})" |

The fake host answers and refuses the same way (`fake_rack_pinion_is_as_strict_as_solidcraft`).
The plugin reads only the reply's `link`, and from `joint.list` each link's `a`, `b` and
`coupling.type`.

**Placement, a picked pinion** (`plan_rack`). Let n be the unit direction at the position angle θ
from the pinion's centre (in its stationary reference) and z its axis. A positive revolute value
turns the pinion counter-clockwise seen from +z ("Tooth 0 and the joint's sign"), so the point of
its pitch circle at n moves along d = z × n. The rack's frame is placed with x = d, y = −n, z = z:
d × (−n) = −(z × n) × n = z, so it is right-handed. Then:

- its teeth (its +y) face the pinion and its reference line (y = 0) lies the pitch line distance
  h = r1 + x1 m_n from the pinion's centre: the origin has h n;
- its slider runs along its x = d (`finish_rack`), so a positive slider value moves the rack the
  way the pinion's pitch point moves for a positive turn; `joint.rack_pinion {a: <pinion axis>, b:
  <id> Slide, radius: r1}` moves it r1 per radian, the pitch line's speed (the reference pitch
  radius, not h: the rack's travel per tooth is its pitch π m_t = 2π r1 / z1, Decision 13);
- its mid-width is the pinion's mid-plane (the helical phase is worked out there): (w1 − w_rack)/2
  along z;
- its middle space k* = ⌊z_rack/2⌋ lies at mid-width at k* p + shear/2 along it (`rack_space_x`;
  a left-hand rack's sections move +x going up); it must stand `rack_shift(pinion, ψ, θ)` = e0
  along d from the pitch point (the space facing the pinion's tooth on the line of centres, the
  pinion turned ψ, within half a pitch): the origin has (e0 − k* p − shear/2) d.

So origin = picked origin + h n + (e0 − k* p − shear/2) d + ((w1 − w_rack)/2) z, the frame gear-math's
2D check uses (`rack_mesh_gap`: the rack's x along d, its y along −n, its middle space at h n +
shift d). The rack is built along its stored frame's x and turned onto that frame by
`occurrence.move` before the slider is made (V3, V4). The reply gives `pitch_line_distance`,
`travel_per_turn`, `contact_ratio` and `rack_shift` (e0, mm) instead of `phase`.

**Placement, a picked rack** (`plan_pinion_on_rack`). R is the rack's frame where it now stands
(its slider's travel included, `component.list`). The pinion stands over the rack's middle plus
`rack_offset`: x_F = L/2 + rack_offset along R.x, its centre C = R.point(x_F, h, w_rack/2) (h above
the reference line, at the rack's mid-width), its axis R.z, its origin C − (w_pinion/2) R.z. Seen
from it the rack lies at n = −R.y, so d = R.z × (−R.y) = R.x: a positive pinion turn moves its
pitch point along the rack's +x, the way a positive slider value moves the rack, and
`joint.rack_pinion {a: <id> Slide, b: <pinion axis>, radius: r1}` turns the pinion 180/(π r1)
degrees per mm. Its face is turned by `pinion_on_rack_phase(rack, pinion, x_F, n_angle)` (n_angle
= n's angle in the rack's stationary reference), which puts a pinion tooth facing the rack space
nearest the foot; the reply gives it as `phase` (deg) with `rack_offset`. The angle is not used.

**Which offsets a pinion may take.** gear-math's `rack_holds_pinion(pinion, rack, shift)` (the
path of contact, the larger of (ha − x1) m_n / tan α_t and the pinion's side, stays over the
rack's teeth through one pitch of the rack's travel along +x, in every section) judges a travel
by its two ends. A rack slides both ways, so the plugin judges the placement with
`rack_holds_pinion_both_ways` (that rule at shift and at shift − p: one pitch either way), shift =
`rack_space_x(k*)` − x_F (Task 8 fix round 1; Task 8 first judged one way only, which accepted
+25.92 mm for a z20 pinion on a z10 rack, its contact at the rack's end at rest). Plan Decision
8's bound L/2 − p/2 (±28.27 mm) would let the contact run off the end. A z20 pinion (reach 5.494955
mm) on a straight z10 rack may stand within ±(4p − 5.494955) = ±19.637786 mm; an 11-tooth pinion
(Auto shift 0.356622, reach 4.93) within ±20.20 (a scan in 0.01 mm steps; the passing offsets are
one interval). An offset outside is refused on `rack_offset`, naming the range rounded inwards
(since 0.4.1 "Offset along the rack 40 mm is too large for this rack and pinion: use -19.63 to
19.63 mm (the pinion stands over the rack, its contact on the teeth through one tooth of travel
either way).", case `mate-pinion-off-rack`; 0.4.0 said "... rack_offset from -19.63 to 19.63 mm"). A rack made from a picked
pinion needs no such check: `check_rack`'s worst-phase length rule implies both ways for every
shift within half a pitch (`a_rack_holds_its_pinion_both_ways`). **`motion.interference` cannot
see lost contact, only collisions**: a pinion past the rack's end collides with nothing, so the
scripts `rack-end` and `rack-end-far` show only that the rack's ends do not hit the pinion; the end
rule itself is proven by the native sweeps.

**Refusals** (before anything is built; each names a field the dialog shows): `size_by` ratio for
a rack partner or a picked rack on `ratio` ("a rack has no turning ratio: give its tooth count");
`angle` other than 0 with a picked rack on `angle`; `rack_offset` other than 0 with a picked gear
that is not a rack on `rack_offset` (`parse_mate` reads `rack_offset` as 0 where the dialog hides
it: crossed axes, the same shaft, type ring or rack); a herringbone or double helical pinion, a
rack, ring or wrong-family pinion for a picked rack on `type`; crossed axes on `relation`. The rack
refusals are placed by their cause, which gear-math returns beside the field and reason
(`check_rack_with_cause`, `rack_partner_with_cause`, `pinion_for_rack_with_cause`: `RackCause`
Types, Mismatch, Spec, TipClearance, ContactRatio, Collision, TooShort, Cost), not by their text.
With a picked pinion the rack copies its tooth values and the pair is judged on the endless rack,
so a copied value the rack cannot take (spaces that close at the root at pressure angle 30 with
dedendum 2), a tip clearance, a collision, a contact ratio under 1 and a check too costly go on
the pick field (`gear`/`gear_id`: "gear g1 cannot mesh with a rack: this pair would mesh with a
contact ratio of 0.71, under 1" for addendum 0.5 at 30 degrees); a rack too short, or longer than
2000 mm, on `teeth`. With a picked rack, a rack too short for the pinion and a tip clearance its
own heights cause go on the pick field ("gear g1 cannot carry this pinion: the rack is too short
...: use a rack of at least 6 teeth"); a collision, a contact ratio and the cost on `teeth` (the
pinion's size can change them), and a pinion over 2000 mm across on `teeth` ("choose another
tooth count").

**Links.** The link kind is `rack`. `Store::check_links` keeps it while a `rack_pinion` coupling
joins the two gears' joints (the pinion's axis, the rack's slider), either way round.
`untracked_links` counts `gear` and `rack_pinion` couplings; `joint_owner` also knows `<id> Slide`;
an edit of a gear whose axis has an untracked rack and pinion link is refused as for a gear link
("... has a rack and pinion link to g2 Slide (gear g2) that Gearwright does not track ..."); for a rack
the refusal names its own joint as the slider it is ("gear g2's slider joint g2 Slide has a rack
and pinion link to g1 Axis (gear g1) ..."). A second pinion on a rack already linked is allowed: a
second `joint.rack_pinion` from the same slider, both links recorded (case
`mate-second-pinion-on-rack`, design `rack-20-with-pinion.sc`).

**On real solids** (`just mesh-check`, scripts `gears/tests/mesh/rack*.json`, dialog defaults
unless stated: backlash 0.1, a pinion's 5 mm bore and root fillet; a study of one pitch of the
driven member in 18 steps, 19 samples, `motion.interference {budget_s: 600}`). Every pair the
plugin made, from either end, is `clear: true`; the link's sign is what the teeth need: the
`rack` pair relinked with `reverse: true` is in phase at rest yet collides as soon as it moves.

| Script | Pair | Result |
|---|---|---|
| `rack` | spur z20 + rack z10 at angle 0 (study `g1 Axis` 0 → 18) | clear |
| `rack-helical` | helical R z20 driven to 7 deg + rack (left) z12 at angle 200, rack_shift −3.009234 (−7 deg would give −1.523362) (study 7 → 25) | clear |
| `rack-shifted` | spur z10 Auto (x 0.415111) + rack z10, pitch line distance 10.830222 (study 0 → 36) | clear |
| `rack-picked` | rack z10 slid to 5 + spur z20 at rack_offset 3, phase 9.405633 (study `g1 Slide` 5 → 11.283185) | clear |
| `rack-helical-wide` | helical rack R z12 (10 wide) + pinion L z20 16 wide at rack_offset 2, mid-planes aligned (study `g1 Slide` 0 → 6.686426) | clear |
| `rack-end` | rack z10 + spur z20 at rack_offset −19.6, near the −x end, the rack slid toward it (study `g1 Slide` 0 → 6.283185) | clear |
| `rack-end-far` | the same at rack_offset +19.6, near the +x end, slid the other way (study `g1 Slide` 0 → −6.283185) | clear |
| `rack-picked-helical-wide` | helical rack L z20 16 wide + pinion R z12 Auto at rack_offset 2, phase 21.026596 (study `g1 Slide` 0 → 6.686426) | clear; the pinion turned to 15.555404 (a value the Task 8 review proposed) collides at all 19 samples, depth 1.033 mm |
| `rack-x-turned` | spur z20 on axis X at (50, 10, 0) driven to 7 deg + rack z10 (rack_shift 2.443461, the rack along +Z) (study 7 → 25) | clear |
| `rack-hand-placed` | helical R z20 + a left-hand rack z10 created at (−33.432131, −21.283555) (its mid-width space under the tooth), linked radius 21.283555: the passing twin of `control/rack-wrong-hand` | clear |
| `control/rack-half-pitch` | `rack`, link deleted, g2 Slide driven 3.141593 (half a pitch), linked again | collides at all 19 samples, 236.24 mm³, depth 2.133 mm |
| `control/rack-reversed-link` | `rack`, relinked `joint.rack_pinion {..., reverse: true}` | collides at steps 1-8 and 10-17 (in phase at 0, 9 and 18), 225.67 mm³, depth 2.100 mm |
| `control/rack-picked-reversed-link` | `rack-picked`, relinked slider first with `reverse: true` | collides at steps 1-8 and 10-17, 226.24 mm³, depth 2.111 mm |
| `control/rack-wrong-hand` | `rack-hand-placed` with a right-hand rack, moved by the shear (3.639702) so that its mid-width space is again under the tooth: (−29.792429, −21.283555) | collides at all 19 samples, depth 1.875 mm, `volume_mm3: null` |

No pair built as the mathematics says collided.

**The cost of the check, through the plugin** (`plugin test` of the cases in a scratch copy of
the package with a lower `fuel` or `deadline_ms`, as for rings). `check_rack` costs 1.6 to 4 ms
natively for ordinary pairs (m2 z20 + z10 1.6 ms, m1 z300 + z200 2.3 ms, m1 z400 + z200 3.9 ms);
with backlash 0 every position is refined: m2 z20 + z10 27 ms, m1 z400 + z200 157 ms (release,
scratch timing program).

| Case | Passes with | Runs out at |
|---|---|---|
| `mate-rack-400-backlash-0` (m1 z400 backlash 0 + rack z200, accepted) | fuel 1e10; deadline 1000 ms | fuel 5e9; deadline 400 ms |
| `mate-rack-turned-backlash-0` (m2 z20 backlash 0, turned 30 deg, + rack z10) | fuel 1.25e9; deadline 200 ms | |
| `mate-rack-on-300` (m1 z300 + rack z200) | fuel 1.25e9; deadline 200 ms | |

`mate-rack-400-backlash-0` is the costliest module 1 rack mate of the dialog's standard heights
(14.1 million units of work; after round 3's cheaper vertex test it fell from 125 to 80 ms
natively and passes with fuel 5e9 and `deadline_ms` 400, which the table's row predates), not the
costliest rack mate: that is
`mate-rack-m03-400-pa25-backlash-0` (spur m0.3 z400 at 25 deg, addendum 1.5, dedendum 1.6, shift
-0.6, backlash 0, + rack z200; 27.4 million, the worst of the corner search below), which passes
with fuel 1.033e10 and runs out at 1.016e10: a margin of 1.9 under the plugin's 2e10.
`mate-rack-m03-400-tall-backlash-0` (spur m0.3 z400 at 14.5 deg, addendum 1.5, dedendum 2,
backlash 0; 24.3 million, the worst known in round 3) passes with fuel 1e10 and runs out at 5e9,
and with `deadline_ms` 1000 (out at 400). Wall time
(`plugin test`, mostly SolidCraft building): `mate-rack-400-backlash-0` 22 to 39 s,
`mate-rack-on-300` 10 to 18 s, the small rack cases 0.1 to 1.6 s.

**The external and rack checks, bounded** (stage 2b math fix rounds 3 to 5). `check_external`
and `check_rack` count their work as the internal check does and stop at a limit; a pair that
needs more is refused on `teeth` ("this pair takes longer to check than a plugin run may: give
it some backlash or use gears with fewer teeth"; a rack's, which `mate` words by its cause,
"... or use a pinion with fewer teeth"), never accepted. The external check stops at
`EXTERNAL_CHECK_WORK` (104 million; its count also includes the sorts of its pieces, so that it
follows its time), the internal check at `CHECK_WORK` (52 million), the rack check at
`RACK_CHECK_WORK` (29.7 million; until round 5 it shared the internal check's 52 million, which
no input found reaches, but a rack unit costs the most fuel: see "The fuel of a run"). The vertex
test of the touching rule was made cheaper in round 3 (each vertex once, the gap's sort reused,
only vertices near the other outline): the costliest rack check of then fell from 366 to 140 ms
natively. All three checks judge a pair at rotation 0 and position angle 0, whatever the
placement, so the verdict does not depend on where `mate` puts the partner (the work of a pair
does vary with the angle: spur m0.3 z400 at 30 deg without backlash, with its twin, needs 146.6
million at 0 and 167.0 at 0.3 rad). The work also differs a little with which gear is given
first (88.3 against 88.9 million for one pair), so an edit re-checks an external pair in the
order it was mated in, the picked gear (the link's `a`) first.

What the limits refuse, as measured by a search over the corners of the valid ranges (gear-math
`rack_pair` test `worst_cost_inputs_of_the_three_checks`, round 5; run in release with
`--ignored`, about an hour). What it covered, inputs `validate` accepts only:

- gears: modules 0.3, 0.4, 0.5, 0.7, 1, 2, 5 and 20; pressure angles 14.5, 20, 25 and 30; six
  tooth heights (1 / 1.25, 1.2 / 1.6, 1.2 / 2, 1.5 / 1.6, 1.5 / 2, 0.3 / 0.4); spur and helical
  20 and 45 degrees; five shifts (none, automatic, 0.5, 1.0, -0.6); fillet on and off; backlash
  0, 0.0005, 0.001 and 0.01;
- tooth counts chosen at each backlash (a gear valid only without backlash is the heaviest
  kind; round 4 chose them at backlash 0.1 and so missed those): the most valid (400 where the
  size allows), and for modules up to 0.5 also 395, 390, 380 and 360;
- external pairs, the larger gear first: the gear of the most teeth with its twin, with one
  tooth fewer (automatic shift) and with unshifted partners of 300 and 200 teeth and, for
  modules up to 1, of 395, 390, 380 and 360; a gear of fewer teeth (modules up to 0.5) with its
  twin and with unshifted partners of each fewer count of that list;
- racks of 200 teeth (or the most valid) with each of those gears;
- rings of 400 teeth (or the most valid; for modules up to 0.5 also 390, 380 and 360) round
  pinions 5 and 8 teeth smaller, at the least ring backlash and at 0.01 more.

Other inputs were not searched; in particular no gear of fewer than 360 teeth as the larger
gear of an external pair, and no ring of fewer than 360 teeth.

| Check (limit) | Inputs reaching the 2D check | Refused for cost | Heaviest accepted |
|---|---|---|---|
| external (104 million) | 161,312 | **4,196**, all at module 0.3, 0.4 or 0.5 with a larger gear of 360 to 400 teeth (every count tried): module 0.3 **2,696** (2,681 at backlash 0: 1,144 with a 400-tooth gear, 625 with 395, 465 with 390, 305 with 380, 142 with 360, their partners down to 200 teeth; 11 at backlash 0.001: helical 20 deg at 14.5 deg, shift 1.0, 380 to 400 teeth; 4 at 0.01: helical twins of 360, 395 and 400 teeth; none at 0.0005), module 0.4 **1,270** (backlash 0: 526, 316, 228, 140 and 60 by the same counts; partners down to 300 teeth), module 0.5 **230** (backlash 0: 99, 56, 41, 24 and 10; partners down to 300 teeth). None at module 0.7 or more | within 0.1 million of the limit at modules 0.3 to 0.5 (so the limit bounds the cost there); 98.6 million at module 0.7, 87.1 at 1, 73.0 at 2, 60.7 at 5, 22.6 at 20, all without backlash |
| rack (29.7 million) | 39,264 | **none** | 27.4 million (spur m0.3 z400 at 25 deg, 1.5 / 1.6, shift 0.5 or -0.6, backlash 0; 27.2 with 395 teeth, 27.0 with 390); 23.6 at module 0.4, 21.6 at 0.5, 19.3 at 0.7, 17.5 at 1, 15.2 at 2, 13.1 at 5, 6.8 at 20 |
| internal (52 million) | 24,100 | **509**, with rings of every size tried at modules 0.3 to 0.5 (360, 380, 390 and 400 teeth, pinions 5 and 8 fewer): module 0.3 **371** (341 at the least backlash 0.004, 30 at 0.014), 0.4 **92** (60 and 32), 0.5 **42** (26 and 16); module 2 **4** (helical 45 deg at 30 deg, 0.3 / 0.4, backlash 0.022, pinions of 392 and 395 teeth in a 400-tooth ring). None at module 0.7, 1, 5 or 20 | within 0.05 million of the limit (m0.3 z375 in z380 at 14.5 deg); 28.8 million at module 0.7, 24.2 at 1, 17.6 at 2, 14.5 at 5, 2.5 at 20 |

For six accepted external pairs within 3% of the limit the verdict depends on which gear is
given first (103.55 to 103.92 million with the larger gear first, over the limit the other way
round): hence the re-check in the mate's own order.

**The fuel of a run** (math fix round 5). Fuel is measured by `plugin test` of a case in a
scratch copy of the package whose `runtime.limits.fuel` is lowered, bisecting between a value at
which the case passes and one at which it "used all ... fuel allowed" (a refusal before any
check needs under 1.7e7). The plugin's fuel stays 2e10.

| Run | Work | Passes with | Runs out at | Fuel a unit |
|---|---|---|---|---|
| `mate-m04-400-too-long-to-check` (external, refused after spending the limit; the calibration pair) | 104 million | 8.19e9 | 8.13e9 | 78 |
| `mate-helical-m03-400-hx45-backlash-0` (external, accepted; the partner built) | 103.8 million | 8.52e9 | 8.28e9 | 81, build included |
| `edit-too-many-large-partners` (three external re-checks; refused when the run's budget is spent) | 104 million | 9.22e9 | 8.98e9 | 87 |
| an edit accepted with one such partner (scratch design: the first two commands of `spur-m05-400-three-heavy.json`), g1 rebuilt | 89.1 million | 7.90e9 | 7.70e9 | 87, rebuild included |
| `mate-ring-too-close-to-check` (internal, refused after spending the limit) | 52 million | 1.156e10 | 1.125e10 | 219 |
| `mate-pinion-395-in-400-pa25` (internal, accepted; the pinion built) | 46.7 million | 1.133e10 | 1.109e10 | 240, build included |
| `mate-rack-m03-400-pa25-backlash-0` (rack, accepted; the rack built) | 27.4 million | 1.033e10 | 1.016e10 | 374, build included |
| `edit-pinion-395-in-400-wider` (Task 10: the pinion of `mate-pinion-395-in-400-pa25`'s pair rebuilt 12 wide; the ring check again, then the 395-tooth pinion rebuilt) | 46.7 million | 1.131e10 | 1.122e10 | 242, rebuild included |
| scratch: helical m0.3 z400 at 25 deg, helix 20, 1.5 / 1.6, shift -0.6, backlash 0, with a 4-tooth rack (the full 2D check, then refused as too short; nothing built) | 26.1 million | 9.69e9 | 9.53e9 | 367 |
| scratch: `create` of a spur gear m0.5 z400 (what a rebuild costs: the outline's points; SolidCraft's own building is not the plugin's fuel) | no check | 2.4e7 | | |

A unit's time varies with the pair. Natively, on one thread (`rack_pair` test
`probe_external_units_against_time`, the best of three runs each; 301 pairs that spend over a
quarter of the limit, a sample of the search's 400-tooth gears of modules 0.3 to 2 at backlash 0
and 0.0005), external units run at 413 to 775 thousand a millisecond, the calibration pair's at
577: a unit costs up to 1.40 times the calibration pair's time (a pair that needs 75.5 million),
and among the 29 pairs of the sample that spend over nine tenths of the limit up to 1.12 times,
which is what the fuel of `edit-too-many-large-partners` shows (87 against 78). Were a pair at
the limit 1.40 times dearer than the calibration pair, the external limit would cost 1.14e10.

One work budget for a whole run. `mate` makes one pair check; an edit re-checks every link of
the edited gear (root fillet, tooth chamfer, face width, a rack's tooth count), so three large
partners cost three checks: before round 5 the edit of case `edit-too-many-large-partners` (g1
with three 300-tooth partners, each pair 89.1 million with g1's fillet off) used all 2e10 fuel
and the run was stopped by SolidCraft instead of answering. Now every check of a run draws on
one budget (gear-math `mesh_check::RunWork`, `RUN_WORK`; the `_within` forms of the three
checks), counted so that it bounds fuel: an external unit weighs 1, an internal unit 2, a rack
unit 3.5 (integers 2, 4 and 7 of a budget of 208 million half units), and the budget is one
external check's limit, 104 million external units, which is also the internal check's limit
(52 million) and the rack check's (29.7 million) at their weights. So the checks of a run cost at
most what one check at its limit may: 1.14e10 fuel for external units at the dearest seen by
time, 1.16e10 for internal units as measured at the limit (1.25e10 at the 240 a unit of the
m1 z395 pair), 1.11e10 for rack units, and no more for any mixture. A check may
spend its own limit or what is left of the budget, whichever is less; one that the budget stops
is refused for cost, never accepted, and the edit is refused on the edited field with nothing
changed: "this change cannot be checked: gear g1's partners g2 and g3 together take longer to
re-check than one plugin run may, so nothing was changed (each pair as it stands was accepted when
it was mated): leave the root fillet as it was, or delete the components of gears g2, g3 and g4
(every gear meshing with gear g1: its backlash cannot change while it meshes), give gear g1 some
backlash with Edit Gear (the default 0.1 mm makes the checks quick) and mate again" (Task 10: it
names the partners whose re-checks cost a hundredth of the budget or more, and the one that ran
out, not crossed or small mates; when none cost that much by itself, every earlier one that spent
any work, since together they made the cost. g4's check never ran. The way out names every gear
meshing with g1, since any mesh locks the backlash, and their components, since a body deleted
alone leaves SolidCraft's link, which locks it as an untracked link; Mate Gear shows no backlash
field for a meshing partner, which copies the picked gear's, for a ring or rack pinion too. Test
`a_gear_refused_for_cost_takes_the_way_out_its_refusal_names` walks this path to an accepted
edit for wheels, and its first steps for a ring and a rack. A gear valid only without backlash
cannot take it.) A pair that alone passes its check's limit keeps the wording of Task 9 ("... are too large a
pair to re-check within a plugin run ..."), and so does a pair that ran out of the budget after
earlier re-checks spent under a hundredth of it: it had nearly the whole budget, its own limit.
Whether a pair cut short after costlier re-checks would alone have passed its own limit cannot be
told without spending more than the budget, so it is named among the partners together. `mate`'s
one check is the whole run's, so its refusals are unchanged. The rebuild that follows an accepted
edit adds little (under 3e7 fuel for a 400-tooth spur gear), so the checks are the cost of a run:
the dearest run measured, the internal limit case, needs 1.156e10, a margin of 1.73 under the
plugin's 2e10; a run of internal checks at 240 fuel a unit would keep 1.6. By native time (a
scratch probe, one thread, the best of three runs: 244 internal pairs that need over 13 million,
every seventh of the search's gears of modules 0.3 to 2 at the least ring backlash, in rings of
400 and 360 teeth) no sampled pair takes longer than the two internal runs measured in fuel (198
ms at most, against 239 and 249 ms), though a unit's time spreads from 111 to 352 thousand a
millisecond: the pairs with the dearest units need few of them.

What the budget refuses: an edit of a gear whose re-checks together need more than 104 million
external units. Without backlash that is soon reached (spur m1 z400 at 20 deg, backlash 0: 78.2
million with a 400-tooth partner, 64.0 with 200, 47.3 with 100, 32.4 with 40 teeth; with the
fillet off 66.1, 52.7, 39.6 and 26.6), so such a gear with two 400-tooth partners, or with four
40-tooth ones, can no longer change its root fillet, chamfer or face width; with the default
backlash 0.1 the same pairs need 3.0, 2.5, 1.8 and 1.3 million. A rack with two of the costliest pinions
(27.4 million rack units each) is refused the same way; one is re-checked.

`just fuel-check` (part of `just test`) pins the margin: it runs the pinned worst-cost cases
(`mate-ring-too-close-to-check`, `mate-pinion-395-in-400-pa25`, `mate-ring-387-gives-up-naming`,
`mate-m04-400-too-long-to-check`, `mate-rack-m03-400-pa25-backlash-0`,
`edit-too-many-large-partners`, and since Task 10 `edit-pinion-395-in-400-wider`) in a copy of the package whose fuel is the manifest's times
2 / 3 (1.33e10), and fails if one runs out. The other pinned cost cases
(`mate-helical-m03-400-hx45-backlash-0`, `mate-ring-391-on-386-pa25`,
`mate-rack-helical-m03-400-backlash-0`, `mate-rack-m03-400-tall-backlash-0`,
`mate-m03-400-backlash-0-too-long-to-check`) were run at that fuel once in round 5 and pass; they
are left out of the recipe for their seven minutes of building. Guest time, at
fuel 2e10: every case passes `deadline_ms` 1000 and the heaviest run out at 400 (rounds 3 and
4), so the heaviest runs take 0.4 to 1 s of guest compute, inside `deadline_ms` 5000.

**An edit that moves gears to fit new teeth** (2026-11-30) makes no more pair checks than any edit
(one per link of the edited gear, from the same run budget); what it adds is the plan (a walk of
the train) and one `joint.edit` per joint moved. Measured by `plugin test` of one case on a chain
of 101 spur gears (each mated to the last, no bore, no fillet; a 17 MB design, not kept): g1
rebuilt with 21 teeth, moving the other 100, runs out at 3.5e8 fuel and passes at 5e8; the same
design's edit of g1's face width alone (nothing moves) passes at 3.5e8. So moving 100 joints costs
under 3e8 more than an edit that moves nothing; at the limit of 130 joints and links (fix round 1:
a star of 65 partners round a busy gear, see "Moving a built gear") the whole edit passes at 8e9,
its 65 pair re-checks drawing on the run's work budget as any edit's do. An edit of the heaviest
pinned pair (1.1225e10) with the most joints to move would stay under about 1.2e10, inside the
1.33e10 `just fuel-check` pins: the worst case of a run is unchanged, and the recipe keeps its
cases.

Tooth spaces that close above the root circle (Task 8's fix rounds; the record that round 4's
rewrite of this section had dropped, restored in round 5). The gear named here is not one that
"cannot be built", as rounds 3 and 4 wrote elsewhere: since Task 8's fix round 1 `validate`
refuses it before anything is built (on `dedendum` at backlash 0, on `teeth` at backlash 0.1).
The review's worst external input (spur m0.3 z400 at 25 deg, addendum 1.5,
dedendum 2, automatic shift) could not be built: `create` of it failed in
`sketch.spline.fit_tolerance` ("a curve needs at least 2 distinct points"). The cause (Task 8 fix
round 1, M7): its flanks start at the root circle (r 59.4, above the base circle 54.378467),
where each tooth is already as wide as the angular pitch, so the tooth spaces close above the
root circle and the root fillet fitted into them (`fitted_fillet` shrinks it until its root point
is not past the middle of the space) shrinks to a point, 41 equal points. Without the fillet the
outline's flanks cross. A sweep of 12012 valid corners (modules 0.3 to 20, 6 to 400 teeth,
14.5 to 30 degrees, six height pairs, four shifts, backlash 0 and 0.1, fillet on and off) found
574 such fillet splines of length 0 and 574 crossing outlines without a fillet, at every module
(the condition is in angles): from dedendum 1.99 at 22.5 degrees (400 teeth), 1.75 to 1.9 at 25
(400 to 100 teeth), 1.4 to 1.55 at 30 (400 to 50 teeth), with addendum 1 and no shift; and 8 flank
splines shorter than 0.001 mm (module 0.3 and 0.5, 10 teeth, heights 0.3 / 0.4, shift −0.6: the tip
circle 0.0005 to 0.0008 mm outside the base circle). `GearSpec::validate` now refuses the first on
`dedendum` ("the tooth spaces close above the root circle at this tooth count and pressure angle:
use a smaller dedendum", case `create-spaces-close-at-root`) and the second on `addendum` (the tip
circle must lie at least `outline::MIN_SPLINE_CHORD`, 0.001 mm, outside the base or root circle),
and `every_spline_of_a_valid_gear_can_be_fitted` checks every spline of the sweep. Arcs are not
fitted and build down to at least 0.0004 mm (the root arc of `spur-m03-400-tall-backlash-0-base`).

Task 8 fix round 2: just inside that boundary the fitted fillet shrinks continuously towards a
point, so a band of accepted dedenda (up to 0.0067 module wide; the review counted 59,452 of 71.5
million typed values) kept a fillet spline under 0.001 mm (m0.3 z30 at 30 degrees, 1 / 1.84,
backlash 0: chord 4.1e-5 mm). Such a fillet is now left out (`outline::fillet_fits`): the outline
is the one the gear gets with the fillet switched off, and the reply warns `fillet_left_out` ("the
root fillet does not fit at this dedendum and was left out: use a smaller dedendum to have one";
case `create-fillet-left-out`, 630.521 mm³ against 630.478 calculated from the no-fillet outline).
Rings and racks fit no fillet. `every_spline_of_a_valid_gear_can_be_fitted` also bisects the
dedendum to the closing boundary for modules 0.3, 1 and 5, 30 to 400 teeth, 22.5 to 30 degrees,
backlash 0 and 0.1, and checks the gears 1e-6 to 1e-2 module inside it; its corner sweep starts at
4 teeth. No gear of standard heights (1 / 1.25) loses its fillet (15,693 valid gears at 20 and 25
degrees, modules 0.5 to 5, 4 to 400 teeth), so no mesh script's gear changes.

**The shortest arc** (stage 2b Task 10; `run --results` of `plugin.run` of `create` and
`inspect.measure`, spur, no bore, width 5, backlash 0, no fillet unless stated; the dedendum (or,
for a tip arc, the manual shift) bisected by a scratch program on gear-math so that one arc of the
outline has the chord or sweep given). Below the closing boundary of "Tooth spaces that close" the
root arc shrinks continuously to nothing, and so does the tip arc where the teeth come to a point:

| Gear (root radius) | Builds | Fails |
|---|---|---|
| m0.3 z30 at 30 deg, 1 / ~1.84 (3.95 mm): root arc by chord | 1e-8 to 1e-6 mm (122 faces), 2e-6 to 7e-6 mm (92 faces: the arc's ends are joined), 2.5e-5 to 1e-3 mm (122 faces) | 1e-5 ("g1 Profile has no closed profiles"), 1.5e-5 and 2e-5 mm ("SMLib's result is not a closed solid") |
| m5 z30 at 30 deg (65.8 mm) | 1e-6 to 7e-6 mm, 2.5e-5 to 6e-5 mm, 3e-4 mm (4.6e-6 rad) and more, every sweep from 5e-6 rad | 1e-5 to 2e-5 mm (as above); 7e-5 to 2e-4 mm, 1.1e-6 to 3.0e-6 rad ("re-import: solidcore: flat arrays: face N: a NURBS form that is not its analytic surface") |
| m20 z30 at 30 deg (263 mm) | 1.2e-3 mm (4.6e-6 rad) and more, every sweep from 5e-6 rad | 3e-4 to 1e-3 mm, 1.1e-6 to 3.8e-6 rad (NURBS form) |
| m4 z400 at 30 deg, 1 / ~1.37 (795 mm) | 6e-6 and 8e-6 rad | 3e-6 and 4.5e-6 rad (NURBS form) |
| m4.9 z400 at 30 deg (973 mm) | 5e-6 to 7e-6 rad | |
| m1 z30 at 30 deg (13.2 mm) | every sweep from 5e-6 to 2e-5 rad (6.6e-5 to 2.6e-4 mm) | |
| m5 z10 at 20 deg, tip arc by manual shift (tip radius 33.5 mm) | 3e-5 mm, 1e-4 mm (3e-6 rad) and more, 5e-6 mm (52 faces) | 1.5e-5 mm (not a closed solid), 6e-5 mm, 1.8e-6 rad (NURBS form) |
| m5 z30 at 25 deg, fillet on, dedendum ~1.3368: the root arc between two full fillets | 3e-6 and 1e-5 rad | 2e-6 rad (NURBS form) |

Two limits, then: an arc of a chord of 1e-5 to 2e-5 mm, and one of a sweep up to about 4.5e-6 rad.
**The sweep limit's margin is thin**: the largest failing sweep grows with the radius (3.0e-6 rad
at 66 mm, 3.8e-6 at 263 mm, 4.5e-6 at 795 mm), a wheel's root may reach a radius of 1000 mm, where
it was not found (at 973 mm, 5e-6 rad built), and the limit cannot be set wider without refusing
the pinned design `spur-m03-400-tall-backlash-0-base`, whose root arc sweeps 6.8e-6 rad and
builds. `outline::arc_drawable` asks for a chord of at
least 4e-5 mm (`MIN_ARC_CHORD`, twice the largest chord failure) and a sweep of at least 6e-6 rad
(`MIN_ARC_SWEEP`, 1.3 times the largest failing sweep seen; the root arc of the pinned design
`spur-m03-400-tall-backlash-0-base` sweeps 6.8e-6 rad and builds). `GearSpec::validate` refuses a
gear whose outline (as built, its fillet included or left out) has a shorter root arc on
`dedendum` with the closing message, a shorter tip arc on `teeth` (`profile_shift` when manual)
with "the teeth come to a point ...", and a ring the same through its virtual gear (its root on
`dedendum`, its tips on `teeth`); `tooth_segments` leaves out a root arc that short between two
full fillets and lets the fillets meet (their ends move together by less than its chord). With the
new plugin the failing gears above are refused, gears just inside the limits (4.1e-5 and 5e-5 mm at
m0.3, 6.1e-6 and 7e-6 rad at m5, m20 and m4.9 z400, a tip arc of 7.2e-6 rad) build, and the fillet
gear of 2e-6 rad builds without its arc (87505.906 mm³, 152 faces; case
`create-root-arc-left-out`). The ring rule rests on the wheels' measurements (a ring's arcs were not
built at these lengths), and only extrudes were tried, no sweep. Rack outlines are lines only and
were not tried at such lengths. Test `every_arc_of_a_valid_gear_can_be_built` bisects the four
boundaries (closing with and without a fillet, the full fillet, the pointed tip, a ring's root) for
modules 0.3 to 20 and checks the gears 1e-9 to 1e-2 module inside each.

**The least root circle** (fix round 2). Module 0.3, 4 teeth, 14.5 degrees, addendum 0.35,
dedendum 2 has a root radius of about 1e-16 and was accepted. On real solids (`plugin.run` of
`create`, `inspect.measure`): root radius 3e-6 (dedendum 1.99999) gave 4 bodies of 1.71 mm³ in
all; 0.0003 (1.999) failed to extrude without a fillet ("SMLib extrude: ... Face has Coincident
Edges"); 0.001 (1.996667), 0.0015, 0.002, 0.003, 0.01, 0.05 and 0.1 each built one body (6.854 to
7.066 mm³), with and without a fillet. So `validate` asks for a root radius of at least
`MIN_SPLINE_CHORD` (0.001 mm), refused on `dedendum` ("the root circle would pass the centre: use
a smaller dedendum or more teeth"). A tip circle less than 0.001 mm outside the base circle is now
refused as "the tooth flank between the base circle and the tip circle would be under 0.001 mm,
too short to draw" (a tip inside the base circle keeps its own message).

## Mating (stage 2a)

Verified for the stage 2a plan (its Appendix A, V1-V17, `solidcraft-cli` 0.51.2, `run --results`
on scratch scripts) and while building `mate`. The facts not repeated in the subsections below:

- **A tilted revolute joint (V11).** `occurrence.move` turning a placement -40 deg about +X through
  (0, 40, 5), then `joint.as_built {type: "revolute", ..., at: {point, z: [0, 0.6428, 0.7660]}}`
  and `joint.gear {ra: 20, rb: 10}` with an upright gear's joint: `ratio` -2; driving the upright
  gear +10 deg turned the tilted one -20 deg about its own z. So a gear link works between joints of
  any directions; `mate` links a crossed partner the same way as a parallel one.
- **`motion.interference` needs `budget_s` (V12).** Without it the check stopped after one sample
  (`truncated: true`, `clear: false`); with `budget_s: 300`, all 19 samples of an 18-step study.
  A spur z20 pair at 40 mm, g2 turned 9 deg (= its phase) before `joint.gear`, study g1 0 -> 18 deg:
  `clear: true` in about 1 s; g2 left at 0 deg: collision 164.69 mm³, depth 1.70 mm. The mesh
  scripts pass `budget_s: 600`.
- **The run approval follows the module (V17).** `plugin.inspect`'s `approval` changes whenever
  `gears.wasm` changes, so every script that runs the plugin (`just test-designs`, `just
  mesh-check`) fetches it just before its run; an approval from an earlier build is refused.
- **`list` reports links with their geometry** (0.2.0): each link `{a, b, kind}`, and for two
  readable gears a `gear` link's `ratio` (teeth of b / teeth of a) and `centre_distance` (the
  working distance, `parallel_geometry`), a `crossed` link's `ratio`, `centre_distance` and
  unsigned `shaft_angle` (deg, `crossed_geometry`); a `shaft` link nothing more. A `gear` link's
  `centre_distance` is `null` when the stored pair has no zero-backlash distance (`parallel_geometry`
  gives NaN, which JSON writes as `null`); `ratio` is teeth over teeth and never null. `lost_links` and
  `unreadable_links` appear only when not empty. Cases `list-links` (`spur-pair.sc`: ratio 2,
  centre distance 60) and `list-lost-link` (`spur-pair-lost-link.sc`, `spur-pair.sc` after
  `joint.delete {"link": 0}`: `links: []`, `lost_links: [{g1, g2, gear}]`). A real run (`mate
  {gear_id: "g1", ratio: 2}` without `size_by`, then the same with `size_by: "ratio"`, on
  `spur-base.sc`) listed `{a: g1, b: g2, kind: gear, ratio: 1, centre_distance:
  40.00000000000001}` and `{a: g1, b: g3, kind: gear, ratio: 2, centre_distance: 60}`: the first
  partner had 20 teeth, since SolidCraft dropped `ratio` (its controller was not sent).
- **`list` gives where each gear stands** (fix round 1): each gear item also has `axis_now` (the
  z of its placement's frame, from `component.list`), `origin_now` (that frame's origin, the
  centre of the lower face) and `shaft_of` (`Store::shaft_base`: the gear owning the axis joint
  the item names, its own id when it has no `lock`; since the final fix wave also its own id when its `lock` is gone, since it is then on no shaft). `untracked_links` (always given) lists SolidCraft gear couplings between joints of the plugin's gears that no stored link explains (see "A gear deleted by hand in a compound train"). `axis_now` and `origin_now` are `null` when
  the placement cannot be found; `list` still answers. A crossed partner's record keeps the axis it
  was built on, the picked gear's (`mate` passes the picked gear's stored axis to `build_partner`),
  so its saved `axis` is Z only when the picked gear is on Z; `axis_now` is its real direction.
  Case `list-crossed-axis` (`crossed-pair.sc`, picked gear on Z: g2 `axis_now` (0, h, h), h =
  1/sqrt 2, `origin_now` C − 5·axis).

### Placing a partner, gear links and the joint check (stage 2a)

Verified for the stage 2a plan (V1-V8, V11 in its appendix) and, where marked, while building
`finish_partner`, `link_gears` and `check_links` (`solidcraft-cli run --results`, two components
`P1`, `P2` holding a cylinder each, revolute joints `j1` at (0, 0, 0) and `j2` at (20, 0, 0)).

| Command | Parameters used | Reply |
|---|---|---|
| `occurrence.move` | `occurrence`, `to_matrix: [12 numbers]` (row-major 3x4, translation last in each row: the absolute placement) | `{"occurrence", "transform" (column-major 4x4, as `component.list`), "pending"}` (V3) |
| `joint.as_built` (rigid) | `type: "rigid"`, `a: <base placement>` (id or name), `b: "<component>:1"`, `name` | `{"joint": 9, "name": "p3 Shaft", "errors": [], "conflicts": [], "fixed": [0], ...}`; the joint turns with `a` (V7; a numeric `a` below) |
| `joint.gear` | `a`, `b` (joint names or ids), `ra`, `rb` (tooth counts work, V2), `internal?: true` | `{"link": 0, "ratio": -0.5}`; with `internal: true`, `ratio` +0.5 (here) |
| `joint.list` | `{}` | `{"joints": [{"id", "name", "type", "a", "b", ...}], "links": [{"a", "b" (joint ids), "coupling": {"type": "gear", "ra", "rb", "internal"?}, "offset", "ratio", ...}]}` (V8); an empty design gives `"joints": [], "links": []` (here) |
| `joint.delete` | `joint` (id or name), or `link` (index) | `{"deleted": 7, ...}`; `{"deleted_link": 0}` (here) |

- **A deleted joint takes its links with it** (here): `joint.gear {a: "j1", b: "j2", ra: 20, rb:
  40, internal: true}`, then `joint.delete {joint: "j1"}`: `joint.list` gives only `j2` and
  `"links": []`. `joint.delete {link: 0}` removes only the link (both joints stay).
- **A rigid joint takes the base placement's numeric id** (2026-11-29, `run --results`):
  `plugin.run` of `create {bore_type: "none", root_fillet: false}` (component 1, placement 2),
  then a component `P3` holding a cylinder, `occurrence.ground {occurrence: "P3:1", grounded:
  false}`, `joint.as_built {type: "rigid", a: 2, b: "P3:1", name: "p3 Shaft"}` → `{"joint": 9,
  "name": "p3 Shaft", "errors": [], "conflicts": []}`; `joint.drive {joint: "g1 Axis", value:
  30}`, then `component.list {compact: true}`: `Spur m2 z20:1` and `P3:1` both have the 30 deg
  transform `[[0.866, 0.5, 0, 0], [-0.5, 0.866, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]`; `joint.list`
  gives `p3 Shaft` as `{type: "rigid", a: 2, b: 7, values: []}`. So `finish_locked` passes the
  base gear's stored `occurrence_id` (a stage 1 record without one: its placement name), which a
  same-named component cannot confuse. The fake host takes either, as SolidCraft does.
- **On the same shaft** (`mate` with `relation: "same_shaft"`): the new gear is built in the
  picked gear's reference axes on its axis, offset s = w1 + hub height 1 + gap (above, beyond the
  picked gear's hub) or −(gap + w2 + hub height 2) (below, its own hub towards the picked gear),
  then locked by the rigid joint `<id> Shaft` to the placement of the gear that owns the shaft's
  revolute joint (the picked gear, or the base of the shaft when the picked gear is itself on a
  shaft, so one deleted lock strands no other gear); a gear whose lock is gone is refused as a
  pick ("gear <id> has lost its lock <lock>") and is on no shaft for the edit rules; stacking on
  a shaft whose base gear cannot be read is refused ("the base gear <id> of gear <id>'s shaft
  cannot be read, so nothing can be locked to the shaft"; a base gear that is gone, its body deleted with its joint left: "the base gear of gear <id>'s shaft, which owned its axis joint <joint>, is gone or its saved data cannot be read, ...") unless the unreadable record still
  holds its `occurrence_id`, which then is the lock's base; it has no revolute
  joint, its record's `joint` is the picked gear's (the shared axis joint) and its `lock` the
  rigid one. A gear meshing with it is linked to that shared joint. Checked on real bodies
  (`run --results`, dialog defaults unless stated): g1 spur z20, g2 on its shaft (spur m1.5 z18,
  above, gap 0: offset 10), g3 meshing g2 (z40, centre distance 43.5, phase 4.5): `joint.list`
  holds `g1 Axis` (revolute, 0 → 2), `g2 Shaft` (rigid, 2 → 9), `g3 Axis` (revolute, 0 → 16) and
  one link `g1 Axis`–`g3 Axis` `{ra: 18, rb: 40}`, `ratio` −0.45; `joint.drive` of `g1 Axis` to 40
  turned g2 with g1 (both transforms 40 deg) and put `g3 Axis` at −18 = −40 × 18/40; `list` gave
  links `[{g1, g2, shaft}, {g2, g3, gear}]` and no `lost_links`. `mesh/shaft-train.json` (the same
  train, study `g1 Axis` 0 → 20 deg, one pitch of g2) is `clear: true` at 19 samples;
  `control/shaft-train-half-pitch.json` (g3 turned 4.5 deg, half its pitch, and linked again)
  collides at all 19 samples, `Spur m1.5 z18 (g2):1` against `Spur m1.5 z40 (g3):1`, 103.77 mm³,
  depth 1.45 mm.
- `occurrence.move` before `joint.as_built`: the joint takes the moved pose as its zero (V4), so
  `finish_partner` moves the partner's placement first and joins it after.
- `joint.gear` keeps `b` where it is and records the difference as the link's `offset` (V1).
- `Store::check_links` (run by `create`, `edit` and `list` after `reconcile`, from `joint.list
  {}`) keeps a `gear` or `crossed` link while a `gear` coupling joins the two gears' joints, and a
  `shaft` link while gear `b`'s own joint (its `lock`) exists (without a `lock` it is lost); `list` reports the others as
  `lost_links`, `create` and `edit` save without them.

- **Tooth 0 and the joint's sign, on real bodies** (2026-11-29, `run --results` of
  `plugin.run` of `create {type: "helical", teeth: 8, face_width: 4, bore_type: "none",
  root_fillet: false}` (right hand; tip radius 11.402823), then two thin boxes as new bodies,
  `solid.box {length: 12, width: 6, height: 0.01, corner: [0, -3, z]}` at z 0.001 (`Low`) and
  3.989 (`High`), and `inspect.interference {bodies: ["g1 Gear", "Low", "High"]}` after each
  `joint.drive` of `g1 Axis`). The box is symmetric about +x, so the overlap's centre lies on
  y = 0 exactly when a tooth or a gap is centred on +x, and its bbox reaches the tip radius only
  when a tooth is there:

  | `g1 Axis` | `Low` (lower face): centre y, bbox max x | `High` (upper face): centre y, bbox max x |
  |---|---|---|
  | 0 | 0.0006, 11.4028 (tooth centred on +x) | +0.3174, 11.2761 (the tooth turned counter-clockwise) |
  | 10 | +0.3184, 11.2691 | +0.0991, 10.4744 |
  | -10 | -0.3183, 11.2700 | -0.0084, 11.4028 (the upper tooth is at +9.8 deg, the twist) |
  | 22.5 (half a pitch) | -0.0005, 10.0344 (a gap centred on +x) | -0.3018, 11.1745 |

  So a fresh gear has tooth 0 centred on its frame's +x at the lower face (z = 0), a positive
  revolute joint value turns it counter-clockwise seen from +axis, and a right-hand helix turns
  the section counter-clockwise going up (`CylDims::twist_rad`). The 0.0006 at 0 deg is the
  twist over the box's 0.001-0.011 mm. `external_phase` and `mid_twist` rest on these.
- **`mate` on real bodies** (`gears/tests/mesh/*.json`, `just mesh-check`): `plugin.run` of
  `create`, `mate`, then `motion.study {name: "pitch", steps: 18, keys: [{joint: "g1 Axis",
  points: [[0, start], [18, start + 360/z1]]}]}` and `motion.interference {study: "pitch",
  budget_s: 600}`. Every pair `mate` made was `clear: true`, 19 samples:

  | Script | Pair | Centre distance | Phase (deg) | `motion.interference` ms |
  |---|---|---|---|---|
  | `spur` | spur z20 (dialog defaults) + z31 at 25 deg | 51 | 6.290323 | 854 |
  | `helical` | helical R z17 Auto, driven to 11 deg, + L z29 at 140 deg, own width 6 | 48.952178 | 3.234737 | |
  | `herringbone` | z20 + z25, both `preview: true` (two bodies each) | 47.888000 | 14.4 | 620 |
  | `double-helical` | z20 + z25, both `preview: true` | 47.888000 | 14.4 | 455 |
  | `shaft-train` | z20; m1.5 z18 on its shaft; m1.5 z40 meshing the z18 (study of one z18 pitch, 20 deg) | 43.5 | 4.5 | |

  The check tells a wrong phase apart: the `spur` pair with g2 turned half its pitch (`joint.delete
  {link: 0}`, `joint.drive` of `g2 Axis` to 180/31, `joint.gear` again) collides at every sample,
  183.95 mm³, depth 1.88 mm.
- **Crossed helical partners** (`mate` with `relation: "crossed"`). Placement: n = the position
  direction in the picked gear's reference plane, contact centre C = picked origin + (w1/2) z1 +
  a n (a = r1 + r2, pitch radii), the partner frame = the flat partner frame at C (turned by the
  phase φ2 in the picked reference) turned about n through C by the signed shaft angle
  Σ = −(β1 + β2) (helix angles signed positive for a right hand), its origin then C − (w2/2) z2.
  `joint.gear` gets the tooth counts, external (`ratio` −z1/z2).
  **Why φ2 is `external_phase`, unchanged** (fresh gear: tooth 0 on frame +x at the lower face, a
  right-hand section turns counter-clockwise going up, both confirmed above). Take θ = 0 (n = x)
  and the contact point P = C − r2 n on the common perpendicular; it lies on both gears' pitch
  cylinders and in both mid-planes. In the common tangent plane at P (spanned by y and z1), gear 1's
  tooth line runs along sin β1 y + cos β1 z1. In the partner's own frame P is at angle π, where
  its counter-clockwise tangent is t2 = −R y and its tooth line −sin β2 R y + cos β2 R z; with R
  the turn about x by Σ this is −sin(β2 + Σ) y + cos(β2 + Σ) z, parallel to gear 1's exactly when
  Σ = −(β1 + β2) (`crossed_geometry`). Let n̂ = cos β1 y − sin β1 z1 be the in-plane normal to the
  shared tooth direction. A gear-1 tooth whose mid-plane centre is u1 (radians, counter-clockwise)
  past P lies r1 u1 (y · n̂) = r1 u1 cos β1 off P along n̂; a partner space centre turned by u2 past
  P lies r2 u2 (t2 · n̂) = −r2 u2 cos β2 off it. The lines coincide (a tooth in the space) when
  u2 = −u1 r1 cos β1 / (r2 cos β2) = −u1 z1/z2, since r cos β = z m_n / 2. That is the parallel
  relation (where t2 = −y and β2 = −β1) term by term: u1 = picked rotation + mid twist 1 − θ, the
  partner's space at θ + π (+ π/z2 from tooth 0) less its own mid twist, so φ2 = θ + π + π/z2 −
  (z1/z2) u1 − mid twist 2. The same −z1/z2 is the speed ratio (equal normal speeds at P), so the
  link keeps the phase while turning. Checked on real bodies (`just mesh-check`, 2026-11-29,
  dialog defaults: backlash 0.1, root fillet, 5 mm bore; study of one picked pitch, 19 samples):

  | Script | Pair | Shaft angle | Centre distance | Phase (deg) | Result |
  |---|---|---|---|---|---|
  | `crossed` (V13 through `mate`) | R β20 z20 + R β25 z15 | 45 | 37.834224 | 9.396482 | clear |
  | `crossed-right-angle` | R β45 z10 driven to 7°, + R β45 z20 at angle 60 | 90 | 42.426407 | 3.242883 | clear |
  | `crossed-opposite-hands` | R β20 z20 + L β30 z15 at angle 200 | 10 | 38.604064 | 13.683860 | clear |
  | `control/crossed-half-pitch` | `crossed`, g2 then turned 12° (half its pitch) | | | | collides at all 19 samples, depth 1.765 mm |
  | `control/crossed-right-angle-half-pitch` | `crossed-right-angle`, g2 turned 9° | | | | collides at all 19 samples, depth 2.016 mm |

  The phase sits in the middle of the backlash window: the `crossed` pair with g2 turned off its
  phase by ±0.1° is clear, by ±0.25° collides (depth 0.0147 / 0.0147 mm), ±0.5° 0.0752 / 0.0753,
  ±1° 0.1966 / 0.1956, ±2° 0.4410 / 0.4383 (expected half window ≈ 0.051 mm / r2 = 0.18°). On
  these point-contact pairs `motion.interference` reports a collision's `depth_mm` but often not
  its volume (`volume_mm3: null`, `not_measured`: SMLib refuses the intersection body, "Bad
  CurveCusp"); a collision is still reported (`clear: false`).
- **More pairs on real solids** (2026-11-29, `just mesh-check` scripts added in the final fix
  wave, dialog defaults unless stated, one picked pitch, 19 samples, run time in brackets):

  | Script | Pair | Centre distance | Phase (deg) | Result |
  |---|---|---|---|---|
  | `shifted-spur` | spur z10 Auto (x 0.415111) + z25 at 30° (standard distance 35) | 35.770591 | 13.2 | clear (3 s) |
  | `helical-left` | helical **L** z18, driven to 9°, + R z27 at 200° | 47.888000 | 7.333333 | clear (11 s) |
  | `crossed-then-meshes` | R β20 z20 + crossed R β25 z15 (45°), then a parallel L z25 mated onto the tilted z15 at angle 0 | 37.834224, 44.135117 | 9.396482, 8.762111 | clear (14 s) |
  | `herringbone-kept` | z20 kept (one body), driven to 7°, + z25 kept | 47.888000 | 8.8 | clear (42 s) |
  | `double-helical-kept` | z20 kept, driven to 7°, + z25 kept | 47.888000 | 8.8 | clear (27 s) |
  | `control/helical-half-pitch` | `helical`, g2 then turned 6.206897° (half its pitch) and linked again | | | collides at all 19 samples, 106.93 mm³, depth 1.911 mm |

- **An undercut picked gear on crossed axes** (2026-11-29, `run --results`, the plugin of commit
  b2ff8ad, which did not check the picked gear yet, from a scratch copy of the package): `plugin.run`
  of `create {type: "helical", teeth: z, helix_angle: 20, hand: "right", profile_shift_mode:
  "none", bore_type: "none"}` (backlash 0.1, root fillet), `mate {gear_id: "g1", relation:
  "crossed", size_by: "teeth", teeth: 30, helix_angle: 25, hand: "right"}` (shaft angle 45, phase
  10.698241), then a study of one picked pitch (360/z, 18 steps) and `motion.interference
  {budget_s: 600}`:

  | Picked z | Undercut without shift | Centre distance | Result |
  |---|---|---|---|
  | 6 | yes | 39.486404 | **collides** from step 0 to step 18, depth 0.0638 mm (`volume_mm3: null`, `not_measured`: SMLib refuses the intersection body) |
  | 8 | yes | 41.614760 | clear, 19 samples |
  | 15 (the least free of undercut at 20°: 2 cos 20 / sin² 21.173 = 14.40) | no | 49.064004 | clear, 19 samples |

  So the rule is needed (an undercut 6-tooth gear collides) and sufficient here (the least count
  it allows is clear). The 8-tooth gear is undercut and still clear on these solids; `check_crossed`
  refuses it anyway, so both ends of a crossed pair follow the same rule (`crossed_partner`
  already refused an undercut partner). Case `mate-crossed-undercut` (`helical-z12-none.sc`).
- **A gear deleted by hand in a compound train** (2026-11-29, `run --results`): g1 spur z20, g2 on
  its shaft (m1.5 z18, above), g3 meshing g2 (z40), all `bore_type: "none"`, `root_fillet:
  false`; `joint.list` before: `g1 Axis` (5, revolute 0 → 2), `g2 Shaft` (10, rigid 2 → 7), `g3
  Axis` (15, revolute 0 → 12), one link 5–15 `{ra: 18, rb: 40}`, `ratio` −0.45.
  - `selection.delete {items: [{type: "body", name: "g2 Gear"}]}`: all three joints and the link
    stay, `errors: []`; g2's component `Spur m1.5 z18 (g2)` and its placement 7 stay with no body.
    `joint.drive` of `g1 Axis` to 40: g1 and g2's empty placement turn 40°, g3 turns −18° (from its
    phase 4.5° to −13.5°): the link still drives g3.
  - `component.delete {component: "Spur m1.5 z18 (g2)"}` (reply `{"deleted": [6], "features": [8,
    9]}`): the component, its placement and `g2 Shaft` go; `g1 Axis`, `g3 Axis` and the link 5–15
    stay, and driving g1 to 40 still turns g3 −18°.
  - In both, `list` (0.2.0 before this fix) gave `dropped: ["g2"]`, `links: []` and no sign of the
    link. `list` now reports it as `untracked_links: [{joints: ["g1 Axis", "g3 Axis"], gears:
    ["g1", "g3"], ratio: -0.45}]` (case `list-untracked-link`, design `train-deleted-shaft-gear.sc`)
    and an edit of g3's teeth is refused (case `edit-untracked-link`). The plugin deletes nothing;
    such a link is removed with `joint.delete {"link": <index in joint.list's links>}` (Delete
    Joint), which leaves both joints (see above).
- **Editing linked gears** (`create` with `gear_id`, `edit_rules::check_edit`, before any build
  command; one more `component.list` on every edit, for the frames of all gears). A gear with a `gear` or `crossed`
  link keeps type, module, pressure angle, helix angle, hand, addendum, dedendum, backlash and
  (double helical) groove; a meshing herringbone or double helical gear also its face width. Its
  teeth and effective profile shift are kept only with a `crossed` link or an untracked
  coupling: on parallel axes a change moves the partners to fit (`follow`, see "Moving a built
  gear" below; before 2026-11-30 they were kept too). A face width change must keep 1 mm of axial overlap with a
  parallel mate and the crossed contact 1 mm inside the teeth; on a shaft, growth into a
  neighbour is refused and a changed gap warned (`shaft_gap`). The shaft is every gear naming
  the same axis joint (a gear whose lock is gone is on none), not only the linked ones. A change
  of root fillet or tooth chamfer re-runs `check_external` with each parallel mate. Any other gear
  whose bounding cylinder the edit newly reaches is warned `overlaps_gear` (case
  `edit-overlap-one-link-away`, design `shaft-below-train.sc`). Verified on real bodies
  (2026-11-29, `just mesh-check`, 19 samples each, all `clear: true`): `edit-spur-width` (spur
  pair driven to 7 deg, g1 rebuilt 12 wide with hub, D bore and holes, g2 rebuilt 8 wide without
  fillet), `edit-shaft-train` (driven to 11 deg, g2 rebuilt 8 wide with a hub, g1 rebuilt 7 wide:
  `shaft_gap` 3.00 mm), `edit-crossed-bore` (crossed pair driven to 5 deg, the tilted g2 rebuilt
  with a hex bore), `edit-helical-width` (helical R z20 + L z30 at 40 deg, driven to 6 deg, g1
  rebuilt 16 wide: the sweep starts at the stored lower face with a constant lead, so the tooth
  angle at every height is unchanged). A rebuilt crossed partner stays tilted in place (case
  `edit-crossed-partner-bore` on `crossed-pair.sc`: bbox and centre of mass unchanged, volume less
  the bore).
- **A field shown under its controller's default must also be shown without it.** SolidCraft
  drops a field whose condition is false, and a missing controller matches neither `eq` nor `in`
  (plugins.md, "Conditional fields"), so `{"field": "size_by", "eq": "teeth"}` hid `teeth` from a
  script that left `size_by` out. Before (on `spur-base.sc`, `run --results`): `plugin.run` of
  `mate {gear_id: "g1", teeth: 40}` built `Spur m2 z20 (g2)` at 40 mm (the default 20 teeth), and
  `create {pos_x: -100, tooth_chamfer: 0.5, keyway: true}` made a gear without them (12050.863
  mm³). The manifest now writes such conditions over the other values (`teeth`: `{"any":
  [{"field": "relation", "eq": "same_shaft"}, {"not": {"field": "size_by", "eq": "ratio"}}]}`;
  `angle`: `{"not": {"field": "relation", "eq": "same_shaft"}}`; create's `keyway`: `{"not":
  {"field": "bore_type", "in": ["none", "d", "hex"]}}` and `tooth_chamfer`: `{"not": {"field":
  "type", "in": ["helical", "herringbone", "double_helical"]}}`). After, the same script: `Spur m2
  z40 (g2)` at 60 mm, and the create gear 12021.944 mm³ (keyway and chamfer applied). The test
  `fields_under_a_default_are_shown_without_their_controller` checks every entry's conditions;
  case `mate-teeth-only`. A field under a non-default value (`ratio`, `side`, ...) still needs its
  controller sent.
- `run --results --json-out FILE` writes a plain JSON array of the steps' results; with
  `--timings` too it writes `{"results": [...], "timings": [...], "total_ms"}`. A
  `motion.interference` that finds a collision does not fail the run (exit 0, `clear: false`), so
  `just mesh-check` reads `clear` from the file (either shape).
- A design with plugin data cannot be saved as `.json` ("this design holds plugin files that a
  .json design can't carry: save it as a .sc design"), so a plugin case's `design` holding gears
  data is a `.sc` file (`gears/tests/one-spur.sc`, made by `gears/tests/make/one-spur.json`;
  `just test-designs` remakes every test design, see `gears/tests/make/README.md`).

### Moving a built gear (`joint.edit`, an edit that changes a meshing gear's teeth)

Verified on SolidCraft 0.52.0 (`solidcraft-cli run --results`, 2026-11-30) on the owner's train:
g1 spur m2 z20 at the origin, g2 z20 mated to it (at x 40, phase 9 deg), g3 z38 mated to g2 (at
x 98), dialog defaults, `g1 Axis` driven to 7 deg (g2 at -7, g3 at 3.684211).

| Command | Parameters used | Reply |
|---|---|---|
| `joint.inspect` | `{}` (every joint) | `{"joints": [{"name", "type", "angle" (deg), "values", "a": {"occurrence": 0, "snap": {"type": "frame", "origin", "x", "z"}, "frame"}, "b": {"snap": {"type": "point", "point", "z"}, ...}, "links", ...}]}`; reads only |
| `joint.edit` | `joint`, `a: {"occurrence": 0, "point", "z", "x"}`, `angle` (deg), `quiet: true` | `{"joint": 15, "errors": [], "conflicts": [], ...}` |

- **A joint made by `joint.as_built` keeps side `a` as a frame**: `joint.inspect` gives `g2 Axis`'s
  `a` as `{"type": "frame", "origin": [40, 0, 0], "x": [-0.156434, 0.987688, 0], "z": [0, 0, 1]}`
  (the partner's pose when it was joined: x turned by its 9 deg phase from the default (0, 1, 0)),
  `b` as the point `[40, 0, 0]` in the component's coordinates. A point origin given without `x`
  takes its x from z, so an edit of side `a` must pass the frame's `x` back, or the gear turns
  (by -9 deg here).
- **`joint.edit` of side `a` moves the gear.** `joint.edit {joint: "g3 Axis", a: {occurrence: 0,
  point: [108, 0, 0], z: [0, 0, 1]}}`: the placement's translation grew by exactly (10, 0, 0), its
  rotation stayed, the joint's value stayed 3.684211, and the link g2-g3 stayed: driving `g1 Axis`
  to 17 then put g3 at 8.947368 = 17 x 20 / 38, its placement turned by that. A gear locked to
  the moved placement by a rigid joint (a shaft) moves with it.
- **`angle` turns the gear about the joint's z without changing its value**: the same edit with
  `angle: 5` turned g3 by +5 deg (counter-clockwise about +z), its value still 3.684211 and the
  link still driving it (at `g1 Axis` 17: 13.947368 = 8.947368 + 5). `joint.list` gives the joint's
  `angle` as null; `joint.inspect` gives 5. The angle is absolute (`angle: 10` afterwards: 10 deg in
  all) and survives a save and reopen. So the plugin reads every joint once (`joint.inspect {}`)
  and passes `angle` + the turn.
- **`occurrence.move` cannot move it**: `occurrence.move {translate: [10, 0, 0], space: "world"}` of
  g3's placement is put back (`reverted: true`, "g3 Axis holds Spur m2 z38 (g3):1 to the design's
  origin ... To move it, change the joint (joint.edit ...)").
- **A link made again where the gears stand**: `joint.gear {a, b, ra, rb, link: <index>}` (and
  `joint.rack_pinion {a, b, radius, link}`) replaces that link, `b` keeping where it is (the
  offset is taken at the current pose): after g2 rebuilt with 30 teeth and moved, `joint.list`
  gave the links `{ra: 20, rb: 30, ratio: -0.666667, offset: -2.333333}` and `{ra: 30, rb: 38,
  ratio: -0.789474, offset: -1.842105}`.
- **On real solids** (`gears/tests/mesh/edit-follow-*.json`, `just mesh-check`): the owner's
  train driven to 7 deg, then g2 rebuilt with 30 teeth (g2 moved to x 50, g3 to x 118, both turned
  to mesh, the links remade): `motion.interference` of a study of `g1 Axis` 7 -> 25 deg is `clear:
  true` at 19 samples; one plugin run of 6.6 s (the edit) in a script of three builds.
- **No loop of gear links**: on the owner's train, `joint.gear {a: "g1 Axis", b: "g3 Axis"}` is
  refused ("g3 Axis already follows a motion link: couple it the other way round (as a)"), and
  `joint.gear {a: "g3 Axis", b: "g1 Axis"}` too ("g1 Axis already drives g3 Axis through motion
  links"). So a design cannot hold the couplings of a loop, and `check_links` drops a stored link
  without its coupling: the follow's refusal of a loop (or of a gear driven from two) is a guard
  only, tried in the native tests on a fake design; no plugin case can make one.
- **Cost**: in a chain of 101 spur gears (each mated to the last), g1 rebuilt with 21 teeth moved
  the other 100: one `plugin.run` of 1498 ms (`run --timings`). A star at the limit (fix round 1):
  g1 the busiest gear the dialog makes (z40, hub, M3 set screw, nut trap, keyway, spokes, tooth
  chamfer) with 65 spur z20 partners round it and a manual page shown, rebuilt with 41 teeth: all 65
  moved and their 65 links made again, one `plugin.run` of 7870 ms; by `plugin test` it passes at
  8e9 fuel and runs out at 4e9 (the 65 pair re-checks are most of it), inside the 1.33e10 `just
  fuel-check` pins. The fake host counts 188 calls for it, and 188 for a chain of 129 at the limit:
  the plugin bounds the joints moved plus the edited gear's links remade at 130
  (`follow::MAX_FOLLOW_CALLS`), so an edit stays under 200 of the 256 calls a run may make. Before
  fix round 1 only the joints were counted (at most 100), and a star of 100 took 256 calls on the
  fake.
- **A plugin run that fails halfway leaves nothing** (fix round 1, `solidcraft-cli mcp --headless`
  on `owner-train.sc`, a session that outlives a failed call): `g3 Axis` re-made by hand with side
  `a` on g1's placement, then the build of a761d22 (which checked each joint just before editing
  it) ran `create {gear_id: "g2", teeth: 30}`: it moved `g2 Axis`, then failed on g3's joint. After
  the failure `component.list` and `joint.inspect` gave g2's placement and joint as before the
  run (`a` still at (40, 0, 0)) and `storage.get` g2 still 20 teeth: SolidCraft discards every
  edit of a failed `plugin.run` ("errors discard all edits", `commands --id plugin.run`). The
  plugin now reads and checks every joint before moving any (`Follow::prepare`), and refuses such
  an edit on `teeth` naming the gear, the joint and what to do.

## Rebuild in place, body names and forms

| Command | Parameters used | Reply |
|---|---|---|
| `component.activate` | `component: "<name>"` | `{"active": 1}` |
| `timeline.delete` | `features: [names]` (features and sketches; ids or names) | `{"deleted": [4, 5, 6, 3]}`; a sketch takes its dependent features with it. A sketch's id is the `sketch` of its `sketch.create` reply (see "The manual"); an id or name the design does not hold fails the whole plugin run |
| `inspect.measure` | `names_only: true` | `{"body_count": 1, "bodies": [{"name": "g1 Gear", "definition": "g1 Gear"}]}` (no longer called by the plugin: reconcile reads `component.list`) |
| `component.list` | `{}` (not compact) | `{"components": [{"name": "Spur m2 z20", "features": ["g1 Teeth", "g1 Bore"], "sketches": ["g1 Profile", "g1 Bore"], "bodies": [...], "occurrences": [{..., "transform": 4x4}], ...}]}` |

- **The joint survives a rebuild.** On `one-spur.sc` (`run --in`): `component.activate` of `Spur m2 z20`,
  `timeline.delete {features: ["g1 Teeth", "g1 Bore", "g1 Profile", "g1 Bore"]}` deleted all four
  (ids 3-6) and the body; the component, its placement `Spur m2 z20:1` and the joint `g1 Axis` stayed
  (`joint.list`: `errors: []`, occurrence 2 still has 1 dof). A new sketch and extrude made while the
  component is active land in it, and the joint still resolves after `component.activate.parent`.
  A name a sketch shares with its feature (`g1 Bore`) is listed twice; both go. So
  `remove_geometry` deletes the record's features and sketches in one `timeline.delete`, after
  one `component.list {}` to keep only the names still in the gear's component: `timeline.delete`
  of a name that no longer exists would fail the run. Checked by hand: on `one-spur.sc`, the bore
  cut deleted by hand (`timeline.delete {feature: 6}`), then `create` with `gear_id: "g1"`
  rebuilt it (1 body, 12261.215 mm³ with no bore, joint 1 dof).
- `plugin.run` of `create` with `gear_id: "g1", teeth: 30, hub: true, pos_x: 99` on `one-spur.sc`:
  1 body (28234.521 mm³, bbox x -32..32, z 0..16, so at the stored placement, not at x 99), the
  same component and joint (1 dof), storage still holds only g1 (`next_id` 2), features
  `g1 Teeth`, `g1 Hub`, `g1 Bore`. 1626 ms. A kept herringbone rebuild with the default bore took
  35464 ms (accepted: the union of the twisted halves, about 17 s, plus the bore cut through them).
- **Coordinates inside a turned component.** Probed in `one-spur.sc` with `g1 Axis` driven to 30
  deg and the component active (a run script: `joint.drive`, `component.activate`, then one small
  feature per command below, each placed at a known point, and `inspect.measure`):

  | Command | Reads its position in |
  |---|---|
  | `solid.cylinder` `base`, `axis` | world (base [10,0,0] axis [1,0,0] gives x 10..15 along world X) |
  | `sketch.create` `plane` (default `frame: "world"`) | world; the reply's `note` says it is stored at that world place in the component |
  | `sketch.create` with `frame: "component"` | the component (circle at [10,0] lands at world (8.66, 5)) |
  | `solid.mirror` `plane: {origin, normal}` | world ((8.66, 5) mirrors to (-8.66, 5)) |
  | `solid.revolve` `axis: {origin, dir}` | world (a world X axis "does not lie in the sketch plane" of a component-frame sketch); `axis: "x"`/`"y"` follow the sketch |

  Only `sketch.create` has a component-frame option, so the plugin builds in world coordinates
  with a `Frame` carried by the placement's transform. `component.list {}` gives every
  occurrence's `transform`: column-major 4x4, `m[column][row]`, translation in the last column
  (30 deg about Z: `[[0.866, 0.5, 0, 0], [-0.5, 0.866, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]`). A
  fresh component is at identity, so a new gear is built exactly as before.
- **Rebuild of a turned gear** (run scripts: create, `joint.drive` 30, `create` with `gear_id`
  wider, `joint.list`, `joint.drive` 0; the last column compares a fresh gear of the wider spec):

  | Gear | Joint after rebuild | Rebuilt at 30 deg: centre of mass, bbox | Driven back to 0 = fresh gear |
  |---|---|---|---|
  | Spur, D bore 8 flat 1.5, backlash 0, no fillet, width 10 -> 20 | 30 deg, no errors | (0.0156, 0.0090, 10) (30 deg; fresh (0.018, 0)), x/y ±21.941, z 0..20 | (0.018, 0, 10), ±22, 23598.543 mm³ |
  | Herringbone, hub 16 x 8, M3 set screw, kept, width 10 -> 14 | 30 deg | (-0.0074, -0.0043, 7.749) (210 deg, as fresh -0.0085 at 180 deg) | (-0.0085, 0, 7.749), 20625.597 mm³; rebuild 37.1 s |
  | Spur, D bore, `axis: "X"`, `pos_x: 50`, width 10 -> 20 | 30 deg | (60, 0.0156, 0.0090), x 50..70, y/z ±21.941 | (60, 0.018, 0), ±22 |

  Before the fix the rebuilt spur came out at 0 deg while the joint read 30 deg. Case
  `edit-rebuild-turned` runs it on `gears/tests/turned-d-spur.sc` (made by
  `gears/tests/make/turned-d-spur.json`).
- **Body names.** A body in a component reports its own name, `g1 Gear`, both in
  `inspect.measure {names_only: true}` (`name` and `definition`) and in a selection
  (`select.set {items: [{type: body, name: "g1 Gear"}]}`, then `selection.get`:
  `{"kind": "body", "name": "g1 Gear", "type": "body"}`). A second placement of the component
  (`occurrence.copy`) names its copy `g1 Gear (Spur m2 z20:2)`, with `definition: "g1 Gear"`, and
  a selection of it reports that world name. `find_by_body` also takes
  `<body> (<component>:<n>)`.
- **A native body delete** (`selection.delete {items: [{type: body, name: "g1 Gear"}]}`) leaves the
  gear's features, sketches and storage in place and adds a feature to the root that removes the
  body (`inspect.measure`: no bodies; `component.list`: the component is still there, with
  `"bodies": []`). `gears/tests/deleted-spur.sc` is `one-spur.sc` after that step
  (`gears/tests/make/deleted-spur.json`).
- **`forms.open` from a script fails the whole run.** In `plugin test` and in `plugin.run` from
  `solidcraft-cli run`, an entry that calls `forms.open` fails with the typed error
  `interactive_required` ("Gears: interactive_required: opening gears.create requires the app form;
  call the entry with params instead"), **whatever the entry then returns**: returning `Ok`
  regardless of the result, or an error naming the result, gave the same failure. plugins.md says
  the import returns WIT `unsupported` to the guest; the guest cannot recover from it, and no
  command tells a scripted run apart beforehand (`plugin.preview` only says preview or not).
  A plugin case expects it as `"expect": {"error": "interactive_required"}` (`unsupported` does
  not match). So a run calling `forms.open` outside the app fails as a whole: `edit` calls it
  only for a picked gear (the dialog); `edit` with `gear_id` (a script) replies with the params
  and never calls it (cases `edit-script`, `edit-pick-needs-app`).
- A `read` entry (`list`) needs no slot; `plugin check` lists entries without fields as
  `gears.list (command)`.

## Renames and the stored gears data

Probed on `one-spur.sc` (`run --in --results`): `body.rename`, then `component.rename`, with
`component.list {}`, `inspect.measure {names_only: true}`, `joint.list` and `storage.get` between.

| Command | Parameters used | Reply |
|---|---|---|
| `body.rename` | `body`, `name` | `{"body": "g1 Gear", "name": "Renamed Body"}` |
| `component.rename` | `component` (name), `name` | `{"component": 1, "name": "My Gear"}` |
| `component.list` | `{}` | each component's `bodies` by name (also given with `compact: true, bodies: true`) |

- **A renamed body** stays in its component: `component.list` gives `"bodies": ["Renamed Body"]` for
  `Spur m2 z20`, and `inspect.measure` names it `Renamed Body` (`definition` too). `Store::reconcile`
  therefore works per component: it drops a gear only when its component is gone or holds no
  body, and otherwise takes the body's current name. `gears/tests/renamed-body-spur.sc` is
  `one-spur.sc` after `body.rename` of `g1 Gear` to `Drive gear` (`gears/tests/make/renamed-body-spur.json`).
- **A renamed component** keeps its id (1) and its placement's id (2), but the placement is renamed
  with it: `Spur m2 z20:1` becomes `My Gear:1`, and no listing shows the old name any more. The joint
  refers to the placement by id and still resolves (`joint.list`: `b: 2`, no errors, 1 dof). The
  gears data is unchanged (it still names `Spur m2 z20`). So a gear whose component the user
  renamed cannot be found by name: reconcile drops it ("component gone").
- **A rebuild renames its component** when the type, module, tooth count or helix angle change
  (`component.rename` to the name a new gear of that spec gets) and stores the placement as
  `<new name>:1`. Checked on `one-spur.sc` (`run --in --results`): `create` with `gear_id: "g1",
  teeth: 30` gave component `Spur m2 z30` with placement `Spur m2 z30:1`; after `joint.drive` 30,
  a second rebuild (`face_width: 20`) found that placement, rebuilt turned (1 body, 55366.721 mm³,
  z 0..20), and `joint.list` showed no errors, 1 dof, angle 30; storage held `component: "Spur m2
  z30"`, `occurrence: "Spur m2 z30:1"`. Case `edit-rebuild-renames`.
- **The placement after a rename is `<new name>:1`** (2026-11-29, `run --results`, target scratch
  script: `create` g1, `component.create` of `Other` and of `Spur m2 z24`, rebuilds of g1 to 30
  and then 24 teeth, `component.list` after each step). The rebuild to 30 teeth renamed component
  1 to `Spur m2 z30`, placement 2 `Spur m2 z30:1`, with `Other:1` (placement 7) and `Spur m2
  z24:1` (placement 9) present. The rebuild to 24 teeth, whose name `Spur m2 z24` was taken, was
  made unique as `Spur m2 z24 (g1)`, placement `Spur m2 z24 (g1):1`. `component.rename` of `Other`
  onto that same name gave both placements `Spur m2 z24 (g1):1` (ids 2 and 7). Renaming `Spur m2
  z24` to `Fresh` gave `Fresh:1`. So the number after the colon counts the placements of that
  component, not of the name (V5's `Spur m2 z20:2` was a second component *created* under a
  taken name; a rename does not renumber). A rebuild reads the renamed placement's name back from
  `component.list` by its id rather than making it (case `edit-after-rename` on `spur-z24.sc`).
- `component.rename` to a name another component already has is accepted: both components are then
  named `Other`, both placements `Other:1` (probe: `component.create {name: "Other"}`, then
  `component.rename` of `Spur m2 z20` to `Other`).
- **Stored record.** Each gear's `spec` is its Create Gear parameters as
  `to_params` writes them (`type`, `module`, ..., `pos_x`, `pos_y`, `pos_z`, `axis`; no `gear_id`),
  read back with `read_create` (the same reading, without `GearSpec::validate`, so a gear saved
  before a rule was tightened still loads; `create` validates what is submitted); the record also holds `component`, `occurrence`, `body`, `joint`,
  `features` and `sketches`, and, only when set, `occurrence_id` and `lock`. `data_format` stays 1. `Store::load` keeps `format` and
  `plugin_format` from the `storage.get` reply and refuses data whose `format` is higher than
  `plugin_format`. A record that cannot be read (a field of the wrong type, a missing key) is kept
  aside as its raw JSON: every save writes it back unchanged, reconcile leaves it alone, new ids
  skip its id, `list` reports it under `unreadable: [{gear, reason}]`, and only `create`/`edit`
  with its `gear_id` or a pick of its body is refused ("the saved data of gear <id> cannot be
  read"). Only a document that cannot be read as a whole fails every entry.
- **A 0.3.0 design in Gears 0.2.0** (stage 2b Task 10, Review Focus 5 of the plan; `solidcraft-cli`
  0.52.0). 0.2.0 extracted outside the repository (`git archive 9891495`), its `gears.wasm` built
  there with `just build`, then `plugin.run` with that package on the 0.3.0 test designs (`--in`,
  not saved):
  - `list` on `ring-pair.sc` (g1 spur z20, g2 its ring z60): `unreadable: [{gear: "g2", reason:
    "type: type: unknown value \"ring\""}]`, `links: [{a: "g1", b: "g2", kind: "internal"}]`, no
    `lost_links`, `untracked_links: []`, `dropped: []`, gears `["g1"]`. On `rack-pair.sc` the same
    with `"rack"` and `kind: "rack"`: the coupling a stored link explains is not untracked, and
    the link of an unknown kind is kept.
  - `create {"gear_id": "g1", "teeth": 21}` on `ring-pair.sc`: refused, `teeth: gear g1 meshes with
    g2, so its teeth cannot change; ...` (0.2.0 takes the unknown kind as a mesh).
  - `create {"gear_id": "g1", "face_width": 12}` on `ring-pair.sc`: built (`gear: "g1"`, no
    warnings): 0.2.0 knows no overlap rule for these kinds. So a 0.3.0 design opens and keeps its
    rings, racks and links in 0.2.0, but 0.2.0 must not be used to edit it ([docs/versions.md](../versions.md)).
- **Same-named components.** A record with an `occurrence_id` is checked against the component
  holding that placement only, while it still has the stored name (a stale id, or one whose
  component was renamed, drops the gear). For a record without one (stage 1), reconcile takes the bodies of all components sharing a gear's
  component name together. A renamed body is adopted only if no other gear names it and it is the
  only such body, or, among several, the one named `<id> ...`; otherwise the stored name stays.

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

## Create dialog schema

- With any `x-solidcraft-visible-when` in the schema, SolidCraft checks the input strictly: a key the
  schema does not declare fails with `<Plugin name>: is not an input of this entry` (no key named),
  in `plugin test` cases too. A key kept for the plugin but not drawn (`gear_id`) needs
  `"additionalProperties": true` on the root `input_schema`; `plugin check` is happy either way.
- A hidden field's key is dropped before the plugin runs, also from test cases: a case that sends
  `keyway_width` without `keyway: true` runs with no keyway. Cases must send the controlling fields.
- Dropdown values are exact: `oneOf` constants `M3`/`M4` reject `m3`.
- `plugin check` accepts `unit` as free text (`"module"` on addendum) and lists fields alphabetically,
  not in declared order; the declared order is only used by the dialog.
- **A conditional choice** (`x-solidcraft-when` on a `oneOf` option; 2026-11-29, stage 2b Task 2,
  scratch copy of the package with the 0.3.0 create schema and the 0.2.0 `gears.wasm`): `form`'s
  `herringbone` option carries `{"field": "type", "eq": "ring"}`. `plugin check` reports `no
  problems`. `plugin.run {entry: "create", params: {"type": "rack", "form": "herringbone"}}` fails
  before the plugin runs with `Gears: is not an available choice`: the kind is `invalid_input` (a
  plugin case expecting `"error": "invalid_input"` passes), but **the message does not name the
  field**, against plugins.md ("an `invalid_input` error naming that field"); a case expecting
  `"message": "form"` fails ("the error does not say \"form\""). The same params with `"type":
  "ring"` pass the schema and reach the plugin. So a script that asks for a herringbone rack gets
  this unnamed refusal, never the plugin's own `form` refusal ("a rack is straight or helical").

## Number fields without bounds (Gearwright 0.4.1)

Verified 2026-12-04 on solidcraft-cli 0.54.1, headless only (`plugin.run` and `plugin check`, with
copies of the package whose schema differed only as said; the first three refusals below were also
seen on 0.53.0).

- **Bounds in the schema are checked by SolidCraft before the plugin runs**, in a script and (by
  plugins.md) in the dialog, where an invalid value keeps Run off and runs no preview. Its message
  names neither the field nor the other bound: `create {"module": 50}` gave `Gearwright: must be at
  most 20`, `{"teeth": 2}` `Gearwright: must be at least 4`, `{"pressure_angle": 40}` `Gearwright:
  must be at most 30`. An `integer` field given `20.5` (`teeth`, `body_count`) gave `Gearwright:
  must be of type integer`, also before the plugin ran.
- **Without `minimum`, `maximum` and `exclusiveMinimum`, and with every count a `number`,** `plugin
  check` reports no problems, and every number reaches the plugin: `{"module": 50}` gave the
  plugin's own refusal, `{"teeth": 20.5}` reached the plugin's whole-number check. A count sent
  whole arrives as before: the gears data saved after a create with `teeth: 24, body_style:
  "spokes", body_count: 6` and a second create was the same, byte for byte, under an `integer` and
  a `number` schema, and `plugin check --json` differed only in the removed keys, the type and the
  approval hash. What the app's dialog draws for a `number` field where it drew an `integer` one
  (its stepper, the decimals it shows) cannot be seen headless.
- **What Gearwright declares since 0.4.1:** no bound on any number field of Create (and Edit) and
  Mate, and `type: number` for Teeth, Starts and Spokes or holes; the plugin refuses every value out
  of range itself (gear-math `ranges`), naming the field by its title, what was entered and the
  whole range, and a count that is not whole (`Teeth must be a whole number, not 20.5.`).
  `just range-check` runs every number field of both dialogs below and above its range through
  `plugin.run` (134 values) and holds each refusal to `Gearwright: <the plugin's message>`.
- **Approval.** A `plugin.install` dry run of the 0.4.1 package and of one with the 0.4.0 manifest
  reports the same commands, capabilities (`commands@0.2`, `storage@0.1`, `forms@0.1`,
  `dialog@0.1`), permissions (no command groups, files, clock or network) and limits; only the
  version and the approval hash differ.

## The dialog hook (`dialog@0.1`, the ratio shown live)

Verified 2026-11-30 on solidcraft-cli 0.52.0, headless only, with a throwaway probe plugin (one
`edit` entry with `"dialog_hook": true`, built against the `command-dialog-plugin` world of
`crates/gears-plugin/wit/plugin.wit`, whose hook echoed what it was given into a field default)
and then with the plugin itself (`just hook-check`).

- **Declaring it.** `"dialog@0.1"` in `capabilities`, `"dialog_hook": true` on each entry, and
  the component exporting `dialog-provider` (`update-fields(entry, values) -> result<json,
  plugin-error>`; the WIT already in the repository has the world, no newer file was needed).
  With the manifest declaring the hook but the component built against `command-plugin`,
  `plugin check` reports `component: dialog-provider export requires dialog@0.1 and is required
  by dialog_hook entries`; with both, `no problems`. Gearwright declares it on `create` (Create Gear,
  and Edit Gear, which opens that form) and `mate`.
- **Scripts call it too.** `plugin.run` of an entry with a hook runs the hook once first, then
  the entry. Its `values` are the params the script sent plus the schema default of every
  omitted field, **including keys the schema does not declare** (`gear_id`) and a selection
  field's array (`gear: [{"type": "body", "name": "g1 Gear"}]`); a field hidden by its
  `x-solidcraft-visible-when` is left out. A `default` or `value` the hook gives fills a key the
  script left out and is what the entry then receives; a key the script sent is kept. A hint
  reaches no reply.
- **The entry gets the defaults too.** Once an entry has a hook, the params it receives hold the
  schema default of every visible field the script left out, as the hook's `values` do; without a
  hook a left-out key stayed out. Adding the hook to `create` first made 8 plugin cases of edits
  that send no position (`edit-follow-last`, `edit-rack-longer`, ...) warn `placement_ignored`:
  the filled `pos_x: 0, pos_y: 0, pos_z: 0, axis: "Z"` differed from where the gear stands. So
  for Edit (`create` with `gear_id`) the hook gives where the gear stands as the `default` of
  `pos_x`, `pos_y`, `pos_z` and `axis` (read from `component.list {compact: true}`, rounded as
  Edit's form rounds it): a left-out key arrives as that, an explicit `pos_x: 0` arrives as 0 and
  warns. With the hook's defaults those 8 cases pass again unchanged, and a new case
  (`edit-explicit-origin-warns`) pins the warning. In the app the Edit form opens with that same
  position, so a default the hook gives there is the value already in the field. A design too large
  for the hook (`dialog::STORAGE_MAX`, `dialog::COMPONENTS_MAX`) gets no default, and SolidCraft
  fills in 0, 0, 0 and Z: a rebuild takes all four at those defaults at once as not asked
  (`moves_the_gear`), so such an edit does not warn falsely; an explicit 0, 0, 0, Z for a gear
  standing elsewhere does not warn either. Seen first in review: `owner-train.sc` plus 100 empty
  components gave a compact `component.list` of 20,922 bytes, over the earlier 16,000-byte cap on
  the whole reply, and `create {gear_id: "g3", teeth: 38}` warned (case `edit-crowded-design`,
  70 components did not).
- **Hidden fields.** A hint on a field hidden by its `x-solidcraft-visible-when` is taken (the
  reply is not refused); a `default` on one is not applied (the key stays out).
- **What a hook may do.** It ran as a read entry: `storage.get {}` answered with the plugin's
  document, `joint.list {}` answered; `selection.get` was refused (`permission denied: edit
  command selection.get from read entry`).
- **Failures fail the script's run.** A hook that returns an error (`Hook probe: it stopped on an
  error inside the plugin (boom). Report this to its author.`), runs out of fuel, or makes a
  refused call fails the whole `plugin.run`, before the entry runs. (The plugin reference says
  the dialog only shows a quiet note for these; not seen headless.) So Gearwright's hook never errs: a
  design it cannot read, or one too large, gives an empty reply.
- **Its fuel** is the smaller of 10,000,000 and the manifest's `limits.fuel`: with the manifest
  at 20,000,000,000 the message reads `used all 10,000,000 fuel allowed. It asks for
  20,000,000,000`, and a copy whose manifest asks 5,000,000 gets 5,000,000 (what `just
  hook-check` uses for its margin of 2).
- **Hints.** A reply is all or nothing: a hint with a line break (`\n`) or a tab made the whole
  reply be ignored (the `default` beside it was not applied either), silently in a script. A hint
  of 1024 bytes (also 512 two-byte characters) was taken, 1025 bytes was not. `→`, `·` and an
  empty hint were taken. So Gearwright's hint is one line, its parts joined by ` · `, cut to 1024
  bytes.
- **Gearwright's cost.** Reading the gears data as `Store::from_reply` does (every record through
  `read_create`) cost about 250,000 fuel a gear: a hook could read 35 gears. The hook reads only
  what it needs (type, teeth, module, helix angle, form, position and axis, body, component and
  placement names, links), borrowing strings from the reply, in one pass; only when a record or a
  link cannot be read does it read the records again one at a time (and only for a reply of at
  most half its size limit, since that reads it twice). Measured by `just hook-check`'s
  placements (each gear in its own placed component) with the fuel bisected to 100,000:
  - Mate on the last of 76 gears of the smallest records (a spur without a bore, about 520 bytes
    each: 39,701 bytes of gears data) needs 2,860,000 fuel (about 75 a byte), on 40 of them
    1,570,000;
  - Edit of the hub of a star of 54 such gears (28,173 bytes, placements 44,650 bytes as
    `solidcraft-cli exec` prints them, 15,884 as the compact text the hook gets) needs 3,390,000;
    of a star of 80 gears 5,530,000.
  For the position the hook does not parse the whole `component.list`: it looks for the gear's
  placement name in the text (preceded by the key `"name"`, in an object without `occurrences`,
  so not a component of that name) and parses only that object. Edit of g3 on `owner-train.sc`
  needs 410,000 fuel; with 2,000 empty components added (381,146 bytes of compact
  `component.list`, about 190 bytes each, a gear's component about 290) 1,340,000: about 2.5 fuel
  a byte. So the hook reads at most 37,000 bytes of gears data (`dialog::STORAGE_MAX`, about 60
  to 70 gears) and 400,000 bytes of placements (`dialog::COMPONENTS_MAX`, about 2,000
  components of any kind), and `just hook-check` runs the largest gears data, with filler
  components bringing the placements near their limit, under 5,000,000 fuel (a margin of 2);
  one gear more gives no hint, and placements over the limit no position. Gears 0.3.0 read
  40,000 bytes (76 gears of the smallest records: Edit of a star's hub 4,450,000 fuel, Edit of a
  chain's last gear 4,300,000, Mate 2,970,000; at 600,000 bytes of placements Edit of the hub ran
  out of 5,000,000). The choices and greyed fields of 0.4.0 (below) cost the hook more, Edit of a
  hub with many partners most (a greyed field's hint names every partner): at 40,000 bytes Edit
  of the star's hub needed 4,860,000, so the limit came down to 37,000. Measured on
  solidcraft-cli 0.53.0 at the limits (fuel bisected to 10,000; placements about 395,950
  bytes): 70 gears of the smallest records, Edit of a star's hub 4,590,000, Edit of a chain's
  last gear 4,300,000, Mate on it 2,870,000; 63 full records (a round bore), Edit 4,110,000,
  Mate 2,680,000.
- **Time.** In a script the hook adds about 50 to 75 ms to a `create` or `mate` run (a kept
  rebuild of g3 on `owner-train.sc`: 564 and 574 ms with the hook, 514 and 511 ms with the same
  package without `dialog_hook`; a `mate`, 1156 against 1083 ms). At the largest designs it reads
  a whole `plugin.run` whose entry does nothing took 130 to 140 ms for Mate and 86 to 91 ms for
  Edit (`target/hook-check/hook-times.txt`), so the hook itself stays well under its 250 ms; that
  deadline was never reached. A hook that ran over it would fail a scripted create or mate, as
  any hook failure does.
- **Not verified (no app here).** How the app's dialog shows a hint; whether its `values` hold
  the selection field (`gear`, which Mate's hint needs) and the undeclared `gear_id` the Edit
  form is opened with (which Edit's hint needs), as `plugin.run` does; and the 120 ms debounce.
  Without them the hook gives no hint: nothing breaks.
- **Worm fields (Gearwright 0.4.0, solidcraft-cli 0.53.0, `just hook-check`).** Mate's Worm drive on
  `worm-drive.sc`'s worm by teeth 40 (a second wheel) answers within the half fuel with the pair
  in words (`This pair: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train
  g1 → g2: 40 : 1 · Whole train g1 → g3: 40 : 1`). The hook also patches Starts (a picked wheel's
  pair; an edited worm's pair and what a new thread does to its wheel), Wheel (the strong wheel's
  time) and, for a new worm in Create Gear, Pitch diameter (its lead and lead angle as the hint,
  10 module as the default); the last reads no design, so Create Gear still makes no host call for
  the hook. Not verified: how the app shows these hints, and whether it applies the Pitch
  diameter default to an open dialog whose module changes (a script that leaves `worm_diameter`
  out gets it, as any hook default).


## Choices and greyed fields (`x-solidcraft-when`, `x-solidcraft-enabled-when`, the hook's patches)

Verified 2026-12-01 on solidcraft-cli 0.53.0, headless only, with a throwaway probe plugin (one
entry with `"dialog_hook": true` whose hook answered a fixed patch chosen by a field of the
script, and whose entry replied with the params it was given; one entry without a hook), then
with the plugin itself (`just hook-check`, the plugin cases).

- **An option with `x-solidcraft-when`.** `plugin check` takes it. A script that sends an option
  whose condition is false fails before the plugin runs with `<Plugin name>: is not an available
  choice`: an `invalid_input` error whose message still **names no field** (as on 0.52.0, Create
  dialog schema above). A schema `default` that is an option unavailable with the other defaults
  fails **every** run that leaves the field out, with or without a hook: Gearwright keeps every
  default available (`manifest::every_default_choice_is_offered`). A conditional default
  (`x-solidcraft-defaults`) follows a value the hook gave as a default (a field whose
  conditional default looked at a field the hook defaulted took the conditional value).
- **`x-solidcraft-enabled-when` false.** The value is kept and sent: a script's value, or, when
  left out, the schema default (filled only on an entry with a hook; without one the key stays
  out).
- **The hook's `enabled: false`.** Taken (the rest of the reply applied with it). It changes
  nothing a script sends: the entry gets the script's value, or the default when it is left
  out; a `value` beside it fills only a left-out key. So the entry must not act on a greyed
  field's value.
- **The hook's `choices`.** Taken when they are an ordered subset of the field's options that
  its conditions offer with the current values. A script value outside them fails before the
  plugin runs with "<Plugin name>: `relation` is outside the dialog hook's available
  choices", an `invalid_input` error that names the field (a plugin case expecting the message
  `relation` passes; one expecting `params.relation` does not). A script that leaves the field out
  gets the hook's `default` (or `value`) when one is given within the choices; without one, the
  schema default, which fails the run when it is outside them. Empty choices fail every run. So
  Gearwright gives a default within the choices whenever it narrows a field. A field's choices patched
  while the field is hidden are taken (and its default applied once it shows).
- **What the host ignores.** A reply that names an option its own conditions do not offer with
  the current values in `choices`, or that sets `enabled: true` on a field its
  `x-solidcraft-enabled-when` greys, is ignored whole and silently in a script (no default of the
  same reply applied). So Gearwright never narrows a field while a controller of its options is
  itself a value the reply leaves out (Mate's type and sizing while the relation is one the
  picked gear does not take), and its own tests hold every reply to these rules
  (`dialog::check_reply`).
- **Once per script.** The hook runs once, before the entry, with the params given and the
  schema defaults: its defaults then fill left-out keys. A worm picked in Mate Gear with no
  relation runs as Worm drive (the only relation the hook offers it, as its default) with the
  wheel's 40 teeth (the conditional default of Teeth, which follows it), while the hook's hint was
  worked out for the schema's Meshes with (`just hook-check`). The hook therefore works out the
  fields of the relation it gives as the default in the same reply: a 2-start worm with no
  relation gets the plain wheel as Wheel's default, and SolidCraft applies it although Wheel was
  hidden (Meshes with) when the hook ran (`just hook-check`, a worm deleted its wheel's component
  and given 2 starts).
- **Links to gears deleted by hand, and links SolidCraft no longer holds.** The saved gears data
  keeps them until the next Create, Mate or Edit saves it again, after reconciling with the design
  and checking the links against `joint.list`. Before a tie (a worm, a driving link, a shaft, a
  lock) narrows or greys anything, the hook confirms both with the entries' own predicates: that
  the gears near the one in the dialog are still there (`store::gear_is_there`: the component of
  the stored name, by placement id when saved, with a body), looking up each component name in
  `component.list {compact: true}`; and that SolidCraft still holds each link and lock
  (`store::link_held`, `store::lock_lost`, `store::joint_driven`, as `check_links` and Mate's
  ties read them), looking up the gears' joint names in `joint.list` and parsing only its
  `links` array (`dialog::find_named`, `read_joint_list`; about 2.5 fuel a byte for each name).
  It does so only when the names times the bytes of the two replies come to at most 200,000
  (`dialog::CONFIRM_MAX`); otherwise no tie narrows or greys anything, the entries' refusals
  remain, and a hint names the ties from the saved links (only words). In a design of gears only
  (a gear about 300 bytes of `component.list` and 500 of `joint.list`), a gear with 1 to 3 other
  gears near it (its partners, the gears on its shaft and theirs) is confirmed in a design of up to
  about 60 gears, one with 5 up to about 44 gears in the design, 10 up to about 23,
  20 up to about 12; each other component counts about 190 and 27 bytes more. Seen on
  `worm-drive.sc` with the worm's component deleted, and on `helical-for-worm-base.sc` after Mate
  and `joint.delete {link: 0}`: Mate on the wheel (on the formerly driven gear) with Worm drive
  takes it as before 0.4.0 (`just hook-check`). Measured (solidcraft-cli 0.53.0, fuel bisected to
  10,000), a chain of 70 gears with placements of 140,916 bytes and joints of 19,116 (179,148 of
  200,000 looked through): Mate on the last gear 4,000,000, Edit of it 4,470,000; at the limits
  above, where nothing is confirmed, Edit of the star's hub 4,490,000, of the chain's last gear
  4,140,000, Mate 2,900,000. A hook run there takes 94 to 152 ms.
- **Not seen headless (owner checks).** How the app draws a greyed row and its hint, a narrowed
  list, and what the open dialog does when the current choice leaves the list (the plugin
  reference: a conditional default or the first available option, for `x-solidcraft-when`; for the
  hook's choices Gearwright also gives the default).

## The manual (sketch text, preview, view)

Verified with the app and `solidcraft-cli` 0.52.0 (2026-11-29, headless, a scratch copy of the
package; the manual plan's Appendix V0 to V8, and what its tasks measured). The repository's
0.51.2 reference documents lack only `view.apply` in a plugin run.

- **`sketch.text`.** Parameters: `text` (`\n` breaks lines) or `text_expression`, `at`, `height`
  (capital height, default 5), `angle`, `font`, `bold`, `italic`, `align` (left, center, right),
  `vertical_align` (baseline, top, middle, bottom), `letter_spacing`, `line_spacing`, `path`,
  `reverse`. There is no fill or stroke: text is outline curves. `bold: true` with the built-in
  font is refused (`invalid parameters for sketch.text: invalid value: the built-in font has no
  bold face: choose an installed font, or its bold file`); the manual uses only the built-in font,
  as an installed one may be missing on another machine. Glyphs drawn and checked: `×`, `°`, `·`,
  `β`, `≥`, `–`, `½`, `é` (each adds curves: `"a×b"` 72 curves against `"ab"` 60).
- **Its cost** (`run --timings`): about 3.5 ms a character in an empty sketch (a 14-character
  title at height 16: 36 ms; a 300-character paragraph of four lines: 1.0 to 1.1 s), and more the
  more text the sketch already holds (a 56-character line: 0.10 to 0.14 s alone, 0.44 s after a
  title and paragraph in the same sketch; see also "Sketch commands"). So the manual puts the
  picture in one sketch and each text line in a sketch of its own, and caps a page at 520
  characters.
- **How text reads.** Measured in snapshots: an advance of 0.64 (lower case) to 0.70 (capitals)
  × height a character, and a line pitch of about 1.74 × height. At the page's scale, outline
  text of 4 to 5 mm reads as solid (its outlines run together), and 7 mm and above draws hollow
  (the 12 mm titles are outlined letters).
- **Lines.** `sketch.line`, `sketch.arc.center_point` and `sketch.circle.center` take only
  `construction` (and `connect`, ids): no colour, weight or dash. Normal geometry is drawn dark
  and construction geometry orange in snapshots, which gives one accent colour. A long closed
  polyline is one cheap call: 400 / 1200 / 3000 points in 3.7 / 14.5 / 61 ms, one profile each, so a
  whole gear outline is one call. `sketch.dimension` exists but constrains or annotates sketch
  geometry; the pages draw their own dimension lines.
- **A dialog's live preview does not show a sketch-only result** (the app, 0.52.0, 2026-11-30,
  the owner): with the Manual dialog open, Preview ticked and a topic chosen, the 3D view stayed
  empty and the camera did not move, with no message. The same page drawn by a kept run
  (`plugin.run`, as Run does) showed at once and readably on the app's dark background, and its
  `view.apply` turned the camera square on. So the manual draws on Run; a preview draws the same
  page (harmless if nothing shows).
- **Preview and kept runs.** `plugin.preview` answers `{"preview": true}` in `plugin.run {...,
  "preview": true}` and `false` otherwise. The manual no longer asks: it does the same in both.
- **Where the page is drawn, and how it is found again** (0.52.0, `run --results`, 2026-11-30):
  - `sketch.create`'s reply `sketch` is the sketch's timeline id: `timeline.inspect {feature:
    "Manual Picture"}` gives the same `id` (8 in `one-spur.sc`, after its joint 7), and
    `timeline.delete {features: [8]}` deletes it. Ids are not reused: after deleting sketch 1, the
    next sketch got 3.
  - A sketch on an explicit world plane lands in the active component; `component.list {}` gives
    `"active"` (0: the root) and lists the root as component 0 with its `sketches` by name. The
    manual activates the root for the drawing and the user's component again after it (below),
    so the page is never inside a gear's component: checked on `spur-pair.sc` with `Spur m2 z20`
    active, the page's six sketches are on the root and `active` is 1 after the run and after
    Close.
  - **A failed command fails the whole plugin run**, even when the plugin ignores the failure:
    a probe calling `timeline.delete {features: [999]}` and carrying on failed with `Gears: command
    timeline.delete failed: invalid parameters for timeline.delete: no feature 999`. So nothing
    missing may ever be deleted.
  - `document.inspect {"timeline": false, "bodies": false}` lists the design's `sketches` with
    their `id` and `name` (and curves, dof, profiles, status), in every component: one call tells
    which recorded ids still exist. With `"timeline": "summary"` it also lists each feature as
    `{id, name, type}` (`"Sketch"`, `"ExtrudeFeature"`), in timeline order, the features inside
    components too.
  - **A sketch takes the features built on it with it**: an extrude of `Manual Picture` and its
    bodies (`My Plate`, `My Plate (2)`, `My Plate (3)`) went with the page. `timeline.dependents
    {feature: id}` tells before: `{"deleted_with_it": ["My Extrude"], "would_fail": []}` for the
    extruded sketch, both empty for a sketch nothing is built on. So the plugin asks it of each of
    the page's sketches when any feature follows the page's first sketch in the timeline, and
    deletes nothing of a page the user built on: Create, Mate and Edit leave the page and add a
    `manual_page_kept` warning naming the feature; the Manual and Close refuse, naming it
    (checked on 0.52.0 by `just manual-check`: Create's reply holds the warning, `My Extrude` and
    the page stay; Close fails with `your feature "My Extrude" is built on its sketch "Manual
    Picture"`; once `My Extrude` is deleted, Close removes the page).
  - **A sketch's name is unique in the whole design**, across components:
    `sketch.create` of a name another sketch holds fails (`another feature is called `Manual
    Text``), also from a nested component for a root sketch's name. So the page is drawn under the
    first free series of names (`Manual Picture (2)`, `Manual Text (2)`, `Manual Text 2 (2)`, …
    when one plain name is taken; checked with a user sketch `Manual Text`), and removal goes by
    the record.
  - **Where the page goes: beside the bodies** (2026-11-30). On world XY at the origin the page lay
    under Create's default gear, which hid the middle of the Backlash picture from the top camera.
    The page is now moved, with the camera's target, just clear of the bodies' plan box (a margin
    of 36 mm, a tenth of the page's width) on the side with the shortest move; an empty design
    keeps it at the origin. Sources of the bodies' bounds, measured on `spur-pair.sc` and
    `ring-400-pa25-pinion-395.sc`:
    - `document.inspect {bodies: true}` gives only names (`{feature, name, visible}`); with
      `measure: true`, and `inspect.measure {}`, every body is measured with its `bbox`: 0.41 s
      for the spur pair, 4.8 s for the 400-tooth pair, too slow for a page.
    - `inspect.measure {within: {min, max}, names_only: true}` names the bodies that meet a box
      (intersects, touching included): 42 ms and 540 ms the first time on those designs, then
      under 0.1 ms a query.
    So the plugin's own gears are boxed from their bounds and frames (no host call), and only a
    design with another body (the user's own, or a gear component placed twice) is measured by
    bisecting with `within` queries to 4 mm: about 25 calls (`just manual-check`, spur-pair plus a
    box of the user's: 148 calls for the Hub page, the busiest). The manifest lists
    `inspect.measure` for this. Probe (`target/t10/beside/`): Create `{}`, then Manual `backlash`:
    the page is drawn 170.5 mm up (22 + 36 + 112.5), the camera's target 188.78, and the gear lies
    below the page's frame, under the History bar, in a 2692 × 1626 snapshot.
  - **A failed plugin run changes nothing**: a probe build that made a cylinder and then failed
    (`timeline.delete` of a missing id) left `body_count` 0 (a plugin case with `expect: {error,
    model}`; the same case expecting 1 body failed with "model.body_count is 0").
  - `component.activate {component: 0}` (or `"root"`) activates the design from any depth, unlike
    `component.activate.parent` (one level up). `component.list` gives `active_path`, the
    placements down to the active component (`[2, 4]` for B inside A), and
    `component.activate {component: 3, occurrence: 4}` activates it again at that placement. The
    manual uses both: with B active two levels down, the page is drawn on the root and B is active
    again after.
  - The manual records its page in the plugin's document, `manual_page: {"sketches": [{id,
    name}]}`. It removes exactly the recorded sketches that `document.inspect` still shows under
    the same id and name, in one `timeline.delete` by id. Without a record nothing is removed,
    whatever it is called (a user's two sketches named `Manual Picture` and `Manual Text` stay
    through Create, Mate, Edit and Close); Close then replies with a message naming the sketches
    to delete by hand. Create, Mate and Edit run the same removal after their reconcile, at no
    host call when there is no record. With a page it costs them 2 host calls
    (`document.inspect`, `timeline.delete`; Edit 3, as it then saves; plus one
    `timeline.dependents` a page sketch when a feature follows the page) and under 1e7 fuel: the
    heaviest pinned rebuild, `edit-pinion-395-in-400-wider`, passes at 1.1225e10 fuel and runs out
    at 1.12203e10 alone, and passes at 1.12297e10 and runs out at 1.1225e10 after a kept manual
    run (searched to 5e6, a scratch copy of the package with the fuel set, 2026-11-30).
  - `storage.patch {patch}` (an RFC 7396 merge patch) keeps the rest of the document as it is:
    `{"manual_page": null}` removes the key, and the document `{}` stays. `storage.set
    {"document": null}` leaves `storage.get` with `"document": null` (and `"format": 1`). The
    manual uses `storage.set` with the document it read, so the gears data is written back as
    read, and Close writes `null` when the record was all the document held.
  - **Undo** after a kept manual run (`edit.undo` → `{"undone": "Run Plugin"}`) removes the page
    and its record together (`spur-pair.sc`: the timeline back to `g1 Profile`, `g1 Teeth`, `g2
    Profile`, `g2 Teeth`; the document without `manual_page`).
  - `just manual-check` evaluates saved designs: a run, a second run and Close the manual give
    `{"body_count": 0, "sketches": [], "timeline": []}` and a `null` document; the two runs alone
    leave exactly the second page's recorded sketches; a run then Create on `spur-pair.sc` give
    the same bodies, sketches, timeline and gears data as Create alone (but for the new gear's
    `occurrence_id`, 18 against 12: the page's sketches took ids).
- **Turning the camera from a run.** With `view.*` listed in the manifest's `runtime.commands`
  (no command group needed), a preview may call `view.front`, `view.top`, `view.isometric`,
  `view.apply`, `view.home`, `view.fit` and `view.list`. The reply's `view` is the last view
  command called: `{"kind": "fit"}`, `{"kind": "home"}`, `{"kind": "camera", "camera": {target,
  yaw, pitch, distance, fov, roll, up}}` (`view.apply`, `view.front`, `view.top` and the others
  that store a camera) or `{"kind": "navigate", ...}`. `view.top` gives pitch
  1.5707953267948966, yaw 0; `view.isometric` yaw −0.7853981633974483, pitch 0.6154797086703874
  (the default Home direction). A run's session starts at the default camera (distance 150,
  target the origin), so **a run cannot read the user's camera**. **`view.apply` from a kept
  plugin run moves the app's camera** (0.52.0, the owner, 2026-11-30: the page went square on).
  The manual's camera (`page_camera` in `render.rs`) is made from the page frame and the part
  of the app's view its panels leave free, measured on a 2692 x 1626 window: the ribbon about the
  top 20 %, the Browser the left 19 % (to about 85 % of the height), the History bar the bottom
  7 %, the view cube the top right corner. The page frame is centred in x 22 % to 90 %, y 23 % to
  87 % with 4 % to spare (the view cube from about x 91 %, a floating view toolbar at the bottom
  centre at about y 89 % to 93 %): distance 457.0313, target (-36.3196, 18.2813, 0). A snapshot
  at 2692 x 1626 with the panels drawn over it shows the frame at about x 26 % to 86 %, y 24 % to
  86 %, clear of them all. `view.home` stays the fallback (`PageView::IsoHome`).
- **Planes.** A sketch on `{"origin": [0,0,0], "x_dir": [1,0,0], "y_dir": [0,1,0]}` reads upright
  in `--view top` (x right, y up). On `"XZ"` sketch y runs along −Z, so text there reads upside
  down from the front. The plane `x_dir [0.70710678, 0.70710678, 0]`, `y_dir [-0.40824829,
  0.40824829, 0.81649658]` is square to the default Home direction and reads upright in
  `--view iso`.
- **Snapshots of a page.** `solidcraft-cli snapshot <script.json> --out <png> --width W --height
  H --camera '{"target": [x,y,z], "yaw": ..., "pitch": ..., "distance": ...}' --no-grid
  --no-axes` (or `--view top|iso|...`); a script whose step is `plugin.run {..., "preview": true}`
  keeps the page in the session, so the snapshot shows it. The visible height is about 0.80 ×
  `distance`, whatever the aspect (a 300 mm rectangle spans 938 px of a 1000 px image at distance
  400). `--body NAME:color=#rrggbb` colours a body and `opacity` below 1 makes it see-through,
  but opacity 0 still draws its edges: to leave a body out, build a scene without it.
- **What a page costs** (`just manual-check`, `run --timings`, kept runs into a design that
  already holds the Hub page, so each also removes a page): the busiest page, Hub, set screw and
  nut trap, 123 host calls; the slowest, Bore, about 1.4 s. The check's margins are 200 calls
  (the manifest allows 256) and 3 s a page. Close the manual with a page: 6 calls.
- **The centre pages draw the builder's own shapes.** Bore, Keyway, Hub and Body run the
  plugin's real `build_centre` against a host that only records its calls, and draw those calls.
  A call they cannot read (another command, a sketch or cylinder of an unknown name, a line
  without points, a pattern of another sketch's entity, a count past what the builder makes) is
  an error, which the entry gives as its refusal, never a panic.
- **The camera after the manual.** A run cannot read the user's camera, so the plugin cannot put
  it back where it was; "Close the manual" removes the page and calls `view.home`.

## Icons and the package

- `plugin check` refuses a `plugin.json` over 64 KiB ("manifest size exceeds 64 KiB"; its fix line
  says 16 KiB), solidcraft-cli 0.53.0. The manifest is written one field to a line (38,818 bytes
  for Gearwright 0.4.0, 35,439 compact; `manifest::the_manifest_stays_under_the_size_limit` keeps it
  under 60 KiB compact); `jq`'s pretty-printed copy of it is 67,582 bytes and is refused,
  so the checks that copy the package with a changed manifest (`fuel-check`, `hook-check`) write
  it with `jq -c`.
- `plugin check` reads every `x-solidcraft-icon` and warns (not errors) about an image the app would
  leave out, e.g. `image "icons/spur.svg": colour red is not a palette colour` with the path of the
  annotation. The gears icons are drawn by `tools/icons/icons.py` (`just icons`) in an isometric
  view with a 64 x 64 `viewBox`, only `<path>` (absolute `M L Z`) and palette colours;
  `plugin check` reports no problems for them. Fill and stroke attributes on the `<svg>` root are
  not drawn by the app although `plugin check` passes them: every element carries its own `fill`,
  and its own `stroke` and `stroke-width` when it has an outline (the test
  `icons_follow_the_app_rules` holds every icon to this). An element with only a `fill` and no
  stroke is drawn as it should be (verified with 0.52.0).
  The `type` pictures only show when all three options name an image that passes.
- The manifest's top-level `description` takes at most 240 printable characters: a longer one
  makes `plugin.inspect` fail with "plugin: invalid manifest field description: requires at most
  240 printable characters", and `plugin check` reports it as an error ("description: requires
  at most 240 printable characters", fix: "longer help goes in a README in the package").
- `just zip` makes `gears.zip` with `plugin.json`, `gears.wasm` and `icons/`; `plugin check
  gears.zip` accepts it. The folder installed is named by the manifest's id, `gears`, whatever the
  zip is called (verified 2026-12-01, solidcraft-cli 0.53.0, with a copy named `gearwright.zip`);
  the zip keeps the id's name, not the shown name Gearwright, for updates (see "Install from URL").
- Install into a scratch folder: `solidcraft-cli --plugins-dir DIR exec plugin.install
  '{"path": "<abs>/gears.zip", "dry_run": true}'` (writes nothing, returns `approval` and `archive`), then
  the same without `dry_run` and with both hashes: `"installed": true`, `DIR/gears/` holds the files.

## The name and the id

Verified 2026-12-01 with `solidcraft-cli` 0.53.0, headless, with the 0.4.0 package renamed
Gearwright (manifest `name`) and its id kept `gears`. What SolidCraft shows comes from two fields:

- **The name** (`name`, Gearwright): `plugin check` and `plugin.install` (its `name`, the install
  confirmation) and the prefix of every failed run: `Gearwright: gear: Body1 was not made by
  Gearwright` (`plugin.run` of Mate on a body the plugin did not make). The app's own strings, not
  seen in the app: the Model tab's group for a ribbon slot is named for the plugin, menu items
  include its name, "{plugin} installed", "This replaces the installed {plugin}." (a dry run over
  an installed Gears 0.3.0 gives `"replaces": "Gears 0.3.0"`), and the plugin's failure
  `{plugin}: {reason}`.
- **The ribbon group's `label`** (Gearwright): the button of the five entries in the Model tab's
  Plugins group (reference/plugins.md, "Grouping ribbon buttons").
- **The id** (`id`, gears), never shown as the name: the entry ids `gears.create`, `gears.edit`,
  `gears.mate`, `gears.list`, `gears.manual` (scripts, `plugin.tools`, `plugin check`), the folder
  the plugin is installed to (`plugins/gears/`), and where a design keeps the plugin's data
  (`plugins/gears/data.json` and `meta.json` in the `.sc` container). The entries themselves are
  listed by their names, `create`, `mate` and so on.
- **The name a design records.** `meta.json` holds `{"plugin": "gears", "name": ..., "plugin_version": ...}`
  and `storage.get` gives that `name` ("the plugin's name as its data records it"). It is written
  when the plugin saves: `gears/tests/spur-base.sc` (saved by Gears 0.3.0) gives `"name": "Gears"`,
  and after a Create by Gearwright `"name": "Gearwright"`, `plugin_version` 0.4.0. The app's
  string for a design whose plugin is not installed is "Contains {name} data (plugin {version}).
  Install it to edit." (not seen in the app; which name it uses, recorded or installed, not
  checked): a design last saved by Gears may say Gears there. The dialog hook's size fixture
  (`dialog::reply_bytes`) counts the longer name.

Entries verified before 0.4.0 quote messages with the name of their time (`Gears: ...`); from
0.4.0 the same messages start `Gearwright: ...`.

## Install from URL (SolidCraft 0.53)

Verified 2026-12-01 with `solidcraft-cli` 0.53.0, headless, dry runs into a scratch `--plugins-dir`
(writes nothing) on public repositories; the app's dialog not seen.

- `plugin.install` takes `url`: "`owner/repo[@ref]`, or an HTTPS repository or release URL on
  github.com. Exactly one of path and url is required." URL installs require both hashes from a
  reviewed dry run. The app's strings: Preferences › Plugins, **Install from URL**, field
  "Repository on GitHub" (hint "owner/repo[@ref] or https://github.com/owner/repo (or a release
  URL)"), button **Review package**.
- Without a ref it takes the repository's latest release (`api.github.com/repos/<owner>/<repo>/releases/latest`).
  The binary's own refusals: the latest release a prerelease, its tag not a version, an asset
  listed without a sha256 digest.
- The release must hold exactly one plugin `.zip`: a release with two (two languages of one
  plugin; a plugin's zip beside a program's `...-windows-x64.zip`) is refused with "the release
  must contain exactly one plugin .zip". Other assets (`.sha256`, `.wasm`, `.pdf`) are ignored.
  Every single-zip release tried was accepted, its asset named `<id>.zip` or `<id>-<version>.zip`
  (`gears.zip` for the id `gears` among them); no release with a single zip named otherwise was
  found, so whether its name must match the id is not known.
- No manifest field is needed: Gears 0.3.0's manifest has no `updates` and no `min_host_version`,
  and `Starkhammar/solidcraft-gears` (its v0.3.0 release, asset `gears.zip`) installs as id
  `gears`, `"source": "github.com/Starkhammar/solidcraft-gears"`. Installed (not a dry run), the
  installed `plugin.json` gains `"updates": {"github": "Starkhammar/solidcraft-gears"}`: the
  repository is recorded for updates in the plugin's own manifest.
- Updates (reference/plugins.md, "Updates", SolidCraft 0.49 and later; not checked on 0.53): a
  release is offered when its tag is a newer version and it has an asset named `<id>.zip` or
  `<id>-<version>.zip`, here `gears.zip` or `gears-<version>.zip`. The binary has the message "the
  latest release has no {}.zip". A package that itself names another repository in `updates` is
  refused ("the package names a different GitHub repository for updates").
- Installing a local `.zip` over a URL install records no repository unless `repository` is given
  (`plugin.install`'s "Preserve the reviewed GitHub owner/repo when installing an update from a
  local archive"): the dry run of the 0.4.0 package over the installed 0.3.0 gave `"repository": null`.
- **The rule this plugin follows**, as found: a release for Install from URL and for updates is a
  stable release with a version tag (`v0.4.0`), holding exactly one plugin `.zip`, with a sha256
  digest, named `<id>.zip` or `<id>-<version>.zip`: 0.3.0's asset was `gears.zip`; from 0.4.0 the asset
  is `gears-<version>.zip` (`just zip` still writes `gears.zip`; the file is renamed when it is
  uploaded), so that a 0.3.0 installed from its repository is offered 0.4.0. Verified on 0.53.0:
  the latest release, the single zip, and the install by URL of both a `gears.zip` and a
  `gears-0.4.0.zip`. Not verified: the update offer itself (it runs in the app only, documented
  for 0.49), and whether a single zip named otherwise installs by URL.

## Worm gears (0.4.0 feasibility)

Verified 2026-11-30 with `solidcraft-cli` 0.52.0, headless only, by scratch scripts outside the
repository (the worm built as the plugin will build it, the strong wheel from sections computed
by a prototype of `gear-math`'s wheel sections) and throwaway probe plugins. Wall times are
indicative: another job was running on the machine. Two z40 wheels of 3 planes for comparison: at
20° and share 0.5 on a worm of pitch diameter 18, 20 s on a quiet machine; at the turntable's 25°
and share 0.45 on the same worm, 33.5 s, and with the turntable's worm (pitch diameter 20) 34.7 s
here (table below). The loaded machine's share of the difference was not measured.

Conventions of these builds (those the plugin follows): the worm is built in its own component
(`component.create {parent: root, activate: true}`) at its built frame, axis Z from z 0 to the
length; its section is a closed `sketch.line` trapezoid on the XZ plane between ρ = r_f1 − 0.25
m_n and r_a1, centred at k π m_x − lead for start k (one lead below z 0); one `solid.coil` per
start (the first `new`, the others `join`), the core `solid.cylinder` of the root diameter
`join`, two cylinder cuts that trim the ends to 0 .. length, and the bore cut. Then
`component.activate.parent`, `occurrence.ground false`, `occurrence.move {to_matrix}` and
`joint.as_built` revolute about the placed axis. Defaults unless stated (the turntable): axial
module 2, 1 start, pitch diameter 20, pressure angle 25°, thread share 0.45, backlash 0.1, wheel
z40, width 12, 3 planes, worm length 20 modules. "Clear" means `motion.interference {budget_s:
900}` of the worm driven 360°/starts in 18 steps found no collision, or, where it flagged one
with volume 0.0, that `inspect.clearance {min_volume: 0.01}` at each of the 19 samples found no
overlap (the smallest distance is given).

- `solid.coil {sketch, axis: "Z", base: [0, 0, c], pitch, revolutions, clockwise, operation,
  targets?, name, body_name?}`: the sketch's plane is the section plane, and the coil starts at
  the section; `clockwise: false` is a right hand, `true` a left hand (a slab probe at a quarter
  lead on +x finds the thread's overlap centred at y +2.5124 and −2.5124 respectively; at z 0.001
  thread 0 is on +x for both). A closed axial trapezoid on the plane through the axis gives
  exactly the analytic ZA volume (to 1e-4 mm³). 0.5 s for 6 to 20 turns of one start; each
  further start joined costs 2.5 to 3 s. Built valid up to 4 starts, a 63° lead angle (4 starts
  at pitch diameter 4) and 20 turns (125.66 mm, 6.2 s). The turntable worm (core diameter
  15.024814, ends cut, bore cut 5.2): **11220.0538 mm³**, 33 faces, both hands; 9 calls
  (component, sketch, line, finish, coil, core, two ends, bore), about 2.1 s (coil 0.53 s, core
  join 0.85 to 0.89 s, ends 0.26 to 0.33 s each, bore 0.17 to 0.19 s); placing it 4 calls under
  1 ms each.
- Worms of 2, 3 and 4 starts at pitch diameter 20: 11222.0750, 11225.5660 and 11230.6302 mm³ (37,
  41, 45 faces; 5.0, 8.2, 11.1 s); at pitch diameter 12 (6 modules), 1 to 4 starts, all valid
  (core walls round a 5.2 mm bore of 0.93 to 1.32 mm still built); at 40 (20 modules), 1 and 4
  starts valid (2.6 s, 10.8 s).
- **A worm built at its frame and then moved** with `occurrence.move` keeps its volume
  (11220.0538 before and after) and lies along the placed axis (turned 90° about x to (30, 20,
  15): bbox x 18.0099 .. 41.9901, y −20 .. 20, z 3.0099 .. 26.9901); `joint.drive` of its
  revolute joint to 90° turns it about that axis (`moved: true`).
- `solid.loft {sections: [{sketch}], operation: "new", name, body_name}` of 3 or 5 closed
  sections of a wheel's tooth space (root arc, `sketch.spline.fit_tolerance` flank, outer arc,
  flank; fit tolerance 0.0005; the feasibility route: the plugin draws its flanks with
  `sketch.spline.fit_point`, "Flanks through every point" below): 0.1 to 0.4 s.
- `solid.pattern.circular {bodies, axis: "Z", count, angle?, join?}`: with `count: 2, angle` it
  copies the space to the sector's other edge (bodies `X` and `X (2)`); with `count: z, join:
  true` it joins the z sectors into the wheel, 88 to 95 % of the wheel's time.
- `solid.combine {target, tools, operation: "cut", name}`: cuts both spaces from the sector.
- `solid.revolve {sketch, axis: "Z", angle: 360/z}` of the sector's radial profile (r_in .. r_e,
  z 0 .. W, the edge at r_e replaced by the throat arc about (a, W/2) of radius r_f1 + c where it
  lies inside r_e) makes the hollowed sector without `solid.torus`. Drawn in a plane with `x_dir
  (1, 0, 0)`, `y_dir (0, 0, −1)` it turns towards +y (0 .. 360/z, as the sector needs); with
  `y_dir (0, 0, 1)` towards −y; `axis: {origin, dir: [0, 0, −1]}` does not change that. The
  wheel is the torus route's body exactly (z40 62051.8479 mm³, z80 245091.0796 mm³), and it
  builds a z80 wheel (module 2, worm pitch diameter 18, 20°, share 0.5, width 11: 222933.3564 mm³,
  1522 faces, 48.7 s) whose torus cut SMLib refused. A core of one cylinder joined inside
  shorter sectors was slower (50.7 s against 34.7 s).
- **Strong wheel times**, sector route, turntable settings, wheel alone (host time without
  `inspect.measure`; calls with the component, ground and joint):

  | teeth | 3 planes | 5 planes |
  |---|---|---|
  | 24 | 16.1 s, 34 calls | 32.5 s, 46 calls |
  | 40 | 34.7 s | 64.0 s |
  | 60 | 42.4 s | fails at the loft ("Control Net doubles back on itself") |
  | 80 | 61.2 s | 85.9 s |

  The plain wheel z40 (the existing helical builder through `plugin.run create`, module
  1.990074, helix 5.710593°, width 12, bore 5): preview 5.9 s, Run 5.6 s (59658.75 mm³, 243 faces).
- **Modules** (pitch diameter 10 modules): module 1.0 (width 6, 3 planes) builds (22.6 s, 34
  calls) and is clear; 1.25 (width 7.5) builds (22.9 s) and is clear, 0.034 mm apart at the
  closest; module 5 with 3 planes fails at the pattern-join after 54 s ("SMLib's check refuses
  the result: 80 failed tests: Bad CurveCusp, Bad Repeated CPts"); with 5 planes (width 30) it
  builds (58.7 s, 46 calls) and is clear, 0.024 mm at the closest, though `motion.interference`
  refuses it ("body exceeds contact sweep tessellation budget"). The worm's tip land is 0.481
  m_x − 0.05 at 25°/0.45 and 0.843 m_x − 0.05 at 20°/0.5.
- **Wheels under 30 teeth**: z24 (25°, 0.45; 15.8 s), z17 (20°; 16.8 s) and z12 (25°; 8.5 s)
  build and are clear; none of them is undercut at the mid-plane, where `least_wheel_teeth` judges
  it (the rack's bound: z16 at 20° and z11 at 25° are undercut there). Off the mid-plane the z17
  wheel's flank dips by about 2.5e-5 mm at the tip (up to 1.6e-3 mm for other counts and widths
  near the bound), far below anything a printer shows: not counted.
- **A wheel 15 mm wide with 5 planes** (module 2, worm pitch diameter 18, 20°, share 0.5, backlash
  0.1; 0.68 times the worm's tip diameter): valid, about 68 s, clear (0.034 mm at the closest);
  the gap between thread and wheel measured on 0.2 mm slabs of the thread at heights −7, −6.75,
  −3.75, 0, 3.75, 6.75 and 7 mm from the mid-plane is 0.039, 0.037, 0.045, 0.046, 0.045, 0.037
  and 0.039 mm: within 0.047 ± 0.01 across the whole width.
- **Two starts** (pitch diameter 20, z40, 20°, share 0.5, width 11, 5 planes): wheel valid, 62.6
  s, 46 calls; worm 11734.6641 mm³; `motion.interference` flags all 19 samples with volume 0.0
  (depth 0.069), and the exact distance at each sample is 0.031 to 0.041 mm: clear.
- **Builds that fail** (SMLib refuses the result): module 5 with 3 planes (the pattern-join); z60
  with 5 planes (the loft); 2 starts at 25°/0.45 with 3 planes, with or without tops (the space
  cut; with 5 planes it builds in 66 s, and at 20°/0.5 with 3 planes in 40 s); every wheel tried
  for 3 or 4 starts, at 25°/0.45 and 20°/0.5, 3 or 5 planes (the space cut or the
  pattern-join). The space body alone passes SMLib's check; the boolean refuses the result.
- **A failed command ends a plugin run at once** and the plugin never sees the error: a probe
  plugin that logged each step stopped at "calling solid.combine", and `plugin.run` failed with
  "Probe: command solid.combine failed: ... SMLib's check refuses the result ..." (the same for
  an ordinary refusal, `timeline.delete` of a missing feature). The run is rolled back whole: the
  design is as before it (no new timeline entry, nothing to undo, not dirty). So a fallback is a
  rule decided before building, never a retry inside the run.
- `joint.gear {a: worm joint, b: wheel joint, ra: starts, rb: teeth}` (reply `ratio −0.025` for
  1 and 40) drives the wheel from the worm: worm 360° gives the wheel −9.0°, 180° −4.5°; the
  wheel driven alone is held (`moved: false`, `held: [{requested: 20, value: −4.5, why: "angle
  follows w Axis's angle through a motion link (gears)"}]`); the study of the linked pair is
  clear. A wheel turned 0.5° before linking collides at every sample (depth 0.316). A worm
  driven a whole turn before linking is still clear; one driven 90° collides (depth 1.416), the
  phase error of a worm turned without its wheel: the link is made before anything drives it.
  With the worm's joint axis along +Y and the wheel's along +Z, a right-hand pair needs the
  external sign and a left-hand pair `internal: true` (ratio +0.025): with the external sign the
  left-hand pair collides at 16 of the 19 samples (depth 2.32).
- `motion.interference` flags worm pairs with "volume 0.0" and a depth up to 0.07 mm that the
  exact distance (`inspect.clearance {min_volume: 0.01}` at each sample) shows to be 0.024 mm or
  more apart; a pair 0.5° off phase gives a real collision (depth 0.32).
- `x-solidcraft-defaults` (`[{when: {field, eq}, value}]` on a field) reach a scripted
  `plugin.run` only when the entry declares `dialog_hook: true`: then every omitted key arrives
  at its default, conditional ones included (`{type: worm}` gives `pressure_angle` 25 where the
  base default is 20; a key the script sends is kept). Without the hook an omitted key does not
  arrive at all. `plugin check` accepts the annotation.
- **Create Gear's worm** (verified 2026-12-01, solidcraft-cli 0.52.0, Gears' own `create` through
  `plugin.run`): the worm is built in place in its component, as the other types are, with the
  coil's `axis` the frame's z as a vector and its `base` the section's centre in world
  coordinates; nothing is moved after the build. The turntable worm with a 5 mm bore
  (`gears/tests/worm-base.sc`) measures 11220.0538 mm³, 33 faces, box ±11.990074 across and
  0 .. 40 along z, as the hand-built worm above. A thin box (0.01 high, from the axis out past
  the tip on +x, ±12.99 across) probes the thread: at z 0.001 the overlap's centre is at y
  +0.0141 and reaches x 11.9901 (thread 0 centred on +x at z 0); at z = lead / 4 = 1.5708 its
  centre is at y +2.5124 (the thread turns counter-clockwise going up: a right hand). The same
  worm with `hand: left`: −0.0141 and −2.5124. On `axis: X` (frame x = +Y, y = +Z, z = +X) the
  probe across x gives z +0.0141 and +2.5124 at the same heights, and the volume is the same: the
  coil's hand follows the axis vector. Plugin cases (`plugin test`, the whole run): the turntable
  worm 2.5 s, 2 starts at pitch diameter 12 4.6 s, 4 starts 10.1 s; refusals under 0.1 s.

| Question | Result | Limit set (`gear_math::limits`) |
|---|---|---|
| Coil worm built then moved | Follows its occurrence: volume equal, along the placed axis, drives; 13 calls, about 2.1 s | |
| 3 and 4 starts | Worms valid; strong wheels for 3 and 4 starts do not build; 2 starts only at 20°/0.5 or with 5 planes (and less reliably than that: see the build table below) | `WORM_STARTS_MAX` 4; the strong wheel for 1 start only (the build table) |
| Steepest thread | The coil built up to 63.4° | `LEAD_ANGLE_MAX` 45, a guard: the steepest worm the other limits allow is 33.7° (4 starts, 6 modules across) |
| Longest worm | 20 turns, 6.2 s, valid | `WORM_TURNS_MAX` 20 |
| Modules ≤ 1.25, largest module | 1.0 and 1.25 build and are clear; a tip land of 0.8 mm from module 1.25 at 20°/0.5; module 5 builds with 5 planes in 59 s | `WORM_MODULE_MIN` 1.25, `WORM_MODULE_MAX` 5 |
| Wheels under 30 teeth | z24, z17 (20°), z12 (25°) build and are clear, no undercut at the mid-plane (a dip of about 2.5e-5 mm off it for z17) | `WORM_WHEEL_TEETH_FLOOR` 12, `WORM_WHEEL_TEETH_MAX` 80 |
| 15 mm wheel, 5 planes | Valid, clear, gaps 0.037 to 0.046 at every height | `WHEEL_WIDTH_PER_TIP_DIAMETER` 0.7 |
| 2-start study at every step | 0.031 to 0.041 mm apart at all 19 samples | |
| Hollowed tops at 80 teeth | The revolved sector blank: the same body, and it builds where the torus failed | route: revolve; no tooth limit for the tops |
| Failed command caught in a run | Not catchable: the run ends and is rolled back | a rule before building |
| Worm as `a`, linked once | Worm 360° turns the wheel −9.0°; the wheel is held; clear; link before any drive | |
| Conditional defaults in scripts | Only with `dialog_hook: true` | |

The other worm limits: `WORM_DIAMETER_MODULES_MIN` 6 and `MAX` 20 (worms built at both),
`WORM_CORE_WALL_MIN` 2 mm (a strength choice; no build failed down to 0.93 mm),
`THREAD_SHARE_MIN` 0.40 and `MAX` 0.50, `THIN_THREAD_TIP` 0.8 mm (a warning),
`WHEEL_FIVE_PLANES_WIDTH` 12 mm, `WHEEL_PLANE_OVERREACH` 0.3 mm, `WHEEL_OUTER_ADDENDUM` 1.5
normal modules, `STRONG_WHEEL_BACKLASH_MIN` 0.1 mm (every pair built at 0.1 stayed 0.024 mm or
more apart), `SELF_HOLDING_LEAD_ANGLE` 6° (a literature figure, not measured). Not settled: why
the 3- and 4-start strong wheels fail (2 starts: see the build table below);
`WORM_DIAMETER_MODULES_MAX` rests on the worm alone.

### The strong wheel's build table

Verified 2026-12-01 with `solidcraft-cli` 0.52.0, headless, by Gears' own build (`build_strong_wheel`)
through `plugin.run create` of a copy built with the `wheel-check` feature (`just wheel-check`);
scratch scripts outside the repository. Times are the whole `plugin.run` and indicative (another
agent's checks ran on the machine part of the time).

The route as the plugin runs it, in the wheel's frame: the radial profile `<id> Blank Profile`
(`sketch.line` from (r_in, W) down, out along the lower face, up to where the throat begins, the
throat `sketch.arc.center_point`, `sketch.line` back; drawn with `x_dir` towards space 0's centre
and `y_dir` −z), `solid.revolve {sketch, axis: {origin, dir: z}, angle: 360/z, operation: new}`;
per plane a sketch (root arc, right flank, outer arc, left flank), `solid.loft` as a body,
`solid.pattern.circular {bodies, axis: {origin, dir}, count: 2, angle: 360/z}` (the copy is named
`<body> (2)`), `solid.combine {operation: cut, tools: both}`, `solid.pattern.circular {bodies,
axis, count: z, join: true}`, and a core cylinder 6 mm across joined when the bore does not take
the sectors' inner circle (r 2.5) away. With the flanks fitted as the feasibility build drew them
(below) the turntable wheel (bore none) measured 62287.47 mm³, the feasibility build's sector body (62051.85) plus the
2.5 mm core, and 62032.62 mm³ with the 5 mm bore (cut 5.2); with the flanks the plugin draws,
62290.17 mm³ (1623 faces, the same in repeated runs). A probe
of the mid-plane at r2 (64 points across a pitch) finds space 0 centred where the plain wheel of
the preview has it. Host calls of the wheel's teeth: 6 for the blank, 6 a plane, 4 (5 with the
core), whatever the tooth count; the heaviest Edit run of a stored 80-tooth wheel of 5 planes
with keyway, hub, set screw and nut trap is 63 calls (native test). The preview (the plain wheel)
of the turntable wheel: 2.9 s. A preview kept headless (`plugin.run` with `preview: true` keeps
its result in a script, above) stores the wheel's record with `wheel_kind: strong`, as the Run
will build it, while the body in the design is the plain stand-in; a later Run of anything that
rebuilds the wheel builds the strong one. This matters only where a preview run is kept, as headless.

**Flanks through every point.** With the flanks drawn by `sketch.spline.fit_tolerance` (tolerance
0.0005, which picks its own subset of the 61 points in each plane) SolidCraft refused 6 of the
first 23 wheels: the loft ("SmBSplineSurface Control Net doubles back on itself", 5 planes:
module 3 z24, module 5 z60 and z80), the cut ("Bad CurveCusp: extremely small radius of
curvature", module 3 z80, and the 2-start wheel of module 1.25 with 40 teeth) and the join
(module 3 z12). Drawn by `sketch.spline.fit_point` through every point, the same number in every
plane, all six of those built. The sections are 31 points a side, at radii i² / 30² of the way from the root to the outer
radius (`RADII`); a natural cubic through them strays from the calculated side by at most 0.0025
mm on the working flank (0.006 mm for module 5 at 12 teeth and 2 starts, at the base circle,
where the involute meets the root's trochoid). Through 13 points the six built too but the
spline strays 0.02 mm; through 21 points one of them (module 3 z24) failed at the join.

The table (d1 = 10 modules, backlash 0.1, bore none; the default width 0.5 d_a1 to 0.5 mm, and
a second width; 3 planes up to 12 mm wide, 5 above; whole-run seconds, or where SolidCraft
refused):

| | z12 (z17 at 20°) | z24 | z40 | z60 | z80 |
|---|---|---|---|---|---|
| 25°/0.45, 1 start, m1.25 W7.5 | 10 | 40 | 46 | 53 | 58 |
| m2 W12 | 17 | 35 | 62 | 67 | 73 |
| m2 W15.5 (5 planes) | **cut** (z17: 96 to 100, 0.53.0) | 56 | 79 | 87 | 118 |
| m3 W12 | 10 | 18 | 36 | 46 | 64 |
| m3 W18 (5 planes) | 25 | 55 | 60 | 84 | 102 |
| m5 W12 | 14 | 23 | 40 | 39 | 47 |
| m5 W30 (5 planes) | 27 | 62 | 69 | 102 | 120 |
| 20°/0.5, 1 start, m1.25 W7.5 | 13 | 15 | 26 | 31 | 47 |
| m2 W12 | 15 | 21 | 37 | 43 | 61 |
| m2 W15.5 (5 planes) | 26 | 53 | 76 | 88 | 86 |
| m3 W12 | 15 | 23 | 30 | 39 | 61 |
| m3 W18 (5 planes) | 22 | 34 | 52 | 77 | 74 |
| m5 W12 | 17 | 22 | 39 | 40 | 48 |
| m5 W30 (5 planes) | 26 | 41 | 70 | 82 | 97 |
| 25°/0.45, 2 starts, m1.25 W7.5 | 12 | 19 | 38 | 48 | 63 |
| m2 W12 | 16 | 38 | 57 | 73 | 96 |
| m2 W15.5 (5 planes) | **cut** | **join** | 73 | 92 | **join** |
| m3 W12 | 12 | 21 | 37 | 52 | 73 |
| m3 W18 (5 planes) | 28 | 68 | 105 | **join** | 130 |
| m5 W12 | 11 | 24 | 41 | 46 | 63 |
| m5 W30 (5 planes) | 25 | 65 | **join** | 95 | 115 |
| 20°/0.5, 2 starts, m1.25 W7.5 | 17 | 21 | **join** | 39 | 58 |
| m2 W12 | 22 | 30 | **join** | 74 | 76 |
| m2 W15.5 (5 planes) | 61 | **join** | 96 | 143 | 187 |
| m3 W12 | 11 | 21 | 33 | 39 | 63 |
| m3 W18 (5 planes) | 35 | **join** | 90 | 131 | 142 |
| m5 W12 | 15 | 20 | 38 | 49 | 48 |
| m5 W30 (5 planes) | 35 | 51 | 83 | 131 | 148 |

Round the turntable wheel (module 2, d1 20, 25°, share 0.45, W 12, z40), one value changed at a
time: z13, 20, 30, 36, 44, 50, 70; share 0.40, 0.42, 0.48, 0.50; 22°, 27°, 30°; d1 12, 16, 30,
40; W 8; left hand. With 1 start all 20 built (16 to 68 s). With 2 starts 16 built and 4 were
refused at the join: z36, share 0.50, d1 30 and W 8.

So with 1 start SolidCraft built 89 of the 90 wheels tried (the one refused: module 2, z12, 5
planes, at the cut; module 2, z17 at 25° with 5 planes, built later on 0.53.0 in 96 s, 15598.8019
mm³, 980 faces, is a corner of `just wheel-check`), and with 2 starts 77 of 90: refusals at 3 planes as well as at 5, at every
module, with nothing in common the plugin could test beforehand (z36 and z44 build, z40 at 20°
does not; share 0.48 builds and 0.50 does not). Every refusal is SMLib's check of a boolean
result (the join, or the cut), never of the space body itself.

**The rule** (`GearSpec::validate`): the strong wheel is made for 1-start worms only
(`STRONG_WHEEL_STARTS_MAX` 1; a worm of 2 to 4 starts gets the plain wheel, which builds and runs
clear with 1, 3 and 4 starts, below), refused on `wheel_kind` otherwise; it is built from 3
planes up to `WHEEL_FIVE_PLANES_WIDTH` (12 mm) wide and from 5 above, and a wheel of 5 planes
needs at least `WHEEL_FIVE_PLANES_TEETH_MIN` 17 teeth (refused on `face_width`, naming the 12 mm
that works). The proven region is the tested grid for 1 start: modules 1.25, 2, 3 and 5, 12 (17
at 20°) to 80 teeth, 25°/0.45 and 20°/0.5, the widths of the table, and the variations round the
turntable wheel. A wheel between or beyond those points has not been built, and SolidCraft may
still refuse it: the run then fails with SolidCraft's message and the design is as it was (a
failed command cannot be caught, above); the plain wheel builds for every worm. A strong wheel
takes from about 10 s to about 2 minutes (the largest, module 5 with 80 teeth and 30 mm wide, 97
to 120 s; the slowest a tooth, module 2 with 17 teeth at 25° and 15.5 mm wide, about 100 s); the
preview's note quotes `strong_wheel_seconds`, `STRONG_WHEEL_SECONDS_BASE` [21, 50] s plus
`STRONG_WHEEL_SECONDS_PER_TOOTH` [0.7, 1] s a tooth with 3 and 5 planes, rounded up to 5 s: 50 s
for the turntable wheel, 130 s for module 5 at 80 teeth, 70 s for module 2 at 17 teeth with 5
planes (a native test holds it to never more than a third under any wheel of the table, nor under
the whole Mate run of the turntable wheel, 55 to 72 s, or the edits measured below). An edit that
moves or turns a strong wheel that is already built takes `STRONG_WHEEL_MOVE_SECONDS` 55 s more
(measured with the turntable pair: a new pitch diameter, the wheel calculated again and moved, 105
to 107 s; a longer worm, the wheel moved along it, 70 to 75 s; a worm of 2 starts, the wheel
rebuilt plain and moved, 70 to 75 s): Edit's hints and the edit's warnings quote
`strong_wheel_edit_seconds`, the build (when the wheel is calculated again) plus that, rounded up
to 5 s, 105 s and 55 s for those edits. An edit of a strong wheel's own teeth or width builds it
after its move, which then adds nothing (the turntable wheel given 50 teeth 63 s, made 15 wide 68
s): that edit quotes `strong_wheel_seconds` alone (60 s and 90 s).

**Pairs on real solids** (the wheel by the plugin at its frame, turned on its joint so that space 0
faces +x, the worm built and placed as the feasibility pairs were, linked worm-first; the exact
distance by `inspect.clearance {min_volume: 0.01}` at each of the 19 samples of one pitch):

- The turntable strong wheel (1 start, 3 planes, flanks through every point): no overlap, 0.025
  to 0.038 mm apart (the feasibility pair with fitted flanks: 0.024 mm or more).
  `motion.interference` refuses this pair ("body exceeds contact sweep tessellation budget").
- A 5-plane strong wheel (the turntable worm with a wheel of 40 teeth 15 mm wide; mesh script
  `worm-drive-strong-5-planes`, solidcraft-cli 0.53.0): no overlap and nothing left unchecked
  at any of the 19 samples, 0.039 to 0.044 mm apart; the whole script (worm, wheel and the 19
  samples) took 246 s, run alone.
- The turntable wheel for a 2-start worm (3 planes; it builds): distance 0 at every sample, and
  `inspect.interference` finds an overlap of 0.0027 mm³ over 2.5 mm² at the worm's root, across
  the width: the teeth touch their worm. (The feasibility pair of 2 starts, 5 planes at 20°/0.5,
  was 0.031 mm apart: between 3 planes the steeper thread's sides stray further than the
  backlash leaves.)
- The plain wheel with 1, 3 and 4 starts (module 2, d1 20, z40, 25°, share 0.45, 12 mm; the
  plugin's plain wheel, a helical gear of helix γ): `motion.interference` clear, and 0.183 to
  0.185, 0.148 to 0.162 and 0.125 to 0.142 mm apart (the play `plain_wheel_play` warns of: a
  share of 0.45). Control: the 3-start pair with the wheel turned 4.5° (half a pitch) collides
  at every sample (depth 2.04 mm). Plain wheels build in 4.3 to 4.7 s.

### Worm drives by Mate Gear

Verified 2026-12-01 with `solidcraft-cli` 0.53.0 (the version now installed; the sections above were
written on 0.52.0), headless, through Gears' own `create` and `mate` (`plugin.run`), by scratch
scripts outside the repository and by the mesh scripts `worm-*` and their controls. Times are
indicative.

- **Placement.** Mate places a worm drive as a crossed helical pair of the two stand-ins
  (`worm_as_helical` of the worm, `plain_wheel` of the wheel, or the picked helical gear itself),
  one code path for the preview and the Run: the contact centre on the picked gear's mid-plane (a
  picked worm's middle), the centre distance (d1 + d2) / 2 at `angle`, the partner turned by
  `external_phase` of the stand-ins and tilted by the shaft angle (−90° for a right hand, +90° for
  a left hand) about the line of centres, its frame then half its width (a worm's length) back
  along its axis. The turntable pair (worm on Z from the origin, angle 0): the wheel's axis +y
  (right hand) or −y (left hand), its joint at (50, ∓6, 20), its centre of mass (50, 0, 20) on
  solids: 62035.3221 mm³, 1624 faces (right) and 1466 faces (left), the worm 11220.0538 mm³.
- **The link's sign.** `joint.gear {a: worm joint, b: wheel joint, ra: starts, rb: teeth}` with the
  external sign (`ratio −0.025` for 1 and 40) is right for both hands with this placement: the
  tilt that reverses with the hand reverses the wheel's axis against the worm's exactly as the hand
  reverses the thread's push on the wheel, so one sign serves (the feasibility pairs, whose wheel
  axis kept one direction for both hands, needed `internal: true` for the left hand). With a picked
  wheel the worm is the new gear and still `a`. Measured: the strong pairs below clear for both
  hands; the left-hand plain pair linked with `internal: true` collides (control, depth 2.08 mm).
- **The turntable strong pair** (worm driven 0 → 360° in 18 steps, `joint.drive` then
  `inspect.clearance {bodies: [worm], against: [wheel], clearance: 1}` at each of the 19 samples,
  about 10 to 13.6 s a sample, 4 min 40 s to 4 min 55 s a script with the strong wheel's build):
  no overlap at any sample, right hand 0.0253 to 0.0373 mm apart, left hand 0.0257 to 0.0373 mm.
  Control: the right-hand pair relinked with `internal: true` overlaps from the first step on (63.63, 173.60, 276.24, 337.26 and 337.38 mm³ at 20° to 100°; 158 s for six samples).
- **Plain wheels** (`motion.interference {budget_s: 600}`, 19 samples): the turntable worm with
  the plain wheel, right and left hand, clear (8 s each); a 2-start worm (pitch diameter 20, 25°,
  share 0.45) with the plain wheel of 40 teeth, worm 0 → 180°, clear (14 s; the 2-start plain
  pair had not been studied before); a worm made for a picked helical gear (z40, normal module
  1.990074, helix 5.710593, 12 wide, no bore: axial module 2, pitch diameter 20, share 0.5) at
  angle 30, right and left hand, clear (8 to 11 s). Control: that pair with the wheel turned 4.5°
  (half a pitch) before the link collides (311.71 mm³, depth 2.11 mm).
- **The mid-plane convention on solids** (`worm-drive.sc`'s placement, the strong wheel and the
  plain one built by the same Mate run but for `wheel_kind`): thin boxes (6 × 0.01 × one axial
  pitch 6.283185) on the wheel's mid-plane (y 0) on the line of centres (x 7 to 13, radii 37 to 43
  from the wheel's axis), centred on the worm's thread at z 6π (a tooth space of the wheel) and
  between threads at z 7π (a tooth): the material each box holds has its centroid at z 18.88608
  (strong) and 18.88862 (plain), and 21.90218 and 21.89671: the two wheels' spaces and teeth stand
  at the same place to 0.006 mm (the centroids lie off 6π and 7π because the boxes are straight and
  the teeth lie on arcs). Their volumes differ (0.186589 against 0.173491 mm³, and 0.182209 against
  0.169165): the strong wheel's teeth are calculated from a thread of share 0.45 and fill more of
  the pitch than the plain wheel's standard teeth, as they should.
- **Timing of a Mate run** (whole `plugin.run`, from the scripts' totals): the turntable strong
  wheel and its link a minute to a minute and a quarter; a plain wheel about 5 s; a worm for a
  picked helical gear about 5 s. The heaviest
  worm-drive Mate run (a strong wheel of 80 teeth, 16 mm wide, 5 planes, with keyway, hub, set
  screw and nut trap, for a worm 60 mm long) makes 64 host calls (native test).
- **A worm for a gear another gear turns** (solidcraft-cli 0.53.0): a helical gear that is Mate's
  partner of another (its joint already follows a link) given a worm: the worm was built, then
  `joint.gear {a: worm joint, b: wheel joint}` failed ("g2 Axis already follows a motion link:
  couple it the other way round (as a)") and the whole run with it. The worm must be `a`, so Mate
  refuses such a pick before building (`mate-worm-on-a-driven-gear-refused`), and the fake host
  refuses a second link to a joint as SolidCraft does. So every SolidCraft link of a worm pair
  starts at the worm, whose joint follows no link: no worm pair lies below another gear in a train.
- **Not verified:** how the app's dialog shows the Wheel field's hint and whether the hook's
  default of `plain` (for a worm of more than 1 start) is shown in the open dialog; a script that
  leaves `wheel_kind` out gets it (the hook's default fills a left-out key, above).

### Worm pairs in Edit Gear (the follow)

Verified 2026-12-01 with `solidcraft-cli` 0.53.0, headless, through Gears' `create` with
`gear_id` on `worm-drive.sc` (the turntable worm g1 and its strong wheel g2 of 40 teeth, 12 wide,
axis +y through (50, −6, 20)) and by the mesh scripts `edit-worm-*` and `edit-follow-worm-*`.
Times are whole `solidcraft-cli run` times, indicative.

- **The same commands as for parallel axes.** A worm pair's partner is moved by `joint.edit` of
  side `a` (the frame's origin moved, its `x` kept, `angle` + the turn), as in "Moving a built
  gear": it works the same for a tilted wheel (axis +y) and for a worm, and the link is made again
  with `joint.gear {a: worm joint, b: wheel joint, ra: starts, rb: teeth, link: <index>}`, the worm
  still `a`.
- **Where the moved gear goes.** The child of the stored link moves along the common perpendicular
  of the two axes (not along its own axis) so that its mid-plane centre (a worm's middle) lies the
  centre distance from the parent's, and is turned by `external_phase` of the two helical stand-ins
  in the parent's reference, exactly as Mate places a new partner. The native tests compare every
  edited pair with the pair Mate makes directly from the new values: the same origin and axis, and
  the same tooth position within a pitch.
- **Measured edits** (each from `worm-drive.sc`): the wheel's teeth 40 → 50: g2 to (60, −6, 20), the
  strong wheel of 50 teeth 96485.1813 mm³ (1638 faces), about 60 s. The worm's pitch diameter 20 →
  24: g2 to (52, −6, 20), rebuilt with helix atan(2 / 24) = 4.763642°, 61782.5424 mm³ (913 faces),
  the worm 16576.8261 mm³, about 105 s. The worm's starts 1 → 2: the strong wheel rebuilt plain
  (59618.3130 mm³), the centre distance 50 kept, ratio 20, about 75 s. The wheel 12 → 15 wide: g2 to
  (50, −7.5, 20) (its mid-plane kept through the worm's middle), 5 planes, 78513.0053 mm³ (755
  faces), about 65 s. The worm 40 → 60 long: g2 to (50, −6, 30), the wheel unchanged, about 70 s.
  The wheel made plain: 59658.7524 mm³, nothing moved, about 6 s.
- **Moving a strong wheel is slow.** Edits that only move or turn the strong wheel (the worm made
  longer; the starts changed, the wheel then rebuilt plain) took 70 to 75 s, where the same plain
  rebuild without a move (the kind changed) took 6 s: the time is in SolidCraft's handling of the
  `joint.edit` of a strong wheel's joint (inferred from these timings, not looked into further).
- **On real solids** (mesh scripts, solidcraft-cli 0.53.0): `edit-follow-worm-train` (the turntable
  worm with the plain wheel, a spur on the wheel's shaft meshing with a spur g4; the worm driven to
  50°; g3 given 24 teeth, which moves g4, then the wheel given 50 teeth, which moves g2, g3 and g4 10
  mm out): `motion.interference` of the worm 50 → 410° clear at 19 samples (24 s for the script);
  its control, the worm turned half a turn before its link is made again, collides (depth 2.07 mm).
  `edit-worm-longer` (the plain pair, the worm driven to 50° then made 60 long, the wheel moved 10
  along the worm's axis): clear at 19 samples. `edit-worm-diameter` (the strong pair, the worm's
  pitch diameter 24, the wheel recalculated and moved 2): `inspect.clearance` at 10 samples of the
  worm 0 → 360°, no overlap, 0.0346 to 0.0400 mm apart. `edit-worm-wheel-teeth` (the strong pair, the wheel given 50 teeth and
  moved 10): 10 samples, no overlap, 0.0256 to 0.0332 mm apart; 237 s for the script.
