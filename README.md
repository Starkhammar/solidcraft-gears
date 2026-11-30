# Gears for SolidCraft

A SolidCraft plugin that makes **spur, helical, herringbone and double helical gears, ring gears and racks** for 3D printing. You choose the module, tooth count and width, add a bore, hub, set screw or spokes, and the plugin builds the gear as its own component with a joint, so you can drive it and see it move: a wheel or a ring gear turns on a revolute joint on its axis, a rack slides on a slider joint along its length.

**Mate Gear** then builds a partner for a gear you pick: one that meshes with it on a parallel axis, a ring gear around it or a pinion inside a ring, a rack beside it or a pinion on a rack, a helical one that meshes on a crossed axis, or a gear stacked on the same shaft. The partner is placed in mesh, its teeth turned to fit between the picked gear's, and linked to it, so driving one gear turns the whole train at the right ratio. Settings and links are saved with the design, so you can change a gear later without breaking its mesh.

Version 0.3.0. Tested on SolidCraft 0.52.0 (app and `solidcraft-cli`); the verified command behaviour in `docs/reference/commands.md` was first recorded on 0.51.2 and the whole suite and `just mesh-check` were run again on 0.52.0.

**Limits of this version.** Bevel gears and worm gears are not in this version.

## Install

1. Get `gears.zip` (see "Build" at the end to make it).
2. In SolidCraft open **Preferences > Plugins** and choose **Install plugin...**, then pick `gears.zip`.
3. Read the confirmation screen and click **Install**. No restart is needed.

The **Gears** button then appears in the **Model** ribbon tab, in the Plugins group. Its menu holds the five entries, in this order, labelled with their entry names: `create`, `mate`, `edit`, `list` and `manual` (a plugin entry cannot carry a display title, so SolidCraft shows the name from the manifest). This README calls them Create Gear, Mate Gear, Edit Gear, List and the Manual. All five are also in the Plugins menu.

## Calling Gears from a script

Read this before you call Gears from a script or an agent (`plugin.run`).

**SolidCraft silently drops a parameter whose controlling option is not sent, and the plugin then uses that parameter's default.** Each dialog shows some fields only when another field has a certain value, such as `hub_diameter` only when `hub` is on. SolidCraft applies the same rule to a script's parameters before the plugin runs. A field whose controller is missing counts as hidden, and its key is removed. The plugin never sees the value, so it cannot warn you.

**The rule: always send the controlling option with the fields it controls,** even when that option is the default.

Two examples of the trap, both checked on SolidCraft 0.51.2 (the rule is unchanged in 0.52.0):

- `mate {"gear_id": "g1", "ratio": 2}` on a 20-tooth gear builds a **20-tooth** partner at 40 mm. `ratio` counts only when `size_by` is `"ratio"`, so it was dropped, and the partner took the default `teeth: 20`. Send `{"gear_id": "g1", "relation": "meshes", "size_by": "ratio", "ratio": 2}` instead, which builds the 40-tooth partner at 60 mm.
- `create {"hub_diameter": 16}` builds a gear **with no hub**. Send `{"hub": true, "hub_diameter": 16}`.

The tables below are generated from the manifest (`gears/plugin.json`). "Safe alone" marks a field that counts even when its controllers are left out, because it is shown while they are at their defaults. Every field without a controller is safe alone too: create's `type`, `module`, `teeth`, `pressure_angle`, `face_width`, `addendum`, `dedendum`, `backlash`, `pos_x`, `pos_y`, `pos_z` and `axis`, and mate's `gear`, `relation` and `type`. `gear_id` is never dropped. For a ring gear or a rack always send `type` (and `form`): its own fields count only when `type` says `ring` or `rack`, and the wheel's centre, shift, oversize, chamfer and fillet fields are dropped for it.

**Create Gear**

| Controlling field | Fields it governs | They count when | Safe alone |
|---|---|---|---|
| `type` | `helix_angle`, `hand` | `type` is `helical`, `herringbone` or `double_helical`, or `type` is `ring` or `rack` and `form` is `helical` or `herringbone` | no |
| | `groove_width` | `type` is `double_helical` | no |
| | `form` | `type` is `ring` or `rack` | no |
| | `ring_rim` | `type` is `ring` | no |
| | `rack_height` | `type` is `rack` | no |
| | `profile_shift_mode`, `bore_type`, `hub`, `body_style`, `bore_oversize`, `root_fillet` | `type` is not `ring` or `rack` | yes |
| | `tooth_chamfer` | `type` is not `helical`, `herringbone`, `double_helical`, `ring` or `rack` | yes |
| `form` (needs `type`) | `helix_angle`, `hand` | see `type` | no |
| `profile_shift_mode` | `profile_shift` | `profile_shift_mode` is `manual` | no |
| `bore_type` | `bore_diameter` | `bore_type` is not `none` (and `type` is not `ring` or `rack`) | yes |
| | `d_flat_depth` | `bore_type` is `d` | no |
| | `keyway` | `bore_type` is not `none`, `d` or `hex` (and `type` is not `ring` or `rack`) | yes |
| `keyway` | `keyway_width`, `keyway_depth` | `keyway` is `true` | no |
| `hub` | `hub_diameter`, `hub_height`, `set_screw` | `hub` is `true` | no |
| `set_screw` (needs `hub`) | `nut_trap` | `set_screw` is `M3` or `M4` | no |
| `body_style` | `body_count`, `rim_thickness`, `web_thickness` | `body_style` is `spokes` or `holes` | no |

**Mate Gear**

| Controlling field | Fields it governs | They count when | Safe alone |
|---|---|---|---|
| `relation` | `size_by`, `angle`, `own_face_width` | `relation` is not `same_shaft` | yes |
| | `teeth` | `relation` is `same_shaft`, or `size_by` is not `ratio` | yes |
| | `side`, `gap`, `module`, `pressure_angle`, `profile_shift_mode`, `addendum`, `dedendum`, `backlash` | `relation` is `same_shaft` | no |
| | `helix_angle`, `hand` | `relation` is `crossed`, or `relation` is `same_shaft` and `type` is `helical`, `herringbone` or `double_helical` | no |
| | `face_width` | `relation` is `same_shaft`, or `own_face_width` is `true` | no |
| | `groove_width` | `relation` is `same_shaft` and `type` is `double_helical` | no |
| | `rack_offset` | `relation` is not `crossed` or `same_shaft`, and `type` is not `ring` or `rack` | yes |
| `size_by` | `ratio` | `size_by` is `ratio` | no |
| `type` | `helix_angle`, `hand` | `relation` is `same_shaft` and `type` is `helical`, `herringbone` or `double_helical` (or `relation` is `crossed`) | no |
| | `groove_width` | `relation` is `same_shaft` and `type` is `double_helical` | no |
| | `ring_rim` | `type` is `ring` | no |
| | `rack_height` | `type` is `rack` | no |
| | `bore_type`, `hub`, `body_style`, `bore_oversize`, `root_fillet` | `type` is not `ring` or `rack` | yes |
| | `rack_offset` | see `relation` | yes |
| | `tooth_chamfer` | `type` is `spur` | no |
| `own_face_width` | `face_width` | see `relation` | no |
| `profile_shift_mode` (needs `relation`) | `profile_shift` | `profile_shift_mode` is `manual` | no |
| `bore_type` | `bore_diameter` | `bore_type` is `round`, `d` or `hex` | no |
| | `d_flat_depth` | `bore_type` is `d` | no |
| | `keyway` | `bore_type` is `round` | no |
| `keyway` | `keyway_width`, `keyway_depth` | `keyway` is `true` | no |
| `hub` | `hub_diameter`, `hub_height`, `set_screw` | `hub` is `true` | no |
| `set_screw` (needs `hub`) | `nut_trap` | `set_screw` is `M3` or `M4` | no |
| `body_style` | `body_count`, `rim_thickness`, `web_thickness` | `body_style` is `spokes` or `holes` | no |

