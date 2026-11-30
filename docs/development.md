# Development

How Gears is built and tested, what the checks prove and how long they take. Verified SolidCraft behaviour (command parameters, replies, costs and quirks) is recorded in [reference/commands.md](reference/commands.md); add to it what you verify.

## Build

You need Rust with the `wasm32-unknown-unknown` target, `wasm-tools`, `just`, `jq` and `solidcraft-cli` (tested with 0.52.0).

```
just build         # compile and make gears/gears.wasm
just check         # solidcraft-cli plugin check gears
just test          # gear-math's tests (release) and gears-plugin's, the plugin test cases, the 0.1.0-design check, the follow undo check, the ring hand check, the fuel check, the dialog hook check and the manual check
just fuel-check    # the heaviest pinned cases with two thirds of the manifest's fuel (the margin a run keeps)
just hook-check    # the dialog hook through SolidCraft: its hints on the owner's train, and the largest design it reads with half its fuel
just mesh-check    # turn a sample of mated pairs through a pitch on real solids (run it alone: about 40 minutes, timed studies)
just test-designs  # remake the .sc designs the test cases start from
just manual-check  # every manual page as a kept run replacing a page, under 200 host calls and 3 s each; Close and Create remove the page
just manual-pages  # draw the manual's pages headless to target/manual/<topic>.png (all, or the topics named), at the app window's aspect
just icons         # draw every icon in gears/icons/ with tools/icons/icons.py (isometric, the app's palette)
just zip           # build, then make gears.zip for Install plugin...
```

## Checks

`just test` runs the native tests, the plugin's test cases (`gears/tests/*.json`) on SolidCraft, `just stage1-check` (a design saved by 0.1.0 gets its placement id at its first rebuild), `just follow-undo-check` (one Undo undoes an edit that moved gears to fit new teeth, links included, and Redo makes it again), `just ring-hand-check`, `just fuel-check`, `just hook-check` (the dialog hook's hints for Mate Gear and Edit Gear on the owner's train, and Edit's position, through `plugin.run`, which calls the hook before the entry: a copy built with the `hook-echo` feature hands them to the entry, which replies with them; and the largest designs the hook reads, a chain of full records, a chain and a star of the smallest, each gear in its own placed component, answered with half of the 10,000,000 fuel a hook may use, and one gear more answered with no hint or no position) and `just manual-check`: every manual page drawn by a kept run through the real plugin into a design that already holds a page (so each run also removes one), each under 200 host calls and 3 s; then, on saved designs, a run, a second run and Close the manual leave no sketch, no timeline entry, no body and no gears data, the same two runs without Close leave exactly the second page (the control), and a run followed by Create Gear leaves the same bodies, sketches, timeline and gears data as Create Gear alone. A plugin case's model has no sketches, so the cases cover only the manual's replies and bodies. Every parallel pair is checked before it is built (the 2D section through one tooth pitch); in addition a sample of pairs is checked on real solids by `just mesh-check`. Each script in `gears/tests/mesh/` creates a gear, mates a partner (or edits a linked pair), turns the picked gear through one tooth pitch in 18 steps, and runs SolidCraft's `motion.interference` on the solid bodies. It must report no overlap at any step (see below for the touching ring pairs). The sample:

- parallel axes: spur; spur with profile shift (a 10-tooth pinion with Auto shift and a 25-tooth partner, so the working centre distance is not the standard one); helical right hand (turned first, partner of its own width); helical left hand (turned first); herringbone and double helical as previews (two bodies each) and as kept runs (one body each, turned first);
- ring gears: a ring around a spur pinion (also at module 5, on axis X and turned first, with a shifted pinion), a pinion in a picked ring, helical and herringbone rings, a helical ring of its own width;
- racks: a rack beside a spur, helical and shifted pinion, a pinion on a picked rack (straight and helical, of its own width), a pinion near either end of a rack, on axis X, and a left-hand rack placed by hand under a right-hand pinion;
- crossed axes: 45°, a right angle (turned first), opposite hands, and a parallel partner mated onto a crossed (tilted) partner;
- a compound shaft train;
- edits of linked pairs: spur width and centre, helical width, the shaft train, a crossed partner's bore, a ring's rim, a pinion in a helical ring made wider, a rack made longer, a helical rack made wider;
- edits of a meshing gear's teeth, the train moved to fit (`edit-follow-*`, each driven off zero first): the owner's train g1 z20 – g2 z20 – g3 z38 with the last gear made 30 teeth, the middle one 30 and the first one 12 (Auto shift); a helical train whose middle gear (of its own width) gets 25 teeth; a ring round a pinion made 54 teeth, a pinion in a picked ring made 21; a pinion with a rack made 17 teeth, a pinion on a picked rack made 16; a compound train whose shaft moves with the gear changed; herringbone and double helical trains as kept runs (one body each, turned first), their middle gear made 28 teeth; a crossed partner further down a helical train moved and driven when the first gear is made 24 teeth.

That is 51 scripts. A ring pair touches its pinion: SolidCraft reports it `clear: false` with a collision of shared volume exactly 0 (contact of the meshes, not overlap), so a script passes when every result is clear or touches with volume 0, and fails on any shared volume above 0.

