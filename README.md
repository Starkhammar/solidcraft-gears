# Gears for SolidCraft

A SolidCraft plugin that makes **spur, helical, herringbone and double helical gears** for 3D printing. You choose the module, tooth count and width, add a bore, hub, set screw or spokes, and the plugin builds the gear as its own component with a revolute joint on its axis, so you can drive it and see it turn.

**Mate Gear** then builds a partner for a gear you pick: one that meshes with it on a parallel axis, a helical one that meshes on a crossed axis, or a gear stacked on the same shaft. The partner is placed in mesh, its teeth turned to fit between the picked gear's, and linked to it, so driving one gear turns the whole train at the right ratio. Settings and links are saved with the design, so you can change a gear later without breaking its mesh.

Version 0.2.0, for SolidCraft 0.51.2.

**Limits of this version.** Gears mesh externally only. Ring gears (internal teeth), racks, bevel gears and worm gears are not in this version.

## Install

1. Get `gears.zip` (see "Build" at the end to make it).
2. In SolidCraft open **Preferences > Plugins** and choose **Install plugin...**, then pick `gears.zip`.
3. Read the confirmation screen and click **Install**. No restart is needed.

The **Gears** button then appears in the **Model** ribbon tab, in the Plugins group. Its menu holds the four entries, in this order, labelled with their entry names: `create`, `mate`, `edit` and `list` (a plugin entry cannot carry a display title, so SolidCraft shows the name from the manifest). This README calls them Create Gear, Mate Gear, Edit Gear and List. All four are also in the Plugins menu.

## Calling Gears from a script

Read this before you call Gears from a script or an agent (`plugin.run`).

**SolidCraft silently drops a parameter whose controlling option is not sent, and the plugin then uses that parameter's default.** Each dialog shows some fields only when another field has a certain value, such as `hub_diameter` only when `hub` is on. SolidCraft applies the same rule to a script's parameters before the plugin runs. A field whose controller is missing counts as hidden, and its key is removed. The plugin never sees the value, so it cannot warn you.

**The rule: always send the controlling option with the fields it controls,** even when that option is the default.

Two examples of the trap, both checked on SolidCraft 0.51.2:

- `mate {"gear_id": "g1", "ratio": 2}` on a 20-tooth gear builds a **20-tooth** partner at 40 mm. `ratio` counts only when `size_by` is `"ratio"`, so it was dropped, and the partner took the default `teeth: 20`. Send `{"gear_id": "g1", "relation": "meshes", "size_by": "ratio", "ratio": 2}` instead, which builds the 40-tooth partner at 60 mm.
- `create {"hub_diameter": 16}` builds a gear **with no hub**. Send `{"hub": true, "hub_diameter": 16}`.

The tables below are generated from the manifest (`gears/plugin.json`). "Safe alone" marks a field that counts even when its controllers are left out, because it is shown while they are at their defaults. Every field without a controller is safe alone too: create's `type`, `module`, `teeth`, `pressure_angle`, `face_width`, `profile_shift_mode`, `addendum`, `dedendum`, `bore_type`, `hub`, `body_style`, `backlash`, `bore_oversize`, `root_fillet`, `pos_x`, `pos_y`, `pos_z` and `axis`, and mate's `gear`, `relation`, `type`, `bore_type`, `hub`, `body_style`, `bore_oversize` and `root_fillet`. `gear_id` is never dropped.

**Create Gear**

| Controlling field | Fields it governs | They count when | Safe alone |
|---|---|---|---|
| `type` | `helix_angle`, `hand` | `type` is `helical`, `herringbone` or `double_helical` | no |
| | `groove_width` | `type` is `double_helical` | no |
| | `tooth_chamfer` | `type` is not `helical`, `herringbone` or `double_helical` | yes |
| `profile_shift_mode` | `profile_shift` | `profile_shift_mode` is `manual` | no |
| `bore_type` | `bore_diameter` | `bore_type` is not `none` | yes |
| | `d_flat_depth` | `bore_type` is `d` | no |
| | `keyway` | `bore_type` is not `none`, `d` or `hex` | yes |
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
| `size_by` | `ratio` | `size_by` is `ratio` | no |
| `type` | `helix_angle`, `hand` | `relation` is `same_shaft` and `type` is `helical`, `herringbone` or `double_helical` (or `relation` is `crossed`) | no |
| | `groove_width` | `relation` is `same_shaft` and `type` is `double_helical` | no |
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

### Mate Gear

