wasm := "target/wasm32-unknown-unknown/release/gears_plugin.wasm"

build:
    cargo build --release --target wasm32-unknown-unknown -p gears-plugin
    wasm-tools component new {{wasm}} -o gears/gears.wasm

check:
    solidcraft-cli plugin check gears

# gear-math's tests run optimised: about 15 s in release against two to three minutes in debug
# (the 2D checks against their brute-force references). gears-plugin's take seconds in debug.
test: build
    cargo test --release -p gear-math
    cargo test -p gears-plugin
    solidcraft-cli plugin test gears --require-cases
    just stage1-check
    just follow-undo-check
    just ring-hand-check
    just fuel-check
    just hook-check
    just range-check
    just manual-check

# The fuel margin, pinned. Every pair check counts its work and gives up at a limit, and a run's
# checks share one budget (gear-math `mesh_check::RunWork`), so that the heaviest run needs at
# most two thirds of the manifest's fuel: a margin of 1.5 (docs/reference/commands.md, "The fuel
# of a run"). Here the pinned worst-cost cases run in a copy of the package whose fuel is the
# manifest's times 2 / 3; a case that runs out of it fails, so a change that makes a check or a
# run dearer in fuel is noticed. The cases: the internal check refused at its limit and its
# heaviest accepted pinned pair, a refusal's search for the smallest ring, the external check
# refused at its limit, the costliest rack check found, an edit refused when the run's budget
# is spent (the dearest external units measured), and a face width edit of the pinion of the
# heaviest accepted ring pair (the ring check again, then the pinion rebuilt). `edit-script` is there only because
# `plugin test` runs an entry without a case with its defaults, which `edit` refuses. The copied
# manifest also holds the `manual` entry, which has no case here either: `plugin test` runs it
# with its defaults as a kept run, which draws the Start here page (`manual (defaults)`). Create,
# Mate and Edit remove a manual page first: with no record of one (as in these cases) they do
# nothing about it and make no host call; with one, 2 host calls (Edit 3, and one
# timeline.dependents a page sketch when a feature follows the page) and under 1e7 fuel
# (edit-pinion-395-in-400-wider passes at 1.1225e10 alone and at 1.1230e10 after a manual run,
# to 5e6; commands.md, "The manual"). The other
# pinned cost cases (`mate-helical-m03-400-hx45-backlash-0`, `mate-ring-391-on-386-pa25`,
# `mate-rack-helical-m03-400-backlash-0`, `mate-rack-m03-400-tall-backlash-0`,
# `mate-m03-400-backlash-0-too-long-to-check`) pass at this fuel too, but take seven more
# minutes of building and are left to the full suite.
fuel-check: build
    #!/bin/sh
    set -e
    pkg=target/fuel-check/gears
    rm -rf target/fuel-check
    mkdir -p $pkg/tests
    cp -R gears/gears.wasm gears/icons $pkg/
    fuel=$(jq '.runtime.limits.fuel * 2 / 3 | floor' gears/plugin.json)
    jq -c --argjson fuel "$fuel" '.runtime.limits.fuel = $fuel' gears/plugin.json > $pkg/plugin.json
    for case in mate-ring-too-close-to-check mate-pinion-395-in-400-pa25 mate-ring-387-gives-up-naming mate-m04-400-too-long-to-check mate-rack-m03-400-pa25-backlash-0 edit-too-many-large-partners edit-pinion-395-in-400-wider edit-script; do
        cp gears/tests/$case.json $pkg/tests/
        design=$(jq -r '.design // empty' gears/tests/$case.json)
        if [ -n "$design" ]; then cp gears/tests/$design $pkg/tests/; fi
    done
    echo "fuel-check: the pinned worst-cost cases with fuel $fuel (the manifest's $(jq '.runtime.limits.fuel' gears/plugin.json) times 2 / 3)"
    solidcraft-cli plugin test $pkg

# A record saved by Gears 0.1.0 (no occurrence_id) gets its placement's id at its first rebuild:
# gears/tests/stage1/rebuild-backfills-id.json rebuilds g1 of the stage 1 fixture stage1-spur.sc
# and reads the saved record before and after (a plugin case cannot read the gears data).
stage1-check: build
    #!/bin/sh
    set -e
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    mkdir -p target/stage1
    sed -e "s|@GEARS@|$gears|g" -e "s|@APPROVAL@|$approval|g" gears/tests/stage1/rebuild-backfills-id.json > target/stage1/rebuild-backfills-id.json
    solidcraft-cli run target/stage1/rebuild-backfills-id.json --in gears/tests/stage1-spur.sc --results --json-out target/stage1/rebuild-backfills-id.out --quiet
    if jq -e '(.[0].document.gears.g1 | has("occurrence_id") | not) and .[2].document.gears.g1.occurrence_id == 2' target/stage1/rebuild-backfills-id.out > /dev/null; then
        echo "stage1 rebuild-backfills-id: occurrence_id saved"
    else
        echo "stage1 rebuild-backfills-id: FAILED (target/stage1/rebuild-backfills-id.out)"
        exit 1
    fi

# One Undo undoes a whole edit that moved gears to fit new teeth, and Redo makes it again (a plugin
# case cannot undo): on owner-train.sc driven to 7 deg, g2 rebuilt with 30 teeth moves g2 to x 50 and
# g3 to x 118; after edit.undo List gives g2 with 20 teeth at x 40, g3 at x 98 and SolidCraft's
# links their old ratios; after edit.redo g2 has 30 teeth at x 50 again, g3 at x 118.
follow-undo-check: build
    #!/bin/sh
    set -e
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    run() { jq -n --arg path "$gears" --arg approval "$approval" --arg entry "$1" --argjson params "$2" \
        '{command: "plugin.run", params: {path: $path, approval: $approval, entry: $entry, preview: false, params: $params}}'; }
    mkdir -p target/follow
    { echo '{"command": "joint.drive", "params": {"joint": "g1 Axis", "value": 7}}'; run create '{"gear_id": "g2", "teeth": 30}'; \
      echo '{"command": "edit.undo", "params": {}}'; run list '{}'; echo '{"command": "joint.list", "params": {}}'; \
      echo '{"command": "edit.redo", "params": {}}'; run list '{}'; } | jq -s '{commands: .}' > target/follow/undo.json
    solidcraft-cli run target/follow/undo.json --in gears/tests/owner-train.sc --results --json-out target/follow/undo.out --quiet
    at='def at($g): .result.gears[] | select(.gear == $g) | [.spec.teeth, (.origin_now[0] * 1e6 | round / 1e6)];'
    if jq -e "$at"' (.[3] | at("g2") == [20, 40] and at("g3") == [38, 98]) and ([.[4].links[].coupling | [.ra, .rb]] == [[20, 20], [20, 38]]) and (.[6] | at("g2") == [30, 50] and at("g3") == [38, 118])' target/follow/undo.out > /dev/null; then
        echo "follow undo: one Undo puts g2 (20 teeth, x 40), g3 (x 98) and the links back; Redo moves them again"
    else
        echo "follow undo: FAILED (target/follow/undo.out)"
        exit 1
    fi

