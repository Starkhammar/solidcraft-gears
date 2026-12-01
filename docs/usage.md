# Using Gears

The full reference for the five entries of the Gears plugin: what each one does, the fields of its dialog, what it refuses and warns about, and how to call it from a script. The [README](../README.md) has the short version; [limits.md](limits.md) collects what the plugin refuses and how long builds take.

Contents: [Calling Gears from a script](#calling-gears-from-a-script) · [Create Gear](#create-gear) · [Mate Gear](#mate-gear) · [Edit Gear](#edit-gear) · [List](#list) · [The manual](#the-manual) · [Parameters](#parameters) · [Warnings](#warnings) · [Things worth knowing](#things-worth-knowing)

## Calling Gears from a script

Read this before you call Gears from a script or an agent (`plugin.run`).

**SolidCraft silently drops a parameter whose controlling option is not sent, and the plugin then uses that parameter's default.** Each dialog shows some fields only when another field has a certain value, such as `hub_diameter` only when `hub` is on. SolidCraft applies the same rule to a script's parameters before the plugin runs. A field whose controller is missing counts as hidden, and its key is removed. The plugin never sees the value, so it cannot warn you.

**The rule: always send the controlling option with the fields it controls,** even when that option is the default.

**A choice the dialog does not offer is refused before Gears runs.** The dialogs offer only the choices that work (see "Only the choices that work"), and SolidCraft holds a script to the same lists. A script that sends one of them gets SolidCraft's `invalid_input` error instead of Gears' own refusal, and nothing is built:

- a choice the dialog's own rules leave out (a ring or rack partner on a crossed axis or on the same shaft, a spur, herringbone or double helical partner on a crossed axis, a rack partner sized by ratio, the strong wheel for an edited wheel of 2 to 4 starts) gives `Gears: is not an available choice`, which does not name the field (solidcraft-cli 0.53.0);
- a choice left out for the picked or edited gear (a relation, partner type, sizing or wheel the picked gear cannot take; a type an edited gear cannot become; a worm wheel in Create Gear) gives ``Gears: `relation` is outside the dialog hook's available choices``, naming the field.

A script that sends only choices that work gets exactly what it got before. Gears' own refusals stay behind the lists (they are the ones a script meets in a design too large for the dialog's helper, below). A script that leaves such a field out gets the dialog's choice for it: a worm picked in Mate Gear with no `relation` gets Worm drive (its only relation) and the wheel's 40 teeth, a worm wheel with its worm and `relation: "same_shaft"` a spur gear; before 0.4.0 both were refused. A field the dialog greys is still sent; Gears does not use it where it is greyed (a worm drive's fields that the picked gear sets, `angle` for a picked rack, `rack_offset` for any other gear: before 0.4.0 a `rack_offset` other than 0 with a gear that is not a rack, and an `angle` other than 0 with a picked rack, were refused), and an edit still refuses a change to a field it greys.

Two examples of the trap, both checked on SolidCraft 0.51.2 (the rule is unchanged in 0.52.0):

- `mate {"gear_id": "g1", "ratio": 2}` on a 20-tooth gear builds a **20-tooth** partner at 40 mm. `ratio` counts only when `size_by` is `"ratio"`, so it was dropped, and the partner took the default `teeth: 20`. Send `{"gear_id": "g1", "relation": "meshes", "size_by": "ratio", "ratio": 2}` instead, which builds the 40-tooth partner at 60 mm.
- `create {"hub_diameter": 16}` builds a gear **with no hub**. Send `{"hub": true, "hub_diameter": 16}`.

The tables below are generated from the manifest (`gears/plugin.json`). "Safe alone" marks a field that counts even when its controllers are left out, because it is shown while they are at their defaults. Every field without a controller is safe alone too: create's `type`, `module`, `pressure_angle`, `addendum`, `dedendum`, `backlash`, `pos_x`, `pos_y`, `pos_z` and `axis`, and mate's `gear` and `relation`. Since 0.4.0 create's `teeth` and `face_width` have a controller (`type`: a worm has neither; its starts and length take their place), and so has mate's `type` (`relation`: a worm drive has no partner type); all three are shown at their controller's default, so they are still safe alone. `gear_id` is never dropped. For a ring gear, a rack, a worm or a worm wheel always send `type` (and for a ring or rack `form`): its own fields count only when `type` names it, and the fields it has not got are dropped for it.

**An edit from a script sends `type`.** `create` with `gear_id` rebuilds the gear from the values sent, and a key left out takes the schema's default, not the gear's saved value (only the position is filled in from where the gear stands, see "Create Gear"). Without `type` the rebuild asks for a spur gear: a linked worm or worm wheel refuses it (it cannot change type), but a worm without a wheel would be rebuilt as a spur gear, its own fields dropped with their controller. Send every value as the `edit` reply's `params` give it, and change only what you mean to change (see "Scripted edits of a worm pair").

**Create Gear**

| Controlling field | Fields it governs | They count when | Safe alone |
|---|---|---|---|
| `type` | `teeth`, `face_width` | `type` is not `worm` | yes |
| | `helix_angle` | `type` is `helical`, `herringbone` or `double_helical`, or `type` is `ring` or `rack` and `form` is `helical` or `herringbone` | no |
| | `hand` | as `helix_angle`, or `type` is `worm` or `worm_wheel` | no |
| | `groove_width` | `type` is `double_helical` | no |
| | `form` | `type` is `ring` or `rack` | no |
| | `ring_rim` | `type` is `ring` | no |
| | `rack_height` | `type` is `rack` | no |
| | `starts`, `worm_diameter`, `thread_share` | `type` is `worm` or `worm_wheel` | no |
| | `worm_length` | `type` is `worm` | no |
| | `wheel_kind` | `type` is `worm_wheel` | no |
| | `bore_type`, `hub`, `bore_oversize` | `type` is not `ring` or `rack` | yes |
| | `profile_shift_mode`, `body_style` | `type` is not `ring`, `rack`, `worm` or `worm_wheel` | yes |
| | `root_fillet` | `type` is not `ring`, `rack`, `worm` or `worm_wheel`, or `type` is `worm_wheel` and `wheel_kind` is `plain` | yes |
| | `tooth_chamfer` | `type` is not `helical`, `herringbone`, `double_helical`, `ring`, `rack`, `worm` or `worm_wheel` | yes |
| `wheel_kind` (needs `type`) | `root_fillet` | see `type` | yes |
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
| | `type` | `relation` is not `worm_drive` | yes |
| | `wheel_kind`, `starts`, `worm_length` | `relation` is `worm_drive` | no |
| | `teeth` | `relation` is `same_shaft`, or `size_by` is not `ratio` | yes |
| | `side`, `gap`, `module`, `pressure_angle`, `profile_shift_mode`, `addendum`, `dedendum`, `backlash` | `relation` is `same_shaft` | no |
| | `helix_angle`, `hand` | `relation` is `crossed`, or `relation` is `same_shaft` and `type` is `helical`, `herringbone` or `double_helical` | no |
| | `face_width` | `relation` is `same_shaft`, or `own_face_width` is `true` | no |
| | `groove_width` | `relation` is `same_shaft` and `type` is `double_helical` | no |
| | `rack_offset` | `relation` is not `crossed`, `same_shaft` or `worm_drive`, and `type` is not `ring` or `rack` | yes |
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

Some defaults follow another field (the dialogs' conditional defaults): create's `pressure_angle` is 25 for a worm (20 otherwise) and its `wheel_kind` `plain` when `starts` is 2 to 4; mate's `teeth` is 40 in a worm drive (20 otherwise). They reach a script through the dialogs' helper, which runs before `create` and `mate` (see "The ratio in the dialogs"), but not for every case: a worm wheel's `pressure_angle` gets no such default, so an edit of a wheel sends it (25 for the default pair), and a script that wants a value sends it rather than relying on a default.

Other notes for scripts:

- Values are exact. Choices are lower case words except the screw sizes and axes: `"type": "helical"`, `"set_screw": "M3"` (not `m3`), `"axis": "Z"`.
- A pick (`gear: [{"type": "body", "name": "g1 Gear"}]`) and `gear_id: "g1"` both name a gear for Mate Gear. Send one of them, not both.
- `edit` from a script needs `gear_id`. Its reply gives the gear's saved settings, with its position (`pos_x`, `pos_y`, `pos_z`) where the gear stands now: after an edit that moved it to fit new teeth, that is not where it was first made. To change the gear, run `create` with `gear_id` and the new values.


## Create Gear

Opens a dialog. Fill it in and run it. The gear appears in a new component named like `Spur m2 z20`. From the second gear on, the name ends in the gear's id (`Spur m2 z20 (g2)`), as does the name of any gear whose name another component already has. The dialog shows the preview while you work. A herringbone preview is shown as two halves and a double helical preview as two rows (two bodies). The final run joins them into one body.

From a script, call `plugin.run` with entry `create` and the keys from the "Parameters" table below (and read "Calling Gears from a script").

- Passing `gear_id` (for example `"g1"`) rebuilds that gear instead of making a new one. A rebuild keeps the gear's position and axis and ignores `pos_x`, `pos_y`, `pos_z` and `axis`. When they differ from where the gear stands (the position Edit's form shows), the reply warns (`placement_ignored`). A key the script leaves out is filled in before Gears runs: with where the gear stands, by the dialogs' helper (see "The ratio in the dialogs"), so it asks for nothing. In a design too large for that helper (over 37,000 bytes of gears data, about 60 to 70 gears, or over 400,000 bytes of placements, about 2,000 components of any kind) a left-out key gets its default instead (0 mm, axis `Z`); when all four are at their defaults Gears takes them as not asked, so the edit does not warn. The price: a script that sends `pos_x: 0, pos_y: 0, pos_z: 0, axis: "Z"` for a gear standing elsewhere gets no warning either (the gear still stays where it is). A gear cannot be moved by giving it another position; only a change of a meshing gear's teeth or profile shift moves it, to keep it in mesh (see "Editing linked gears").
- A rebuild that changes the type, module, tooth count or helix angle renames the gear's component to match, for example from `Spur m2 z20` to `Spur m2 z30`.
- A rebuild of a gear that is linked to others must keep its meshes whole: see "Editing linked gears".

### Ring gears and racks

Choose **Ring** or **Rack** as the `type`. The dialog then shows the tooth `form` (`straight` or `helical`, and for a ring also `herringbone`; the helix angle and hand appear for a helical or herringbone form), the ring's `ring_rim` or the rack's `rack_height`, and the shared tooth fields (module, teeth, pressure angle, face width, addendum, dedendum, backlash, position and axis). The centre fields (bore, keyway, hub, set screw, spokes or holes), the profile shift, the bore oversize, the tooth chamfer and the root fillet disappear: a ring gear or a rack has none of them.

- **A ring gear** (internal teeth) is an annulus: its teeth point inwards from a rim `ring_rim` mm thick outside its tooth roots. It turns on a revolute joint `<id> Axis` like a wheel. Its addendum is the depth of its teeth inside the pitch circle and its dedendum the depth of its spaces outside it, as for the pinion that meshes with it. It has 10 to 400 teeth; the rim is at least one module. Its component is named like `Ring m2 z60`. The reply's `dims` give `tip_diameter` (the inner circle of its tooth tips), `root_diameter` (the outer circle of its roots) and `outside_diameter`.
- **A rack** is a straight bar of teeth. Its length is `teeth` × pitch (π × module, measured along the rack; for a helical rack the transverse pitch), from its origin along its frame's +x: with `axis: "Z"` (the default) it lies along +X, its teeth face +Y and its width runs along +Z, so `axis` names the direction of its width, as it names a wheel's axis (`X`: the length along +Y, the teeth towards +Z; `Y`: the length along +Z, the teeth towards +X). It starts and ends in the middle of a tooth space, so tooth spaces lie at whole pitches from its start. `rack_height` is its whole height from the tooth tips to its back (at least 1 mm more than the teeth are deep). It has 4 to 200 teeth and may be at most 2000 mm long: that rule measures `teeth` × pitch only, so a helical rack, whose teeth lean along its length by its face width × tan(helix angle), can reach a little further. It slides on a slider joint `<id> Slide` along its length: a positive value moves it along +x. Its component is named like `Rack m2 z10`. The reply's `dims` give `pitch`, `length`, `height` and `pitch_line_height` (from the back).
- **Hand.** A ring's hand is the hand of its tooth spaces, which is the hand of the pinion that meshes with it (a right-hand ring takes a right-hand pinion). A rack's `hand` names its own teeth: a left-hand rack's teeth lean towards +x going up its width, and it meshes with a right-hand pinion.
- **Conventions** (checked on built bodies, see `docs/reference/commands.md`): a fresh ring has a tooth space centred on its frame's +x at its lower face, as a wheel has a tooth there; a positive joint value turns a ring anticlockwise seen from +axis; a rack's tooth spaces are centred at x = 0, p, 2p, ... with its reference line at y = 0, the tips at y = addendum × module.
- **Large rings.** A ring's flanks are built within 0.0015 × module of their exact shape (at least 0.001 mm, at most 0.0075 mm), slightly fuller: with the tighter fit used for wheels SolidCraft's kernel refused large rings. Below four times that backlash `create` warns `ring_fit` (a pinion may bind), so keep a ring's backlash at least that large: 0.012 mm at module 2, 0.03 mm at module 20 (the default 0.1 mm is far above). Should SolidCraft still refuse to build a gear's solid, the run fails with nothing changed and says so in words, with SolidCraft's message, suggesting a slightly different tooth count or a smaller module.

### Worms

Choose **Worm** as the `type`. A worm is a screw-like gear: its thread winds round it, and as it turns it pushes the teeth of a worm wheel at right angles to it, one tooth per turn for each thread. Create Gear makes the worm; its wheel is made by Mate Gear from it (Worm drive), so Create Gear does not offer the type Worm wheel.

The dialog shows the worm's own fields in place of the teeth and the width: `starts` (how many threads wind round it side by side, 1 to 4), `worm_diameter` (its pitch diameter: where its thread meets the wheel), `thread_share` (how much of the pitch the thread fills; the wheel's teeth fill the rest), `worm_length` (along its axis) and `hand`, besides the module (the axial module: the thread's pitch along the axis is π × module), the pressure angle, the heights, the backlash, the centre (bore, keyway, hub, set screw, nut trap; no spokes or holes) and the position. The defaults are a worm for a turntable drive, the one the dialog shows first:

| | Default | Why |
|---|---|---|
| Module | 2 mm | prints well with an ordinary 0.4 mm nozzle |
| Starts | 1 | the largest ratio (40 : 1 with a 40-tooth wheel), and the most likely to hold its wheel still |
| Pitch diameter | 20 mm (the dialog takes 10 × module; the schema's own default is 20) | room for a 5 mm motor shaft and a hub with a set screw |
| Pressure angle | 25° (20° for the other types) | stronger teeth on the wheel |
| Thread share | 0.45 | leaves the wheel's teeth a little more than half the pitch |
| Length | 40 mm | covers a 40-tooth wheel with some to spare |
| Backlash | 0.1 mm | as for the other gears |

The default worm has a lead (how far its thread advances in one turn) of 6.283 mm and a lead angle of 5.71°; the dialog's Pitch diameter field shows both as you type. Its component is named like `Worm m2 1 start` (`Worm m2 2 starts`). It turns on a revolute joint `<id> Axis` along its axis, which runs from its lower end (the position) along `axis` for its length. The reply's `dims` give `pitch_diameter`, `tip_diameter`, `root_diameter`, `lead`, `lead_angle` (degrees) and `length`. Refused, naming the field: the limits of [Limits](limits.md#worm-gears) (a pitch diameter outside 6 to 20 modules, a lead angle over 45°, a length of more than 20 leads, a bore that leaves less than 2 mm of core round it, which names the largest bore that fits); warned: a thread tip under 0.8 mm wide (`thin_thread_tip`).

**A worm wheel in Edit Gear.** A worm wheel made by Mate Gear is edited like any gear: its Edit form shows its teeth, width, `wheel_kind`, centre and print settings; its starts, pitch diameter and thread share are its worm's, and they are greyed with what the pair shares (type, module, pressure angle, hand, heights, backlash): edit the worm, and the wheel is made for it again. `wheel_kind` offers `strong` only when its worm has 1 start. What an edit of a worm or its wheel moves is in "Editing linked gears", under "A worm pair follows too".

## Mate Gear

Pick a gear made by Gears (or give its `gear_id`), choose how the new gear relates to it, and run. Mate Gear builds the partner in its own component, places it, and links it to the picked gear. Driving the picked gear's joint (`g1 Axis`) then turns the partner too.

While you change the partner's teeth (or its ratio, its type or the relation), the field you size it with shows the ratio of the pair and of the whole train it joins, updated as you type (see "The ratio in the dialogs" below).

Mate Gear always builds a new partner. It cannot link two gears that already exist: to link two existing gears, delete one of them and mate the other with a new partner of the same settings.

There are four relations.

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

**Worm drive** (`relation: "worm_drive"`) makes a worm and its wheel, at right angles, linked so that the worm drives (a wheel driven alone is held by the link).

- **A wheel for a picked worm**: you choose its teeth (`teeth`, 40 by default here: 40 : 1 with a one-start worm), or its `ratio` (wheel teeth per worm start), its width (`own_face_width` and `face_width`; by default half the worm's tip diameter, rounded to 0.5 mm: 12 mm for the turntable worm), `wheel_kind` and `angle`, and its centre. It copies the worm's module, pressure angle, hand, heights, backlash and thread.
- **`wheel_kind`**: `strong` (the default) calculates the wheel's teeth from the worm's thread, so they touch it along lines; SolidCraft takes from about 10 s to about 2 minutes to build one, so a preview shows the plain wheel in its place (the reply's `built` is `plain (preview)`, with the warning `strong_wheel_on_run`), and only Run builds the strong one, at exactly the place, phase and link the preview showed. The strong wheel is made for 1-start worms only: a worm of 2 to 4 starts gets the `plain` wheel when no kind is chosen (the dialog says why, and gives a script that leaves `wheel_kind` out the plain wheel as its default), and asking for the strong one is refused on `wheel_kind`. In a design whose gears data is too large for the dialog's helper (see "The ratio in the dialogs") SolidCraft fills a left-out `wheel_kind` with the schema's `strong`, which such a worm refuses: a script there gives `wheel_kind: "plain"`. `plain` is a helical gear whose helix is the worm's lead angle: quick to build, touching at points, and with a worm whose thread share is not 0.5 it has some play (`plain_wheel_play` names it).
- **A worm for a picked wheel**: a worm wheel whose worm is gone, or a helical gear made with Create without profile shift, whose helix angle a worm of 1 to 4 starts can take (its pitch diameter, starts × axial module / tan helix, must be 6 to 20 axial modules). You choose `starts` (1 by default) and `worm_length` (40 mm); the worm takes the wheel's tooth values (a helical gear's worm has thread share 0.5, a worm wheel's worm the thread the wheel was made for).
- **Placed**: the worm's middle on the wheel's mid-plane, the centre distance (worm pitch diameter + wheel pitch diameter) / 2 from it at `angle`, the axes at right angles; the partner's teeth turned (the `phase`) to fit where the picked gear has been turned to. A worm must cover the length of it the wheel's teeth reach (35.69 mm for the turntable pair), or the mate is refused (on the picked worm, or on `worm_length`).
- **Linked**: SolidCraft's gear link always has the worm first (`joint.gear {a: worm, b: wheel, ra: starts, rb: teeth}`), whichever was picked; Gears' own link keeps the picked gear as `a` (kind `worm`). Drive the worm's joint: one turn moves the wheel one tooth per start.
- **Refused**: a worm for a gear that another gear turns (a Mate partner, a crossed partner, or a gear on such a gear's shaft): SolidCraft lets a joint follow one link only and the worm must drive, so give the worm to the gear that drives the train (`gear g2 is turned by another gear, ...`); a picked wheel sized by ratio (`the wheel has its teeth: choose the worm's starts`, on `size_by`); a worm in any other relation (`a worm meshes only with its wheel: use Worm drive`; in this version no other gear shares a worm's shaft); a worm wheel meshing or crossed with anything but its worm (On the same shaft it may carry a gear of a type of its own); a wheel that already has its worm (`gear g2 already has its worm g1`); any other picked gear (`a worm drive needs a worm, or a helical gear or worm wheel to give a worm to`); a wheel outside the tooth count, width or backlash rules of [Limits](limits.md).
- A failed SolidCraft build cannot be caught by the plugin: should SolidCraft refuse a strong wheel the rules allowed, the whole run fails with SolidCraft's message and the design is as it was; choose the plain wheel or other values.

**Position angle.** `angle` is measured, in degrees, around the picked gear's axis from its reference direction to the partner's centre. The reference is the picked gear's own x direction as it was built, made square to the gear's current axis: +X for a gear on the Z axis (90° is +Y), +Y for a gear on the X axis (90° is +Z), +Z for a gear on the Y axis (90° is +X). For a gear that is tilted (a crossed partner), the built x is its x for the axis it was built on (its saved `axis`), with the part along its real axis (`axis_now`) taken away; if nothing is left of it, its built y is used. It does not change when the gear turns, so turning a gear before mating it does not move where the partner goes.

**Ratio.** `ratio` is partner teeth / picked teeth. It must land within 0.01 tooth of a whole number, so `1.3333` on a 30-tooth gear means 40 teeth. Otherwise it is refused, and the refusal names the two nearest ratios that give whole teeth: on a 20-tooth gear, 1.53 gives 30.6 teeth, and the refusal offers 1.5 (30 teeth) and 1.55 (31 teeth). The partner needs 4 to 400 teeth.

**Compound trains.** A gear on a shaft can be picked like any other. A partner that meshes with it is linked to the shaft's axis joint, so the whole train turns from one joint. For example: g1 (20 teeth), g2 on g1's shaft (18 teeth), g3 meshing g2 (40 teeth). Driving `g1 Axis` to 40° turns g2 with g1 and puts g3 at −18°.

### Mate Gear fields

Lengths are in mm, angles in degrees. "Applies when" says which field must be set for the field to count (see "Calling Gears from a script").

| Key | Meaning | Default | Limits | Applies when |
|---|---|---|---|---|
| `gear` | The gear to mate with (a body pick), or `gear_id` from a script | | one gear body | always |
| `relation` | `meshes`, `crossed`, `same_shaft` or `worm_drive` | `meshes` | | always |
| `type` | `same` (the picked gear's), `spur`, `helical`, `herringbone`, `double_helical`, `ring`, `rack` | `same` | meshes: the picked gear's type, or a ring or rack for a picked wheel; crossed: helical | `relation` is not `worm_drive` |
| `wheel_kind` | A picked worm's wheel: `strong` or `plain` | `strong` (`plain` for a worm of more than 1 start) | strong: 1-start worms | `relation` is `worm_drive` and the picked gear is a worm |
| `size_by` | `teeth` or `ratio` | `teeth` | in a worm drive, `ratio` only for a picked worm (a picked wheel has its teeth: refused) | `relation` is not `same_shaft` |
| `teeth` | Partner teeth | 20 (40 in a worm drive) | 4 to 400; a worm wheel 12 to 80 (17 at 20°) | `relation` is `same_shaft`, or `size_by` is not `ratio` (in a worm drive, only for a picked worm) |
| `ratio` | Partner teeth / picked teeth | 1 | above 0; whole teeth within 0.01 | `size_by` is `ratio` (and not `same_shaft`; in a worm drive, only for a picked worm) |
| `starts` | A picked wheel's worm: its starts | 1 | 1 to 4 | `relation` is `worm_drive` and the picked gear is a worm wheel or helical gear |
| `worm_length` | A picked wheel's worm: its length, mm | 40 | must cover the wheel's teeth | `relation` is `worm_drive` and the picked gear is a worm wheel or helical gear |
| `angle` | Where the partner sits around the picked gear, degrees | 0 | not used for a picked rack (greyed: the pinion stands along it by `rack_offset`) | `relation` is not `same_shaft` |
| `helix_angle` | The partner's helix angle | 20 | 0 to 45 | `relation` is `crossed`, or `same_shaft` with a helical, herringbone or double helical type of its own |
| `hand` | `right` or `left` | `right` | | as `helix_angle` |
| `side` | `above` or `below` the picked gear | `above` | | `relation` is `same_shaft` |
| `gap` | Space to the picked gear, mm | 0 | at least 0 | `relation` is `same_shaft` |
| `own_face_width` | Give the partner a face width of its own | off | not for double helical | `relation` is not `same_shaft` (in a worm drive, only for a picked worm's wheel) |
| `ring_rim` | The ring's rim outside its tooth roots, mm | 5 | at least one module | `type` is `ring` |
| `rack_height` | The rack's height from its tips to its back, mm | 12 | at least 1 mm more than the teeth are deep | `type` is `rack` |
| `rack_offset` | Where the pinion stands along a picked rack, from its middle, mm | 0 | must keep the contact on the teeth (see "Rings and racks in Mate Gear"); used only with a picked rack (greyed otherwise) | `relation` is `meshes` and `type` is not `ring` or `rack` |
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

### What Mate Gear replies

`{gear, component, body, joint, relation, link: {a, b, kind}, phase, partner, dims, warnings}`, where `partner` is the new gear's Create Gear parameters. Also:

- meshes: `centre_distance`, `ratio`, `working_pressure_angle` (degrees), `contact_ratio`; a ring pair the same (`ratio` positive: both turn the same way), its `dims` with the ring's `outside_diameter`; a rack pair `pitch_line_distance`, `travel_per_turn` (mm), `contact_ratio` and, for a rack partner, `rack_shift` (mm) instead of `phase`, for a pinion on a picked rack `rack_offset` and `phase`;
- crossed: `shaft_angle` (degrees, unsigned), `centre_distance`, `ratio`;
- worm drive: `centre_distance`, `shaft_angle` (90), `ratio` (wheel teeth / starts), `lead_angle` (degrees), `wheel_kind`, and for a new wheel `built` (`strong`, `plain`, or `plain (preview)`);
- same shaft: `lock` (its rigid joint) and `offset` (where its bottom face is, along the axis from the picked gear's), no phase. `joint` is the shared axis joint.

### What Mate Gear refuses

Nothing is built when a mate is refused. The message names the field to change. When a copied value is the cause, it names the field the dialog shows (for example `bore_type` for a copied bore that does not fit a small partner).

- **The pick:** a body not made by Gears; another placement (copy) of a gear's component; a gear whose saved data cannot be read; a gear whose axis joint is gone; a gear on a shaft that has lost its lock (`gear g2 has lost its lock g2 Shaft`); for the same-shaft relation, a shaft whose base gear (the one that owns the axis joint) cannot be read, so nothing can be locked to it (`the base gear g1 of gear g2's shaft cannot be read, so nothing can be locked to the shaft`; it is not refused when the damaged data still names the base gear's placement), or whose base gear is gone, for example its body was deleted by hand while its axis joint stayed (`the base gear of gear g2's shaft, which owned its axis joint g1 Axis, is gone or its saved data cannot be read, so nothing can be locked to the shaft: make a new gear with Create Gear and stack on that`). The pick refusals name `gear_id` when the gear was named by id and `gear` when it was picked in the model.
- **The ratio:** one that does not give a whole tooth count (see "Ratio"), or a count outside 4 to 400. When you size by ratio, a refusal of the tooth count it gives (the collision, tip clearance, contact ratio and crossed undercut rules below) is put on `ratio` and says which count it gave (`ratio 0.6 gives 12 teeth: ...`); sized by teeth, it is on `teeth`.
- **Type:** meshes with another type of gear (a spur gear meshes only with a spur gear, and so on); crossed axes with anything but two helical gears. The dialog offers only the relations, types and sizing that pass these rules (see "Only the choices that work"), so a script meets them only as SolidCraft's refusal (see "Calling Gears from a script").
- **Pairs that would collide.** Every parallel pair is checked as a 2D section through one tooth pitch before it is built. A pair whose teeth would touch is refused. The usual cause is a small pinion with too little profile shift: it is undercut, and the partner's tips run into its flank. The message says which gear: an unshifted 7-tooth pinion gives `the teeth of this pair would collide: the 7-tooth gear has too little profile shift and is undercut; use automatic profile shift on the 7-tooth gear`. The remedy: edit that gear to profile shift Auto before you mate it. The partner always gets its own Auto shift.
- **Shifts that do not fit together:** shifts too negative to mesh without play ("use less negative shift"), or too large ("use less shift"); tips that would reach into the other gear's root (tip clearance at or below 0); a contact ratio under 1.
- **Crossed pairs:** crossed pairs cannot use profile shift, so both gears must be free of undercut without it. A picked gear with too few teeth for its helix angle is refused, whatever its shift, naming the least tooth count that works (`gear g1 has too few teeth for a crossed mate at helix angle 20°: crossed helical gears cannot use profile shift, and without it 12 teeth are undercut; use at least 15 teeth`): rebuild it with that many teeth, or mate it on a parallel axis. A picked gear with enough teeth but a profile shift of its own (Manual) is refused too: give it profile shift None. A partner with too few teeth to go without shift is refused the same way (the message names the least tooth count). Helix angles and hands that would put the shafts parallel (shaft angle under 1°: use Meshes with instead). These refusals of the picked gear name `gear_id` when it was named by id and `gear` when it was picked.
- Any value of the new gear that Create Gear would refuse (see [Refusals](limits.md#refusals)).

### Overlap warnings (Mate Gear and edits)

- **Overlaps a gear** (`overlaps_gear`): the new gear's bounding cylinder (its tip radius, from its lower face to the top of its hub) reaches into the bounding cylinder of another gear. Mate Gear compares the new gear with every readable gear except the gear it was mated with (for a crossed partner too; a gear whose placement cannot be read is left out). On parallel axes the cylinders overlap when their spans along the axis overlap and their centres are closer than the two tip radii. Where the axes are not parallel (a crossed partner and a third gear), the two cylinders' bounding spheres are compared: this never misses an overlap, but it can warn about two gears that only come close. The gear is still made. Move it with another `angle`, or delete it.
- An edit gives the same warning for a gear it newly runs into: see "Editing linked gears".

## Edit Gear

In the app: pick the gear's body (click it in the model, then run Edit Gear). The dialog opens with that gear's settings. Change them, and the gear is rebuilt in place, keeping its component, joint, position and links; a new tooth count or profile shift on a gear that meshes moves the gears it meshes with to fit (see "Editing linked gears"). For a gear that meshes, the Teeth field shows the ratio of each of its pairs and of its train with the teeth you type (see "The ratio in the dialogs").

From a script: edit only works with `gear_id`, for example `{"gear_id": "g1"}`; a pick works only in the app. The script form only replies with the gear's saved settings and a note. To change a gear from a script, run `create` with `gear_id` and the new values.

### Editing linked gears

A gear linked by Mate Gear may change what keeps its meshes and its shaft whole. Its tooth count and its profile shift set the distance to each gear it meshes with, so a change of either moves those gears to fit (below). Everything that both gears of a mesh must share is refused before anything is built, naming the mate (`gear g1 meshes with g2, so its module cannot change; ...`). The rules apply at both ends of a link.

| Change | Meshing on a parallel axis | Meshing on a crossed axis | On a shaft only |
|---|---|---|---|
| Type, module, pressure angle, helix angle, hand, addendum, dedendum, backlash | refused | refused | allowed (the shaft gears do not mesh) |
| Teeth, profile shift (its effective value) | allowed: the gears move to fit (below), and every pair the gear is part of is checked as Mate Gear checks a new pair | refused | allowed |
| Groove width (double helical) | refused | | allowed |
| Form of a ring or rack (straight, helical, herringbone) | refused | | |
| A rack's tooth count (its length) | allowed while each pinion stays over it, its contact on the teeth through one tooth of travel either way, where it now stands; nothing moves | | |
| A ring's rim, a rack's height | allowed | | |
| Face width | spur and helical wheels, straight and helical rings and racks: allowed while it keeps at least 1 mm of overlap along the axis with each mate (a helical rack also keeps each pinion over its slanting teeth), and while a helical pair keeps a contact ratio of at least 1; herringbone and double helical, and a herringbone ring: refused (the halves or rows must stay matched) | allowed while the contact point stays at least 1 mm inside the teeth | allowed unless it grows into a neighbour on the shaft; a changed gap is built and warned (`shaft_gap`) |
| Hub height | allowed | allowed | as face width |
| Bore, keyway, hub, set screw, nut trap, spokes or holes, bore oversize, tooth chamfer (spur), root fillet | allowed | allowed | allowed |

**A new tooth count or profile shift moves the train.** Each link has a direction: its `a` is the gear that was picked in Mate Gear (the parent), its `b` the partner Mate Gear built. The gears that turn on one axis joint (a gear and the gears stacked on its shaft) move as one. When gear X changes:

- X is rebuilt with its new teeth, as any edit rebuilds it.
- X's parent stays where it is. X (with its shaft) moves along the line of centres, in the direction it lies in now, to the new centre distance, and is turned to mesh with its parent. A pinion on a rack moves at right angles to the rack to its new pitch line distance.
- Each gear X is the parent of moves along its present line of centres, from X's new place, to the new distance, and is turned to mesh with X (a rack beside X moves away from it and slides along its length to mesh).
- Every gear further down (their partners, theirs, and the gears on the same shafts) moves by the same move as the gear above it, and turns as its link drives it from the turn of the gear above, so every pair down the train stays in mesh.
- Nothing else moves; X's links take the new ratio (`joint.gear`, or `joint.rack_pinion` with the pinion's new radius) where the gears now stand.
- Each pair X is part of is checked as Mate Gear checks a new pair (colliding teeth, contact ratio, a ring too small, a rack too short for the pinion where it stands; a helical pair's contact ratio counts its overlap over only the length the two share, as for a width edit); a change that fails is refused naming the partner (`with this change gear g1 no longer meshes with gear g2: the teeth of this pair would collide: ...`), before anything is built or moved.

The reply then also gives `moved` (each gear that moved, with `origin_now`, the centre of its lower face where it now stands) and `links` (X's links as List gives them, with their new `centre_distance` or `pitch_line_distance` and `ratio`). One Undo undoes the whole edit, moves included. For example, in a train g1 (spur m2 z20) – g2 (z20, at x 40) – g3 (z38, at x 98): g3 changed to 30 teeth moves to x 90; g2 changed to 30 teeth moves to x 50 and g3 with it to x 118; g1 changed to 12 teeth (Auto shift 0.298) stays, and g2 moves to the working distance 32.561, g3 with it.

What the move cannot do is refused, saying what to do instead:

- a gear with a crossed mate keeps its teeth and shift (`gear g1 meshes with gear g2 on a crossed axis, so its teeth cannot change: ...`: delete the crossed partner's component, change the gear and mate again). A crossed partner further down the train is moved by the same move as the gear it meshes with and turned by its link's ratio, as any other (checked on real solids: `edit-follow-crossed-below`);
- a loop: the gears meshing on from the edited gear lead back to one of them, or a gear further down is driven from two gears (`gear g3 is driven from two gears, g2 and g1, so two chains of meshing gears reach it (a loop) ...: delete one of them first`). Mate Gear never makes one, and SolidCraft 0.52.0 refuses the links one would need (a joint follows one link at most, and no links may drive round in a circle), so the plugin's data can hold one only if they were changed by other means;
- a gear that would have to move but cannot: its saved data cannot be read, its placement cannot be found, its lock to its shaft is lost, its link is of a kind this version does not know, or its joint was changed by hand so that it is no longer held at a point of the design's origin (`gear g4 would have to move to fit this change of gear g2, but its joint g4 Axis is not held at a point of the design's origin as Gears made it (it was changed by hand): put the joint back, or delete gear g4's component and mate again, or leave gear g2's teeth as they were`). Every joint is read and checked before any is moved, so a refused edit moves nothing (and a plugin run that fails halfway leaves nothing behind: SolidCraft discards all of its edits);
- more than 130 SolidCraft calls to move the gears: one per axis joint to move (each gear further down, a shaft counting once) and one per link of the edited gear to make again: `this change of gear g1 would move or turn 66 gears' axes and make its 66 links again, more than the 130 one edit may (each is a SolidCraft call): delete some of the gears beyond it (they can be mated again), or leave its teeth as they were`. The limit keeps an edit under 200 calls, the margin the plugin keeps below the 256 a plugin run may make: the worst shapes at the limit (a chain of 129 gears beyond the edited one, or a star of 65 partners round it, the edited gear with a hub, set screw, nut trap, keyway and spokes, renamed, a manual page removed first) took 188 calls in the tests; a real edit moving 100 gears of a chain took 1.5 s.

**A worm pair follows too.** A worm and its wheel (a `worm` link) keep what they share: type, module, pressure angle, hand, addendum, dedendum, backlash and thread share, on either gear (`gear g1 is the worm of wheel g2, which is made for it, so its backlash cannot change; ...`). A worm wheel's starts and pitch diameter are its worm's (`edit worm g1 and the wheel is made for it again`), and a helical gear made with Create that a worm meshes with keeps its helix angle (the worm's lead angle). What may change moves the pair so that it stands as Mate Gear would place it, the worm's middle on the wheel's mid-plane, and turns the moved gear to mesh:

- **The wheel's teeth**: the gear that was mated (the link's `b`) moves along the common perpendicular of the two axes to the new centre distance (worm pitch diameter + wheel pitch diameter) / 2; the link takes the new ratio, worm first. The turntable wheel of 40 teeth given 50 moves 10 mm further out (centre distance 60, ratio 50).
- **The worm's pitch diameter or starts** (its thread): the wheel's helix is the worm's lead angle, so the wheel is rebuilt for the new thread in the same run, where it stands after the move (a strong wheel takes about 10 s to about 2 minutes again, and SolidCraft about 55 s more to move it: the turntable wheel's new thread took 105 to 107 s; a preview shows the plain wheel, as for Mate Gear), and the reply gives `rebuilt` and the warning `wheel_rebuilt` with the time (`the strong wheel is calculated again and moved (about 105 s)`). The turntable worm given a pitch diameter of 24 moves its wheel 2 mm out (centre distance 52, lead angle 4.76°). A strong wheel is made for 1-start worms only, so a worm given 2 to 4 starts has its strong wheel rebuilt as the plain wheel, warned `wheel_made_plain` (with `plain_wheel_play` when the worm's thread share is not 0.5; moving the strong wheel that was there still takes about 55 s, which `wheel_rebuilt` says). A worm given 1 start again keeps its plain wheel, warned `wheel_stays_plain`: choose Strong on the wheel with Edit Gear to have it calculated again. Refused, on the field changed: a worm that drives more than one wheel (each would be rebuilt: delete all but one wheel), a wheel that also meshes with another gear (that gear's helix would no longer match: `wheel g1 also meshes with g3, whose helix angle must match the wheel's: ...`), a gear on the wheel's shaft that meshes on (the wheel's move would carry that train), a helical gear made with Create that the new thread does not fit (its helix angle and module stay), and a wheel the new thread's rules refuse (its width, its teeth), naming why.
- **The worm's length, the wheel's width**: an edit keeps a gear's lower face, so one of the two moves to keep the worm's middle on the wheel's mid-plane, and turns to mesh: the gear that was mated (the link's `b`) moves along the other's axis when the other changes (a picked worm made longer moves its wheel along the worm's axis), and along its own axis when its own length or width changes (the turntable wheel made 15 wide moves 1.5 mm back along its axis and is calculated with 5 planes; a worm made for a picked wheel, made longer, moves along its own axis). A strong wheel that moves takes SolidCraft about 55 s (warned `strong_wheel_moved`; the turntable's worm made 60 long took 70 to 75 s), and an edit of a strong wheel itself calculates it again where it now stands (warned `strong_wheel_rebuilt`; built after its move, which then adds nothing: the turntable wheel given 50 teeth took 63 s, quoted 60 s; made 15 wide 68 s, quoted 90 s). The worm must still cover the length its wheel's teeth reach (`a worm 30 mm long does not cover wheel g2, whose teeth reach 35.69 mm of it: make it at least 35.69 mm long`), and a wheel may be at most 0.7 times its worm's tip diameter wide (see [Limits](limits.md)).
- **The wheel's kind** (`strong` or `plain`): rebuilt in place; the two stand and mesh alike.
- **Beyond the pair**: the gears on the wheel's shaft and the gears meshing on from them move with the wheel (its teeth, width, or its worm's length changed) and turn as their links drive them; an ordinary gear there is edited as anywhere else (checked on real solids: `edit-follow-worm-train`). No worm pair lies further down a train than another gear: SolidCraft's gear links all start at the worm, whose joint follows no other link.

Each wheel rebuilt counts 60 SolidCraft calls of the 130 a move may make (the heaviest strong wheel's rebuild takes 56), and an edit of a strong wheel itself counts 10 more. In the tests, a new pitch diameter for a worm whose strong wheel has 80 teeth, 16 mm wide, with every centre feature, took 83 calls, and that wheel given 79 teeth with 118 gears moved beyond its shaft (the limit) and a manual page shown took 189 (without the 10 it took 199 with 128 gears: too near the 200 the project keeps as its margin).

**Scripted edits of a worm pair** send every value as the `edit` reply's `params` give it (`gears.edit {"gear_id": ...}`): a wheel's `pressure_angle` (25 for the turntable; the schema's default of 20 would change it, and a wheel's pressure angle cannot change), and the stored `worm_diameter` and `module`. A worm made for a picked helical gear stores them derived from the gear's (a pitch diameter of 19.99999665679075 for 20); a value within 0.000001 of the stored one is taken as unchanged, anything further as a change (a new thread, which a helical gear's worm cannot take).

**Where a moved gear stands.** Edit's form (and the scripted `edit` reply's `params`) shows the gear's position where it stands now, the centre of its lower face, so a moved gear shows its new place; run unchanged, the edit moves nothing and warns nothing. A rebuild compares the `pos_x`, `pos_y`, `pos_z` it is given with that place: a script that still sends a moved gear's old position gets `placement_ignored` and the gear stays where it stands. The saved position does not change when a gear moves: it is where the gear was built, where its teeth sit inside its component (its joint moved it), as for a gear turned on its joint or a slid rack. List's `spec` gives that saved position; List's `origin_now` gives where the gear stands.

A gear with several kinds of link follows each rule. A link of a kind this version does not know (from a later version) counts as a mesh. A gear whose axis joint (or a rack's slider) has a SolidCraft gear link or rack and pinion link that no saved link explains (`untracked_links` in List) keeps its teeth and shift (a rack its tooth count too, since no pinion is known to stay over it, and no partner is known to move); the refusal names the link and says to delete it or to mate again. A neighbour on the shaft is never moved along the shaft: growth into it is refused (`face_width`, or `hub_height` when the hub grew). The gears on a shaft are the gears that turn on the same axis joint, so a gear stacked two up still counts after the gear between was deleted. A link that SolidCraft no longer holds (see "List") no longer locks anything. A gear whose own `<id> Shaft` lock is gone is on no shaft: it is not checked against the gears it was stacked with, and the other gears on the shaft do not count it. A refused profile shift names `profile_shift_mode` unless the new mode is manual.

A gear's type cannot change to or from a rack (a rack slides on a slider joint, every other gear turns on a revolute joint: create a new gear instead), nor, on a shaft, to or from a ring. A change of a meshing gear's tooth profile (root fillet, tooth chamfer), of its face width, of its teeth or shift, or of a rack's tooth count is checked again against each parallel mate (wheel, ring or rack, by the same check Mate Gear used) and refused if the pair no longer meshes. A helical pair narrowed until its contact ratio falls under 1 is refused on `face_width` (`... would mesh with a contact ratio of 0.90, under 1: the face is too narrow for the teeth to overlap enough at this helix angle ...`). An edit keeps the gear's lower face, so narrowing the wider gear of a pair can leave the two sharing less than the narrower face: the contact ratio counts the overlap of the teeth over only the length they share. A rack shortened until it cannot keep its pinion in mesh wherever the pinion stood is refused naming the least tooth count (`a rack of 5 teeth (31.42 mm long) is too short to keep gear g1 in mesh through one tooth of travel wherever it stands: use a rack of at least 6 teeth`); one that could hold the pinion elsewhere says where the pinion would have to stand (an edit of the rack never moves it). The checks of one edit share one work budget, so that no edit can run the plugin out of its time: a gear whose partners together take too long to re-check (large gears of several hundred teeth without backlash, for example a 400-tooth gear of module 1 with backlash 0 and two 400-tooth partners) is refused with nothing changed, naming the partners whose re-checks were costly (`this change cannot be checked: gear g1's partners g2 and g3 together take longer to re-check than one plugin run may ...`). The way out: leave the value as it was, or delete the components of every gear meshing with it (the refusal names them; its backlash cannot change while it meshes, and deleting only a gear's body leaves SolidCraft's link, which still locks it), give the gear some backlash with Edit Gear (the default 0.1 mm makes the checks quick), and mate again: a new partner copies the picked gear's backlash. This holds for wheels, ring gears and racks alike. A gear so extreme that it is valid only without backlash (some module 0.3 gears with tall teeth) cannot take this way out. A single pair that alone takes too long is refused as `too large a pair to re-check within a plugin run`. An edit that makes the gear's bounding cylinder (see "Overlap warnings") reach into a gear that is not one of its mates (a gear it meshes with) and not on its shaft is built and warned `overlaps_gear` (`gear g3 now overlaps gear g1`; for example a gear meshing with a shaft gear, widened into the gear at the other end of the shaft). It is never refused for this. An overlap that was there before the edit, with the old settings, is not reported again.

A linked gear or shaft neighbour whose placement cannot be found in the design makes the edit refuse (`the placement of gear g2, linked to gear g1, cannot be found`, on `gear_id`). A gear that is neither linked nor on the shaft is then simply not checked.

## The ratio in the dialogs

Mate Gear and Edit Gear show the ratio of the gears while you change them, in the hint of the field you size the gear with: Teeth, or Ratio when Mate Gear sizes the partner by ratio. It is worked out again as you type, from the gears and links saved in the design and the values in the dialog; nothing is built for it.

- **Mate Gear:** `This pair: 38 : 20 = 1.9 : 1`, the partner's teeth to the picked gear's, then the same as turns: the picked gear turns 1.9 times for each turn of the partner. Sized by ratio, it starts with the teeth the ratio gives (`Partner: 38 teeth`), as teeth are whole numbers; a ratio that gives no whole number of teeth shows Mate's refusal with the nearest ratios that do. A rack partner shows how far it moves for each turn of the picked gear, and a gear on the same shaft that it turns with it. A pair Mate would refuse (a ring gear or a rack on a crossed axis, a crossed partner that is not helical, a ring gear for a picked ring, a rack or ring gear with a picked rack) shows Mate's refusal, though the dialog no longer offers those choices. A tooth count that is cleared, not whole or out of range shows nothing.
- **Worm drive:** the pair reads wheel teeth : starts, then in words: `This pair: 40 : 1, the worm turns 40 times for each turn of the wheel` (`40 : 2 = 20 : 1, the worm turns 20 times ...` for 2 starts), on Teeth (or Ratio) for a picked worm and on Starts for a picked wheel, whose worm is sized by its starts. The fields the picked gear sets are greyed and say so (`Set by the picked wheel`: Teeth, Wheel, the wheel's width; `Set by the picked worm`: Starts, Length), and a picked wheel is sized by its worm's starts only (Ratio is not offered). For a picked worm the Wheel field says how long Run takes to calculate the strong wheel (`Run calculates the strong wheel, about 50 s for 40 teeth; the preview shows the plain one`).
- **Edit Gear:** a line for each pair the gear meshes in, with the teeth in the dialog: `Pair g2 → g3: 30 : 20 = 1.5 : 1`; at most 3, then `and N more`, so the train's lines always follow. A worm's lines are on Starts (it has no Teeth field), with the starts in the dialog, followed by what a new thread does to its wheel (`Wheel g2 is calculated again for the new thread and moved: about 105 s`, or `Wheel g2 is rebuilt as the plain wheel: ...; about 55 s`); a new length says how long its strong wheel takes to move (on Length), and a strong wheel's own new teeth or width how long it takes to calculate again. A gear whose partners a new tooth count moves ends its line with `A new tooth count moves the partners to fit`. A gear with no mesh shows nothing, and neither does Create Gear for a new gear, except for a worm: its Pitch diameter shows the lead and lead angle (`Lead 6.283 mm, lead angle 5.71°`) and takes 10 module as its default (20 mm at module 2; a value you typed is kept).
- **The whole train:** `Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1`, from the gear the train was mated from to its last gear, and, for a train with one last gear, `g1 turns 1.9 times for each turn of g3` (said the other way round when the last gear turns faster, so the number is at least 1). A gear in mesh between two others (an idler) changes the direction, not the ratio; gears on one shaft turn together, so a compound train multiplies its pairs. A pinion and its ring turn the same way, two external gears opposite ways; across a crossed pair the direction depends on the hands and is not said. A rack at the end gives the mm it moves per turn. A train that branches has one line per last gear, at most 6, then `and N more`. A gear on a shaft with nothing mated on it turns with its shaft and is not a last gear.

The hint is one line of at most 1024 bytes; SolidCraft does not take a line break in it. A hint that has nothing to say is emptied, so an earlier one does not stay. The same ratios are in List's reply (`trains`).

The hint follows the gears and links as saved in the design. A gear whose component or body was deleted by hand, and a link SolidCraft no longer holds, still count until the next Create Gear, Mate Gear or Edit Gear saves the design's gears again; List checks them against the design and is the one to trust (checking them in the dialog would mean reading every component, body and joint on each change). A gear record or link that cannot be read is left out, in gears data of at most 18,500 bytes (half the limit below, as finding it means reading the data twice); in larger gears data one unreadable record leaves the dialogs without a ratio.

In a design whose gears data is larger than 37,000 bytes (about 60 to 70 gears) the dialogs show no ratio, so that working it out stays well inside what SolidCraft lets a dialog's helper use; List still gives it.

## Only the choices that work

The dialogs offer only what will work in the situation at hand, and grey out, saying why, what does not apply or may not change. A refusal after Run is left for what cannot be known before (a number out of range, a pair the checks find colliding).

- **By the dialog's own fields** (the same rules in a script): Mate Gear offers a ring or rack partner only for Meshes with, and on a crossed axis only a helical partner (or the picked gear's type); a rack partner is sized by its teeth, not by ratio. Edit Gear offers a worm wheel the strong wheel only for a worm of 1 start (`plain` otherwise, and as its default).
- **Mate Gear, by the picked gear:** only the relations it can take (a worm: Worm drive alone; a worm wheel: Worm drive, unless it has its worm, and On the same shaft; a ring gear or a rack: Meshes with; a spur, herringbone or double helical gear: no crossed axes and no worm; a gear another gear turns: no worm, as the worm must drive), only the partner types that mesh with it, Ratio only where it can size the partner (not for a picked rack, nor for a picked wheel's worm), and the strong wheel only for a 1-start worm with a backlash of at least 0.1 mm (else the plain wheel alone, and why). The relation, type and sizing say in their hint why the others are left out. Worm drive greys what the picked gear sets (see "The ratio in the dialogs"), Angle is greyed for a picked rack and Offset along the rack for any other gear. With nothing picked nothing is narrowed or greyed.
- **Edit Gear, for a gear that is linked:** every value it shares with the gears it meshes with is greyed, with the edit rule's reason (`Gear g1 meshes with g2, so its module cannot change; ...`; a worm and its wheel: `Gear g1 is the worm of wheel g2, which is made for it, so its backlash cannot change; ...`); Teeth and profile shift stay open, as they move the partners. Type offers only the types the gear may become (never a worm wheel; not to or from a rack; no ring or worm on a shaft) and is greyed when it may become none.
- **Create Gear:** the type Worm wheel is not offered (Mate Gear makes it from its worm).

The lists follow the gears and links as saved in the design, as the ratio does; in a design too large for the dialog's helper (below) nothing is narrowed or greyed, and Gears' own refusals remain. How the app draws a greyed field and a shortened list has not been seen here (checked headless only).

## List

Lists the gears in the design with their ids and settings, and the links between them. It changes nothing.

- `gears`: each gear's `gear` (id), `component`, `body`, `joint` and `spec` (its Create Gear parameters, as saved). A gear on a shaft lists the shared axis joint (the base gear's) as its `joint`. Each gear also gives where it stands now, read from its placement: `axis_now` (its axis direction, `[x, y, z]`) and `origin_now` (the centre of its lower face). It also gives `shaft_of`, the id of the gear whose axis joint turns it: its own id for a gear with its own axis joint, and also for a stacked gear whose lock is gone (it is on no shaft any more); the base gear's id for a gear stacked on a shaft; `null` if no gear owns that joint any more. Turning a gear on its joint changes neither `axis_now` nor `origin_now`. A rack also gives `along_now`, the direction it runs in now (its frame's x): a rack made by Mate Gear is turned by its placement, so its saved `axis` does not say which way it lies, and sliding it moves `origin_now` along `along_now`. A crossed partner's `axis_now` is its real, tilted axis. When a gear's placement cannot be found, `axis_now` and `origin_now` are `null`; `list` still answers. The scripted `edit` reply returns the saved Create Gear fields except the position, which is `origin_now` (rounded to 1e-9 mm), as Edit's form shows it.
- `links`: each link `{a, b, kind}`, where `kind` is `gear` (meshing on parallel axes), `internal` (a pinion and its ring gear), `rack` (a pinion and a rack), `crossed` (meshing on crossed axes) or `shaft` (`b` is on `a`'s shaft); `a` is the gear that was picked. A `gear` link also gives `ratio` (teeth of b / teeth of a) and `centre_distance`; an `internal` link `ratio` (positive: both turn the same way) and `centre_distance`; a `rack` link `pitch_line_distance` and `travel_per_turn` (mm the rack moves for one turn of the pinion), whichever of the two is `a`; a `crossed` link gives `ratio`, `centre_distance` and `shaft_angle` (degrees); a `worm` link (a worm and its wheel, either one `a`) gives `ratio` (wheel teeth / starts), `centre_distance`, `shaft_angle` (90), `lead_angle` (degrees) and `wheel_kind` (`strong` or `plain`; a helical gear made with Create is `plain`). A `shaft` link has nothing more. The numbers are left out when either gear's saved data cannot be read. A `gear` link's `centre_distance` is `null` when the saved pair has no working distance (profile shifts too large or too negative to mesh without play).
- `lost_links` (only when there are some): links the design no longer holds. A `gear` or `crossed` link is lost when SolidCraft's gear link between the two joints is gone, and a `shaft` link when the gear's lock joint is gone. The next Create, Mate or Edit saves the design without them.
- `dropped`: gears whose component or body is gone. Their links go with them.
- `trains`: each gear train, a set of gears joined by links with at least one mesh, as `{root, ends}`. The `root` is the gear the train was mated from (no link's `b`; a worm drives its wheel, so a train with a worm pair is read from the worm whichever of the two was picked); `ends` has one item per last gear (no link's `a`): its `gear`, its `ratio` (turns of the root for one turn of that gear; an idler drops out, gears on one shaft count once), its `direction` (`same` or `opposite` as the root, `null` when a crossed pair or a rack is on the way), and `text`, the same in words (`g1 → g3: 1.9 : 1, g3 turns the same way as g1`). A rack at the end gives `travel_per_turn` (mm it moves per turn of the root) instead of a ratio; a rack at the root gives `travel_per_turn` too (mm of the rack per turn of that end gear).
- `untracked_links` (always given, empty when there are none): SolidCraft gear links between the axis joints of Gears gears (gears in the data, or a gear deleted by hand, by its joint's name `<id> Axis` or `<id> Shaft`) that no saved link explains, for example the link left behind by a gear deleted by hand. Each item gives the two `joints`, the `gears` they belong to, and the link's `ratio` (as SolidCraft gives it); a rack and pinion link (a rack's `<id> Slide` and a pinion's axis) gives `coupling: "rack_pinion"` instead of a ratio, which would be mm per degree, not a turn ratio. `list` only reports them; see "Things worth knowing" to remove one.
- `unreadable`: a gear whose saved data cannot be read (damaged, or written in a shape this version does not know), with the reason. It is kept in the design as it is, and the other gears work as usual. Only editing, rebuilding or mating that gear is refused. A link that cannot be read is listed under `unreadable_links`, only when there is one.

A gear saved with a value a later version no longer accepts still loads and lists. The limits apply when you apply an edit.

## The manual

The manual (`manual`) is described in the README: [The manual](../README.md#the-manual).

## Parameters

The Create Gear fields. Lengths are in mm, angles in degrees. "Applies when" says which field must be set for the field to count.

| Key | Meaning | Default | Limits | Applies when |
|---|---|---|---|---|
| `type` | Gear type: `spur`, `helical`, `herringbone`, `double_helical` (two helical rows of opposite hand with a groove between them), `ring` (a ring gear, internal teeth), `rack`, `worm`, `worm_wheel` (made by Mate Gear from its worm: Create Gear offers it only to edit a wheel) | `spur` | | always |
| `form` | A ring's or rack's tooth form: `straight`, `helical`, `herringbone` (rings only) | `straight` | | `type` is `ring` or `rack` |
| `module` | Tooth size (pitch diameter / teeth), mm; for a worm and its wheel the axial module (the thread's pitch along the worm is π × module) | 2 | 0.3 to 20; a worm's axial module 1.25 to 5 | always |
| `starts` | A worm's threads, side by side; the wheel turns one tooth per start for each turn of the worm | 1 | 1 to 4; the strong wheel 1 only | `type` is `worm` or `worm_wheel` |
| `worm_diameter` | A worm's pitch diameter, where its thread meets the wheel, mm | 20 (the dialog: 10 × module) | 6 to 20 axial modules; the lead angle at most 45° | `type` is `worm` or `worm_wheel` |
| `teeth` | Number of teeth | 20 (a worm wheel 40) | 4 to 400; a ring 10 to 400, a rack 4 to 200 (its length is teeth × pitch, at most 2000 mm); a worm wheel 12 to 80 (17 at 20°) | `type` is not `worm` (a worm has `starts`) |
| `pressure_angle` | Pressure angle, degrees | 20 (25 for a worm) | 14.5 to 30 | always |
| `thread_share` | How much of a worm's axial pitch its thread fills at the pitch diameter; the wheel's teeth fill the rest | 0.45 | 0.4 to 0.5; a thread tip under 0.8 mm is warned | `type` is `worm` or `worm_wheel` |
| `face_width` | Gear thickness along the axis, mm | 10 (a worm wheel: half its worm's tip diameter, to 0.5 mm) | above 0, at most 500; the teeth may twist at most 4 turns over the width (over one half for herringbone, over one row for double helical); a worm wheel at most 0.7 times its worm's tip diameter, and a strong one wider than 12 mm at least 17 teeth | `type` is not `worm` (a worm has `worm_length`) |
| `worm_length` | A worm's length along its axis, mm | 40 | at most 20 leads; it must cover the length of it the wheel's teeth reach | `type` is `worm` |
| `wheel_kind` | A worm wheel's kind: `strong` (teeth calculated from the worm's thread, hollowed tops; 1-start worms only) or `plain` (a helical gear at the worm's lead angle) | `strong` (`plain` for 2 to 4 starts) | strong: backlash at least 0.1 mm | `type` is `worm_wheel` |
| `helix_angle` | Tooth slant, degrees | 20 | 0 to 45 | `type` is `helical`, `herringbone` or `double_helical`, or a ring or rack whose `form` is `helical` or `herringbone` |
| `hand` | `right` or `left`; for herringbone and double helical, the hand of the lower half or row (the other has the opposite hand); for a ring the hand of its spaces (the pinion's), for a rack the hand of its own teeth (it meshes with a pinion of the opposite hand); for a worm the hand of its thread (its wheel takes the same) | `right` | | as `helix_angle`, or `type` is `worm` or `worm_wheel` |
| `groove_width` | Width of the groove between the two rows, mm; `face_width` is the total, each row is (face width - groove width) / 2 | 3 | at least 0.5; each row at least 1 mm wide | `type` is `double_helical` |
| `profile_shift_mode` | `none`, `auto` or `manual`. Auto shifts the teeth to avoid undercut on small gears | `auto` | | `type` is not `ring`, `rack`, `worm` or `worm_wheel` (they have no shift) |
| `profile_shift` | Shift amount (fraction of module) | 0 | -0.6 to 1 | `profile_shift_mode` is `manual` |
| `addendum` | Tooth height above the pitch circle, in modules | 1.0 | above 0, at most 1.5; the tip circle must be outside the base circle | always |
| `dedendum` | Tooth depth below the pitch circle, in modules | 1.25 | at least the addendum + 0.1, at most 2; the root circle must stay outside the centre, and the tooth spaces must not close above it | always |
| `ring_rim` | A ring gear's rim outside its tooth roots, mm | 5 | at least one module; the ring at most 2000 mm across | `type` is `ring` |
| `rack_height` | A rack's whole height from its tooth tips to its back, mm | 12 | at least the tooth depth (addendum + dedendum) × module + 1 mm | `type` is `rack` |
| `bore_type` | `none`, `round`, `d` (D shaft) or `hex` | `round` | | `type` is not `ring` or `rack` |
| `bore_diameter` | Bore size (across flats for hex), mm | 5 | above 0; the bore plus `bore_oversize` must leave at least 1 module of material below the root circle (a worm: a core wall of at least 2 mm under its thread's root). A hex bore counts by its corners (across flats + oversize, times 2/√3) in this and every other size rule | `bore_type` is not `none` |
| `d_flat_depth` | Depth of the flat on a D bore, mm | 0.5 | above 0, below half the bore diameter | `bore_type` is `d` |
| `keyway` | Cut a keyway | off | | `bore_type` is `round` |
| `keyway_width` | Keyway width, mm | 2 | above 0, below the bore diameter | `keyway` is on |
| `keyway_depth` | Keyway depth, mm | 1 | above 0; the keyway must end at least 1 mm inside the hub, or without a hub at least 1 module below the root circle | `keyway` is on |
| `hub` | Add a hub on one side | off | | `type` is not `ring` or `rack` |
| `hub_diameter` | Hub diameter, mm | 12 | more than bore + 2 mm; at most the root diameter | `hub` is on |
| `hub_height` | Hub height above the gear, mm | 6 | above 0 | `hub` is on |
| `set_screw` | `none`, `M3` or `M4` radial hole through the hub | `none` | hub at least screw diameter + 3 mm high | `hub` is on |
| `nut_trap` | Add a nut pocket for the set screw | off | hub wall at least nut thickness + 2 mm, and the nut's slot must stay inside the hub (a wider hub) | `set_screw` is `M3` or `M4` |
| `body_style` | `solid`, `spokes` or `holes` | `solid` | | `type` is not `ring`, `rack`, `worm` or `worm_wheel` |
| `body_count` | Number of spokes or holes | 5 | 3 to 12 | `body_style` is `spokes` or `holes` |
| `rim_thickness` | Rim width outside the pockets, mm | 3 | at least 1 module; leaves at least 3 mm to the hub or bore, and a ring at least 2 mm wide for the pockets | `body_style` is `spokes` or `holes` |
| `web_thickness` | Solid web left under the pockets, mm (0 = open) | 0 | at least 0, below the face width | `body_style` is `spokes` or `holes` |
| `backlash` | Print clearance per mesh, mm; each gear's teeth lose half (a ring's spaces are widened by half, a rack's teeth thinned by half) | 0.1 | 0 to 1; a ring pair needs at least four times the ring's flank fit | always |
| `bore_oversize` | Extra bore diameter so a shaft fits a printed hole, mm | 0.2 | 0 to 1 | `type` is not `ring` or `rack` |
| `tooth_chamfer` | Chamfer on the tooth ends, mm | 0 | at least 0, below 0.4 module and below half the face width | `type` is `spur` |
| `root_fillet` | Round the tooth roots | on | | `type` is not `ring`, `rack`, `worm` or `worm_wheel` (they have none), or a `plain` worm wheel |
| `pos_x`, `pos_y`, `pos_z` | Gear centre, mm | 0 | | always (ignored by a rebuild) |
| `axis` | Gear axis: `X`, `Y` or `Z` | `Z` | | always (ignored by a rebuild) |

## Warnings

The gear is still made; these are hints.

- **Undercut**: this tooth count needs a positive profile shift. Set the profile shift to Auto.
- **Thin tip**: the tooth tip is under 0.4 mm wide.
- **Small module**: a module under 0.8 is too fine for most printers.
- **Thin face**: a face width (for a double helical gear, one row's width) under 0.4 mm is thinner than a print line.
- **Placement ignored** (`placement_ignored`): a rebuild was given another position or axis than where the gear stands (the position Edit's form shows, its saved axis); the gear stays where it is.
- **Overlaps a gear** (`overlaps_gear`, Mate Gear and an edit): the new gear, or the edited gear, reaches into another gear. See "Overlap warnings".
- **Ring fit** (`ring_fit`, a ring gear): its backlash is below four times the tolerance its flanks are built to, so a pinion may bind; the message names the backlash to use (see "Ring gears and racks").
- **Fillet left out** (`fillet_left_out`): the root fillet that fits the tooth space at this dedendum is too small to draw, so the gear is built without one; use a smaller dedendum to have one.
- **Shaft gap** (`shaft_gap`, an edit of a gear on a shaft): the gap to the neighbour on the shaft changed, for example "the gap to gear g2 on the same shaft is now 2.00 mm". The neighbour is not moved.
- An edit that moves gears to fit a new tooth count warns `overlaps_gear` for each moved gear that now reaches into a gear it does not mesh with and is not on its shaft (`gear g3 now overlaps gear g5`).
- **Thin thread tip** (`thin_thread_tip`, a worm): the top of its thread is under 0.8 mm wide, finer than a 0.4 mm nozzle prints well; a larger thread share or a smaller pressure angle widens it.
- **Plain wheel play** (`plain_wheel_play`, a plain worm wheel): its worm's thread share is not 0.5, so the pair has the play the message names in mm; a worm made with share 0.5 has none, and the strong wheel is made to the thread whatever its share.
- **Strong wheel on Run** (`strong_wheel_on_run`, a preview of Mate Gear's worm drive or of an edit): the preview shows the plain wheel; Run calculates the strong one, in about the time the message gives.
- **Wheel rebuilt, made plain, stays plain; strong wheel moved, rebuilt** (`wheel_rebuilt`, `wheel_made_plain`, `wheel_stays_plain`, `strong_wheel_moved`, `strong_wheel_rebuilt`, an edit of a worm pair): what the edit did to the wheel and how long SolidCraft took for it; see "A worm pair follows too".

## Things worth knowing

- Rebuilding a gear that has been turned keeps its angle and its joint; a rack slid along its slider is rebuilt where it stands.
- The plugin checks the design each time you use it, by each gear's component. If you rename a gear's body, it still finds the gear and uses the new name. If you rename a gear's component, the plugin can no longer find it (SolidCraft renames the component's placement with it): the gear drops out of the list with its links, and its id can no longer be edited, though its body stays in the design. If you delete the body by hand, the gear drops out the same way.
- **What deleting a gear by hand leaves behind.** Deleting a gear's body (or its component) with SolidCraft's own Delete forgets the gear and its links in the plugin's data, but SolidCraft's own joints and gear links can stay and keep driving: after a body delete the gear's component, its axis joint (or its `<id> Shaft` lock) and its gear links all stay; deleting the component takes its joints with it, but a gear link that runs through a shaft's axis joint stays. In a compound train (g1; g2 on g1's shaft; g3 meshing g2), deleting g2 leaves the link between `g1 Axis` and `g3 Axis`, so g3 still turns with g1. `list` reports such links under `untracked_links`, and an edit treats a gear with one on its axis joint as if it still had a mesh mate (its teeth are locked). The plugin never deletes them: they are joints of your design. To remove one, run `joint.list` to find its index in `links`, then Delete Joint with that link index (`joint.delete {"link": <index>}`); or delete the other gear too and mate again.
- **Joint names matter.** The plugin finds a gear's joints and links by their names (`g1 Axis`, `g2 Shaft`). If you rename a gear's joint by hand, the plugin considers its links lost (`lost_links`). It then no longer protects that mesh when you edit the gear, and it refuses to mate with the gear ("has lost its axis joint"). Deleting SolidCraft's gear link between two joints, or a shaft gear's `<id> Shaft` joint, loses the link the same way; the shaft gear is then also refused as a pick ("has lost its lock") and counts as on no shaft.
- **A crossed partner's saved `axis` is not its real axis.** Its saved `axis` (in List's `spec` and in Edit's reply) is the axis it was built on, which is the picked gear's axis: Z only when the picked gear is on Z. The tilt lives in its component's placement, and a rebuild keeps it tilted in place. List gives the real axis in `axis_now` (and the centre of its lower face in `origin_now`).
- A tooth chamfer is only offered on spur gears; the swept helical, herringbone and double helical bodies cannot take it. A `tooth_chamfer` sent from a script for one of them is ignored, not refused.