Mate's `bore_type` defaults to `same` (the picked gear's bore), which shows none of the bore fields. To give a partner a bore of its own, send `bore_type` with them.

Other notes for scripts:

- Values are exact. Choices are lower case words except the screw sizes and axes: `"type": "helical"`, `"set_screw": "M3"` (not `m3`), `"axis": "Z"`.
- A pick (`gear: [{"type": "body", "name": "g1 Gear"}]`) and `gear_id: "g1"` both name a gear for Mate Gear. Send one of them, not both.
- `edit` from a script needs `gear_id`. Its reply gives the gear's saved settings; to change the gear, run `create` with `gear_id` and the new values.

## The commands

### Create Gear

Opens a dialog. Fill it in and run it. The gear appears in a new component named like `Spur m2 z20`. From the second gear on, the name ends in the gear's id (`Spur m2 z20 (g2)`), as does the name of any gear whose name another component already has. The dialog shows the preview while you work. A herringbone preview is shown as two halves and a double helical preview as two rows (two bodies). The final run joins them into one body.

From a script, call `plugin.run` with entry `create` and the keys from the "Parameters" table below (and read "Calling Gears from a script").

- Passing `gear_id` (for example `"g1"`) rebuilds that gear instead of making a new one. A rebuild keeps the gear's position and axis and ignores `pos_x`, `pos_y`, `pos_z` and `axis`. When they differ from where the gear stands, the reply warns (`placement_ignored`). A gear cannot be moved by editing it.
- A rebuild that changes the type, module, tooth count or helix angle renames the gear's component to match, for example from `Spur m2 z20` to `Spur m2 z30`.
- A rebuild of a gear that is linked to others must keep its meshes whole: see "Editing linked gears".

#### Ring gears and racks

Choose **Ring** or **Rack** as the `type`. The dialog then shows the tooth `form` (`straight` or `helical`, and for a ring also `herringbone`; the helix angle and hand appear for a helical or herringbone form), the ring's `ring_rim` or the rack's `rack_height`, and the shared tooth fields (module, teeth, pressure angle, face width, addendum, dedendum, backlash, position and axis). The centre fields (bore, keyway, hub, set screw, spokes or holes), the profile shift, the bore oversize, the tooth chamfer and the root fillet disappear: a ring gear or a rack has none of them.

- **A ring gear** (internal teeth) is an annulus: its teeth point inwards from a rim `ring_rim` mm thick outside its tooth roots. It turns on a revolute joint `<id> Axis` like a wheel. Its addendum is the depth of its teeth inside the pitch circle and its dedendum the depth of its spaces outside it, as for the pinion that meshes with it. It has 10 to 400 teeth; the rim is at least one module. Its component is named like `Ring m2 z60`. The reply's `dims` give `tip_diameter` (the inner circle of its tooth tips), `root_diameter` (the outer circle of its roots) and `outside_diameter`.
- **A rack** is a straight bar of teeth. Its length is `teeth` × pitch (π × module, measured along the rack; for a helical rack the transverse pitch), from its origin along its frame's +x: with `axis: "Z"` (the default) it lies along +X, its teeth face +Y and its width runs along +Z, so `axis` names the direction of its width, as it names a wheel's axis (`X`: the length along +Y, the teeth towards +Z; `Y`: the length along +Z, the teeth towards +X). It starts and ends in the middle of a tooth space, so tooth spaces lie at whole pitches from its start. `rack_height` is its whole height from the tooth tips to its back (at least 1 mm more than the teeth are deep). It has 4 to 200 teeth and may be at most 2000 mm long: that rule measures `teeth` × pitch only, so a helical rack, whose teeth lean along its length by its face width × tan(helix angle), can reach a little further. It slides on a slider joint `<id> Slide` along its length: a positive value moves it along +x. Its component is named like `Rack m2 z10`. The reply's `dims` give `pitch`, `length`, `height` and `pitch_line_height` (from the back).
- **Hand.** A ring's hand is the hand of its tooth spaces, which is the hand of the pinion that meshes with it (a right-hand ring takes a right-hand pinion). A rack's `hand` names its own teeth: a left-hand rack's teeth lean towards +x going up its width, and it meshes with a right-hand pinion.
- **Conventions** (checked on built bodies, see `docs/reference/commands.md`): a fresh ring has a tooth space centred on its frame's +x at its lower face, as a wheel has a tooth there; a positive joint value turns a ring counter-clockwise seen from +axis; a rack's tooth spaces are centred at x = 0, p, 2p, ... with its reference line at y = 0, the tips at y = addendum × module.
- **Large rings.** A ring's flanks are built within 0.0015 × module of their exact shape (at least 0.001 mm, at most 0.0075 mm), slightly fuller: with the tighter fit used for wheels SolidCraft's kernel refused large rings. Below four times that backlash `create` warns `ring_fit` (a pinion may bind), so keep a ring's backlash at least that large: 0.012 mm at module 2, 0.03 mm at module 20 (the default 0.1 mm is far above). Should SolidCraft still refuse to build a gear's solid, the run fails with nothing changed and says so in words, with SolidCraft's message, suggesting a slightly different tooth count or a smaller module.

### Mate Gear

Pick a gear made by Gears (or give its `gear_id`), choose how the new gear relates to it, and run. Mate Gear builds the partner in its own component, places it, and links it to the picked gear. Driving the picked gear's joint (`g1 Axis`) then turns the partner too.

Mate Gear always builds a new partner. It cannot link two gears that already exist: to link two existing gears, delete one of them and mate the other with a new partner of the same settings.

There are three relations.

**Meshes with** (`relation: "meshes"`, the default) builds a partner on a parallel axis: a wheel beside the picked wheel, a ring gear around it (`type: "ring"`), a rack beside it (`type: "rack"`), a pinion inside a picked ring or a pinion on a picked rack (see "Rings and racks in Mate Gear").

- You choose: its size (`size_by`: a tooth count `teeth`, or a `ratio`), where it sits around the picked gear (`angle`), optionally a face width of its own, and its centre (bore, keyway, hub, set screw, spokes or holes) and print settings (bore oversize, root fillet, tooth chamfer on spur gears).
- Copied from the picked gear: the type (`type: "same"`; any other choice must be the same type, or the mate is refused), module, pressure angle, addendum, dedendum and backlash, which the two gears share. Also copied: the helix angle with the opposite hand, the face width (unless `own_face_width`), the groove of a double helical gear, and the bore and keyway (while `bore_type` is `same`). A double helical partner always has the picked gear's face width.
- Derived: the partner's profile shift is the Auto value for its tooth count, saved as a fixed number (or none). A later change in the Auto rule can then never move a mesh. The centre distance is the working distance of the pair, with its shifts. The partner's mid-plane lies on the picked gear's mid-plane. Its teeth are turned (the `phase`) to sit centred between the picked gear's, wherever the picked gear has been turned to.

**Rings and racks in Mate Gear.** All on a parallel axis only (crossed axes or the same shaft with a ring or rack are refused on `relation`, or for a picked ring or rack on the pick: a ring has no bore, and a gear stacked on a rack would slide with it).