# A ring's hand shows in no value a plugin case can assert (a left ring is the mirror image of a
# right one), so it is pinned here on the body: a thin box across one pitch at radius 55..70 on +x,
# just below the top face (gears/tests/hand/). A fresh ring has a space centred on +x at its lower
# face; a right-hand ring's spaces turn counter-clockwise going up (by 3.266 deg over its width),
# so the ring left in the box at the top lies at y > 0, and at y < 0 for a left hand
# (commands.md, Ring gears).
ring-hand-check: build
    #!/bin/sh
    set -e
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    mkdir -p target/hand
    for hand in right left; do
        sed -e "s|@GEARS@|$gears|g" -e "s|@APPROVAL@|$approval|g" gears/tests/hand/ring-$hand.json > target/hand/ring-$hand.json
        solidcraft-cli run target/hand/ring-$hand.json --results --json-out target/hand/ring-$hand.out --quiet
        y=$(jq '[.[] | objects | select(has("interferences"))][0].interferences[0].center[1]' target/hand/ring-$hand.out)
        if [ "$hand" = right ]; then sign='> 0'; else sign='< 0'; fi
        # an empty probe gives null, and jq takes null < 0 as true: the value must be a number
        if jq -e -n --argjson y "$y" "(\$y | type) == \"number\" and \$y $sign" > /dev/null; then
            echo "ring hand $hand: the top overlap lies at y $y ($sign)"
        else
            echo "ring hand $hand: FAILED, the top overlap lies at y $y, not $sign (target/hand/ring-$hand.out)"
            exit 1
        fi
    done

# Every number field of Create Gear (and Edit Gear) and Mate Gear given a value below and above its
# range, through SolidCraft: the cases of gears/tests/ranges/sweep.json (pinned natively by
# gears-plugin `ranges::the_sweep`, which also holds every number field of the manifest to having
# them). The schema has no bounds, so each value must reach the plugin: the run is refused with
# exactly `Gearwright: <the case's message>`, not SolidCraft's own terse refusal (`must be at most
# 20`). Each case runs alone (a refused step ends a script): its `setup` creates as kept runs, then
# the case as a preview, as the dialog runs it while a value is typed.
range-check: build
    #!/bin/sh
    set -e
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    rm -rf target/range-check
    mkdir -p target/range-check
    n=$(jq '.cases | length' gears/tests/ranges/sweep.json)
    failed=0
    i=0
    while [ $i -lt $n ]; do
        jq --arg path "$gears" --arg approval "$approval" --argjson i $i '.cases[$i] as $c | {commands: (
            [($c.setup // [])[] | {command: "plugin.run", params: {path: $path, approval: $approval, entry: "create", preview: false, params: .}}]
            + [{command: "plugin.run", params: {path: $path, approval: $approval, entry: $c.entry, preview: true, params: $c.params}}])}' \
            gears/tests/ranges/sweep.json > target/range-check/case-$i.json
        want="Gearwright: $(jq -r --argjson i $i '.cases[$i].message' gears/tests/ranges/sweep.json)"
        if solidcraft-cli run target/range-check/case-$i.json --quiet > /dev/null 2> target/range-check/case-$i.err; then
            echo "range-check: FAILED, case $i was accepted: $(jq -c --argjson i $i '.cases[$i] | [.entry, .params]' gears/tests/ranges/sweep.json)"
            failed=$((failed + 1))
        else
            got=$(sed -n 's/^error: step [0-9]* (plugin.run): //p' target/range-check/case-$i.err)
            if [ "$got" != "$want" ]; then
                echo "range-check: FAILED, case $i: $(jq -c --argjson i $i '.cases[$i] | [.entry, .params]' gears/tests/ranges/sweep.json)"
                echo "  wanted: $want"
                echo "  got:    $(cat target/range-check/case-$i.err)"
                failed=$((failed + 1))
            fi
        fi
        i=$((i + 1))
    done
    if [ $failed -gt 0 ]; then
        echo "range-check: $failed of $n cases FAILED"
        exit 1
    fi
    echo "range-check: all $n values out of range refused by Gearwright with the message its case pins"

