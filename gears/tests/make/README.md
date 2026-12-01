# Test designs

The `.sc` designs in `gears/tests/` that plugin cases start from (`"design"`) are made by the run
scripts here. Remake them all after a change to the stored gears data, from the repository root:

```
just test-designs
```

The recipe builds the plugin, gets the run approval from `plugin.inspect`, fills it and the
absolute path of `gears/` into the scripts (`@APPROVAL@`, `@GEARS@`) and runs each with
`solidcraft-cli run ... --save`. It needs `jq`.

| Design | Made by | From |
|---|---|---|
| `one-spur.sc` | `one-spur.json`: `create` with the dialog defaults (g1, `Spur m2 z20`) | an empty design |
| `deleted-spur.sc` | `deleted-spur.json`: a native delete of the body `g1 Gear` | `one-spur.sc` |
| `renamed-body-spur.sc` | `renamed-body-spur.json`: `body.rename` of `g1 Gear` to `Drive gear` | `one-spur.sc` |
| `same-named-spur.sc` | `same-named-spur.json`: `component.create` of an empty user component also named `Spur m2 z20` (not activated) | `one-spur.sc` |
| `turned-d-spur.sc` | `turned-d-spur.json`: a spur with an 8 mm D bore (flat 1.5), backlash 0, no fillet, its joint driven to 30 degrees | an empty design |
| `turned-double-helical.sc` | `turned-double-helical.json`: a 9-tooth double helical gear (groove 3) with an 8 mm D bore (flat 1.5), backlash 0, no fillet, its joint driven to 30 degrees | an empty design |
| `spur-base.sc` | `spur-base.json`: `create` of a default spur with `bore_type: "none"`, `root_fillet: false` (g1, `Spur m2 z20`) | an empty design |
| `helical-base.sc` | `helical-base.json`: the same as a helical gear (right hand, 20 degrees) | an empty design |
| `herringbone-base.sc` | `herringbone-base.json`: the same as a herringbone gear (kept: one body) | an empty design |
| `double-helical-base.sc` | `double-helical-base.json`: the same as a double helical gear (groove 3) | an empty design |
| `spur-pair.sc` | `spur-pair.json`: `mate` of g1 with a 40-tooth partner (g2, `Spur m2 z40 (g2)`, at 60 mm), `bore_type: "none"`, `root_fillet: false` | `spur-base.sc` |
| `owner-train-crowded.sc` | `owner-train-crowded.json`: `component.create` of 100 empty components `Part 1` ... `Part 100` (not activated): a design with many components that are not gears | `owner-train.sc` |
| `pair-stacked.sc` | `pair-stacked.json`: `mate` of g2 `on the same shaft` with a spur m2 z15 (g3, above g2 with no gap, locked by `g3 Shaft`), `bore_type: "none"`, `root_fillet: false`: the last meshed gear of a train carrying a stacked gear | `spur-pair.sc` |
| `spur-pair-lost-link.sc` | `spur-pair-lost-link.json`: `joint.delete {"link": 0}`, the gear link between `g1 Axis` and `g2 Axis` (the gears data still holds the link) | `spur-pair.sc` |
| `shaft-pair.sc` | `shaft-pair.json`: `mate` of g1 `on the same shaft` with a spur m1.5 z30 (g2, `Spur m1.5 z30 (g2)`, above g1 with no gap: z 10..20, locked by the rigid joint `g2 Shaft`), `bore_type: "none"`, `root_fillet: false` | `spur-base.sc` |
| `crossed-pair.sc` | `crossed-pair.json`: `mate` of g1 on a crossed axis with a right-hand 25 degree z15 partner (g2, `Helical m2 z15 β25 (g2)`, shaft angle 45, centre distance 37.834224; its saved `axis` is the picked gear's, Z here; the tilt is its placement's transform, shown by `list` as `axis_now`), `bore_type: "none"`, `root_fillet: false` | `helical-base.sc` |
| `shaft-below-train.sc` | `shaft-below-train.json`: `mate` of g1 `on the same shaft` below it with no gap (g2, spur m1.5 z18, z −10..0, locked to g1), then `mate` of g2 with a 40-tooth partner (g3, `Spur m1.5 z40 (g3)`, 43.5 from the axis, z −10..0); `bore_type: "none"`, `root_fillet: false` | `spur-base.sc` |
| `spur-z24.sc` | `spur-z24.json`: `create` with `gear_id: "g1"`, `teeth: 24` (a rebuild that renames g1's component to `Spur m2 z24`, placement `Spur m2 z24:1`) | `spur-base.sc` |
| `helical-z12-none.sc` | `helical-z12-none.json`: `create` of a right-hand 20 degree helical gear with 12 teeth and profile shift `none` (undercut), `bore_type: "none"`, `root_fillet: false` | an empty design |
| `spur-300-base.sc` | `spur-300-base.json`: `create` of a spur, module 1, 300 teeth, `bore_type: "none"`, root fillet on (the default) (g1, `Spur m1 z300`) | an empty design |
| `x-turned-d-spur.sc` | `x-turned-d-spur.json`: `turned-d-spur`'s gear (8 mm D bore, flat 1.5, backlash 0, no fillet) on `axis: "X"` at `pos_x: 50`, its joint driven to 30 degrees | an empty design |
| `train-deleted-shaft-gear.sc` | `train-deleted-shaft-gear.json`: a native delete of the body `g2 Gear` (g2's component, its lock `g2 Shaft` and SolidCraft's gear link `g1 Axis`–`g3 Axis` stay; the gears data still holds g2 until a plugin run drops it) | `shaft-below-train.sc` |
| `ring-base.sc` | `ring-base.json`: `create` of a straight ring gear, module 2, 60 teeth, rim 5 (g1, `Ring m2 z60`, at the origin; no centre features: a ring has none) | an empty design |
| `rack-base.sc` | `rack-base.json`: `create` of a straight rack, module 2, 10 teeth, height 12 (g1, `Rack m2 z10`, along +x from the origin, teeth towards +y, on the slider `g1 Slide` along +x) | an empty design |
| `rack-moved.sc` | `rack-moved.json`: `joint.drive` of `g1 Slide` to 7 (the rack's placement then has the translation (7, 0, 0): a positive slider value moves it +x) | `rack-base.sc` |
| `rack-x-slid.sc` | `rack-x-slid.json`: `create` of a straight rack, module 2, 10 teeth, height 12, on `axis: "X"` at `pos_x: 5` (length along +Y), then `joint.drive` of `g1 Slide` to 7 (the rack moves +Y) | an empty design |
| `ring-pair.sc` | `ring-pair.json`: `mate` of g1 with a straight ring gear of 60 teeth, rim 5 (g2, `Ring m2 z60 (g2)`, at 40 mm on +x, phase 0, linked by an internal gear coupling; link kind `internal`) | `spur-base.sc` |
| `owner-train.sc` | `owner-train.json`: the owner's train of 2026-11-30, dialog defaults: `create` (g1, spur m2 z20 at the origin), `mate` of g1 with 20 teeth (g2, at 40 mm on +x, phase 9 degrees), `mate` of g2 with 38 teeth (g3, at 98 mm) | an empty design |
| `ring-400-base.sc` | `ring-400-base.json`: `create` of a straight ring gear, module 1, 400 teeth, rim 5 (g1, `Ring m1 z400`, outside diameter 412.5) | an empty design |
| `ring-400-pa25-base.sc` | `ring-400-pa25-base.json`: the same at pressure angle 25 | an empty design |
| `ring-400-pa25-pinion-395.sc` | `ring-400-pa25-pinion-395.json`: `mate` of g1 with a 395-tooth spur pinion (`type: "same"`, no bore, root fillet; g2, `Spur m1 z395 (g2)`, at 2.5 on +x, link kind `internal`): the heaviest accepted ring pair, for the fuel of an edit of its pinion | `ring-400-pa25-base.sc` |
| `x-turned-spur.sc` | `x-turned-spur.json`: `create` of a spur m2 z20 on `axis: "X"` at `pos_x: 50`, `pos_y: 10`, `bore_type: "none"`, `root_fillet: false` (backlash 0.1: a ring may be mated on it), its joint driven to 7 degrees | an empty design |
| `spur-386-pa25-base.sc` | `spur-386-pa25-base.json`: `create` of a spur gear, module 1, 386 teeth, pressure angle 25, no bore (g1, `Spur m1 z386`) | an empty design |
| `helical-398-short-base.sc` | `helical-398-short-base.json`: `create` of a helical gear, module 1, 398 teeth, pressure angle 25, helix 20 right, addendum 0.5, dedendum 0.75, no bore (g1, `Helical m1 z398`) | an empty design |
| `spur-400-base.sc` | `spur-400-base.json`: `create` of a spur gear, module 1, 400 teeth, no bore (g1, `Spur m1 z400`) | an empty design |
| `spur-400-backlash-0-base.sc` | `spur-400-backlash-0-base.json`: the same with backlash 0 (a rack mated to it takes backlash 0: the costliest rack check) | an empty design |
| `spur-m03-400-tall-backlash-0-base.sc` | `spur-m03-400-tall-backlash-0-base.json`: `create` of a spur gear, module 0.3, 400 teeth, pressure angle 14.5, addendum 1.5, dedendum 2, no shift, backlash 0, no bore (g1, `Spur m0.3 z400`): the costliest rack check found | an empty design |
| `spur-m03-400-pa30-backlash-0-base.sc` | `spur-m03-400-pa30-backlash-0-base.json`: `create` of a spur gear, module 0.3, 400 teeth, pressure angle 30, no shift, backlash 0, no bore (g1, `Spur m0.3 z400`): an external pair of two of them is too long to check | an empty design |
| `spur-m04-400-pa25-tall-backlash-0-base.sc` | `spur-m04-400-pa25-tall-backlash-0-base.json`: `create` of a spur gear, module 0.4, 400 teeth, pressure angle 25, addendum 1.5, dedendum 1.6, shift 0.5, backlash 0, no bore (g1, `Spur m0.4 z400`): an external pair with it is refused for cost, the calibration of the external work limit | an empty design |
| `helical-m03-400-hx45-tall-backlash-0-base.sc` | `helical-m03-400-hx45-tall-backlash-0-base.json`: `create` of a helical gear, module 0.3, 400 teeth, pressure angle 20, helix 45 right, addendum 1.5, dedendum 2, no shift, backlash 0, no bore (g1): the heaviest accepted external pair | an empty design |
| `helical-m03-400-pa25-tall-backlash-0-base.sc` | `helical-m03-400-pa25-tall-backlash-0-base.json`: `create` of a helical gear, module 0.3, 400 teeth, pressure angle 25, helix 20 right, addendum 1.5, dedendum 1.6, shift -0.6, backlash 0, no bore (g1): the costliest rack check | an empty design |
| `spur-m03-400-pa25-tall-backlash-0-base.sc` | `spur-m03-400-pa25-tall-backlash-0-base.json`: `create` of a spur gear, module 0.3, 400 teeth, pressure angle 25, addendum 1.5, dedendum 1.6, shift -0.6, backlash 0, no bore (g1, `Spur m0.3 z400`): the costliest rack check found (the gear is valid only without backlash) | an empty design |
| `spur-m05-400-three-heavy.sc` | `spur-m05-400-three-heavy.json`: `create` of a spur gear, module 0.5, 400 teeth, pressure angle 25, addendum 1.5, dedendum 1.6, shift -0.6, backlash 0, no bore (g1), then three `mate`s of a 300-tooth partner (`type: "same"`, no bore) at angles 0, 120 and 240 (g2, g3, g4, each linked to g1 by a gear link): each pair needs 103.9 million of the external check's 104 million, so an edit of g1 that re-checks all three exhausts the run's work budget | an empty design |
| `spur-m03-z30-tight-base.sc` | `spur-m03-z30-tight-base.json`: `create` of a spur gear, module 0.3, 30 teeth, pressure angle 30, addendum 1, dedendum 1.84, no shift, backlash 0, no bore, no fillet (g1): a partner of it that asks for a fillet has it left out | an empty design |
| `rack-pair.sc` | `rack-pair.json`: `mate` of g1 with a straight rack of 10 teeth, height 12 (g2, `Rack m2 z10 (g2)`, its frame at (20, −31.415927, 0) turned +90 degrees about Z: along +y beside g1, teeth towards it, on the slider `g2 Slide` along +y, linked to `g1 Axis` by a rack and pinion coupling of radius 20; link kind `rack`) | `spur-base.sc` |
| `worm-base.sc` | `worm-base.json`: `create` of the turntable worm with a round 5 mm bore (g1, `Worm m2 1 start`: module 2, 1 start, pitch diameter 20, 40 mm long along +z from the origin, pressure angle 25, thread share 0.45, right hand; thread 0 centred on +x at z 0) | an empty design |
| `worm-drive.sc` | `worm-drive.json`: `mate` of g1 with relation Worm drive, the strong wheel of 40 teeth (g2, `Worm wheel m2 z40 (g2)`, 12 wide, its axis +y through (50, -6, 20), its mid-plane through the worm's middle; linked worm first by `joint.gear {a: g1 Axis, b: g2 Axis, ra: 1, rb: 40}`, link kind `worm`); about a minute | `worm-base.sc` |
| `helical-for-worm-base.sc` | `helical-for-worm-base.json`: `create` of a right-hand helical gear of 40 teeth, normal module 1.990074, helix 5.710593 degrees, 12 wide, no bore (g1): the turntable wheel's plain stand-in, a wheel that a worm of axial module 2 and pitch diameter 20 can be mated to | an empty design |
| `worm-backlash-0-base.sc` | `worm-backlash-0-base.json`: `create` of the turntable worm with backlash 0 and a round 5 mm bore (g1): too little backlash for a strong wheel | an empty design |
| `worm-wheel-train.sc` | `worm-wheel-train.json`: `mate` of g1 with relation Worm drive (its worm g2: axial module 2 worked out from g1's normal module and helix, pitch diameter 20, share 0.5, 40 long, 1 start), then `mate` of g1 meshing with g3 of 20 teeth at angle 180: a wheel that also meshes with another gear | `helical-for-worm-base.sc` |
| `rack-20-with-pinion.sc` | `rack-20-with-pinion.json`: `create` of a straight rack, module 2, 20 teeth, height 12 (g1), then `mate` of a spur z20 at `rack_offset` −40, `bore_type: "none"`, `root_fillet: false` (g2, on `g2 Axis`, linked from `g1 Slide`) | an empty design |

## Stage 1 fixtures (not remade)

Two designs are saved by Gears 0.1.0, so their gear records have neither `occurrence_id` nor
`lock`: they test the paths every 0.1.0 design takes on its first 0.2.0 run (a gear found by its
component name, or among same-named components by one of its features; the placement id saved at
the first rebuild; a same-shaft lock made to a placement named rather than numbered). They are
fixtures of an old format: `just test-designs` does not remake them, and they must never be
regenerated with a newer plugin.

| Design | How it was made |
|---|---|
| `stage1-spur.sc` | `git show c0cff9b:gears/tests/one-spur.sc`, byte for byte (the stage 1 `one-spur.sc`: `create` with the dialog defaults, g1 `Spur m2 z20`) |
| `stage1-same-named.sc` | `same-named-spur.json` (an empty user component `Spur m2 z20`, id 8, placement `Spur m2 z20:2`) run once on `stage1-spur.sc` with `solidcraft-cli run gears/tests/make/same-named-spur.json --in gears/tests/stage1-spur.sc --quiet --save gears/tests/stage1-same-named.sc`; the script runs no plugin, so the gears data is untouched |

Verified by reading the stored plugin data: `unzip -p gears/tests/<design>.sc plugins/gears/data.json
| jq '.gears[] | has("occurrence_id"), has("lock")'` gives `false`, `false` for both, the two
`data.json` files are identical (SHA-1 `99b824ed95a45816ee844e21811a1554d817c71c`), and
`plugins/gears/meta.json` names `plugin_version` 0.1.0. `just stage1-check` (run by `just test`)
rebuilds g1 of `stage1-spur.sc` and checks that the saved record then has `occurrence_id` 2.