- **A ring around the picked pinion** (`type: "ring"`, its rim `ring_rim`, 5 mm by default): it copies the pinion's module, pressure angle, heights, backlash, helix angle and hand (the same hand); you choose its tooth count (`teeth`, or `ratio` = ring teeth / pinion teeth) and `angle`, where its centre lies from the pinion's (the pinion sits inside it, off its centre by the centre distance). The centre distance is the working distance of the pair, m × (ring teeth − pinion teeth) / 2 without profile shift. Its mid-plane lies on the pinion's, and its spaces are turned to take the pinion's teeth. It gets no centre features whatever `bore_type` says. The pinion and its ring turn the same way: SolidCraft's gear link is internal.
- **A pinion inside the picked ring** (`type` same, or the ring's family): it copies the ring's tooth values and gets its own Auto shift; `angle` says where its centre lies from the ring's. With `bore_type: "same"` it gets no bore (the ring has none).
- **A rack beside the picked pinion** (`type: "rack"`, its height `rack_height`, 12 mm by default): it copies the pinion's tooth values, with the opposite hand; you choose its tooth count and `angle`, where it lies from the pinion's centre. It is placed with its reference line the pitch line distance from the pinion's centre (the pinion's pitch radius plus its profile shift), along the direction the pinion's pitch point moves for a positive turn, its middle tooth space under the pinion's tooth, and its mid-width on the pinion's mid-plane. The reply gives `rack_shift` (mm) instead of `phase`. The link: a positive pinion turn moves the rack along its +x by the pinion's pitch radius per radian.
- **A pinion on the picked rack**: it stands over the rack's middle plus `rack_offset` (mm along the rack, 0 by default), wherever the rack has been slid to; `angle` must be 0. The offset must keep the pinion's contact on the rack's teeth through one tooth of travel either way, or it is refused on `rack_offset`, naming the offsets that work (a 20-tooth module 2 pinion on a 10-tooth rack: −19.63 to 19.63 mm). `rack_offset` is refused for any other pick.
- **Derived:** the tooth count of a rack cannot come from a ratio (a rack has no turning ratio): `size_by: "ratio"` with a rack, picked or asked for, is refused on `ratio`.
- **Refused before anything is built:** a pinion that would interfere with its ring, naming the smallest ring that takes it (`the pinion and ring would interfere: this pinion needs a ring of at least 29 teeth`; for a picked ring the same number, since a smaller pinion is not always the remedy); for a large pinion of nearly the ring's size, where finding that number would take too long, only `this ring is too small for this pinion: use a ring with more teeth`. A pair whose backlash is below the ring's least (four times its flank fit, see "Ring gears and racks") is refused on the pick, saying to give the picked gear more backlash with Edit Gear. A double helical pinion, a herringbone pinion for a rack, a ring for a picked ring and a rack for a picked rack are refused on `type`. A rack too short for the pinion names the least tooth count. A contact ratio under 1, tips that would reach the other member's root, and a pair too large to check within a plugin run are refused as for wheels.
- **The smallest ring is a geometric limit, not a printing one.** The smallest ring a refusal names, and the smallest the plugin accepts, is the one whose teeth just clear the pinion's on paper: at the position where the pinion's tips come closest to the ring's, it leaves only microns (with the default backlash of 0.1 mm, at module 2: 0.0084 mm for a 20-tooth pinion in a 29-tooth ring, 0.0021 mm for a 12-tooth pinion with Auto shift in a 30-tooth ring), less than a printer is accurate to. For a printed pair use a ring a few teeth larger (each tooth more widens that gap: 0.012 mm in 30 teeth and 0.017 mm in 31 for the 20-tooth pinion, 0.0058 mm in 31 and 0.011 mm in 32 for the 12-tooth one) or more backlash.

**Meshes with, crossed axes** (`relation: "crossed"`) builds a helical partner whose axis is skew to the picked gear's. Both gears must be helical.

- You choose: the partner's own `helix_angle` and `hand`, its size, `angle`, face width, centre and print settings, as above.
- Derived: the shaft angle between the two axes. With the same hand the helix angles add (right 20° and right 25° give 45°); with opposite hands they subtract (right 20° and left 30° give 10°). The centre distance is the sum of the two pitch radii, because both gears are built without profile shift. The partner touches the picked gear at the middle of both gears' face widths. Its axis is tilted about the line between the two centres.

**On the same shaft** (`relation: "same_shaft"`) stacks a gear on the picked gear's axis. The two do not mesh, so this gear's teeth are free.

- You choose: its type, teeth, module, pressure angle, profile shift, addendum, dedendum, backlash, face width, `side` (`above` or `below`) and `gap`, plus centre and print settings. With `type: "same"` it also copies the picked gear's helix angle, hand and groove. With a type of its own, the helix angle, hand and groove come from the fields.
- Placed: `above` starts beyond the picked gear's top face and its hub; `below` ends below the picked gear's bottom face, with its own hub (if any) towards the picked gear. `gap` is the space between them.
- Joined: a rigid joint named `<id> Shaft` locks it to the gear whose axis joint turns the shaft, and it turns on that axis joint. When you stack on a gear that is itself on a shaft, the new gear is locked to the base gear of the shaft (the gear that owns the axis joint), not to the gear you picked. Deleting one gear's lock then strands no other gear.

**Position angle.** `angle` is measured, in degrees, around the picked gear's axis from its reference direction to the partner's centre. The reference is the picked gear's own x direction as it was built, made square to the gear's current axis: +X for a gear on the Z axis (90° is +Y), +Y for a gear on the X axis (90° is +Z), +Z for a gear on the Y axis (90° is +X). For a gear that is tilted (a crossed partner), the built x is its x for the axis it was built on (its saved `axis`), with the part along its real axis (`axis_now`) taken away; if nothing is left of it, its built y is used. It does not change when the gear turns, so turning a gear before mating it does not move where the partner goes.

**Ratio.** `ratio` is partner teeth / picked teeth. It must land within 0.01 tooth of a whole number, so `1.3333` on a 30-tooth gear means 40 teeth. Otherwise it is refused, and the refusal names the two nearest ratios that give whole teeth: on a 20-tooth gear, 1.53 gives 30.6 teeth, and the refusal offers 1.5 (30 teeth) and 1.55 (31 teeth). The partner needs 4 to 400 teeth.

**Compound trains.** A gear on a shaft can be picked like any other. A partner that meshes with it is linked to the shaft's axis joint, so the whole train turns from one joint. For example: g1 (20 teeth), g2 on g1's shaft (18 teeth), g3 meshing g2 (40 teeth). Driving `g1 Axis` to 40° turns g2 with g1 and puts g3 at −18°.

#### Mate Gear fields

Lengths are in mm, angles in degrees. "Applies when" says which field must be set for the field to count (see "Calling Gears from a script").