# The dialog hook through SolidCraft (commands.md, "The dialog hook"). A script's plugin.run calls
# an entry's hook once before the entry, with the params given and the schema defaults; its hints
# reach no reply, so this check builds a copy of the plugin with the `hook-echo` feature, whose create
# and mate declare one more field, `probe`: the hook also sets its default to the hint it gives
# (`teeth: ...` or `ratio: ...`, `none` with no hint, then ` | at x, y, z, axis` when it gives
# Edit's position), and the entries reply with it instead of building. On owner-train.sc: Mate on
# a picked g3 and on g3 by ratio, Edit (create with gear_id) of g3 with its own 38 teeth and with
# 30, a new gear (no hint). Then the fuel, on the largest designs the hook reads (under
# dialog::STORAGE_MAX; crate::dialog::sample_store), seeded by one copy with each gear's component
# placed by occurrence.move and empty filler components bringing the placements near
# dialog::COMPONENTS_MAX, the hook run by a copy with fuel 5,000,000, half of the 10,000,000 a hook
# may use (the margin of 2): a chain of full records and one of the smallest (a spur without a
# bore, the most gears), Mate on the last gear and Edit of it; a star of the smallest, Edit of its
# hub (every gear its partner). One gear more than the largest gives no hint, and placements over
# the limit no position. hook-times.txt keeps each run's time.
hook-check: build
    #!/bin/sh
    set -e
    cargo build --release --target wasm32-unknown-unknown -p gears-plugin --features hook-echo --target-dir target/hook-echo
    rm -rf target/hook-check
    mkdir -p target/hook-check/half/gears target/hook-check/seed/gears
    for pkg in half seed; do
        wasm-tools component new target/hook-echo/wasm32-unknown-unknown/release/gears_plugin.wasm -o target/hook-check/$pkg/gears/gears.wasm
        cp -R gears/icons target/hook-check/$pkg/gears/
    done
    probe='(.runtime.entries[] | select(.name == "create" or .name == "mate") | .input_schema.properties) += {"probe": {"type": "string", "title": "Probe", "default": ""}}'
    jq -c "$probe | .runtime.limits.fuel = 5000000" gears/plugin.json > target/hook-check/half/gears/plugin.json
    jq -c "$probe" gears/plugin.json > target/hook-check/seed/gears/plugin.json
    half="$PWD/target/hook-check/half/gears"; seed="$PWD/target/hook-check/seed/gears"
    ah=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$half\"}" | jq -r .approval)
    as=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$seed\"}" | jq -r .approval)
    run() { jq -n --arg path "$1" --arg approval "$2" --arg entry "$3" --argjson params "$4" \
        '{command: "plugin.run", params: {path: $path, approval: $approval, entry: $entry, preview: false, params: $params}}'; }
    cd target/hook-check
    { run "$half" "$ah" mate '{"gear": [{"type": "body", "name": "g3 Gear"}], "teeth": 19}'
      run "$half" "$ah" mate '{"gear_id": "g3", "size_by": "ratio", "ratio": 0.5}'
      run "$half" "$ah" create '{"gear_id": "g3", "teeth": 38}'
      run "$half" "$ah" create '{"gear_id": "g3", "teeth": 30}'
      run "$half" "$ah" create '{"teeth": 30}'; } | jq -s '{commands: .}' > owner.json
    solidcraft-cli run owner.json --in ../../gears/tests/owner-train.sc --results --json-out owner.out --quiet
    jq -r '.[].result.probe' owner.out > owner.txt
    printf '%s\n' \
        'teeth: This pair: 19 : 38 = 1 : 2 · Whole train g1 → g4: 1 : 1.053, g4 turns the opposite way to g1 · g4 turns 1.053 times for each turn of g1' \
        'ratio: Partner: 19 teeth · This pair: 19 : 38 = 1 : 2 · Whole train g1 → g4: 1 : 1.053, g4 turns the opposite way to g1 · g4 turns 1.053 times for each turn of g1' \
        'teeth: A new tooth count moves the partners to fit · Pair g2 → g3: 38 : 20 = 1.9 : 1 · Whole train g1 → g3: 1.9 : 1, g3 turns the same way as g1 · g1 turns 1.9 times for each turn of g3 | at 98.0, 0.0, 0.0, Z' \
        'teeth: A new tooth count moves the partners to fit · Pair g2 → g3: 30 : 20 = 1.5 : 1 · Whole train g1 → g3: 1.5 : 1, g3 turns the same way as g1 · g1 turns 1.5 times for each turn of g3 | at 98.0, 0.0, 0.0, Z' \
        'none' > owner.expected
    if diff owner.expected owner.txt; then
        echo "hook: Mate (picked and by ratio) and Edit on the owner's train give the expected hints, Edit g3's position, a new gear none"
    else
        echo "hook: FAILED on the owner's train (target/hook-check/owner.out)"
        exit 1
    fi
    # a worm drive: Mate on worm-drive.sc's worm by teeth 40 (a second wheel, g3), within the same half fuel
    run "$half" "$ah" mate '{"gear_id": "g1", "relation": "worm_drive", "size_by": "teeth", "teeth": 40}' | jq -s '{commands: .}' > worm.json
    solidcraft-cli run worm.json --in ../../gears/tests/worm-drive.sc --results --json-out worm.out --quiet
    worm=$(jq -r '.[0].result.probe' worm.out)
    if [ "$worm" = 'teeth: This pair: 40 : 1, the worm turns 40 times for each turn of the wheel · Whole train g1 → g2: 40 : 1 · Whole train g1 → g3: 40 : 1 · This worm covers wheels of up to 50 teeth; a longer worm takes more' ]; then
        echo "hook: Mate's worm drive on worm-drive.sc gives the expected hint"
    else
        echo "hook: FAILED, Mate's worm drive on worm-drive.sc says $worm (target/hook-check/worm.out)"
        exit 1
    fi
    # the choices (Gears 0.4.0): the worm's Mate with no relation gets Worm drive, the only one
    # the hook offers a worm, as its default, and the wheel's 40 teeth by the schema's conditional
    # default that follows it (the entry's params; the hook ran once, before, on the schema's
    # default Meshes with, so its hint is for that); asked to mesh, SolidCraft refuses the run
    # before the plugin runs, naming the field
    run "$half" "$ah" mate '{"gear_id": "g1"}' | jq -s '{commands: .}' > worm-default.json
    solidcraft-cli run worm-default.json --in ../../gears/tests/worm-drive.sc --results --json-out worm-default.out --quiet
    if jq -e '.[0].result.relation == "worm_drive" and .[0].result.teeth == 40' worm-default.out > /dev/null; then
        echo "hook: a worm's Mate with no relation takes Worm drive and 40 teeth"
    else
        echo "hook: FAILED, a worm's Mate with no relation was given $(jq -c '.[0].result' worm-default.out) (target/hook-check/worm-default.out)"
        exit 1
    fi
    run "$half" "$ah" mate '{"gear_id": "g1", "relation": "meshes"}' | jq -s '{commands: .}' > worm-meshes.json
    if solidcraft-cli run worm-meshes.json --in ../../gears/tests/worm-drive.sc --quiet 2> worm-meshes.err; then
        echo "hook: FAILED, a worm asked to mesh was run"; exit 1
    fi
    if grep -q '`relation` is outside the dialog hook' worm-meshes.err; then
        echo "hook: a worm asked to mesh is refused by SolidCraft, naming relation"
    else
        echo "hook: FAILED, a worm asked to mesh: $(cat worm-meshes.err)"; exit 1
    fi
    # a 2-start worm (its wheel deleted, then given 2 starts by the plugin itself) with no relation:
    # Worm drive and the plain wheel, worked out in the same reply, not the schema's strong one
    gears="$(cd ../../gears && pwd)"; ag=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    { echo '{"command": "component.delete", "params": {"component": "Worm wheel m2 z40 (g2)"}}'
      run "$gears" "$ag" create '{"gear_id": "g1", "type": "worm", "bore_type": "round", "bore_diameter": 5, "starts": 2}'
      run "$half" "$ah" mate '{"gear_id": "g1"}'; } | jq -s '{commands: .}' > worm-two.json
    solidcraft-cli run worm-two.json --in ../../gears/tests/worm-drive.sc --results --json-out worm-two.out --quiet
    if jq -e '.[2].result.relation == "worm_drive" and .[2].result.wheel_kind == "plain"' worm-two.out > /dev/null; then
        echo "hook: a 2-start worm's Mate with no relation takes Worm drive and the plain wheel"
    else
        echo "hook: FAILED, a 2-start worm's Mate with no relation was given $(jq -c '.[2].result' worm-two.out) (target/hook-check/worm-two.out)"
        exit 1
    fi
    # a module-3 worm made with the dialog's defaults (the hook gives its pitch diameter, 30, and
    # its length, 55 mm, which covers Mate's default wheel of 40 teeth) takes that wheel (plain,
    # for speed)
    { run "$gears" "$ag" create '{"type": "worm", "module": 3}'
      run "$gears" "$ag" mate '{"gear_id": "g1", "relation": "worm_drive", "wheel_kind": "plain"}'; } | jq -s '{commands: .}' > worm-m3.json
    if solidcraft-cli run worm-m3.json --results --json-out worm-m3.out --quiet 2> worm-m3.err \
        && jq -e '.[0].result.dims.length == 55 and .[1].result.relation == "worm_drive" and .[1].result.partner.teeth == 40' worm-m3.out > /dev/null; then
        echo "hook: a module-3 worm made with the dialog's defaults is 55 mm long and takes the default wheel"
    else
        echo "hook: FAILED, a module-3 worm with the defaults: $(cat worm-m3.err) (target/hook-check/worm-m3.out)"; exit 1
    fi
    # a link SolidCraft no longer holds (deleted there, both gears kept): Mate on helical-for-worm-base.sc
    # makes g2 for g1, the link is deleted, and g2 takes a worm (it is no longer driven)
    { run "$gears" "$ag" mate '{"gear_id": "g1", "teeth": 40, "bore_type": "none"}'
      echo '{"command": "joint.delete", "params": {"link": 0}}'
      run "$half" "$ah" mate '{"gear_id": "g2", "relation": "worm_drive"}'; } | jq -s '{commands: .}' > link-gone.json
    if solidcraft-cli run link-gone.json --in ../../gears/tests/helical-for-worm-base.sc --results --json-out link-gone.out --quiet 2> link-gone.err \
        && jq -e '.[2].result.relation == "worm_drive"' link-gone.out > /dev/null; then
        echo "hook: a gear whose driving link was deleted in SolidCraft takes a worm"
    else
        echo "hook: FAILED, a lost link: $(cat link-gone.err) (target/hook-check/link-gone.out)"; exit 1
    fi
    # a wheel whose worm was deleted by hand (its link still saved) still takes a worm
    { echo '{"command": "component.delete", "params": {"component": "Worm m2 1 start"}}'
      run "$half" "$ah" mate '{"gear_id": "g2", "relation": "worm_drive", "wheel_kind": "plain"}'; } | jq -s '{commands: .}' > worm-gone.json
    if solidcraft-cli run worm-gone.json --in ../../gears/tests/worm-drive.sc --results --json-out worm-gone.out --quiet 2> worm-gone.err \
        && jq -e '.[1].result.relation == "worm_drive"' worm-gone.out > /dev/null; then
        echo "hook: a wheel whose worm was deleted by hand takes a worm again"
    else
        echo "hook: FAILED, a wheel whose worm was deleted: $(cat worm-gone.err) (target/hook-check/worm-gone.out)"; exit 1
    fi
    : > hook-times.txt
    storage_max=$(sed -n 's/^pub const STORAGE_MAX: usize = \([0-9_]*\);/\1/p' ../../crates/gears-plugin/src/dialog.rs | tr -d _)
    components_max=$(sed -n 's/^pub const COMPONENTS_MAX: usize = \([0-9_]*\);/\1/p' ../../crates/gears-plugin/src/dialog.rs | tr -d _)
    confirm_max=$(sed -n 's/^pub const CONFIRM_MAX: usize = \([0-9_]*\);/\1/p' ../../crates/gears-plugin/src/dialog.rs | tr -d _)
    # $1 shape, $2 small records, $3 filler components: "near" (the placements just under
    # COMPONENTS_MAX), "over" (just over it) or "none", $4 extra gears, $5 the gear to edit or
    # "last": seed, place each gear's component, add the fillers, then Mate on the last gear and
    # Edit of the gear named; sets n, mate, edit and placed (whether the placements fit)
    large() {
        name="$1-$2-$3-$4"
        run "$seed" "$as" create "{\"probe_seed\": \"$1\", \"probe_small\": $2, \"probe_extra\": $4}" | jq -s '{commands: .}' > seed-$name.json
        solidcraft-cli run seed-$name.json --results --json-out seed-$name.out --save seed-$name.sc --quiet
        n=$(jq '.[0].result.seeded' seed-$name.out)
        jq -c '{commands: [.[0].result.components[] | {command: "component.create", params: {name: .name, parent: "root"}},
            {command: "occurrence.ground", params: {occurrence: "\(.name):1", grounded: false}},
            {command: "occurrence.move", params: {occurrence: "\(.name):1", to_matrix: [1, 0, 0, .x, 0, 1, 0, 0, 0, 0, 1, 0]}}]}' seed-$name.out > place-$name.json
        solidcraft-cli run place-$name.json --in seed-$name.sc --save placed-$name.sc --quiet
        if [ "$3" != none ]; then
            # empty components of about 190 bytes each, to 97 % of the limit or 1 % over it
            have=$(solidcraft-cli exec --in placed-$name.sc component.list '{"compact": true}' | jq -c . | wc -c | tr -d ' ')
            case "$3" in near) want=$((components_max * 97 / 100));; confirm) want=$((confirm_max * 70 / 100));; *) want=$((components_max * 101 / 100));; esac
            jq -n --argjson k $(( (want - have) / 190 )) '{commands: [range($k) | {command: "component.create", params: {name: "Filler \(.)", parent: "root", activate: false}}]}' > fill-$name.json
            solidcraft-cli run fill-$name.json --in placed-$name.sc --save filled-$name.sc --quiet
            mv filled-$name.sc placed-$name.sc
        fi
        bytes=$(solidcraft-cli exec --in placed-$name.sc storage.get '{"plugin": "gears"}' | jq -c . | wc -c | tr -d ' ')
        cbytes=$(solidcraft-cli exec --in placed-$name.sc component.list '{"compact": true}' | jq -c . | wc -c | tr -d ' ')
        placed=$([ "$cbytes" -le "$components_max" ] && echo yes || echo no)
        edited=$([ "$5" = last ] && echo "g$n" || echo "$5")
        x=$(jq -r --arg g "$edited" '.[0].result.components[] | select(.name | endswith("(\($g))")) | .x * 2 | tostring | if test("[.]") then . else . + ".0" end' seed-$name.out)
        { run "$half" "$ah" mate "{\"gear_id\": \"g$n\", \"teeth\": 20}"
          run "$half" "$ah" create "{\"gear_id\": \"$edited\", \"teeth\": 20}"; } | jq -s '{commands: .}' > $name.json
        if ! solidcraft-cli run $name.json --in placed-$name.sc --results --timings --json-out $name.out --quiet > /dev/null; then
            echo "hook: FAILED with $name ($n gears) and fuel 5,000,000 (target/hook-check/$name.out)"
            exit 1
        fi
        echo "$name: $n gears, gears data $bytes bytes, placements $cbytes bytes: $(jq -r '"mate \(.timings[0].ms) ms, edit \(.timings[1].ms) ms"' $name.out)" >> hook-times.txt
        mate=$(jq -r '.results[0].result.probe' $name.out); edit=$(jq -r '.results[1].result.probe' $name.out)
    }
    for case in "chain false near last" "chain true near last" "star true near g1"; do
        set -- $case
        large $1 $2 $3 0 $4
        case "$mate" in "teeth: This pair: 20 : "*) ;; *) echo "hook: FAILED, Mate on $name says $mate"; exit 1;; esac
        [ "$placed" = yes ] || { echo "hook: FAILED, $name: the placements ($cbytes bytes) are over $components_max"; exit 1; }
        [ "$cbytes" -ge $((components_max * 9 / 10)) ] || { echo "hook: FAILED, $name: the placements ($cbytes bytes) are not near $components_max"; exit 1; }
        case "$edit" in "teeth: Pair "*" | at $x, 0.0, 0.0, Z") ;; *) echo "hook: FAILED, Edit on $name says $edit (x $x)"; exit 1;; esac
        echo "hook: $name, $n gears and placements of $cbytes bytes, answered for Mate and Edit (with the position) within fuel 5,000,000 (half the hook's)"
    done
    # just under the limit of the links' confirmation (dialog::CONFIRM_MAX): Mate on and Edit of the
    # last gear of the chain look up one component (its neighbour's) and two joints (its own axis
    # and its neighbour's) in the replies; the seeded design has no joints, so nothing is greyed,
    # but the whole look is made, within the half fuel
    large chain true confirm 0 last
    jbytes=$(solidcraft-cli exec --in placed-$name.sc joint.list '{}' | jq -c . | wc -c | tr -d ' ')
    looked=$((cbytes + 2 * jbytes))
    [ "$looked" -le "$confirm_max" ] && [ "$looked" -ge $((confirm_max * 8 / 10)) ] \
        || { echo "hook: FAILED, $name: $looked bytes to look through, not just under $confirm_max"; exit 1; }
    case "$edit" in "teeth: Pair "*" | at $x, 0.0, 0.0, Z") ;; *) echo "hook: FAILED, Edit on $name says $edit (x $x)"; exit 1;; esac
    echo "hook: $name, $n gears, placements of $cbytes bytes and joints of $jbytes ($looked of $confirm_max to look through), confirmed for Mate and Edit within fuel 5,000,000"
    # one gear more than the largest: no hint
    large chain true none 1 last
    if [ "$mate" != none ] || [ "$edit" != none ]; then echo "hook: FAILED, $name says $mate / $edit"; exit 1; fi
    # placements over the limit: Edit's lines, no position
    large star true over 0 g1
    [ "$placed" = no ] || { echo "hook: FAILED, $name: the placements ($cbytes bytes) are not over $components_max"; exit 1; }
    case "$edit" in "teeth: Pair "*" | at "*) echo "hook: FAILED, $name gave a position: $edit"; exit 1;; "teeth: Pair "*) ;; *) echo "hook: FAILED, $name says $edit"; exit 1;; esac
    echo "hook: one gear more gives no hint (gears data over $storage_max bytes), and placements over $components_max bytes no position"
    cat hook-times.txt

