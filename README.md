# Gears for SolidCraft

A SolidCraft plugin that makes **spur, helical, herringbone and double helical gears** for 3D printing. You choose the module, tooth count and width, add a bore, hub, set screw or spokes, and the plugin builds the gear as its own component with a revolute joint on its axis, so you can drive it and see it turn. Settings are saved with the design, so you can change a gear later.

Version 0.1.0, for SolidCraft 0.51.2.

**Limits of this version.** Gears are single, free-standing parts. Meshing pairs, ring gears, racks, bevel gears and worm gears are not in this version.

## Install

1. Get `gears.zip` (see "Build" at the end to make it).
2. In SolidCraft open **Preferences > Plugins** and choose **Install plugin...**, then pick `gears.zip`.
3. Read the confirmation screen and click **Install**. No restart is needed.

The commands then appear in the **Model** ribbon tab, in the Plugins group, and in the Plugins menu.

## The three commands

### Create Gear

Opens a dialog. Fill it in and run it; the gear appears in a new component named like `Spur m2 z20`. The dialog shows the preview while you work. A herringbone preview is shown as two halves and a double helical preview as two rows (two bodies); the final run joins them into one body.

From a script, call `plugin.run` with entry `create` and the keys from the table below. Notes:

- Values are exact. Choices are lower case words except the screw sizes and axes: `"type": "helical"`, `"set_screw": "M3"` (not `m3`), `"axis": "Z"`.
- A field is ignored unless the field that controls it is on. `set_screw` is ignored unless `"hub": true`; `keyway_*` unless `"keyway": true` (which needs a round bore); `nut_trap` unless a set screw is chosen. Send the controlling field too.
- Passing `gear_id` (for example `"g1"`) rebuilds that gear instead of making a new one. A rebuild keeps the gear's position and axis and ignores `pos_x`, `pos_y`, `pos_z` and `axis`; when they differ from where the gear stands, the reply warns (`placement_ignored`). A gear cannot be moved by editing it.
- A rebuild that changes the type, module, tooth count or helix angle renames the gear's component to match, for example from `Spur m2 z20` to `Spur m2 z30`.

### Edit Gear

In the app: pick the gear's body (click it in the model, then run Edit Gear). The dialog opens with that gear's settings; change them and the gear is rebuilt in place, keeping its component, joint and position.

From a script: edit only works with `gear_id`, for example `{"gear_id": "g1"}`; a pick works only in the app. The script form only replies with the gear's saved settings and a note; to change a gear from a script, run `create` with `gear_id` and the new values.

### List

Lists the gears in the design with their ids and settings. It changes nothing. A gear whose saved data cannot be read (damaged, or written in a shape this version does not know) is listed under `unreadable` with the reason; it is kept in the design as it is, the other gears work as usual, and only editing or rebuilding that gear is refused. A gear saved with a value a later version no longer accepts still loads and lists; the limits apply when you apply an edit.

## Parameters

Lengths are in mm, angles in degrees. "Applies when" says which field must be set for the field to count.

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

The gear is still made; these are hints that it may print badly.

- **Undercut**: this tooth count needs a positive profile shift. Set the profile shift to Auto.
- **Thin tip**: the tooth tip is under 0.4 mm wide.
- **Small module**: a module under 0.8 is too fine for most printers.
- **Thin face**: a face width (for a double helical gear, one row's width) under 0.4 mm is thinner than a print line.
- **Placement ignored** (`placement_ignored`): a rebuild was given another position or axis than where the gear stands; the gear stays where it is.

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
- the spokes or holes do not fit: the rim is thinner than one module, the ring for the pockets is under 2 mm wide, the holes would be under 2 mm across, or the spokes would overlap next to the hub or bore. Use fewer, or a thinner rim.

## Things worth knowing

- A herringbone gear takes about 20 seconds for the final run (the two twisted halves are joined). A kept herringbone rebuild with the default bore took 35.5 seconds in testing. The preview is quick and shows two halves.
- A double helical gear takes about 10 seconds for the final run (10.3 to 10.5 seconds for the default gear with its 5 mm bore in testing; 22.6 seconds for the default herringbone and 3.5 seconds for the default helical gear on the same machine). Its preview shows the two rows as two bodies and takes about 9 seconds: mirroring the twisted row costs most of the time, not the join.
- A gear with 200 teeth takes about 15 seconds.
- Rebuilding a gear that has been turned keeps its angle and its joint.
- The plugin checks the design each time you use it, by each gear's component. If you rename a gear's body, it still finds the gear and uses the new name. If you rename a gear's component, the plugin can no longer find it (SolidCraft renames the component's placement with it): the gear drops out of the list and its id can no longer be edited, though its body stays in the design. If you delete the body by hand, the gear drops out the same way.
- A tooth chamfer is only offered on spur gears; the swept helical, herringbone and double helical bodies cannot take it. A `tooth_chamfer` sent from a script for one of them is ignored, not refused.

## Build

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just` and `solidcraft-cli` 0.51.2.

```
just build    # compile and make gears/gears.wasm
just check    # solidcraft-cli plugin check gears
just test     # cargo test --workspace and the plugin test cases
just zip      # build, then make gears.zip for Install plugin...
```