Pick a gear made by Gears (or give its `gear_id`), choose how the new gear relates to it, and run. Mate Gear builds the partner in its own component, places it, and links it to the picked gear. Driving the picked gear's joint (`g1 Axis`) then turns the partner too.

Mate Gear always builds a new partner. It cannot link two gears that already exist: to link two existing gears, delete one of them and mate the other with a new partner of the same settings.

There are three relations.

**Meshes with** (`relation: "meshes"`, the default) builds a partner on a parallel axis.

- You choose: its size (`size_by`: a tooth count `teeth`, or a `ratio`), where it sits around the picked gear (`angle`), optionally a face width of its own, and its centre (bore, keyway, hub, set screw, spokes or holes) and print settings (bore oversize, root fillet, tooth chamfer on spur gears).
- Copied from the picked gear: the type (`type: "same"`; any other choice must be the same type, or the mate is refused), module, pressure angle, addendum, dedendum and backlash, which the two gears share. Also copied: the helix angle with the opposite hand, the face width (unless `own_face_width`), the groove of a double helical gear, and the bore and keyway (while `bore_type` is `same`). A double helical partner always has the picked gear's face width.
- Derived: the partner's profile shift is the Auto value for its tooth count, saved as a fixed number (or none). A later change in the Auto rule can then never move a mesh. The centre distance is the working distance of the pair, with its shifts. The partner's mid-plane lies on the picked gear's mid-plane. Its teeth are turned (the `phase`) to sit centred between the picked gear's, wherever the picked gear has been turned to.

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
| `type` | `same` (the picked gear's), `spur`, `helical`, `herringbone`, `double_helical` | `same` | meshes: the picked gear's type; crossed: helical | always |
| `size_by` | `teeth` or `ratio` | `teeth` | | `relation` is not `same_shaft` |
| `teeth` | Partner teeth | 20 | 4 to 400 | `relation` is `same_shaft`, or `size_by` is not `ratio` |
| `ratio` | Partner teeth / picked teeth | 1 | above 0; whole teeth within 0.01 | `size_by` is `ratio` (and not `same_shaft`) |
| `angle` | Where the partner sits around the picked gear, degrees | 0 | | `relation` is not `same_shaft` |
| `helix_angle` | The partner's helix angle | 20 | 0 to 45 | `relation` is `crossed`, or `same_shaft` with a helical, herringbone or double helical type of its own |
| `hand` | `right` or `left` | `right` | | as `helix_angle` |
| `side` | `above` or `below` the picked gear | `above` | | `relation` is `same_shaft` |
| `gap` | Space to the picked gear, mm | 0 | at least 0 | `relation` is `same_shaft` |
| `own_face_width` | Give the partner a face width of its own | off | not for double helical | `relation` is not `same_shaft` |
| `face_width` | Face width, mm | 10 | as create | `relation` is `same_shaft`, or `own_face_width` is on |
| `module`, `pressure_angle`, `profile_shift_mode`, `addendum`, `dedendum`, `backlash` | As create | as create | as create | `relation` is `same_shaft` |
| `groove_width` | As create | 3 | as create | `relation` is `same_shaft` and `type` is `double_helical` |
| `profile_shift` | As create | 0 | as create | `profile_shift_mode` is `manual` (on the same shaft) |
| `bore_type` | `same` (the picked gear's bore and keyway), `none`, `round`, `d`, `hex` | `same` | as create | always |
| `bore_diameter`, `d_flat_depth`, `keyway`, `keyway_width`, `keyway_depth` | As create | as create | as create | `bore_type` is a bore of its own, as create |
| `hub`, `hub_diameter`, `hub_height`, `set_screw`, `nut_trap`, `body_style`, `body_count`, `rim_thickness`, `web_thickness` | As create (the partner's own; not copied) | as create | as create | as create |
| `bore_oversize`, `root_fillet` | As create | 0.2, on | as create | always |
| `tooth_chamfer` | As create | 0 | as create | `type` is `spur` |

A tooth chamfer is only offered when `type` is `spur`. With the default `type: "same"` it is not offered, even when the picked gear is a spur gear, so neither the dialog nor a script can set it, and the partner gets none: choose Spur to give it one. (SolidCraft removes the hidden `tooth_chamfer` before the plugin runs. A chamfer that did reach the plugin for a spur partner, whether the pick is a spur gear or the type is Spur, would be used.) A partner of any other type always gets chamfer 0, whatever is sent. The picked gear's chamfer is never copied.

#### What Mate Gear replies

`{gear, component, body, joint, relation, link: {a, b, kind}, phase, partner, dims, warnings}`, where `partner` is the new gear's Create Gear parameters. Also:

- meshes: `centre_distance`, `ratio`, `working_pressure_angle` (degrees), `contact_ratio`;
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
| Face width | spur and helical: allowed while it keeps at least 1 mm of overlap along the axis with each mate; herringbone and double helical: refused (the halves or rows must stay matched) | allowed while the contact point stays at least 1 mm inside the teeth | allowed unless it grows into a neighbour on the shaft; a changed gap is built and warned (`shaft_gap`) |
| Hub height | allowed | allowed | as face width |
| Bore, keyway, hub, set screw, nut trap, spokes or holes, bore oversize, tooth chamfer (spur), root fillet | allowed | allowed | allowed |

A gear with several kinds of link follows each rule. A link of a kind this version does not know (from a later version) counts as a mesh. A gear whose axis joint has a SolidCraft gear link that no saved link explains (`untracked_links` in List) keeps its teeth as if it had a mesh mate; the refusal names the link and says to delete it or to mate again. A neighbour on the shaft is never moved: growth into it is refused (`face_width`, or `hub_height` when the hub grew). The gears on a shaft are the gears that turn on the same axis joint, so a gear stacked two up still counts after the gear between was deleted. A link that SolidCraft no longer holds (see "List") no longer locks anything. A gear whose own `<id> Shaft` lock is gone is on no shaft: it is not checked against the gears it was stacked with, and the other gears on the shaft do not count it. A refused profile shift names `profile_shift_mode` unless the new mode is manual.

A change of a meshing gear's tooth profile (root fillet, tooth chamfer) is checked again against each parallel mate and refused if the pair no longer meshes. The checks of one edit share one work budget, so that no edit can run the plugin out of its time: a gear whose partners together take too long to re-check (large gears of several hundred teeth without backlash, for example a 400-tooth gear of module 1 with backlash 0 and two 400-tooth partners) is refused with nothing changed (`this change cannot be checked: gear g1 has too many large partners (g2 and g3) to re-check within one plugin run ...`). Giving the gears some backlash before mating them makes the check quick. An edit that makes the gear's bounding cylinder (see "Overlap warnings") reach into a gear that is not one of its mates (a gear it meshes with) and not on its shaft is built and warned `overlaps_gear` (`gear g3 now overlaps gear g1`; for example a gear meshing with a shaft gear, widened into the gear at the other end of the shaft). It is never refused for this. An overlap that was there before the edit, with the old settings, is not reported again.

A linked gear or shaft neighbour whose placement cannot be found in the design makes the edit refuse (`the placement of gear g2, linked to gear g1, cannot be found`, on `gear_id`). A gear that is neither linked nor on the shaft is then simply not checked.

### List

Lists the gears in the design with their ids and settings, and the links between them. It changes nothing.

- `gears`: each gear's `gear` (id), `component`, `body`, `joint` and `spec` (its Create Gear parameters, as saved). A gear on a shaft lists the shared axis joint (the base gear's) as its `joint`. Each gear also gives where it stands now, read from its placement: `axis_now` (its axis direction, `[x, y, z]`) and `origin_now` (the centre of its lower face). It also gives `shaft_of`, the id of the gear whose axis joint turns it: its own id for a gear with its own axis joint, and also for a stacked gear whose lock is gone (it is on no shaft any more); the base gear's id for a gear stacked on a shaft; `null` if no gear owns that joint any more. Turning a gear on its joint changes neither `axis_now` nor `origin_now`. A crossed partner's `axis_now` is its real, tilted axis. When a gear's placement cannot be found, `axis_now` and `origin_now` are `null`; `list` still answers. The scripted `edit` reply still returns the saved Create Gear fields (`spec`), not these.
- `links`: each link `{a, b, kind}`, where `kind` is `gear` (meshing on parallel axes), `crossed` (meshing on crossed axes) or `shaft` (`b` is on `a`'s shaft). A `gear` link also gives `ratio` (teeth of b / teeth of a) and `centre_distance`; a `crossed` link gives `ratio`, `centre_distance` and `shaft_angle` (degrees). A `shaft` link has nothing more. The numbers are left out when either gear's saved data cannot be read. A `gear` link's `centre_distance` is `null` when the saved pair has no working distance (profile shifts too large or too negative to mesh without play).
- `lost_links` (only when there are some): links the design no longer holds. A `gear` or `crossed` link is lost when SolidCraft's gear link between the two joints is gone, and a `shaft` link when the gear's lock joint is gone. The next Create, Mate or Edit saves the design without them.
- `dropped`: gears whose component or body is gone. Their links go with them.
- `untracked_links` (always given, empty when there are none): SolidCraft gear links between the axis joints of Gears gears (gears in the data, or a gear deleted by hand, by its joint's name `<id> Axis` or `<id> Shaft`) that no saved link explains, for example the link left behind by a gear deleted by hand. Each item gives the two `joints`, the `gears` they belong to, and the link's `ratio` (as SolidCraft gives it). `list` only reports them; see "Things worth knowing" to remove one.
- `unreadable`: a gear whose saved data cannot be read (damaged, or written in a shape this version does not know), with the reason. It is kept in the design as it is, and the other gears work as usual. Only editing, rebuilding or mating that gear is refused. A link that cannot be read is listed under `unreadable_links`, only when there is one.

A gear saved with a value a later version no longer accepts still loads and lists. The limits apply when you apply an edit.

## Parameters

The Create Gear fields. Lengths are in mm, angles in degrees. "Applies when" says which field must be set for the field to count.

| Key | Meaning | Default | Limits | Applies when |
|---|---|---|---|---|
| `type` | Gear type: `spur`, `helical`, `herringbone`, `double_helical` (two helical rows of opposite hand with a groove between them) | `spur` | | always |
| `module` | Tooth size (pitch diameter / teeth), mm | 2 | 0.3 to 20 | always |
| `teeth` | Number of teeth | 20 | 4 to 400 | always |
| `pressure_angle` | Pressure angle, degrees | 20 | 14.5 to 30 | always |
| `face_width` | Gear thickness along the axis, mm | 10 | above 0, at most 500; the teeth may twist at most 4 turns over the width (over one half for herringbone, over one row for double helical) | always |
| `helix_angle` | Tooth slant, degrees | 20 | 0 to 45 | `type` is `helical`, `herringbone` or `double_helical` |
| `hand` | `right` or `left`; for herringbone and double helical, the hand of the lower half or row (the other has the opposite hand) | `right` | | `type` is `helical`, `herringbone` or `double_helical` |
| `groove_width` | Width of the groove between the two rows, mm; `face_width` is the total, each row is (face width - groove width) / 2 | 3 | at least 0.5; each row at least 1 mm wide | `type` is `double_helical` |
| `profile_shift_mode` | `none`, `auto` or `manual`. Auto shifts the teeth to avoid undercut on small gears | `auto` | | always |
| `profile_shift` | Shift amount (fraction of module) | 0 | -0.6 to 1 | `profile_shift_mode` is `manual` |
| `addendum` | Tooth height above the pitch circle, in modules | 1.0 | above 0, at most 1.5; the tip circle must be outside the base circle | always |
| `dedendum` | Tooth depth below the pitch circle, in modules | 1.25 | at least the addendum + 0.1, at most 2; the root circle must stay outside the centre | always |
| `bore_type` | `none`, `round`, `d` (D shaft) or `hex` | `round` | | always |
| `bore_diameter` | Bore size (across flats for hex), mm | 5 | above 0; the bore plus `bore_oversize` must leave at least 1 module of material below the root circle. A hex bore counts by its corners (across flats + oversize, times 2/√3) in this and every other size rule | `bore_type` is not `none` |
| `d_flat_depth` | Depth of the flat on a D bore, mm | 0.5 | above 0, below half the bore diameter | `bore_type` is `d` |
| `keyway` | Cut a keyway | off | | `bore_type` is `round` |
| `keyway_width` | Keyway width, mm | 2 | above 0, below the bore diameter | `keyway` is on |
| `keyway_depth` | Keyway depth, mm | 1 | above 0; the keyway must end at least 1 mm inside the hub, or without a hub at least 1 module below the root circle | `keyway` is on |
| `hub` | Add a hub on one side | off | | always |
| `hub_diameter` | Hub diameter, mm | 12 | more than bore + 2 mm; at most the root diameter | `hub` is on |
| `hub_height` | Hub height above the gear, mm | 6 | above 0 | `hub` is on |
| `set_screw` | `none`, `M3` or `M4` radial hole through the hub | `none` | hub at least screw diameter + 3 mm high | `hub` is on |
| `nut_trap` | Add a nut pocket for the set screw | off | hub wall at least nut thickness + 2 mm, and the nut's slot must stay inside the hub (a wider hub) | `set_screw` is `M3` or `M4` |
| `body_style` | `solid`, `spokes` or `holes` | `solid` | | always |
| `body_count` | Number of spokes or holes | 5 | 3 to 12 | `body_style` is `spokes` or `holes` |
| `rim_thickness` | Rim width outside the pockets, mm | 3 | at least 1 module; leaves at least 3 mm to the hub or bore, and a ring at least 2 mm wide for the pockets | `body_style` is `spokes` or `holes` |
| `web_thickness` | Solid web left under the pockets, mm (0 = open) | 0 | at least 0, below the face width | `body_style` is `spokes` or `holes` |
| `backlash` | Print clearance per mesh, mm; each gear's teeth lose half | 0.1 | 0 to 1 | always |
| `bore_oversize` | Extra bore diameter so a shaft fits a printed hole, mm | 0.2 | 0 to 1 | always |
| `tooth_chamfer` | Chamfer on the tooth ends, mm | 0 | at least 0, below 0.4 module and below half the face width | `type` is `spur` |
| `root_fillet` | Round the tooth roots | on | | always |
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
- **Shaft gap** (`shaft_gap`, an edit of a gear on a shaft): the gap to the neighbour on the shaft changed, for example "the gap to gear g2 on the same shaft is now 2.00 mm". The neighbour is not moved.

## Refusals

The plugin refuses to build, and tells you which field to change, when:

- a value is outside the limits in the table;
- a number is not finite;
- the teeth would come to a point (too few teeth with a large profile shift);
- the root circle would pass the centre, or the tip circle would be inside the base circle (see `addendum` and `dedendum`);
- a helical, herringbone or double helical gear is so wide that its teeth would twist more than 4 turns;
- a double helical gear's groove is under 0.5 mm, or leaves a tooth row under 1 mm wide;
- the gear would be more than 2000 mm across;
- the bore, hub, keyway, set screw or nut trap does not fit (see the limits column);
- the spokes or holes do not fit: the rim is thinner than one module, the ring for the pockets is under 2 mm wide, the holes would be under 2 mm across, or the spokes would overlap next to the hub or bore. Use fewer, or a thinner rim;
- a rebuild of a linked gear would break its mesh or shaft (see "Editing linked gears"), or a gear it is linked to, or one on its shaft, cannot be found in the design;
- for Mate Gear, see "What Mate Gear refuses".

## Things worth knowing

- A herringbone gear takes about 20 seconds for the final run (the two twisted halves are joined). A kept herringbone rebuild with the default bore took 35.5 seconds in testing. The preview is quick and shows two halves.
- A double helical gear takes about 10 seconds for the final run (10.3 to 10.5 seconds for the default gear with its 5 mm bore in testing; 22.6 seconds for the default herringbone and 3.5 seconds for the default helical gear on the same machine). Its preview shows the two rows as two bodies and takes about 9 seconds: mirroring the twisted row costs most of the time, not the join.
- A gear with 200 teeth takes about 15 seconds. Large pairs take long to build: in one measured run (module 1, no bore, root fillet on), the mate step for a 400-tooth partner of a 400-tooth gear took 33 s wall time on the development machine, after 56 s to create the 400-tooth gear; times on another computer will differ. SolidCraft's sketch and extrude of so many teeth take the time; the mesh check takes a few milliseconds.
- Rebuilding a gear that has been turned keeps its angle and its joint.
- The plugin checks the design each time you use it, by each gear's component. If you rename a gear's body, it still finds the gear and uses the new name. If you rename a gear's component, the plugin can no longer find it (SolidCraft renames the component's placement with it): the gear drops out of the list with its links, and its id can no longer be edited, though its body stays in the design. If you delete the body by hand, the gear drops out the same way.
- **What deleting a gear by hand leaves behind.** Deleting a gear's body (or its component) with SolidCraft's own Delete forgets the gear and its links in the plugin's data, but SolidCraft's own joints and gear links can stay and keep driving: after a body delete the gear's component, its axis joint (or its `<id> Shaft` lock) and its gear links all stay; deleting the component takes its joints with it, but a gear link that runs through a shaft's axis joint stays. In a compound train (g1; g2 on g1's shaft; g3 meshing g2), deleting g2 leaves the link between `g1 Axis` and `g3 Axis`, so g3 still turns with g1. `list` reports such links under `untracked_links`, and an edit treats a gear with one on its axis joint as if it still had a mesh mate (its teeth are locked). The plugin never deletes them: they are joints of your design. To remove one, run `joint.list` to find its index in `links`, then Delete Joint with that link index (`joint.delete {"link": <index>}`); or delete the other gear too and mate again.
- **Joint names matter.** The plugin finds a gear's joints and links by their names (`g1 Axis`, `g2 Shaft`). If you rename a gear's joint by hand, the plugin considers its links lost (`lost_links`). It then no longer protects that mesh when you edit the gear, and it refuses to mate with the gear ("has lost its axis joint"). Deleting SolidCraft's gear link between two joints, or a shaft gear's `<id> Shaft` joint, loses the link the same way; the shaft gear is then also refused as a pick ("has lost its lock") and counts as on no shaft.
- **A crossed partner's saved `axis` is not its real axis.** Its saved `axis` (in List's `spec` and in Edit's reply) is the axis it was built on, which is the picked gear's axis: Z only when the picked gear is on Z. The tilt lives in its component's placement, and a rebuild keeps it tilted in place. List gives the real axis in `axis_now` (and the centre of its lower face in `origin_now`).
- A tooth chamfer is only offered on spur gears; the swept helical, herringbone and double helical bodies cannot take it. A `tooth_chamfer` sent from a script for one of them is ignored, not refused.

## Versions

A design saved by Gears 0.2.0 opens in Gears 0.1.0, but do not edit it with 0.1.0. Any Create or Edit there writes the records back without `occurrence_id` and `lock` and applies none of the rules for linked gears: the shaft links are lost and meshes can be broken. A design saved by 0.1.0 works in 0.2.0; each gear gets its placement id the first time it is rebuilt.

## Checks

`just test` runs the native tests, the plugin's test cases (`gears/tests/*.json`) on SolidCraft, and `just stage1-check` (a design saved by 0.1.0 gets its placement id at its first rebuild). Every parallel pair is checked before it is built (the 2D section through one tooth pitch); in addition a sample of pairs is checked on real solids by `just mesh-check`. Each script in `gears/tests/mesh/` creates a gear, mates a partner (or edits a linked pair), turns the picked gear through one tooth pitch in 18 steps, and runs SolidCraft's `motion.interference` on the solid bodies. It must report no contact at any step. The sample:

- parallel axes: spur; spur with profile shift (a 10-tooth pinion with Auto shift and a 25-tooth partner, so the working centre distance is not the standard one); helical right hand (turned first, partner of its own width); helical left hand (turned first); herringbone and double helical as previews (two bodies each) and as kept runs (one body each, turned first);
- crossed axes: 45°, a right angle (turned first), opposite hands, and a parallel partner mated onto a crossed (tilted) partner;
- a compound shaft train;
- edits of linked pairs: spur width and centre, helical width, the shaft train, a crossed partner's bore.

The four controls in `gears/tests/mesh/control/` take the 45° crossed pair, the right-angle crossed pair, the shaft train and the helical pair, turn the partner half a pitch off its phase, and must collide. They prove the check can tell a wrong phase from a right one: a clear result means the teeth really sit in each other's gaps, not that the check saw nothing.

The native tests take time in a debug build: on the development machine (8 cores) `cargo test -p gear-math` took 1 min 51 s, and 2 min 20 s while the machine was busy with other work (about 770 seconds of processor time; the comparisons of the 2D checks with their brute-force references are most of it, and the longest single test sets the wall time), and `cargo test -p gears-plugin` 9 to 20 s. `just fuel-check`, the last step of `just test`, runs the heaviest pinned cases with two thirds of the manifest's fuel and takes about three minutes more.

Run `just mesh-check` on its own, not alongside `just test` or another SolidCraft run: each study has a time budget (`budget_s`), and a study that runs out of it before its last sample is reported UNFINISHED and fails the check (it is neither a pass nor a collision).

## Build

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `jq` and `solidcraft-cli` 0.51.2.

```
just build         # compile and make gears/gears.wasm
just check         # solidcraft-cli plugin check gears
just test          # cargo test --workspace, the plugin test cases, the 0.1.0-design check, the ring hand check and the fuel check
just fuel-check    # the heaviest pinned cases with two thirds of the manifest's fuel (the margin a run keeps)
just mesh-check    # turn a sample of mated pairs through a pitch on real solids (run it alone: about 40 minutes, timed studies)
just test-designs  # remake the .sc designs the test cases start from
just zip           # build, then make gears.zip for Install plugin...
```
