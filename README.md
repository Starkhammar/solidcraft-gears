# <img src="gears/icons/gear.svg" alt="" width="40" align="top"> Gears for SolidCraft

A plugin for the SolidCraft CAD app that makes spur, helical, herringbone, double helical, ring and rack gears for 3D printing, and mates them so they turn together.

![A spur pair with a hub and spokes, a herringbone gear with holes, a helical pair, a pinion in a ring gear and a pinion on a rack, all made by Gears](docs/images/showcase.png)

## What you get

- **Six gear types:** spur, helical, herringbone and double helical wheels, ring gears (internal teeth, straight, helical or herringbone) and racks (straight or helical).
- **A centre for the shaft:** a round, D or hexagonal bore, a keyway, a hub with a set screw and a nut trap, and a solid body or one with spokes or holes.
- **Mate:** pick a gear and get a partner that meshes with it beside it, on a crossed axis, as a ring around it or a pinion inside a ring, as a rack or a pinion on a rack, or stacked on the same shaft. Each partner is placed in mesh, its teeth between the picked gear's, linked by SolidCraft's joints so that driving one gear turns the whole train, and every parallel pair is checked for colliding teeth before it is built.
- **Edit and List:** change a gear later without breaking its meshes (what would break one is refused), and list the gears, their settings and links.
- **A manual inside the app:** 31 illustrated pages, drawn in the 3D view from the plugin's own geometry, and every dialog field names the page that explains it.
- **Made for 3D printing:** backlash between the teeth, an oversize for printed bores, root fillets, a tooth chamfer on spur gears, and a warning for teeth too fine to print.

## Gallery

