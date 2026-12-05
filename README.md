<p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/gearwright-logo-for-dark-backgrounds-2026-12-05.svg">
    <img src="docs/images/gearwright-logo-for-light-backgrounds-2026-12-05.svg" alt="Gearwright" width="440">
  </picture>
</p>

# Gearwright for SolidCraft

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/Y4M02BKWTY)

A plugin for the SolidCraft CAD app that makes spur, helical, herringbone, double helical, ring and rack gears and worm drives for 3D printing, and mates them so they turn together.

Its gears come out in mesh, linked and checked: a partner is placed with its teeth between the other gear's, linked by SolidCraft's joints so that the train turns together, and checked for colliding teeth before it is built.

Gearwright was called Gears up to version 0.3.0; it is the same plugin, and designs made with Gears open unchanged ([versions](docs/versions.md)).

![A worm turning its wheel, and a spur pair driven from the wheel's shaft, all made and mated by Gearwright](docs/images/train.gif)

![A spur pair with a hub and spokes, a herringbone gear with holes, a helical pair, a pinion in a ring gear, a pinion on a rack and a worm with its wheel, all made by Gearwright](docs/images/showcase.png)

## What you get

- **Seven gear types:** spur, helical, herringbone and double helical wheels, ring gears (internal teeth, straight, helical or herringbone), racks (straight or helical), and worms with their worm wheels.
- **Worm drives:** a worm (a screw-like gear) turns a wheel at right angles to it, slowly and with force: with the default 1-start worm and a 40-tooth wheel the worm turns 40 times for one turn of the wheel, which suits a turntable or a slow winch. The wheel comes in two kinds. The **strong** wheel's teeth are calculated to follow the worm's thread across the whole width of the wheel, with their tops hollowed to wrap round the worm, so each tooth carries the load along a line instead of a point; SolidCraft takes from about 10 seconds to about 2 minutes to build one. The **plain** wheel is an ordinary helical gear set to the worm's slant: it builds in a few seconds and touches the worm at points only, so it is weaker and wears faster.
- **A centre for the shaft:** a round, D or hexagonal bore, a keyway, a hub with a set screw and a nut trap, and a solid body or one with spokes or holes.
- **Mate:** pick a gear and get a partner that meshes with it beside it, on a crossed axis, as a ring around it or a pinion inside a ring, as a rack or a pinion on a rack, as a worm and its wheel, or stacked on the same shaft. Each partner is placed in mesh, its teeth between the picked gear's, linked by SolidCraft's joints so that driving one gear turns the whole train, and every parallel pair is checked for colliding teeth before it is built.
- **Edit and List:** change a gear later without breaking its meshes: give a meshing gear other teeth and the gears it meshes with move to fit, still in mesh (what would break a mesh is refused), and give a worm another diameter and its wheel is calculated again and moved to fit; and list the gears, their settings, links and the ratio of each gear train.
- **The ratio as you type:** while you change the teeth (or the ratio) in Mate Gear or Edit Gear, the field shows the ratio of the pair and of the whole train, for example `This pair: 38 : 20 = 1.9 : 1 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3`.
- **A manual inside the app:** 33 illustrated pages, each drawn in the 3D view from the plugin's own geometry when you run the Manual, and removed again when you close it or build a gear; every dialog field names the page that explains it.
- **Made for 3D printing:** backlash between the teeth, an oversize for printed bores, root fillets, a tooth chamfer on spur gears, and a warning for teeth too fine to print.

## Gallery

| | |
|---|---|
| ![Spur, helical, herringbone and double helical wheels, a ring gear, a rack and a worm](docs/images/types.png) | ![A worm and its strong worm wheel, the wheel lying flat with a hub](docs/images/worm-drive.png) |
| The seven gear types | A worm drive: the default 1-start worm and its strong 40-tooth wheel |
| ![A spur pinion inside a ring gear](docs/images/ring-pair.png) | ![A spur pinion on a rack](docs/images/rack-pair.png) |
| A pinion in a ring gear | A pinion on a rack |
| ![The manual's Start here page](docs/images/manual-start-here.png) | ![The manual's Backlash page](docs/images/manual-backlash.png) |
| A manual page as it is drawn in the 3D view (headless render): Start here | A manual page as drawn (headless render): Backlash |
| ![The manual's Pinion in a ring gear page](docs/images/manual-pinion-in-ring.png) | |
| A manual page as drawn (headless render): Pinion in a ring gear | |

![The plugin's 18 icons](docs/images/icons.png)

The icons of the ribbon menu and the dialogs, as they are seen in the app: the entry icons in colour, and the pictures of a dialog's choices as the one-colour shapes its lists draw.

## Install

**From GitHub** (SolidCraft 0.53 or later):

1. In SolidCraft open **Preferences › Plugins** and choose **Install from URL…**.
2. Enter `Starkhammar/solidcraft-gearwright` and choose **Review package**: SolidCraft fetches the package of the latest release.
3. Read the confirmation screen and click **Install**. No restart is needed. SolidCraft records the repository for updates.

This route was checked headless only: `solidcraft-cli` 0.53.0 installs from a repository's latest release with the same command (`plugin.install` with `url`), tried on this plugin's 0.3.0 release; the dialog itself has not been seen yet.

**From a .zip:**

1. Download `gears-0.4.1.zip` from the [latest release](https://github.com/Starkhammar/solidcraft-gearwright/releases/latest) (the file keeps the plugin's internal name, `gears`, followed by the version), or build `gears.zip` yourself with `just zip` (see [Build and test](#build-and-test)).
2. In SolidCraft open **Preferences › Plugins**, choose **Install plugin…** and pick the file.
3. Read the confirmation screen and click **Install**. No restart is needed.

Installed over Gears 0.3.0, the confirmation says that it replaces the installed Gears 0.3.0 (seen in a dry run with `solidcraft-cli` 0.53.0): it is the same plugin, its id still `gears`, so the designs made with Gears keep working. It asks for approval again, since it uses more of SolidCraft than 0.3.0 did (see [versions](docs/versions.md)).

Gearwright 0.4.1, whose changes are about values out of range (the plugin's own messages naming the range, the dialogs' number fields without bounds and with counts as plain numbers, each field's range shown in its description, refusals naming the field's title), was tested headless with `solidcraft-cli` 0.54.1; those messages have not yet been seen in the app. Gearwright 0.4.0 was tested with SolidCraft 0.53.0: in full with `solidcraft-cli`, and in the app for creating a worm, mating its wheel (the Relation list narrowing to Worm drive by itself) and the pictures in the dialogs' lists; the ratio line and the greyed fields of Edit Gear have not yet been seen in the app. Gears 0.3.0 was tested on SolidCraft 0.52.0, the app and `solidcraft-cli` (see [Development](docs/development.md)).

Gearwright is not tied to one operating system: it runs inside SolidCraft's own sandbox and holds no code for a particular system, so it should work wherever SolidCraft 0.53 runs. It has been tested on macOS only. The **Gearwright** button appears in the **Model** ribbon tab, in the Plugins group; its menu, and the Plugins menu, hold the five entries `create`, `mate`, `edit`, `list` and `manual` (SolidCraft shows a plugin entry by its manifest name). This README calls them Create Gear, Mate Gear, Edit Gear, List and the Manual. Scripts and agents reach them as `gears.create`, `gears.mate` and so on: SolidCraft names an entry by the plugin's id, `gears`, which did not change with the name.

## Use

- **Create Gear** opens a dialog: choose the type, module, teeth and width, the centre and the print settings, and run. The gear is built in its own component with a joint, so you can drive it: a wheel or a ring gear turns on a revolute joint on its axis, a rack slides on a slider joint along its length. The dialog shows a preview while you work.
- **Mate Gear** builds a partner for a gear you pick: choose how it relates (meshes beside it, meshes on a crossed axis, on the same shaft, or a worm drive: a wheel for a picked worm, or a worm for a picked wheel), its type and size (by teeth or by ratio), and where it sits. The partner copies what the two must share, is placed and turned to mesh, and is linked to the picked gear. While you change its teeth or ratio, the field shows the ratio of the new pair and of the whole train it joins.
- **Edit Gear** opens a gear's settings; the gear is rebuilt in place, keeping its component, joint, position and links. A gear that meshes may change its teeth or profile shift: the gears it meshes with move along their lines of centres to the new distance and turn to mesh, and the gears beyond them move along (on parallel axes; at most 130 moved axes and remade links per edit). What both gears of a mesh share (module, pressure angle, helix angle ...) is kept, and every changed pair is checked as Mate Gear checks a new one. A worm and its wheel follow each other too: new wheel teeth move the wheel, and a new worm diameter or number of starts calculates the wheel again and moves it.
- **List** lists the gears in the design, their settings, where they stand, the links between them, and each gear train's ratio from its first gear to each last one. It changes nothing.
- **Manual** draws a page of the manual in the 3D view; Close the manual, or building a gear, removes it: see [The manual](#the-manual).

A gear's settings and links are saved with the design, so a gear can be changed later without breaking its meshes.

Each entry can be called from a script with `plugin.run`. SolidCraft drops a field whose controlling option is not sent, so send the controlling field with it: to size a partner by ratio, send `size_by` too, and with a worm or worm wheel always send `type`. A scripted edit (`create` with `gear_id`) sends every value the gear has, `type` included, as the `edit` reply gives them: a value left out takes the field's default, which for a worm wheel's pressure angle would be a change.

```json
{"command": "plugin.run", "params": {"path": "<folder>/gears", "approval": "<from plugin.inspect>", "entry": "mate",
  "params": {"gear_id": "g1", "relation": "meshes", "size_by": "ratio", "ratio": 2}}}
```

The full reference, with every field, reply, refusal and warning, and the tables of which fields control which: [docs/usage.md](docs/usage.md).

## The manual

Open it with **Gearwright › manual**; its dialog has one field, the Topic (the manifest titles the entry "Manual" and tells you to choose a topic and press Run; whether SolidCraft shows that title and line in the dialog has not been seen yet, on 0.52.0 or 0.53.0). Choose a topic and press **Run**: the page is drawn in the 3D view, in the design's root component, beside your bodies (at the origin in an empty design, otherwise just clear of the bodies on the nearest side, never over or under them), and the camera turns square on to it, placed clear of the ribbon, the Browser and the History bar. A page is a title, a picture drawn from the plugin's own geometry (the gears on a page are ones Create Gear and Mate Gear would make, by the plugin's own rules), a short explanation and the related topics. The topics, grouped as in the list:

- **Start:** Start here.
- **Gear types:** Spur gear, Helical gear, Herringbone gear, Double helical gear, Ring gear, Rack, Worm.
- **Teeth:** Module, Teeth, Pressure angle, Addendum and dedendum, Profile shift, Backlash, Root fillet, Tooth chamfer.
- **Size and shape:** Face width, Helix angle and hand, Groove width, Ring rim, Rack height and length, Position and axis.
- **Centre:** Bore; Keyway; Hub, set screw and nut trap; Body: solid, spokes, holes.
- **Working together:** Meshing side by side, Same shaft, Crossed helical gears, Pinion in a ring gear, Pinion on a rack, Worm drive, Editing linked gears.

The first choice of the list, **Close the manual**, removes the page and returns the view to Home (the list opens on Start here).

Every field in Create Gear, Mate Gear and Edit Gear explains itself in one sentence and ends with the page to read, as "Manual: Backlash". Every limit a page quotes is the one the plugin applies (`gear_math::limits`, tied by tests).

The page is made of sketches named `Manual Picture`, `Manual Text`, `Manual Text 2` and so on, and nothing else; the plugin records which ones in the design. It goes away by itself:

- running the Manual again replaces it with the new topic's page (there is never more than one);
- **Close the manual** removes it and leaves the design as it was before the first page;
- the next Create Gear, Mate Gear or Edit Gear removes it before building (List leaves it);
- one **Undo** after the Manual removes it, since each run is one undo step.

Only the sketches the plugin recorded are removed, so a sketch of your own stays, whatever its name; without a record (a page from an earlier build, or one whose record an older version dropped) nothing is removed, and Close the manual says so: delete such a page's sketches (`Manual Picture`, `Manual Text`, `Manual Text 2` and so on) by hand. If one of the page's names is already taken in your design, the page is drawn under the next free set (`Manual Picture (2)`, `Manual Text (2)`, …). Nothing you made is ever deleted: if you build a feature on a page's sketch (an extrude of the picture, say), Create, Mate and Edit leave the page where it is and say so in a warning, and the Manual and Close the manual refuse, naming your feature, until you delete it or build it on a sketch of your own. Anything you draw inside one of the page's sketches is part of that sketch and goes with the page. The page never touches your gears, their links or which component is active. SolidCraft 0.52.0 did not show a sketch-only result in a dialog's live preview (seen in the app on 0.52.0; not seen again on 0.53.0), so the page appears when you press Run, not while the dialog is open.

From a script, `plugin.run` with entry `manual` and `{"topic": "<id>"}` draws a page (the ids are the manifest's, such as `pressure_angle`); `{"topic": "close"}` removes it.

## Limits

- Bevel, planetary and hypoid gears are not made (see [Roadmap](#roadmap)).
- Worm drives: a worm has 1 to 4 starts and an axial module of 1.25 to 5; its wheel has 12 to 80 teeth (at least 17 at a pressure angle of 20°). The strong wheel is made for 1-start worms only (a worm of 2 to 4 starts gets the plain wheel), and a strong wheel wider than 12 mm needs at least 17 teeth. It was built and checked on a grid of tested sizes; outside them SolidCraft may refuse to build a strong wheel the rules allow, and then the run fails with SolidCraft's message and nothing in the design is changed: choose the plain wheel or other values. A worm of a small lead angle (under about 6°, as the default's 5.7°) usually holds its wheel still when the motor stops, but that depends on friction, wear and vibration: never rely on it for safety, as for a load that could fall; use a brake or a lock.
- Values outside a field's limits are refused, naming the field: module 0.3 to 20, 4 to 400 teeth (a ring 10 to 400, a rack 4 to 200 and at most 2000 mm long), and so on. So are gears whose teeth would come to a point or whose spaces close, centres that do not fit (a bore, hub, keyway, set screw, nut trap, spokes or holes too large for the gear), and gears over 2000 mm across.
- Mate Gear refuses a pair whose teeth would collide (usually an undercut pinion: use automatic profile shift), a ring too small for its pinion (it names the smallest), a rack too short, and a contact ratio under 1. It always builds a new partner: it cannot link two gears that already exist.
- Edit Gear refuses a change that would break a mesh, such as the module of a gear that meshes. New teeth on a meshing gear move its partners, but not on a crossed axis, not round a loop of meshing gears, and not more than 130 moved axes and remade links in one edit. Very large gears without backlash can be too costly to re-check within one plugin run; give them some backlash.
- Some builds are slow: a herringbone gear about 20 seconds, a 400-tooth gear about a minute, a strong worm wheel from about 10 seconds to about 2 minutes (about a minute for the default 40 teeth). The dialog's preview shows the plain wheel in its place; Run builds the strong one.

The details, and why: [docs/limits.md](docs/limits.md). Older versions and the designs they made: [docs/versions.md](docs/versions.md).

## Build and test

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `jq` and `solidcraft-cli` (Gearwright 0.4.0 is tested with 0.53.0: `just test` in full, `just wheel-check` and the worm mesh scripts, but not yet the whole of `just mesh-check`; Gears 0.3.0 was tested with 0.52.0).

```
just build         # compile and make gears/gears.wasm
just check         # solidcraft-cli plugin check gears
just test          # the Rust tests, the plugin's test cases and the scripted checks
just mesh-check    # turn a sample of mated pairs through a pitch on real solids (run it alone: over an hour)
just wheel-check   # build strong worm wheels at the corners of their tested sizes (run it alone: about six minutes)
just manual-check  # every manual page through the plugin, kept, replacing a page: under 200 host calls and 3 s each; Close and Create remove it
just manual-pages  # draw the manual's pages to target/manual/<topic>.png
just icons         # draw the icons in gears/icons/
just zip           # build, then make gears.zip for Install plugin…
```

What each check proves, the test sample, timings and the rules for working on the code: [docs/development.md](docs/development.md). Verified SolidCraft command behaviour: [docs/reference/commands.md](docs/reference/commands.md).

## Roadmap

Planned, not built: bevel gears, planetary sets and hypoid gears. Worm drives came in 0.4.0.

## User manual

A 40-page manual for people who are new to gears, from installing the plugin to a printed, working pair, comes with every release: download `Gearwright-0.4.0-User-Manual.pdf` from the [latest release](https://github.com/Starkhammar/solidcraft-gearwright/releases/latest).

## Questions, ideas, problems

Ask a question or show what you made in [Discussions](https://github.com/Starkhammar/solidcraft-gearwright/discussions); report a problem or suggest a gear in [Issues](https://github.com/Starkhammar/solidcraft-gearwright/issues).

## Licence

MIT: see [LICENSE](LICENSE).