| Key | Meaning | Default | Limits | Applies when |
|---|---|---|---|---|
| `gear` | The gear to mate with (a body pick), or `gear_id` from a script | | one gear body | always |
| `relation` | `meshes`, `crossed` or `same_shaft` | `meshes` | | always |
| `type` | `same` (the picked gear's), `spur`, `helical`, `herringbone`, `double_helical`, `ring`, `rack` | `same` | meshes: the picked gear's type, or a ring or rack for a picked wheel; crossed: helical | always |
| `size_by` | `teeth` or `ratio` | `teeth` | | `relation` is not `same_shaft` |
| `teeth` | Partner teeth | 20 | 4 to 400 | `relation` is `same_shaft`, or `size_by` is not `ratio` |
| `ratio` | Partner teeth / picked teeth | 1 | above 0; whole teeth within 0.01 | `size_by` is `ratio` (and not `same_shaft`) |
| `angle` | Where the partner sits around the picked gear, degrees | 0 | | `relation` is not `same_shaft` |
| `helix_angle` | The partner's helix angle | 20 | 0 to 45 | `relation` is `crossed`, or `same_shaft` with a helical, herringbone or double helical type of its own |
| `hand` | `right` or `left` | `right` | | as `helix_angle` |
| `side` | `above` or `below` the picked gear | `above` | | `relation` is `same_shaft` |
| `gap` | Space to the picked gear, mm | 0 | at least 0 | `relation` is `same_shaft` |
| `own_face_width` | Give the partner a face width of its own | off | not for double helical | `relation` is not `same_shaft` |
| `ring_rim` | The ring's rim outside its tooth roots, mm | 5 | at least one module | `type` is `ring` |
| `rack_height` | The rack's height from its tips to its back, mm | 12 | at least 1 mm more than the teeth are deep | `type` is `rack` |
| `rack_offset` | Where the pinion stands along a picked rack, from its middle, mm | 0 | must keep the contact on the teeth (see "Rings and racks in Mate Gear"); only with a picked rack | `relation` is `meshes` and `type` is not `ring` or `rack` |
| `face_width` | Face width, mm | 10 | as create | `relation` is `same_shaft`, or `own_face_width` is on |
| `module`, `pressure_angle`, `profile_shift_mode`, `addendum`, `dedendum`, `backlash` | As create | as create | as create | `relation` is `same_shaft` |
| `groove_width` | As create | 3 | as create | `relation` is `same_shaft` and `type` is `double_helical` |
| `profile_shift` | As create | 0 | as create | `profile_shift_mode` is `manual` (on the same shaft) |
| `bore_type` | `same` (the picked gear's bore and keyway), `none`, `round`, `d`, `hex` | `same` | as create | `type` is not `ring` or `rack` |
| `bore_diameter`, `d_flat_depth`, `keyway`, `keyway_width`, `keyway_depth` | As create | as create | as create | `bore_type` is a bore of its own, as create |
| `hub`, `hub_diameter`, `hub_height`, `set_screw`, `nut_trap`, `body_style`, `body_count`, `rim_thickness`, `web_thickness` | As create (the partner's own; not copied) | as create | as create | as create |
| `bore_oversize`, `root_fillet` | As create | 0.2, on | as create | `type` is not `ring` or `rack` |
| `tooth_chamfer` | As create | 0 | as create | `type` is `spur` |

A tooth chamfer is only offered when `type` is `spur`. With the default `type: "same"` it is not offered, even when the picked gear is a spur gear, so neither the dialog nor a script can set it, and the partner gets none: choose Spur to give it one. (SolidCraft removes the hidden `tooth_chamfer` before the plugin runs. A chamfer that did reach the plugin for a spur partner, whether the pick is a spur gear or the type is Spur, would be used.) A partner of any other type always gets chamfer 0, whatever is sent. The picked gear's chamfer is never copied.

#### What Mate Gear replies

`{gear, component, body, joint, relation, link: {a, b, kind}, phase, partner, dims, warnings}`, where `partner` is the new gear's Create Gear parameters. Also:

- meshes: `centre_distance`, `ratio`, `working_pressure_angle` (degrees), `contact_ratio`; a ring pair the same (`ratio` positive: both turn the same way), its `dims` with the ring's `outside_diameter`; a rack pair `pitch_line_distance`, `travel_per_turn` (mm), `contact_ratio` and, for a rack partner, `rack_shift` (mm) instead of `phase`, for a pinion on a picked rack `rack_offset` and `phase`;
- crossed: `shaft_angle` (degrees, unsigned), `centre_distance`, `ratio`;
- same shaft: `lock` (its rigid joint) and `offset` (where its bottom face is, along the axis from the picked gear's), no phase. `joint` is the shared axis joint.

#### What Mate Gear refuses

Nothing is built when a mate is refused. The message names the field to change. When a copied value is the cause, it names the field the dialog shows (for example `bore_type` for a copied bore that does not fit a small partner).

- **The pick:** a body not made by Gears; another placement (copy) of a gear's component; a gear whose saved data cannot be read; a gear whose axis joint is gone; a gear on a shaft that has lost its lock (`gear g2 has lost its lock g2 Shaft`); for the same-shaft relation, a shaft whose base gear (the one that owns the axis joint) cannot be read, so nothing can be locked to it (`the base gear g1 of gear g2's shaft cannot be read, so nothing can be locked to the shaft`; it is not refused when the damaged data still names the base gear's placement), or whose base gear is gone, for example its body was deleted by hand while its axis joint stayed (`the base gear of gear g2's shaft, which owned its axis joint g1 Axis, is gone or its saved data cannot be read, so nothing can be locked to the shaft: make a new gear with Create Gear and stack on that`). The pick refusals name `gear_id` when the gear was named by id and `gear` when it was picked in the model.
- **The ratio:** one that does not give a whole tooth count (see "Ratio"), or a count outside 4 to 400. When you size by ratio, a refusal of the tooth count it gives (the collision, tip clearance, contact ratio and crossed undercut rules below) is put on `ratio` and says which count it gave (`ratio 0.6 gives 12 teeth: ...`); sized by teeth, it is on `teeth`.
- **Type:** meshes with another type of gear (a spur gear meshes only with a spur gear, and so on); crossed axes with anything but two helical gears.
- **Pairs that would collide.** Every parallel pair is checked as a 2D section through one tooth pitch before it is built. A pair whose teeth would touch is refused. The usual cause is a small pinion with too little profile shift: it is undercut, and the partner's tips run into its flank. The message says which gear: an unshifted 7-tooth pinion gives `the teeth of this pair would collide: the 7-tooth gear has too little profile shift and is undercut; use automatic profile shift on the 7-tooth gear`. The remedy: edit that gear to profile shift Auto before you mate it. The partner always gets its own Auto shift.
- **Shifts that do not fit together:** shifts too negative to mesh without play ("use less negative shift"), or too large ("use less shift"); tips that would reach into the other gear's root (tip clearance at or below 0); a contact ratio under 1.
- **Crossed pairs:** crossed pairs cannot use profile shift, so both gears must be free of undercut without it. A picked gear with too few teeth for its helix angle is refused, whatever its shift, naming the least tooth count that works (`gear g1 has too few teeth for a crossed mate at helix angle 20°: crossed helical gears cannot use profile shift, and without it 12 teeth are undercut; use at least 15 teeth`): rebuild it with that many teeth, or mate it on a parallel axis. A picked gear with enough teeth but a profile shift of its own (Manual) is refused too: give it profile shift None. A partner with too few teeth to go without shift is refused the same way (the message names the least tooth count). Helix angles and hands that would put the shafts parallel (shaft angle under 1°: use Meshes with instead). These refusals of the picked gear name `gear_id` when it was named by id and `gear` when it was picked.
- Any value of the new gear that Create Gear would refuse (see "Refusals").

#### Overlap warnings (Mate Gear and edits)

- **Overlaps a gear** (`overlaps_gear`): the new gear's bounding cylinder (its tip radius, from its lower face to the top of its hub) reaches into the bounding cylinder of another gear. Mate Gear compares the new gear with every readable gear except the gear it was mated with (for a crossed partner too; a gear whose placement cannot be read is left out). On parallel axes the cylinders overlap when their spans along the axis overlap and their centres are closer than the two tip radii. Where the axes are not parallel (a crossed partner and a third gear), the two cylinders' bounding spheres are compared: this never misses an overlap, but it can warn about two gears that only come close. The gear is still made. Move it with another `angle`, or delete it.
- An edit gives the same warning for a gear it newly runs into: see "Editing linked gears".

### Edit Gear

In the app: pick the gear's body (click it in the model, then run Edit Gear). The dialog opens with that gear's settings. Change them, and the gear is rebuilt in place, keeping its component, joint, position and links.

From a script: edit only works with `gear_id`, for example `{"gear_id": "g1"}`; a pick works only in the app. The script form only replies with the gear's saved settings and a note. To change a gear from a script, run `create` with `gear_id` and the new values.

#### Editing linked gears

A rebuild never moves, re-links or re-joins a gear or its partners. So a gear linked by Mate Gear may change only what keeps its meshes and its shaft whole. The rest is refused before anything is built, naming the mate (`gear g1 meshes with g2, so its teeth cannot change; ...`). The rules apply at both ends of a link.

| Change | Meshing on a parallel axis | Meshing on a crossed axis | On a shaft only |
|---|---|---|---|
| Type, module, teeth, pressure angle, helix angle, hand, profile shift (its effective value), addendum, dedendum, backlash | refused | refused | allowed (the shaft gears do not mesh) |
| Groove width (double helical) | refused | | allowed |
| Form of a ring or rack (straight, helical, herringbone) | refused | | |
| A rack's tooth count (its length) | allowed while each pinion stays over it, its contact on the teeth through one tooth of travel either way, where it now stands | | |
| A ring's rim, a rack's height | allowed | | |
| Face width | spur and helical wheels, straight and helical rings and racks: allowed while it keeps at least 1 mm of overlap along the axis with each mate (a helical rack also keeps each pinion over its slanting teeth), and while a helical pair keeps a contact ratio of at least 1; herringbone and double helical, and a herringbone ring: refused (the halves or rows must stay matched) | allowed while the contact point stays at least 1 mm inside the teeth | allowed unless it grows into a neighbour on the shaft; a changed gap is built and warned (`shaft_gap`) |
| Hub height | allowed | allowed | as face width |
| Bore, keyway, hub, set screw, nut trap, spokes or holes, bore oversize, tooth chamfer (spur), root fillet | allowed | allowed | allowed |

A gear with several kinds of link follows each rule. A link of a kind this version does not know (from a later version) counts as a mesh. A gear whose axis joint (or a rack's slider) has a SolidCraft gear link or rack and pinion link that no saved link explains (`untracked_links` in List) keeps its teeth as if it had a mesh mate (a rack its tooth count too, since no pinion is known to stay over it); the refusal names the link and says to delete it or to mate again. A neighbour on the shaft is never moved: growth into it is refused (`face_width`, or `hub_height` when the hub grew). The gears on a shaft are the gears that turn on the same axis joint, so a gear stacked two up still counts after the gear between was deleted. A link that SolidCraft no longer holds (see "List") no longer locks anything. A gear whose own `<id> Shaft` lock is gone is on no shaft: it is not checked against the gears it was stacked with, and the other gears on the shaft do not count it. A refused profile shift names `profile_shift_mode` unless the new mode is manual.

A gear's type cannot change to or from a rack (a rack slides on a slider joint, every other gear turns on a revolute joint: create a new gear instead), nor, on a shaft, to or from a ring. A change of a meshing gear's tooth profile (root fillet, tooth chamfer), of its face width or of a rack's tooth count is checked again against each parallel mate (wheel, ring or rack, by the same check Mate Gear used) and refused if the pair no longer meshes. A helical pair narrowed until its contact ratio falls under 1 is refused on `face_width` (`... would mesh with a contact ratio of 0.90, under 1: the face is too narrow for the teeth to overlap enough at this helix angle ...`): its teeth and shift, which could raise it, cannot change while it meshes. An edit keeps the gear's lower face, so narrowing the wider gear of a pair can leave the two sharing less than the narrower face: the contact ratio counts the overlap of the teeth over only the length they share. A rack shortened until it cannot keep its pinion in mesh wherever the pinion stood is refused naming the least tooth count (`a rack of 5 teeth (31.42 mm long) is too short to keep gear g1 in mesh through one tooth of travel wherever it stands: use a rack of at least 6 teeth`); one that could hold the pinion elsewhere says where the pinion would have to stand (an edit never moves it). The checks of one edit share one work budget, so that no edit can run the plugin out of its time: a gear whose partners together take too long to re-check (large gears of several hundred teeth without backlash, for example a 400-tooth gear of module 1 with backlash 0 and two 400-tooth partners) is refused with nothing changed, naming the partners whose re-checks were costly (`this change cannot be checked: gear g1's partners g2 and g3 together take longer to re-check than one plugin run may ...`). The way out: leave the value as it was, or delete the components of every gear meshing with it (the refusal names them; its backlash cannot change while it meshes, and deleting only a gear's body leaves SolidCraft's link, which still locks it), give the gear some backlash with Edit Gear (the default 0.1 mm makes the checks quick), and mate again: a new partner copies the picked gear's backlash. This holds for wheels, ring gears and racks alike. A gear so extreme that it is valid only without backlash (some module 0.3 gears with tall teeth) cannot take this way out. A single pair that alone takes too long is refused as `too large a pair to re-check within a plugin run`. An edit that makes the gear's bounding cylinder (see "Overlap warnings") reach into a gear that is not one of its mates (a gear it meshes with) and not on its shaft is built and warned `overlaps_gear` (`gear g3 now overlaps gear g1`; for example a gear meshing with a shaft gear, widened into the gear at the other end of the shaft). It is never refused for this. An overlap that was there before the edit, with the old settings, is not reported again.

A linked gear or shaft neighbour whose placement cannot be found in the design makes the edit refuse (`the placement of gear g2, linked to gear g1, cannot be found`, on `gear_id`). A gear that is neither linked nor on the shaft is then simply not checked.

### List

Lists the gears in the design with their ids and settings, and the links between them. It changes nothing.

- `gears`: each gear's `gear` (id), `component`, `body`, `joint` and `spec` (its Create Gear parameters, as saved). A gear on a shaft lists the shared axis joint (the base gear's) as its `joint`. Each gear also gives where it stands now, read from its placement: `axis_now` (its axis direction, `[x, y, z]`) and `origin_now` (the centre of its lower face). It also gives `shaft_of`, the id of the gear whose axis joint turns it: its own id for a gear with its own axis joint, and also for a stacked gear whose lock is gone (it is on no shaft any more); the base gear's id for a gear stacked on a shaft; `null` if no gear owns that joint any more. Turning a gear on its joint changes neither `axis_now` nor `origin_now`. A rack also gives `along_now`, the direction it runs in now (its frame's x): a rack made by Mate Gear is turned by its placement, so its saved `axis` does not say which way it lies, and sliding it moves `origin_now` along `along_now`. A crossed partner's `axis_now` is its real, tilted axis. When a gear's placement cannot be found, `axis_now` and `origin_now` are `null`; `list` still answers. The scripted `edit` reply still returns the saved Create Gear fields (`spec`), not these.
- `links`: each link `{a, b, kind}`, where `kind` is `gear` (meshing on parallel axes), `internal` (a pinion and its ring gear), `rack` (a pinion and a rack), `crossed` (meshing on crossed axes) or `shaft` (`b` is on `a`'s shaft); `a` is the gear that was picked. A `gear` link also gives `ratio` (teeth of b / teeth of a) and `centre_distance`; an `internal` link `ratio` (positive: both turn the same way) and `centre_distance`; a `rack` link `pitch_line_distance` and `travel_per_turn` (mm the rack moves for one turn of the pinion), whichever of the two is `a`; a `crossed` link gives `ratio`, `centre_distance` and `shaft_angle` (degrees). A `shaft` link has nothing more. The numbers are left out when either gear's saved data cannot be read. A `gear` link's `centre_distance` is `null` when the saved pair has no working distance (profile shifts too large or too negative to mesh without play).
- `lost_links` (only when there are some): links the design no longer holds. A `gear` or `crossed` link is lost when SolidCraft's gear link between the two joints is gone, and a `shaft` link when the gear's lock joint is gone. The next Create, Mate or Edit saves the design without them.
- `dropped`: gears whose component or body is gone. Their links go with them.
- `untracked_links` (always given, empty when there are none): SolidCraft gear links between the axis joints of Gears gears (gears in the data, or a gear deleted by hand, by its joint's name `<id> Axis` or `<id> Shaft`) that no saved link explains, for example the link left behind by a gear deleted by hand. Each item gives the two `joints`, the `gears` they belong to, and the link's `ratio` (as SolidCraft gives it); a rack and pinion link (a rack's `<id> Slide` and a pinion's axis) gives `coupling: "rack_pinion"` instead of a ratio, which would be mm per degree, not a turn ratio. `list` only reports them; see "Things worth knowing" to remove one.
- `unreadable`: a gear whose saved data cannot be read (damaged, or written in a shape this version does not know), with the reason. It is kept in the design as it is, and the other gears work as usual. Only editing, rebuilding or mating that gear is refused. A link that cannot be read is listed under `unreadable_links`, only when there is one.

A gear saved with a value a later version no longer accepts still loads and lists. The limits apply when you apply an edit.

## The manual

Gears › `manual` opens a dialog with one field, the Topic. While the dialog is open (with Preview on) the chosen topic's page is drawn in the 3D view, square on and filling it: a title, a picture drawn from the plugin's own geometry (the gears it shows are ones Create Gear and Mate Gear would make, with the plugin's own rules), a short explanation and the related topics. Switching the topic redraws the page. The topics, grouped as in the list:

- **Start:** Start here.
- **Gear types:** Spur gear, Helical gear, Herringbone gear, Double helical gear, Ring gear, Rack.
- **Teeth:** Module, Teeth, Pressure angle, Addendum and dedendum, Profile shift, Backlash, Root fillet, Tooth chamfer.
- **Size and shape:** Face width, Helix angle and hand, Groove width, Ring rim, Rack height and length, Position and axis.
- **Centre:** Bore; Keyway; Hub, set screw and nut trap; Body: solid, spokes, holes.
- **Working together:** Meshing side by side, Same shaft, Crossed helical gears, Pinion in a ring gear, Pinion on a rack, Editing linked gears.

Cancel closes the dialog and leaves the design as it was: the page is only a preview. Run adds nothing either and says so (`The manual is shown while its dialog is open and adds nothing to your design.`). The camera stays where the manual put it (nothing of a plugin runs on Cancel), so press Home, or a saved view, to go back. Every limit a page quotes is the one the plugin applies (`gear_math::limits`, tied by tests). From a script, `plugin.run` with entry `manual`, `preview: true` and `{"topic": "<id>"}` draws a page (the ids are the manifest's, such as `pressure_angle`).

## Parameters

The Create Gear fields. Lengths are in mm, angles in degrees. "Applies when" says which field must be set for the field to count.

| Key | Meaning | Default | Limits | Applies when |
|---|---|---|---|---|
| `type` | Gear type: `spur`, `helical`, `herringbone`, `double_helical` (two helical rows of opposite hand with a groove between them), `ring` (a ring gear, internal teeth), `rack` | `spur` | | always |
| `form` | A ring's or rack's tooth form: `straight`, `helical`, `herringbone` (rings only) | `straight` | | `type` is `ring` or `rack` |
| `module` | Tooth size (pitch diameter / teeth), mm | 2 | 0.3 to 20 | always |
| `teeth` | Number of teeth | 20 | 4 to 400; a ring 10 to 400, a rack 4 to 200 (its length is teeth × pitch, at most 2000 mm) | always |
| `pressure_angle` | Pressure angle, degrees | 20 | 14.5 to 30 | always |
| `face_width` | Gear thickness along the axis, mm | 10 | above 0, at most 500; the teeth may twist at most 4 turns over the width (over one half for herringbone, over one row for double helical) | always |
| `helix_angle` | Tooth slant, degrees | 20 | 0 to 45 | `type` is `helical`, `herringbone` or `double_helical`, or a ring or rack whose `form` is `helical` or `herringbone` |
| `hand` | `right` or `left`; for herringbone and double helical, the hand of the lower half or row (the other has the opposite hand); for a ring the hand of its spaces (the pinion's), for a rack the hand of its own teeth (it meshes with a pinion of the opposite hand) | `right` | | as `helix_angle` |
| `groove_width` | Width of the groove between the two rows, mm; `face_width` is the total, each row is (face width - groove width) / 2 | 3 | at least 0.5; each row at least 1 mm wide | `type` is `double_helical` |
| `profile_shift_mode` | `none`, `auto` or `manual`. Auto shifts the teeth to avoid undercut on small gears | `auto` | | `type` is not `ring` or `rack` (they have no shift) |
| `profile_shift` | Shift amount (fraction of module) | 0 | -0.6 to 1 | `profile_shift_mode` is `manual` |
| `addendum` | Tooth height above the pitch circle, in modules | 1.0 | above 0, at most 1.5; the tip circle must be outside the base circle | always |
| `dedendum` | Tooth depth below the pitch circle, in modules | 1.25 | at least the addendum + 0.1, at most 2; the root circle must stay outside the centre, and the tooth spaces must not close above it | always |
| `ring_rim` | A ring gear's rim outside its tooth roots, mm | 5 | at least one module; the ring at most 2000 mm across | `type` is `ring` |
| `rack_height` | A rack's whole height from its tooth tips to its back, mm | 12 | at least the tooth depth (addendum + dedendum) × module + 1 mm | `type` is `rack` |
| `bore_type` | `none`, `round`, `d` (D shaft) or `hex` | `round` | | `type` is not `ring` or `rack` |
| `bore_diameter` | Bore size (across flats for hex), mm | 5 | above 0; the bore plus `bore_oversize` must leave at least 1 module of material below the root circle. A hex bore counts by its corners (across flats + oversize, times 2/√3) in this and every other size rule | `bore_type` is not `none` |
| `d_flat_depth` | Depth of the flat on a D bore, mm | 0.5 | above 0, below half the bore diameter | `bore_type` is `d` |
| `keyway` | Cut a keyway | off | | `bore_type` is `round` |
| `keyway_width` | Keyway width, mm | 2 | above 0, below the bore diameter | `keyway` is on |
| `keyway_depth` | Keyway depth, mm | 1 | above 0; the keyway must end at least 1 mm inside the hub, or without a hub at least 1 module below the root circle | `keyway` is on |
| `hub` | Add a hub on one side | off | | `type` is not `ring` or `rack` |
| `hub_diameter` | Hub diameter, mm | 12 | more than bore + 2 mm; at most the root diameter | `hub` is on |
| `hub_height` | Hub height above the gear, mm | 6 | above 0 | `hub` is on |
| `set_screw` | `none`, `M3` or `M4` radial hole through the hub | `none` | hub at least screw diameter + 3 mm high | `hub` is on |
| `nut_trap` | Add a nut pocket for the set screw | off | hub wall at least nut thickness + 2 mm, and the nut's slot must stay inside the hub (a wider hub) | `set_screw` is `M3` or `M4` |
| `body_style` | `solid`, `spokes` or `holes` | `solid` | | `type` is not `ring` or `rack` |
| `body_count` | Number of spokes or holes | 5 | 3 to 12 | `body_style` is `spokes` or `holes` |
| `rim_thickness` | Rim width outside the pockets, mm | 3 | at least 1 module; leaves at least 3 mm to the hub or bore, and a ring at least 2 mm wide for the pockets | `body_style` is `spokes` or `holes` |
| `web_thickness` | Solid web left under the pockets, mm (0 = open) | 0 | at least 0, below the face width | `body_style` is `spokes` or `holes` |
| `backlash` | Print clearance per mesh, mm; each gear's teeth lose half (a ring's spaces are widened by half, a rack's teeth thinned by half) | 0.1 | 0 to 1; a ring pair needs at least four times the ring's flank fit | always |
| `bore_oversize` | Extra bore diameter so a shaft fits a printed hole, mm | 0.2 | 0 to 1 | `type` is not `ring` or `rack` |
| `tooth_chamfer` | Chamfer on the tooth ends, mm | 0 | at least 0, below 0.4 module and below half the face width | `type` is `spur` |
| `root_fillet` | Round the tooth roots | on | | `type` is not `ring` or `rack` (they have none) |
| `pos_x`, `pos_y`, `pos_z` | Gear centre, mm | 0 | | always (ignored by a rebuild) |
| `axis` | Gear axis: `X`, `Y` or `Z` | `Z` | | always (ignored by a rebuild) |

## Warnings

The gear is still made; these are hints.

- **Undercut**: this tooth count needs a positive profile shift. Set the profile shift to Auto.
- **Thin tip**: the tooth tip is under 0.4 mm wide.
- **Small module**: a module under 0.8 is too fine for most printers.
- **Thin face**: a face width (for a double helical gear, one row's width) under 0.4 mm is thinner than a print line.
- **Placement ignored** (`placement_ignored`): a rebuild was given another position or axis than where the gear stands; the gear stays where it is.
- **Overlaps a gear** (`overlaps_gear`, Mate Gear and an edit): the new gear, or the edited gear, reaches into another gear. See "Overlap warnings".
- **Ring fit** (`ring_fit`, a ring gear): its backlash is below four times the tolerance its flanks are built to, so a pinion may bind; the message names the backlash to use (see "Ring gears and racks").
- **Fillet left out** (`fillet_left_out`): the root fillet that fits the tooth space at this dedendum is too small to draw, so the gear is built without one; use a smaller dedendum to have one.
- **Shaft gap** (`shaft_gap`, an edit of a gear on a shaft): the gap to the neighbour on the shaft changed, for example "the gap to gear g2 on the same shaft is now 2.00 mm". The neighbour is not moved.

## Refusals

The plugin refuses to build, and tells you which field to change, when:

- a value is outside the limits in the table;
- a number is not finite;
- the teeth would come to a point (too few teeth with a large profile shift);
- the root circle would pass the centre, or the tip circle would be inside the base circle (see `addendum` and `dedendum`);
- the tooth spaces close above the root circle (a large dedendum at a high pressure angle), or come so close to it, or the teeth so close to a point, that an arc of the outline would be shorter than SolidCraft can build (under 4e-5 mm or 6e-6 rad: refused as spaces that close, on `dedendum`, or as teeth that come to a point);
- a ring gear's spaces come to a point at the root or its teeth at the tips, or a rack's spaces close at the root, or a rack's teeth come to a point; a rack is not 1 mm taller than its teeth; a herringbone rack;
- a helical, herringbone or double helical gear is so wide that its teeth would twist more than 4 turns;
- a double helical gear's groove is under 0.5 mm, or leaves a tooth row under 1 mm wide;
- the gear would be more than 2000 mm across (a ring: on `module` when its teeth alone are too large, on `ring_rim` when the rim makes it so), or a rack longer than 2000 mm (`teeth` × pitch);
- the bore, hub, keyway, set screw or nut trap does not fit (see the limits column);
- the spokes or holes do not fit: the rim is thinner than one module, the ring for the pockets is under 2 mm wide, the holes would be under 2 mm across, or the spokes would overlap next to the hub or bore. Use fewer, or a thinner rim;
- a rebuild of a linked gear would break its mesh or shaft (see "Editing linked gears"), or a gear it is linked to, or one on its shaft, cannot be found in the design;
- for Mate Gear, see "What Mate Gear refuses".

## Things worth knowing

- A herringbone gear takes about 20 seconds for the final run (the two twisted halves are joined). A kept herringbone rebuild with the default bore took 35.5 seconds in testing. The preview is quick and shows two halves.
- A double helical gear takes about 10 seconds for the final run (10.3 to 10.5 seconds for the default gear with its 5 mm bore in testing; 22.6 seconds for the default herringbone and 3.5 seconds for the default helical gear on the same machine). Its preview shows the two rows as two bodies and takes about 9 seconds: mirroring the twisted row costs most of the time, not the join.
- A gear with 200 teeth takes about 15 seconds. Large pairs take long to build: in one measured run (module 1, no bore, root fillet on), the mate step for a 400-tooth partner of a 400-tooth gear took 33 s wall time on the development machine, after 56 s to create the 400-tooth gear; times on another computer will differ. SolidCraft's sketch and extrude of so many teeth take the time; the mesh check takes a few milliseconds.
- Ring gears take longer than wheels of the same size: in testing a straight 60-tooth ring (module 2) took 1.7 s, a helical one 6.1 s, a kept herringbone one 20 s (its preview 11 s), and a 400-tooth module 1 ring 15 s straight, 32 s helical and 108 s as a kept herringbone. A rack is one sketch line and one extrude or sweep whatever its tooth count: under 2 s at 200 teeth.
- Rebuilding a gear that has been turned keeps its angle and its joint; a rack slid along its slider is rebuilt where it stands.
- The plugin checks the design each time you use it, by each gear's component. If you rename a gear's body, it still finds the gear and uses the new name. If you rename a gear's component, the plugin can no longer find it (SolidCraft renames the component's placement with it): the gear drops out of the list with its links, and its id can no longer be edited, though its body stays in the design. If you delete the body by hand, the gear drops out the same way.
- **What deleting a gear by hand leaves behind.** Deleting a gear's body (or its component) with SolidCraft's own Delete forgets the gear and its links in the plugin's data, but SolidCraft's own joints and gear links can stay and keep driving: after a body delete the gear's component, its axis joint (or its `<id> Shaft` lock) and its gear links all stay; deleting the component takes its joints with it, but a gear link that runs through a shaft's axis joint stays. In a compound train (g1; g2 on g1's shaft; g3 meshing g2), deleting g2 leaves the link between `g1 Axis` and `g3 Axis`, so g3 still turns with g1. `list` reports such links under `untracked_links`, and an edit treats a gear with one on its axis joint as if it still had a mesh mate (its teeth are locked). The plugin never deletes them: they are joints of your design. To remove one, run `joint.list` to find its index in `links`, then Delete Joint with that link index (`joint.delete {"link": <index>}`); or delete the other gear too and mate again.
- **Joint names matter.** The plugin finds a gear's joints and links by their names (`g1 Axis`, `g2 Shaft`). If you rename a gear's joint by hand, the plugin considers its links lost (`lost_links`). It then no longer protects that mesh when you edit the gear, and it refuses to mate with the gear ("has lost its axis joint"). Deleting SolidCraft's gear link between two joints, or a shaft gear's `<id> Shaft` joint, loses the link the same way; the shaft gear is then also refused as a pick ("has lost its lock") and counts as on no shaft.
- **A crossed partner's saved `axis` is not its real axis.** Its saved `axis` (in List's `spec` and in Edit's reply) is the axis it was built on, which is the picked gear's axis: Z only when the picked gear is on Z. The tilt lives in its component's placement, and a rebuild keeps it tilted in place. List gives the real axis in `axis_now` (and the centre of its lower face in `origin_now`).
- A tooth chamfer is only offered on spur gears; the swept helical, herringbone and double helical bodies cannot take it. A `tooth_chamfer` sent from a script for one of them is ignored, not refused.

## Versions

**Do not edit a design holding ring gears or racks with Gears 0.2.0.** A design saved by 0.3.0 keeps the same data format (1), so 0.2.0 opens it: it lists a ring or rack as `unreadable` (`type: unknown value "ring"`) and keeps its record and its links as they are (`links` still holds the `internal` or `rack` link, none is lost), and it refuses to mesh-edit the linked wheel (`gear g1 meshes with g2, so its teeth cannot change`). But 0.2.0 knows none of the rules of the new pairs: it rebuilds the wheel of a ring or rack pair with another face width without checking the pair's overlap, and it lists the ring or rack only as unreadable and cannot rebuild or mate it (checked on SolidCraft 0.52.0 with a build of 0.2.0, designs `gears/tests/ring-pair.sc` and `rack-pair.sc`). Designs saved by 0.2.0 or 0.1.0 work in 0.3.0 unchanged.

Gears 0.3.0 checks a pair more finely than 0.2.0 did (its 2D check also looks between its samples where the teeth come close), so a few pairs made in 0.2.0 no longer pass it: for example a spur gear of module 2 at 25° with 8 teeth, no profile shift and backlash 0.03 mm, mated with a 35-tooth partner (whose Auto shift is none): their teeth collide between the samples 0.2.0 looked at. Such a pair keeps working as it is, and an edit that changes nothing its check reads (centre features, body style, bore oversize) still goes through; but an edit that re-checks it (its root fillet, tooth chamfer or face width) is refused with `with this change gear g1 no longer meshes with gear g2: the teeth of this pair would collide: ...`, even when the change itself is harmless. The advice at the end of that message (here automatic profile shift on the 8-tooth gear) cannot be followed while the two mesh, since the teeth and shift are locked. To make the edit, delete the partner's component (a gear that no longer meshes may change its teeth and shift), make the change the message names and the edit, and mate again: Mate Gear checks the new pair and says if anything else must change.

A design saved by Gears 0.2.0 opens in Gears 0.1.0, but do not edit it with 0.1.0. Any Create or Edit there writes the records back without `occurrence_id` and `lock` and applies none of the rules for linked gears: the shaft links are lost and meshes can be broken. A design saved by 0.1.0 works in 0.2.0; each gear gets its placement id the first time it is rebuilt.

## Checks

`just test` runs the native tests, the plugin's test cases (`gears/tests/*.json`) on SolidCraft, `just stage1-check` (a design saved by 0.1.0 gets its placement id at its first rebuild), `just ring-hand-check`, `just fuel-check` and `just manual-check` (every manual page drawn as a preview through the real plugin, each under 200 host calls and 3 s; a plugin case cannot run a preview, so the cases only cover the manual's kept run). Every parallel pair is checked before it is built (the 2D section through one tooth pitch); in addition a sample of pairs is checked on real solids by `just mesh-check`. Each script in `gears/tests/mesh/` creates a gear, mates a partner (or edits a linked pair), turns the picked gear through one tooth pitch in 18 steps, and runs SolidCraft's `motion.interference` on the solid bodies. It must report no overlap at any step (see below for the touching ring pairs). The sample:

- parallel axes: spur; spur with profile shift (a 10-tooth pinion with Auto shift and a 25-tooth partner, so the working centre distance is not the standard one); helical right hand (turned first, partner of its own width); helical left hand (turned first); herringbone and double helical as previews (two bodies each) and as kept runs (one body each, turned first);
- ring gears: a ring around a spur pinion (also at module 5, on axis X and turned first, with a shifted pinion), a pinion in a picked ring, helical and herringbone rings, a helical ring of its own width;
- racks: a rack beside a spur, helical and shifted pinion, a pinion on a picked rack (straight and helical, of its own width), a pinion near either end of a rack, on axis X, and a left-hand rack placed by hand under a right-hand pinion;
- crossed axes: 45°, a right angle (turned first), opposite hands, and a parallel partner mated onto a crossed (tilted) partner;
- a compound shaft train;
- edits of linked pairs: spur width and centre, helical width, the shaft train, a crossed partner's bore, a ring's rim, a pinion in a helical ring made wider, a rack made longer, a helical rack made wider.

That is 39 scripts. A ring pair touches its pinion: SolidCraft reports it `clear: false` with a collision of shared volume exactly 0 (contact of the meshes, not overlap), so a script passes when every result is clear or touches with volume 0, and fails on any shared volume above 0.

The 11 controls in `gears/tests/mesh/control/` must collide: the 45° crossed pair, the right-angle crossed pair, the shaft train, the helical pair, a ring pair and a rack pair, each with the partner turned (or slid) half a pitch off its phase; a ring at module 5 turned 0.1° past its backlash; a rack linked the wrong way round (twice); a ring and a rack of the wrong hand. A control passes only on a collision of measured volume above 0, or, where SolidCraft could not measure the volume, of a depth above 0.5 mm. They prove the check can tell a wrong phase from a right one: a clear result means the teeth really sit in each other's gaps, not that the check saw nothing.

No plugin case can tell a ring's hand: a left-hand ring is the mirror image of a right-hand one, and every value a case can assert (volume, area, centre of mass, faces, bounding box) is the same for both. The hand is pinned by `just ring-hand-check` (part of `just test`: a thin box probes the ring's top face, where a right-hand ring's material lies on the other side from a left-hand ring's) and by the ring mesh scripts with their wrong-hand control.

The native tests take time in a debug build: on the development machine (8 cores) `cargo test -p gear-math` took 1 min 51 s, and 2 min 20 s while the machine was busy with other work (about 770 seconds of processor time; the comparisons of the 2D checks with their brute-force references are most of it, and the longest single test sets the wall time), and `cargo test -p gears-plugin` 9 to 20 s. In a release build (`cargo test --release -p gear-math`) the same tests take about 15 s, so `just test` runs gear-math's tests in release (and gears-plugin's in debug). `just fuel-check` runs the heaviest pinned cases with two thirds of the manifest's fuel and takes about three minutes more; `just manual-check`, the last step, about a minute.

Run `just mesh-check` on its own, not alongside `just test` or another SolidCraft run: each study has a time budget (`budget_s`), and a study that runs out of it before its last sample is reported UNFINISHED and fails the check (it is neither a pass nor a collision).

## Build

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `jq` and `solidcraft-cli` (tested with 0.52.0).

```
just build         # compile and make gears/gears.wasm
just check         # solidcraft-cli plugin check gears
just test          # gear-math's tests (release) and gears-plugin's, the plugin test cases, the 0.1.0-design check, the ring hand check, the fuel check and the manual check
just fuel-check    # the heaviest pinned cases with two thirds of the manifest's fuel (the margin a run keeps)
just mesh-check    # turn a sample of mated pairs through a pitch on real solids (run it alone: about 40 minutes, timed studies)
just test-designs  # remake the .sc designs the test cases start from
just manual-check  # draw every manual page through the plugin: under 200 host calls and 3 s each
just manual-pages  # draw the manual's pages headless to target/manual/<topic>.png (all, or the topics named)
just icons         # draw every icon in gears/icons/ with tools/icons/icons.py (isometric, the app's palette)
just zip           # build, then make gears.zip for Install plugin...
```