| | |
|---|---|
| ![Spur, helical, herringbone, double helical, a ring gear and a rack](docs/images/types.png) | ![A spur pinion inside a ring gear](docs/images/ring-pair.png) |
| The six gear types | A pinion in a ring gear |
| ![A spur pinion on a rack](docs/images/rack-pair.png) | ![The manual's Start here page](docs/images/manual-start-here.png) |
| A pinion on a rack | The manual: Start here |
| ![The manual's Backlash page](docs/images/manual-backlash.png) | ![The manual's Pinion in a ring gear page](docs/images/manual-pinion-in-ring.png) |
| The manual: Backlash | The manual: Pinion in a ring gear |

![The plugin's 14 icons](docs/images/icons.png)

The icons of the ribbon menu and the dialogs.

## Install

1. Get `gears.zip`: build it with `just zip` (see [Build and test](#build-and-test)). No release is published yet.
2. In SolidCraft open **Preferences › Plugins**, choose **Install plugin…** and pick `gears.zip`.
3. Read the confirmation screen and click **Install**. No restart is needed.

Gears 0.3.0 was tested on SolidCraft 0.52.0 (the app and `solidcraft-cli`). The **Gears** button appears in the **Model** ribbon tab, in the Plugins group; its menu, and the Plugins menu, hold the five entries `create`, `mate`, `edit`, `list` and `manual` (SolidCraft shows a plugin entry by its manifest name). This README calls them Create Gear, Mate Gear, Edit Gear, List and the Manual.

## Use

- **Create Gear** opens a dialog: choose the type, module, teeth and width, the centre and the print settings, and run. The gear is built in its own component with a joint, so you can drive it: a wheel or a ring gear turns on a revolute joint on its axis, a rack slides on a slider joint along its length. The dialog shows a preview while you work.
- **Mate Gear** builds a partner for a gear you pick: choose how it relates (meshes beside it, meshes on a crossed axis, or on the same shaft), its type and size (by teeth or by ratio), and where it sits. The partner copies what the two must share, is placed and turned to mesh, and is linked to the picked gear.
- **Edit Gear** opens a gear's settings; the gear is rebuilt in place, keeping its component, joint, position and links. A gear that meshes keeps its teeth; what it may still change is checked against its partners.
- **List** lists the gears in the design, their settings, where they stand, and the links between them. It changes nothing.
- **Manual** shows the manual: see [The manual](#the-manual).

A gear's settings and links are saved with the design, so a gear can be changed later without breaking its meshes.

Each entry can be called from a script with `plugin.run`. SolidCraft drops a field whose controlling option is not sent, so send the controlling field with it: to size a partner by ratio, send `size_by` too.

```json
{"command": "plugin.run", "params": {"path": "<folder>/gears", "approval": "<from plugin.inspect>", "entry": "mate",
  "params": {"gear_id": "g1", "relation": "meshes", "size_by": "ratio", "ratio": 2}}}
```

The full reference, with every field, reply, refusal and warning, and the tables of which fields control which: [docs/usage.md](docs/usage.md).

## The manual

Open it with **Gears › manual**. Its dialog has one field, the Topic. While the dialog is open (with Preview on) the chosen topic's page is drawn in the 3D view, square on and filling it: a title, a picture drawn from the plugin's own geometry (the gears on a page are ones Create Gear and Mate Gear would make, by the plugin's own rules), a short explanation and the related topics. Choosing another topic redraws the page. The topics, grouped as in the list:

- **Start:** Start here.
- **Gear types:** Spur gear, Helical gear, Herringbone gear, Double helical gear, Ring gear, Rack.
- **Teeth:** Module, Teeth, Pressure angle, Addendum and dedendum, Profile shift, Backlash, Root fillet, Tooth chamfer.
- **Size and shape:** Face width, Helix angle and hand, Groove width, Ring rim, Rack height and length, Position and axis.
- **Centre:** Bore; Keyway; Hub, set screw and nut trap; Body: solid, spokes, holes.
- **Working together:** Meshing side by side, Same shaft, Crossed helical gears, Pinion in a ring gear, Pinion on a rack, Editing linked gears.

Every field in Create Gear, Mate Gear and Edit Gear explains itself in one sentence and ends with the page to read, as "Manual: Backlash". Every limit a page quotes is the one the plugin applies (`gear_math::limits`, tied by tests).

**Cancel** closes the dialog and leaves the design as it was: the page is only a preview. **Run** adds nothing either and says so (`The manual is shown while its dialog is open and adds nothing to your design.`).

Two things have not yet been seen in the app, only headless:

- Whether the page appears square on at once, on the dialog's first preview. The plugin turns the camera with `view.apply`; SolidCraft's plugin documentation (0.51.2) promises only that a first preview's `view.fit` or `view.home` is applied, and later previews leave the camera alone. The page lies flat on the XY plane, so if it appears at an angle, SolidCraft's Top view shows it square on. `PageView::IsoHome` in `crates/gears-plugin/src/manual/render.rs` is the fallback that uses `view.home` instead.
- What happens to the camera after Cancel. Nothing of a plugin runs on Cancel, and a preview cannot read your camera, so the plugin cannot put it back. SolidCraft does not say that it restores it, so the view may stay where the manual put it: press **Home** (or pick a saved view) to go back to your design.

From a script, `plugin.run` with entry `manual`, `preview: true` and `{"topic": "<id>"}` draws a page (the ids are the manifest's, such as `pressure_angle`).

## Limits

- Bevel, worm, planetary and hypoid gears are not made (see [Roadmap](#roadmap)).
- Values outside a field's limits are refused, naming the field: module 0.3 to 20, 4 to 400 teeth (a ring 10 to 400, a rack 4 to 200 and at most 2000 mm long), and so on. So are gears whose teeth would come to a point or whose spaces close, centres that do not fit (a bore, hub, keyway, set screw, nut trap, spokes or holes too large for the gear), and gears over 2000 mm across.
- Mate Gear refuses a pair whose teeth would collide (usually an undercut pinion: use automatic profile shift), a ring too small for its pinion (it names the smallest), a rack too short, and a contact ratio under 1. It always builds a new partner: it cannot link two gears that already exist.
- Edit Gear refuses a change that would break a mesh, such as the teeth of a gear that meshes. Very large gears without backlash can be too costly to re-check within one plugin run; give them some backlash.
- Some builds are slow: a herringbone gear about 20 seconds, a 400-tooth gear about a minute.

The details, and why: [docs/limits.md](docs/limits.md). Older versions and the designs they made: [docs/versions.md](docs/versions.md).

## Build and test

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `jq` and `solidcraft-cli` (tested with 0.52.0).

```
just build         # compile and make gears/gears.wasm
just check         # solidcraft-cli plugin check gears
just test          # the Rust tests, the plugin's test cases and the scripted checks (about 16 minutes)
just mesh-check    # turn a sample of mated pairs through a pitch on real solids (run it alone: about 40 minutes)
just manual-check  # draw every manual page through the plugin: under 200 host calls and 3 s each
just manual-pages  # draw the manual's pages to target/manual/<topic>.png
just icons         # draw the icons in gears/icons/
just zip           # build, then make gears.zip for Install plugin…
```

What each check proves, the test sample, timings and the rules for working on the code: [docs/development.md](docs/development.md). Verified SolidCraft command behaviour: [docs/reference/commands.md](docs/reference/commands.md).

## Roadmap

Planned, not built: bevel gears, worm gears, planetary sets and hypoid gears.

## Licence

MIT: see [LICENSE](LICENSE).