# Draw every icon in gears/icons/ (tools/icons/icons.py); gear.svg comes out as committed.
icons:
    python3 tools/icons/icons.py gears/icons

# The package for Install plugin… and the release: gears.zip, named for the plugin's id, not its
# shown name (Gearwright): SolidCraft offers a release as an update only when its asset is named
# <id>.zip or <id>-<version>.zip (docs/reference/commands.md, "Install from URL").
zip: build
    rm -f gears.zip
    cd gears && zip -r ../gears.zip plugin.json gears.wasm icons

# Scripts that run the manual entry as a preview, target/manual/<topic>.json, for the topics given
# or for every page of the manifest's manual entry (a preview draws the page as Run does; the
# session keeps it, so a snapshot of the script shows it).
manual-scripts *topics:
    #!/bin/sh
    set -e
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    topics="{{topics}}"
    if [ -z "$topics" ]; then
        topics=$(jq -r '.runtime.entries[] | select(.name == "manual") | .input_schema.properties.topic.oneOf[].const | select(. != "close")' gears/plugin.json)
    fi
    mkdir -p target/manual
    for t in $topics; do
        jq -n --arg path "$gears" --arg approval "$approval" --arg topic "$t" \
            '{commands: [{command: "plugin.run", params: {path: $path, approval: $approval, entry: "manual", preview: true, params: {topic: $topic}}}]}' \
            > "target/manual/$t.json"
    done

