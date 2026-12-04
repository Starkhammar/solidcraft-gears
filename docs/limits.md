# Limits

What Gearwright does not make, what it refuses and why, and how long its builds take. The limits of each field are in the [Parameters](usage.md#parameters) table, and Mate Gear's own refusals in [What Mate Gear refuses](usage.md#what-mate-gear-refuses).

## Not in this version

Bevel gears, planetary sets (as one command) and hypoid gears are not made by this version: see the Roadmap in the [README](../README.md#roadmap). Mate Gear cannot link two gears that already exist; it always builds a new partner ([Mate Gear](usage.md#mate-gear)).

## Worm gears

A worm is made by Create Gear, its wheel by Mate Gear (Worm drive), or a worm by Mate Gear for a helical gear made with Create (see [Mate Gear](usage.md#mate-gear)).

The wheel comes in two kinds. The **strong** wheel's teeth are calculated from the worm's thread: each tooth is shaped, plane by plane across the wheel's width, to follow the thread as it winds past, and the tops of the teeth are hollowed to wrap round the worm, so a tooth bears on the thread along a line and the taller edges of the teeth carry the load out to the full width. The **plain** wheel is a helical gear whose teeth slant at the worm's lead angle: it builds in seconds, but touches the thread at points only, so it carries less and wears sooner, and with a worm whose thread share is not 0.5 it has some play (warned `plain_wheel_play`).

Their rules:

- a worm has 1 to 4 starts, an axial module of 1.25 to 5, a pitch diameter of 6 to 20 axial modules, a lead angle up to 45°, a thread share of 0.4 to 0.5, at most 20 leads of length, and a core wall of at least 2 mm round its bore; a thread tip under 0.8 mm is warned (`thin_thread_tip`);
- a worm wheel has 12 to 80 teeth (more at a pressure angle of 20°, where its teeth would be undercut: 17), and is at most 0.7 times its worm's tip diameter wide; the worm must cover the length of it the wheel's teeth reach;
- the strong wheel (its teeth calculated from the worm's thread) is made for 1-start worms only, needs a backlash of at least 0.1 mm, and wider than 12 mm (5 planes) at least 17 teeth; it takes SolidCraft about 10 s to about 2 minutes to build. It was built and checked on a tested grid (modules 1.25 to 5, 12 to 80 teeth, both pressure angles), and turned against its worm on real solids at two sizes only (the default 40-tooth wheel 12 mm wide, 3 planes, both hands and after edits; 40 teeth 15 mm wide, 5 planes): other sizes are build-checked only; outside it SolidCraft may refuse a wheel these rules allow, and then the whole run fails with SolidCraft's message and the design is unchanged: choose the plain wheel or other values;
- a worm wheel meshes only with its worm, and a worm shares its shaft with no gear in this version;
- a worm whose lead angle is under about 6° (the default worm's is 5.7°) is likely to hold its wheel when it is not driven, but whether it does depends on friction, lubrication, wear and vibration, and has not been measured: never rely on it for safety (a load that could fall, a door, a lift): use a brake or a lock.

A strong wheel's tops are always hollowed: the hollow is turned into the blank the tooth spaces are cut from, which SolidCraft built at every tested size, up to 80 teeth. No strong wheel is built with flat tops instead; where SolidCraft refuses one, the run fails as above.

## Refusals

The plugin refuses to build, and tells you which field to change, when the following happen. A value outside its field's range is refused in one plain sentence that names the field as the dialog shows it, what was entered and the whole range (`Module 50 mm is too large: use 0.3 to 20 mm.`), and each number field's description in the dialog shows its range before anything is typed.

- a value is outside the limits in the [Parameters](usage.md#parameters) table;
- a number is not finite;
- the teeth would come to a point (too few teeth with a large profile shift);
- the root circle would pass the centre, or the tip circle would be inside the base circle (see `addendum` and `dedendum`);
- the tooth spaces close above the root circle (a large dedendum at a high pressure angle), or come so close to it, or the teeth so close to a point, that an arc of the outline would be shorter than SolidCraft can build (under 4e-5 mm or 6e-6 rad: refused as spaces that close, on `dedendum`, or as teeth that come to a point);
- a ring gear's spaces come to a point at the root or its teeth at the tips, or a rack's spaces close at the root, or a rack's teeth come to a point; a rack is not 1 mm taller than its teeth; a herringbone rack;
- a helical, herringbone or double helical gear is so wide that its teeth would twist more than 4 turns;
- a double helical gear's groove is under 0.5 mm, or leaves a tooth row under 1 mm wide;
- the gear would be more than 2000 mm across (a ring: on `module` when its teeth alone are too large, on `ring_rim` when the rim makes it so), or a rack longer than 2000 mm (`teeth` × pitch);
- the bore, hub, keyway, set screw or nut trap does not fit (see the limits column of [Parameters](usage.md#parameters));
- the spokes or holes do not fit: the rim is thinner than one module, the ring for the pockets is under 2 mm wide, the holes would be under 2 mm across, or the spokes would overlap next to the hub or bore. Use fewer, or a thinner rim;
- a rebuild of a linked gear would break its mesh or shaft (see [Editing linked gears](usage.md#editing-linked-gears)), or a gear it is linked to, or one on its shaft, cannot be found in the design;
- a new tooth count or profile shift of a meshing gear would have to move a gear it cannot move: a crossed mate of the edited gear, a loop of meshing gears, a gear that cannot be read or found or has lost its shaft lock, or more than 130 axis joints and links in one edit (each joint moved and each of the gear's links made again is one SolidCraft call; the limit keeps an edit under 200 of the 256 calls a plugin run may make; see [Editing linked gears](usage.md#editing-linked-gears));
- for Mate Gear, see [What Mate Gear refuses](usage.md#what-mate-gear-refuses).

The limits a refusal applies are named constants (`crates/gear-math/src/limits.rs`), held to the rules by tests, and the manual quotes them from there.

The smallest ring Mate Gear accepts for a pinion is a geometric limit, not a printing one: see "The smallest ring is a geometric limit" under [Rings and racks in Mate Gear](usage.md#mate-gear).

## How long a build takes

- A herringbone gear takes about 20 seconds for the final run (the two twisted halves are joined). A kept herringbone rebuild with the default bore took 35.5 seconds in testing. The preview is quick and shows two halves.
- A double helical gear takes about 10 seconds for the final run (10.3 to 10.5 seconds for the default gear with its 5 mm bore in testing; 22.6 seconds for the default herringbone and 3.5 seconds for the default helical gear on the same machine). Its preview shows the two rows as two bodies and takes about 9 seconds: mirroring the twisted row costs most of the time, not the join.
- A gear with 200 teeth takes about 15 seconds. Large pairs take long to build: in one measured run (module 1, no bore, root fillet on), the mate step for a 400-tooth partner of a 400-tooth gear took 33 s wall time on the development machine, after 56 s to create the 400-tooth gear; times on another computer will differ. SolidCraft's sketch and extrude of so many teeth take the time; the mesh check takes a few milliseconds.
- Ring gears take longer than wheels of the same size: in testing a straight 60-tooth ring (module 2) took 1.7 s, a helical one 6.1 s, a kept herringbone one 20 s (its preview 11 s), and a 400-tooth module 1 ring 15 s straight, 32 s helical and 108 s as a kept herringbone. A rack is one sketch line and one extrude or sweep whatever its tooth count: under 2 s at 200 teeth.
- A strong worm wheel takes from about 10 s to about 2 minutes to build, depending on its size and teeth (measured on solidcraft-cli 0.53.0 and 0.52.0, whole runs, on a development machine that was sometimes busy): at module 2 and 12 mm wide, 17 s with 12 teeth, 35 s with 24, 62 s with 40, 67 s with 60 and 73 s with 80; at module 5 and 30 mm wide (5 planes) up to 120 s with 80 teeth; the slowest a tooth, module 2 with 17 teeth and 15.5 mm wide, about 100 s. Mate Gear's whole run for the default pair took 55 to 72 s. The preview shows the plain wheel in its place (a plain wheel builds in about 3 to 5 s), and Run builds the strong one; the preview's note quotes an estimate for the wheel (50 s for the default 40 teeth). An edit that moves a strong wheel already built takes SolidCraft about 55 s more (a worm made longer: 70 to 75 s; a new worm diameter, the wheel calculated again and moved: 105 to 107 s).
- An edit of a gear whose partners are large and have no backlash can be refused because the re-checks would take longer than one plugin run may: see [Editing linked gears](usage.md#editing-linked-gears).
