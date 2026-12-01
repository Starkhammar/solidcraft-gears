# Versions and compatibility

Version 0.4.0. Tested headless with `solidcraft-cli` 0.53.0: `just test` in full, `just wheel-check` and the worm mesh scripts; the whole of `just mesh-check` has not yet been run on 0.53.0 (it was last run in full on 0.52.0, with 0.3.0), and the new dialog behaviour has not yet been seen in the app (see [development.md](development.md)). Gears 0.3.0 was tested on SolidCraft 0.52.0 (app and `solidcraft-cli`); the verified command behaviour in `docs/reference/commands.md` was first recorded on 0.51.2, and each later entry names the version it was verified on.

## Gears 0.4.0

**New:** worm drives. Create Gear makes a worm (1 to 4 starts); Mate Gear's Worm drive makes its wheel, strong (its teeth calculated from the worm's thread, for 1-start worms) or plain (a helical gear at the worm's lead angle), or a worm for a picked worm wheel or a helical gear made with Create; Edit Gear moves and remakes a worm pair to fit a change; List gives the `worm` link and the ratio. Also new since the first 0.3.0 builds: a meshing gear's new tooth count or profile shift moves the gears it meshes with to fit (Edit Gear); the ratio of the pair and the whole train shown as you type in Mate Gear and Edit Gear, and per train in List; the dialogs offer only the choices that work and grey what does not apply; the manual's Worm and Worm drive pages (33 pages).

**Installing 0.4.0 asks for approval again.** Against Gears 0.3.0 its manifest lists seven more SolidCraft commands and one more capability, all used by features added since:

- `joint.edit`: moving a gear's axis joint, and with it the gear, to keep it in mesh after an edit;
- `joint.inspect`: reading where each joint stands before any is moved (read only);
- `solid.coil`: a worm's thread, swept along its helix;
- `solid.loft`: a strong worm wheel's tooth space, through its sections across the width;
- `solid.pattern.circular`: the strong wheel's tooth space copied round the wheel;
- `solid.combine`: the strong wheel's tooth spaces cut from its blank;
- `sketch.spline.fit_point`: the strong wheel's tooth sides, drawn through every calculated point;
- the capability `dialog@0.1`: the dialogs' helper (the ratio as you type, the choices offered, the greyed fields), which reads the design's gears data and placements and changes nothing.

Nothing else changed: the fuel (2e10 a run), memory (64 MiB), deadline (5 s) and host calls (256 a run) are as in 0.3.0, and it asks for no permission beyond the design (no files, no network).

**The data format stays 1.** A design saved by 0.4.0 holds the same data, in the same shape, as one saved by 0.3.0: the records of the earlier gear types are written exactly as 0.3.0 wrote them, and the only new things are the records of the new types (`type` `worm` and `worm_wheel`, with their own keys) and the new link kind (`worm`). Gears 0.3.0 already keeps a record it cannot read and a link of a kind it does not know, unchanged, so it can open such a design and work on its other gears; a new data format would make 0.3.0 refuse the whole of the design's gears data (as data saved by a newer version), which protects nothing more. So the format is not raised.

**A design with worms opened by Gears 0.3.0** (checked on `solidcraft-cli` 0.53.0 with a build of the last 0.3.0 commit, on `gears/tests/worm-drive.sc` and on a design where a helical gear made with Create was given a worm by Mate Gear):

- List gives the worm and the worm wheel under `unreadable` (`type: unknown value "worm"`, `"worm_wheel"`) and keeps the `worm` link in `links` (without its numbers); the other gears are listed as usual.
- A Create of a new gear in that design writes every record and link back exactly as it was (compared before and after, byte for byte), and 0.4.0 then reads the design as before, the worm pair whole.
- Editing or mating the worm or its wheel is refused (`the saved data of gear g1 cannot be read`).
- A helical gear that was given a worm counts the `worm` link as a mesh: 0.3.0 refuses to change its module, teeth or helix angle (`gear g1 meshes with g2, so its module cannot change`). **But 0.3.0 lets it change its face width without knowing the worm** (checked: the 12 mm gear made 14 mm wide was built): an edit of its width keeps its lower face, so its mid-plane moves off the worm's middle by half the change, and nothing checks the pair. Edit a worm pair with 0.4.0.

Designs saved by 0.3.0, 0.2.0 or 0.1.0 work in 0.4.0 unchanged.

## Earlier versions

**Do not edit a design holding ring gears or racks with Gears 0.2.0.** A design saved by 0.3.0 keeps the same data format (1), so 0.2.0 opens it: it lists a ring or rack as `unreadable` (`type: unknown value "ring"`) and keeps its record and its links as they are (`links` still holds the `internal` or `rack` link, none is lost), and it refuses to mesh-edit the linked wheel (`gear g1 meshes with g2, so its teeth cannot change`). But 0.2.0 knows none of the rules of the new pairs: it rebuilds the wheel of a ring or rack pair with another face width without checking the pair's overlap, and it lists the ring or rack only as unreadable and cannot rebuild or mate it (checked on SolidCraft 0.52.0 with a build of 0.2.0, designs `gears/tests/ring-pair.sc` and `rack-pair.sc`). Designs saved by 0.2.0 or 0.1.0 work in 0.3.0 unchanged.

Gears 0.3.0 checks a pair more finely than 0.2.0 did (its 2D check also looks between its samples where the teeth come close), so a few pairs made in 0.2.0 no longer pass it: for example a spur gear of module 2 at 25° with 8 teeth, no profile shift and backlash 0.03 mm, mated with a 35-tooth partner (whose Auto shift is none): their teeth collide between the samples 0.2.0 looked at. Such a pair keeps working as it is, and an edit that changes nothing its check reads (centre features, body style, bore oversize) still goes through; but an edit that re-checks it (its root fillet, tooth chamfer or face width) is refused with `with this change gear g1 no longer meshes with gear g2: the teeth of this pair would collide: ...`, even when the change itself is harmless. The advice at the end of that message (here automatic profile shift on the 8-tooth gear) cannot be followed while the two mesh, since the teeth and shift are locked. To make the edit, delete the partner's component (a gear that no longer meshes may change its teeth and shift), make the change the message names and the edit, and mate again: Mate Gear checks the new pair and says if anything else must change.

**Installing this build asks for approval again.** Against Gears 0.2.0 its manifest lists seven more SolidCraft commands, all used by features added since: `joint.rack_pinion` (racks), `sketch.text` (the manual's text), `view.apply` and `view.home` (turning the camera onto a manual page), `document.inspect` (finding the manual's recorded page and free names for it), `timeline.dependents` (never deleting a page the user built on) and `inspect.measure` (placing a page beside bodies that are not the plugin's own gears; read only, with `within` and `names_only`). Its fuel limit per run is 2e10, where 0.2.0's was 5e9 (the ring and rack checks). Memory, deadline and host calls are as in 0.2.0, and it asks for no permission beyond the design (no files, no network).

**Gears moved to fit new teeth** (0.4.0, and builds after the first 0.3.0 ones): nothing new is saved for them: a moved gear's record keeps the position it was built at, and its place is its joint's, so 0.3.0 reads a design with moved gears correctly (it only refuses, as it always did, a new tooth count on a meshing gear).

**While a manual page is shown**, the plugin's data in the design holds a record of it (`manual_page`). An older Gears (0.2.0, 0.1.0, or a 0.3.0 build from before the manual drew on Run) ignores that key in a design with gears and drops it when it saves, after which this version no longer takes the page for the manual's (nothing without a record is removed, whatever it is called): delete its sketches (`Manual Picture`, `Manual Text`, `Manual Text 2` and so on) by hand; in a design with no gears, where the record is all the data holds, it reports the Gears data as unreadable. Close the manual first (or build a gear with this version): that leaves the data exactly as it was before the first page, with nothing at all where there was nothing.

A design saved by Gears 0.2.0 opens in Gears 0.1.0, but do not edit it with 0.1.0. Any Create or Edit there writes the records back without `occurrence_id` and `lock` and applies none of the rules for linked gears: the shaft links are lost and meshes can be broken. A design saved by 0.1.0 works in 0.2.0; each gear gets its placement id the first time it is rebuilt.