The 12 controls in `gears/tests/mesh/control/` must collide: the 45° crossed pair, the right-angle crossed pair, the shaft train, the helical pair, a ring pair and a rack pair, each with the partner turned (or slid) half a pitch off its phase, and the owner's train after its middle gear was made 30 teeth with the last gear then turned half a pitch; a ring at module 5 turned 0.1° past its backlash; a rack linked the wrong way round (twice); a ring and a rack of the wrong hand. A control passes only on a collision of measured volume above 0, or, where SolidCraft could not measure the volume, of a depth above 0.5 mm. They prove the check can tell a wrong phase from a right one: a clear result means the teeth really sit in each other's gaps, not that the check saw nothing.

No plugin case can tell a ring's hand: a left-hand ring is the mirror image of a right-hand one, and every value a case can assert (volume, area, centre of mass, faces, bounding box) is the same for both. The hand is pinned by `just ring-hand-check` (part of `just test`: a thin box probes the ring's top face, where a right-hand ring's material lies on the other side from a left-hand ring's) and by the ring mesh scripts with their wrong-hand control.

The native tests take time in a debug build: on the development machine (8 cores) `cargo test -p gear-math` took 1 min 51 s, and 2 min 20 s while the machine was busy with other work (about 770 seconds of processor time; the comparisons of the 2D checks with their brute-force references are most of it, and the longest single test sets the wall time), and `cargo test -p gears-plugin` 9 to 20 s. In a release build (`cargo test --release -p gear-math`) the same tests take about 15 s, so `just test` runs gear-math's tests in release (and gears-plugin's in debug). `just fuel-check` runs the heaviest pinned cases with two thirds of the manifest's fuel and takes about three minutes more; `just manual-check`, the last step, about two minutes. The whole of `just test` took 16 min 22 s on 2026-11-30 (Gears 0.3.0 with the manual's Task 10, solidcraft-cli 0.52.0, nothing else running), and 17 min 17 s with the edit that moves the train (155 cases; another SolidCraft session was running on the machine), 18 min 5 s with the dialog hook (156 cases and `just hook-check`), and 18 min 33 s after its first review (157 cases, the larger `just hook-check`).

No check sees the app's dialogs. Owner checks (reference/commands.md, "The dialog hook"): whether the app draws the ratio hint under Teeth (and Ratio) in Mate Gear and Edit Gear and clears it when there is nothing to say; whether the dialog's `values` carry the picked gear (`gear`, which Mate's hint needs) and the `gear_id` the Edit form is opened with (which Edit's hint and position need), as `plugin.run` does; and that the position the Edit form shows is unchanged by the hook. How long `component.list` takes in a design with hundreds of real components (bodies, features, sketches) is not measured against the hook's 250 ms: the checks use empty filler components, and 2,000 of them answered within a 101 ms run. A hook that ran over its 250 ms would fail a scripted create or mate as a whole (as an error or a lack of fuel does, both seen headless); `just hook-check` keeps a run of the largest design the hook reads at about 90 to 140 ms, entry included. The app's live preview of an edit that moves gears to fit new teeth has not been seen yet either (an owner check): headless, a preview run (`plugin.run` with `preview: true`) moves the gears as Run does, and the native test `the_preview_moves_as_the_run_does` holds the two to the same placements.

Run `just mesh-check` on its own, not alongside `just test` or another SolidCraft run: each study has a time budget (`budget_s`), and a study that runs out of it before its last sample is reported UNFINISHED and fails the check (it is neither a pass nor a collision).

## The README's pictures

The pictures in `docs/images/` are made with what the repository already has; none is drawn by hand.

- `showcase.png`, `types.png`, `ring-pair.png`, `rack-pair.png`: `sh tools/showcase/make.sh` (after `just build`) runs the scenes in `tools/showcase/*.json` through the plugin's own `create` and `mate` entries, headless, and draws each with `solidcraft-cli snapshot ... --camera ... --no-grid --no-axes --quality fine --body "gN Gear:color=#rrggbb"`. About 80 seconds.
- `icons.png`: `sh tools/icons/contact-sheet.sh` draws the 14 icons of `gears/icons/` with `rsvg-convert` and ImageMagick's `magick montage` (tools of the development machine, not dependencies of the build).
- `manual-start-here.png`, `manual-backlash.png`, `manual-pinion-in-ring.png`: headless renders of the pages as the plugin draws them, with the entry's own camera at the app window's size (`solidcraft-cli snapshot target/manual/<topic>.json --width 2692 --height 1626 --no-grid --no-axes --camera <the reply's camera>`, scripts from `just manual-scripts`), cropped to the part of the view the app's panels leave free (`magick ... -crop 1831x1041+592+374 +repage -resize 1600x`: x 22 % to 90 %, y 23 % to 87 %).

## Working on Gears

- Every fact about SolidCraft that the code relies on is verified with `solidcraft-cli` first and recorded in [reference/commands.md](reference/commands.md), with the version it was verified on.
- A limit lives once, in `crates/gear-math/src/limits.rs`; `validate`, the partner rules and the manual's pages use the constants, and tests hold each to the rule.
- A geometry change needs `just mesh-check` as well as `just test`; run it alone.
- A change to a manual page: keep it within its text budget (520 characters, at most four explanation lines of 95), run `just manual-check` and look at the page from `just manual-pages`.
- Every field of Create, Mate and Edit names the manual page that explains it (`Manual: <title>` at the end of its description), pinned in `FIELD_TOPICS` in `crates/gears-plugin/src/manifest.rs`.
- British spelling (centre, colour, anticlockwise): the tests refuse the American forms in the descriptions and on the pages.