# Draw the manual's pages headless, target/manual/<topic>.png, seen as the entry's own view
# command leaves the camera (the camera of its reply, or the iso view when it asks for Home), at
# the aspect of the window the framing is made for (2692 x 1626, render.rs `framing`): with no
# panels in a snapshot, the page sits right of and below the middle, where the app's panels leave
# room for it.
manual-pages *topics: build
    #!/bin/sh
    set -e
    just manual-scripts {{topics}}
    topics="{{topics}}"
    if [ -z "$topics" ]; then
        topics=$(jq -r '.runtime.entries[] | select(.name == "manual") | .input_schema.properties.topic.oneOf[].const | select(. != "close")' gears/plugin.json)
    fi
    first=$(echo $topics | cut -d' ' -f1)
    reply=$(solidcraft-cli run "target/manual/$first.json" --results --quiet)
    cam=$(echo "$reply" | jq -c '.[0].view.camera // empty | {target, yaw, pitch, distance}')
    for t in $topics; do
        if [ -n "$cam" ]; then
            solidcraft-cli snapshot "target/manual/$t.json" --out "target/manual/$t.png" --width 1346 --height 813 --no-grid --no-axes --camera "$cam"
        elif [ "$(echo "$reply" | jq -r '.[0].view.kind')" = home ]; then
            solidcraft-cli snapshot "target/manual/$t.json" --out "target/manual/$t.png" --width 1346 --height 813 --no-grid --no-axes --view iso
        else
            echo "manual-pages: the entry left no camera and did not ask for Home"; exit 1
        fi
        echo "target/manual/$t.png"
    done

# Run every topic through the real plugin as a kept run (Run pressed) into a design that already
# holds a page (the busiest, Hub's), two mated gears and a plate of the user's (spur-pair.sc and a
# box), so each run removes that page, measures the plate and draws its own beside them: it must draw
# (shown), stay under 200 host calls (the manifest allows 256) and take under 3 s. Then, saved
# designs evaluated (an erroring run fails the check, as `eval` then fails):
# - a run, a second run and Close the manual on an empty design leave no sketch, no timeline entry,
#   no body and no gears data; the same two runs without Close leave exactly the second page's
#   sketches (the control: a missing page fails);
# - a run and then Create on spur-pair.sc leave the same bodies, sketches, timeline and gears data
#   as Create alone (the placement ids aside: the page took timeline ids);
# - a design saved with a page and opened again: Create removes it, Undo brings it back, Redo
#   removes it again;
# - a page the user extruded: Create leaves it with a warning and the extrude stays; Close is
#   refused, naming the extrude.
manual-check: build
    #!/bin/sh
    set -e
    just manual-scripts
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    run() { jq -n --arg path "$gears" --arg approval "$approval" --arg entry "$1" --argjson params "$2" \
        '{command: "plugin.run", params: {path: $path, approval: $approval, entry: $entry, preview: false, params: $params}}'; }
    script() { jq -s '{commands: (. + [{command: "storage.get", params: {plugin: "gears"}}])}'; }
    out=target/manual/check
    mkdir -p $out
    # run, run again, close; and the control without close
    { run manual '{"topic": "teeth"}'; run manual '{"topic": "backlash"}'; run manual '{"topic": "close"}'; } | script > $out/closed.json
    { run manual '{"topic": "teeth"}'; run manual '{"topic": "backlash"}'; } | script > $out/open.json
    solidcraft-cli run $out/closed.json --results --json-out $out/closed.results --save $out/closed.sc --quiet
    solidcraft-cli eval $out/closed.sc --json-out $out/closed.out --quiet
    if jq -e '.body_count == 0 and .sketches == [] and .timeline == []' $out/closed.out > /dev/null \
        && jq -e '.[2].result.removed == true and .[3].document == null' $out/closed.results > /dev/null; then
        echo "run, run, Close the manual: no sketch, no timeline entry, no body, no gears data"
    else
        echo "Close the manual: FAILED, the design is not as before ($out/closed.out, $out/closed.results)"; exit 1
    fi
    solidcraft-cli run $out/open.json --results --json-out $out/open.results --save $out/open.sc --quiet
    solidcraft-cli eval $out/open.sc --json-out $out/open.out --quiet
    recorded=$(jq -c '[.[-1].document.manual_page.sketches[].name]' $out/open.results)
    if jq -e --argjson recorded "$recorded" '[.sketches[].name] == $recorded and ([.sketches[] | select(.name == "Manual Picture")] | length) == 1 and ($recorded | length) > 2 and .body_count == 0' $out/open.out > /dev/null; then
        echo "run, run (control): exactly the second page's sketches, as recorded: $recorded"
    else
        echo "run, run: FAILED, not exactly one page ($out/open.out)"; exit 1
    fi
    # Create after a page, against Create alone
    { run manual '{"topic": "teeth"}'; run create '{"teeth": 24, "pos_x": 80}'; } | script > $out/page-create.json
    run create '{"teeth": 24, "pos_x": 80}' | script > $out/create.json
    for c in page-create create; do
        solidcraft-cli run $out/$c.json --in gears/tests/spur-pair.sc --results --json-out $out/$c.results --save $out/$c.sc --quiet
        solidcraft-cli eval $out/$c.sc --json-out $out/$c.out --quiet
    done
    # the gears data but for the new placement's id, which the page's sketches moved on
    data='.[-1].document | del(.gears[].occurrence_id)'
    same='{bodies: [.bodies[] | {name, volume_mm3, bbox}], sketches: [.sketches[].name], timeline: [.timeline[].name]}'
    if [ "$(jq -c "$same" $out/page-create.out)" = "$(jq -c "$same" $out/create.out)" ] \
        && [ "$(jq -c "$data" $out/page-create.results)" = "$(jq -c "$data" $out/create.results)" ]; then
        echo "run, Create: the same bodies, sketches, timeline and gears data as Create alone, no page"
    else
        echo "run, Create: FAILED, it differs from Create alone ($out/page-create.out, $out/create.out)"; exit 1
    fi
    # a design saved with a page and opened again: Create removes the page; Undo brings page and
    # record back, Redo removes them again
    run manual '{"topic": "teeth"}' | jq -s '{commands: .}' > $out/page.json
    rm -f $out/page.sc
    solidcraft-cli run $out/page.json --in gears/tests/spur-pair.sc --save $out/page.sc --quiet
    inspect='{"command": "document.inspect", "params": {"timeline": "summary", "bodies": false}}'
    stored='{"command": "storage.get", "params": {"plugin": "gears"}}'
    { run create '{"pos_x": 120}'; echo "$inspect"; echo "$stored"; echo '{"command": "edit.undo", "params": {}}'; echo "$inspect"; echo "$stored"; \
      echo '{"command": "edit.redo", "params": {}}'; echo "$inspect"; echo "$stored"; } | jq -s '{commands: .}' > $out/reopened.json
    solidcraft-cli run $out/reopened.json --in $out/page.sc --results --json-out $out/reopened.results --quiet
    page='[.timeline[].name | select(startswith("Manual "))] | length'
    if jq -e "(.[1] | $page) == 0 and (.[2].document | has(\"manual_page\") | not) and (.[4] | $page) > 2 and (.[5].document | has(\"manual_page\")) and (.[7] | $page) == 0 and (.[8].document | has(\"manual_page\") | not) and (.[8].document.gears | length) == 3" $out/reopened.results > /dev/null; then
        echo "saved with a page, reopened, Create: no page; Undo: page and record back; Redo: gone again"
    else
        echo "reopened design: FAILED ($out/reopened.results)"; exit 1
    fi
    # the user built on the page: Create leaves it, warns and keeps the user's feature; Close is refused
    { run manual '{"topic": "teeth"}'; echo '{"command": "solid.extrude", "params": {"sketch": "Manual Picture", "distance": 3, "operation": "new", "name": "My Extrude", "body_name": "My Plate"}}'; \
      run create '{"pos_x": 120}'; echo "$inspect"; } | jq -s '{commands: .}' > $out/built-on.json
    rm -f $out/built-on.sc
    solidcraft-cli run $out/built-on.json --results --json-out $out/built-on.results --save $out/built-on.sc --quiet
    run manual '{"topic": "close"}' | jq -s '{commands: .}' > $out/built-on-close.json
    if jq -e '(.[2].result.warnings | map(.code) | index("manual_page_kept")) != null and ([.[3].timeline[].name] | index("My Extrude")) != null and ([.[3].timeline[].name] | index("Manual Picture")) != null' $out/built-on.results > /dev/null \
        && ! solidcraft-cli run $out/built-on-close.json --in $out/built-on.sc --quiet 2> $out/built-on-close.err \
        && grep -q 'your feature "My Extrude" is built on its sketch "Manual Picture"' $out/built-on-close.err; then
        echo "built on the page: Create leaves it and warns, the user's extrude stays; Close is refused, naming it"
    else
        echo "built on the page: FAILED ($out/built-on.results, $out/built-on-close.err)"; exit 1
    fi
    # every page goes beside a gear pair and a plate of the user's, which it finds by measuring
    plate='{"command": "solid.box", "params": {"length": 60, "width": 40, "height": 5, "corner": [-30, 60, 0], "name": "My Plate", "body_name": "My Plate"}}'
    failed=""
    for t in $(jq -r '.runtime.entries[] | select(.name == "manual") | .input_schema.properties.topic.oneOf[].const | select(. != "close")' gears/plugin.json); do
        { echo "$plate"; run manual '{"topic": "hub"}'; run manual "{\"topic\": \"$t\"}"; } | jq -s '{commands: .}' > $out/kept-$t.json
        solidcraft-cli run $out/kept-$t.json --in gears/tests/spur-pair.sc --results --timings --json-out "$out/kept-$t.out" --quiet
        calls=$(jq '.results[2].result.host_calls' "$out/kept-$t.out")
        ms=$(jq '.timings[2].ms | floor' "$out/kept-$t.out")
        if jq -e '.results[2].result.shown == true and .results[2].result.host_calls < 200 and .timings[2].ms < 3000' "$out/kept-$t.out" > /dev/null; then
            echo "$t: $calls calls, $ms ms (kept, replacing a page, beside two gears and a body of the user's)"
        else
            echo "$t: FAILED, $calls calls, $ms ms ($out/kept-$t.out)"
            failed="$failed $t"
        fi
    done
    if [ -n "$failed" ]; then echo "manual check failed:$failed"; exit 1; fi

# Remake the .sc designs the plugin cases start from (gears/tests/make/README.md). The stage 1
# fixtures stage1-spur.sc and stage1-same-named.sc are designs of an old format, kept as they were
# saved and never remade here (see that README).
test-designs: build
    #!/bin/sh
    set -e
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    mkdir -p target/test-designs
    fill() { sed -e "s|@GEARS@|$gears|g" -e "s|@APPROVAL@|$approval|g" "gears/tests/make/$1.json" > "target/test-designs/$1.json"; }
    # --save keeps a .bak of a file it replaces, so each design is removed first
    rm -f gears/tests/one-spur.sc gears/tests/turned-d-spur.sc gears/tests/deleted-spur.sc gears/tests/renamed-body-spur.sc gears/tests/same-named-spur.sc gears/tests/turned-double-helical.sc gears/tests/spur-base.sc gears/tests/helical-base.sc gears/tests/herringbone-base.sc gears/tests/double-helical-base.sc gears/tests/spur-pair.sc gears/tests/spur-pair-lost-link.sc gears/tests/shaft-pair.sc gears/tests/spur-300-base.sc gears/tests/x-turned-d-spur.sc gears/tests/crossed-pair.sc gears/tests/shaft-below-train.sc gears/tests/spur-z24.sc gears/tests/helical-z12-none.sc gears/tests/train-deleted-shaft-gear.sc gears/tests/ring-base.sc gears/tests/rack-base.sc gears/tests/rack-moved.sc gears/tests/rack-x-slid.sc gears/tests/ring-pair.sc gears/tests/ring-400-base.sc gears/tests/ring-400-pa25-base.sc gears/tests/x-turned-spur.sc gears/tests/spur-386-pa25-base.sc gears/tests/helical-398-short-base.sc gears/tests/spur-400-base.sc gears/tests/spur-400-backlash-0-base.sc gears/tests/rack-pair.sc gears/tests/spur-m03-400-tall-backlash-0-base.sc gears/tests/spur-m03-400-pa30-backlash-0-base.sc gears/tests/spur-m04-400-pa25-tall-backlash-0-base.sc gears/tests/helical-m03-400-hx45-tall-backlash-0-base.sc gears/tests/helical-m03-400-pa25-tall-backlash-0-base.sc gears/tests/rack-20-with-pinion.sc gears/tests/spur-m03-400-pa25-tall-backlash-0-base.sc gears/tests/spur-m05-400-three-heavy.sc gears/tests/ring-400-pa25-pinion-395.sc gears/tests/spur-m03-z30-tight-base.sc gears/tests/owner-train.sc gears/tests/pair-stacked.sc gears/tests/owner-train-crowded.sc gears/tests/worm-base.sc gears/tests/worm-drive.sc gears/tests/helical-for-worm-base.sc gears/tests/worm-backlash-0-base.sc gears/tests/worm-wheel-train.sc
    fill one-spur && solidcraft-cli run target/test-designs/one-spur.json --quiet --save gears/tests/one-spur.sc
    fill turned-d-spur && solidcraft-cli run target/test-designs/turned-d-spur.json --quiet --save gears/tests/turned-d-spur.sc
    fill turned-double-helical && solidcraft-cli run target/test-designs/turned-double-helical.json --quiet --save gears/tests/turned-double-helical.sc
    fill x-turned-d-spur && solidcraft-cli run target/test-designs/x-turned-d-spur.json --quiet --save gears/tests/x-turned-d-spur.sc
    fill x-turned-spur && solidcraft-cli run target/test-designs/x-turned-spur.json --quiet --save gears/tests/x-turned-spur.sc
    fill owner-train && solidcraft-cli run target/test-designs/owner-train.json --quiet --save gears/tests/owner-train.sc
    fill owner-train-crowded && solidcraft-cli run target/test-designs/owner-train-crowded.json --in gears/tests/owner-train.sc --quiet --save gears/tests/owner-train-crowded.sc
    for d in deleted-spur renamed-body-spur same-named-spur; do fill $d && solidcraft-cli run target/test-designs/$d.json --in gears/tests/one-spur.sc --quiet --save gears/tests/$d.sc; done
    for d in spur-base helical-base herringbone-base double-helical-base spur-300-base helical-z12-none ring-base rack-base rack-x-slid ring-400-base ring-400-pa25-base spur-386-pa25-base helical-398-short-base spur-400-base spur-400-backlash-0-base spur-m03-400-tall-backlash-0-base spur-m03-400-pa30-backlash-0-base spur-m04-400-pa25-tall-backlash-0-base helical-m03-400-hx45-tall-backlash-0-base helical-m03-400-pa25-tall-backlash-0-base spur-m03-400-pa25-tall-backlash-0-base spur-m05-400-three-heavy spur-m03-z30-tight-base worm-base helical-for-worm-base worm-backlash-0-base; do fill $d && solidcraft-cli run target/test-designs/$d.json --quiet --save gears/tests/$d.sc; done
    fill spur-pair && solidcraft-cli run target/test-designs/spur-pair.json --in gears/tests/spur-base.sc --quiet --save gears/tests/spur-pair.sc
    fill pair-stacked && solidcraft-cli run target/test-designs/pair-stacked.json --in gears/tests/spur-pair.sc --quiet --save gears/tests/pair-stacked.sc
    fill spur-pair-lost-link && solidcraft-cli run target/test-designs/spur-pair-lost-link.json --in gears/tests/spur-pair.sc --quiet --save gears/tests/spur-pair-lost-link.sc
    fill shaft-pair && solidcraft-cli run target/test-designs/shaft-pair.json --in gears/tests/spur-base.sc --quiet --save gears/tests/shaft-pair.sc
    fill crossed-pair && solidcraft-cli run target/test-designs/crossed-pair.json --in gears/tests/helical-base.sc --quiet --save gears/tests/crossed-pair.sc
    fill shaft-below-train && solidcraft-cli run target/test-designs/shaft-below-train.json --in gears/tests/spur-base.sc --quiet --save gears/tests/shaft-below-train.sc
    fill spur-z24 && solidcraft-cli run target/test-designs/spur-z24.json --in gears/tests/spur-base.sc --quiet --save gears/tests/spur-z24.sc
    fill rack-moved && solidcraft-cli run target/test-designs/rack-moved.json --in gears/tests/rack-base.sc --quiet --save gears/tests/rack-moved.sc
    fill ring-pair && solidcraft-cli run target/test-designs/ring-pair.json --in gears/tests/spur-base.sc --quiet --save gears/tests/ring-pair.sc
    fill rack-pair && solidcraft-cli run target/test-designs/rack-pair.json --in gears/tests/spur-base.sc --quiet --save gears/tests/rack-pair.sc
    fill ring-400-pa25-pinion-395 && solidcraft-cli run target/test-designs/ring-400-pa25-pinion-395.json --in gears/tests/ring-400-pa25-base.sc --quiet --save gears/tests/ring-400-pa25-pinion-395.sc
    fill rack-20-with-pinion && solidcraft-cli run target/test-designs/rack-20-with-pinion.json --quiet --save gears/tests/rack-20-with-pinion.sc
    fill train-deleted-shaft-gear && solidcraft-cli run target/test-designs/train-deleted-shaft-gear.json --in gears/tests/shaft-below-train.sc --quiet --save gears/tests/train-deleted-shaft-gear.sc
    fill worm-drive && solidcraft-cli run target/test-designs/worm-drive.json --in gears/tests/worm-base.sc --quiet --save gears/tests/worm-drive.sc
    fill worm-wheel-train && solidcraft-cli run target/test-designs/worm-wheel-train.json --in gears/tests/helical-for-worm-base.sc --quiet --save gears/tests/worm-wheel-train.sc

# Run every mesh script in gears/tests/mesh/ (create, mate, then motion.interference over one tooth
# pitch of the picked gear) and every control in gears/tests/mesh/control/. Real solids judge a
# pair by the exact shared volume (stage 2b, Decision 14): a script passes when every
# motion.interference result is clear, or is complete (not truncated) with collisions that all
# have a volume_mm3 of exactly 0 (a ring pair touches its pinion through the contact meshes of its
# concave hole and is reported clear: false with volume 0). A control (a partner turned half a
# pitch off, a wrong hand, a ring turned past its backlash) passes only when some result is
# clear: false with a collision of a measured volume above 0, or, when SolidCraft could not
# measure the volume (null), of a depth above 0.5 mm: touching contact is at most about 0.09 mm
# deep, the controls' collisions 1.89 mm or more. A strong worm wheel's pair is too fine for
# motion.interference (it refuses it), so its scripts drive the worm through the samples and
# measure each with inspect.clearance: such a script passes when no sample finds an overlap (and
# none is left unchecked), its control when one finds an overlap of volume above 0. `run --json-out` writes the step results as a JSON array (an object
# with `results` under --timings), and a collision does not fail the run, so the results are
# read from the file. A study that did not finish (`truncated`: motion.interference ran out of its
# `budget_s`, as a kept herringbone ring pair can when the machine is busy) is reported UNFINISHED
# (UNFINISHED and COLLIDES when it had already found a collision of volume above 0) and fails the
# run, never taken for a plain collision or a pass; a control that found its collision
# before stopping still passes. Run mesh-check alone, not alongside `just test` or another
# SolidCraft run: it takes about 65 minutes (the worm drives and their edits about 25 of them) and its studies are timed.
mesh-check: build
    #!/bin/sh
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    mkdir -p target/mesh
    failed=""
    results='[(if type == "array" then .[] else .results[] end) | objects | select(has("clear"))]'
    clearances='[(if type == "array" then .[] else .results[] end) | objects | select(has("pairs_checked"))]'
    touching='((.truncated | not) and (.collisions | length > 0) and all(.collisions[]; (.volume_mm3 | type) == "number" and .volume_mm3 == 0))'
    apart='(($c | length) == 0 or all($c[]; (.overlaps | length) == 0 and .unchecked_count == 0 and (.truncated | not)))'
    overlap='any($c[]; any(.overlaps[]?; .volume_mm3 > 0))'
    for script in gears/tests/mesh/*.json; do
        name=$(basename "$script" .json)
        sed -e "s|@GEARS@|$gears|g" -e "s|@APPROVAL@|$approval|g" "$script" > "target/mesh/$name.json"
        if ! solidcraft-cli run "target/mesh/$name.json" --results --json-out "target/mesh/$name.out" --quiet; then
            echo "$name: RUN FAILED (target/mesh/$name.out)"
            failed="$failed $name"
        elif jq -e "$clearances as \$c | ($results | length) + (\$c | length) > 0 and ($results | all(.clear)) and $apart" "target/mesh/$name.out" > /dev/null; then
            echo "$name: clear"
        elif jq -e "$clearances as \$c | $results | length > 0 and all(.clear or $touching) and $apart" "target/mesh/$name.out" > /dev/null; then
            echo "$name: touching only, shared volume 0"
        else
            if jq -e "$results | any(.truncated and any(.collisions[]?; (.volume_mm3 | type) == \"number\" and .volume_mm3 > 0))" "target/mesh/$name.out" > /dev/null; then
                echo "$name: UNFINISHED and COLLIDES, a study ran out of its budget_s after finding a collision of volume above 0 (target/mesh/$name.out)"
            elif jq -e "$results | any(.truncated)" "target/mesh/$name.out" > /dev/null; then
                echo "$name: UNFINISHED, a study ran out of its budget_s before its last sample (target/mesh/$name.out)"
            else
                echo "$name: COLLIDES (target/mesh/$name.out)"
            fi
            failed="$failed $name"
        fi
    done
    for script in gears/tests/mesh/control/*.json; do
        name=control-$(basename "$script" .json)
        sed -e "s|@GEARS@|$gears|g" -e "s|@APPROVAL@|$approval|g" "$script" > "target/mesh/$name.json"
        if solidcraft-cli run "target/mesh/$name.json" --results --json-out "target/mesh/$name.out" --quiet \
            && jq -e "$clearances as \$c | ($results | any((.clear | not) and any(.collisions[]?; ((.volume_mm3 | type) == \"number\" and .volume_mm3 > 0) or (.volume_mm3 == null and .depth_mm > 0.5)))) or $overlap" "target/mesh/$name.out" > /dev/null; then
            echo "$name: collides, as it must"
        else
            if jq -e "$results | any(.truncated)" "target/mesh/$name.out" > /dev/null 2>&1; then
                echo "$name: UNFINISHED, a study ran out of its budget_s before it found a collision (target/mesh/$name.out)"
            else
                echo "$name: DID NOT COLLIDE (target/mesh/$name.out)"
            fi
            failed="$failed $name"
        fi
    done
    if [ -n "$failed" ]; then echo "mesh check failed:$failed"; exit 1; fi

# Strong worm wheels on real solids. Only Mate makes a worm wheel (from its worm), so no plugin
# case builds one alone: a copy built with the `wheel-check` feature lets `create` make a lone
# wheel. Each case in gears/tests/wheels/ is one wheel at the corners of the region where the
# strong wheel is offered (docs/reference/commands.md, "The strong wheel's build table"), built
# through `plugin.run`; it passes when SolidCraft builds it as one closed body of the volume and
# face count it states (to 0.01 mm³), and no other body. A strong wheel takes about 10 s to about 2
# minutes; the check takes about six minutes. Run it alone, as mesh-check.
wheel-check:
    #!/bin/sh
    set -e
    cargo build --release --target wasm32-unknown-unknown -p gears-plugin --features wheel-check --target-dir target/wheel-check-build
    pkg="$PWD/target/wheel-check/gears"
    rm -rf target/wheel-check
    mkdir -p "$pkg" target/wheel-check/runs
    wasm-tools component new target/wheel-check-build/wasm32-unknown-unknown/release/gears_plugin.wasm -o "$pkg/gears.wasm"
    cp -R gears/icons gears/plugin.json "$pkg/"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$pkg\"}" | jq -r .approval)
    failed=""
    for case in gears/tests/wheels/*.json; do
        name=$(basename "$case" .json)
        jq --arg path "$pkg" --arg approval "$approval" \
            '[{command: "plugin.run", params: {path: $path, approval: $approval, entry: "create", preview: false, params: .params}},
              {command: "inspect.measure", params: {}}]' "$case" > "target/wheel-check/runs/$name.json"
        start=$(date +%s)
        if ! solidcraft-cli run "target/wheel-check/runs/$name.json" --results --json-out "target/wheel-check/runs/$name.out" --quiet; then
            echo "$name: BUILD FAILED (target/wheel-check/runs/$name.out)"
            failed="$failed $name"
            continue
        fi
        took=$(( $(date +%s) - start ))
        if jq -e --slurpfile c "$case" '.[1].bodies as $b | ($b | length) == 1 and $b[0].name == "g1 Gear" and $b[0].closed
                and (($b[0].volume_mm3 - $c[0].volume) | fabs) < 0.01 and $b[0].faces == $c[0].faces' \
                "target/wheel-check/runs/$name.out" > /dev/null; then
            echo "$name: built, $(jq '.[1].bodies[0].volume_mm3' "target/wheel-check/runs/$name.out") mm³ (${took} s)"
        else
            echo "$name: WRONG BODY $(jq -c '[.[1].bodies[] | {name, volume_mm3, faces, closed}]' "target/wheel-check/runs/$name.out")"
            failed="$failed $name"
        fi
    done
    if [ -n "$failed" ]; then echo "wheel-check failed:$failed"; exit 1; fi
