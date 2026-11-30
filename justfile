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
    just ring-hand-check
    just fuel-check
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
# with its defaults as a kept run, which adds nothing to the design (`manual (defaults)`). The other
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
    jq --argjson fuel "$fuel" '.runtime.limits.fuel = $fuel' gears/plugin.json > $pkg/plugin.json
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

# Draw every icon in gears/icons/ (tools/icons/icons.py); gear.svg comes out as committed.
icons:
    python3 tools/icons/icons.py gears/icons

zip: build
    rm -f gears.zip
    cd gears && zip -r ../gears.zip plugin.json gears.wasm icons

# Scripts that run the manual entry as a preview, target/manual/<topic>.json, for the topics given
# or for every topic of the manifest's manual entry. A plugin case cannot run a preview
# (commands.md), so the pages are drawn and checked through these.
manual-scripts *topics:
    #!/bin/sh
    set -e
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    topics="{{topics}}"
    if [ -z "$topics" ]; then
        topics=$(jq -r '.runtime.entries[] | select(.name == "manual") | .input_schema.properties.topic.oneOf[].const' gears/plugin.json)
    fi
    mkdir -p target/manual
    for t in $topics; do
        jq -n --arg path "$gears" --arg approval "$approval" --arg topic "$t" \
            '{commands: [{command: "plugin.run", params: {path: $path, approval: $approval, entry: "manual", preview: true, params: {topic: $topic}}}]}' \
            > "target/manual/$t.json"
    done

# Draw the manual's pages headless, target/manual/<topic>.png, seen as the entry's own view
# command leaves the camera: the camera of its reply, or the iso view when it asks for Home.
manual-pages *topics: build
    #!/bin/sh
    set -e
    just manual-scripts {{topics}}
    topics="{{topics}}"
    if [ -z "$topics" ]; then
        topics=$(jq -r '.runtime.entries[] | select(.name == "manual") | .input_schema.properties.topic.oneOf[].const' gears/plugin.json)
    fi
    first=$(echo $topics | cut -d' ' -f1)
    reply=$(solidcraft-cli run "target/manual/$first.json" --results --quiet)
    cam=$(echo "$reply" | jq -c '.[0].view.camera // empty | {target, yaw, pitch, distance}')
    for t in $topics; do
        if [ -n "$cam" ]; then
            solidcraft-cli snapshot "target/manual/$t.json" --out "target/manual/$t.png" --width 1600 --height 1000 --no-grid --no-axes --camera "$cam"
        elif [ "$(echo "$reply" | jq -r '.[0].view.kind')" = home ]; then
            solidcraft-cli snapshot "target/manual/$t.json" --out "target/manual/$t.png" --width 1600 --height 1000 --no-grid --no-axes --view iso
        else
            echo "manual-pages: the entry left no camera and did not ask for Home"; exit 1
        fi
        echo "target/manual/$t.png"
    done

# Run every topic's preview through the real plugin: it must draw (shown), stay under 200 host
# calls (the manifest allows 256) and take under 3 s. Then Run pressed instead of Cancel: a kept
# run must leave an empty design with no sketch and no timeline entry (a plugin case's model has
# no sketches, so `manual-run-adds-nothing` can assert only the bodies). The same script as a
# preview leaves the page's sketches, so the check can see one.
manual-check: build
    #!/bin/sh
    set -e
    just manual-scripts
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    jq -n --arg path "$gears" --arg approval "$approval" \
        '{commands: [{command: "plugin.run", params: {path: $path, approval: $approval, entry: "manual", preview: false, params: {topic: "pressure_angle"}}}]}' \
        > target/manual/kept-run.json
    solidcraft-cli eval target/manual/kept-run.json --json-out target/manual/kept-run.out --quiet
    if jq -e '.body_count == 0 and .sketches == [] and .timeline == []' target/manual/kept-run.out > /dev/null; then
        echo "kept run: no sketch, no timeline entry, no body"
    else
        echo "kept run: FAILED, it left something in the design (target/manual/kept-run.out)"; exit 1
    fi
    failed=""
    for t in $(jq -r '.runtime.entries[] | select(.name == "manual") | .input_schema.properties.topic.oneOf[].const' gears/plugin.json); do
        solidcraft-cli run "target/manual/$t.json" --results --timings --json-out "target/manual/$t.out" --quiet
        calls=$(jq '.results[0].result.host_calls' "target/manual/$t.out")
        ms=$(jq '.total_ms | floor' "target/manual/$t.out")
        if jq -e '.results[0].result.shown == true and .results[0].result.host_calls < 200 and .total_ms < 3000' "target/manual/$t.out" > /dev/null; then
            echo "$t: $calls calls, $ms ms"
        else
            echo "$t: FAILED, $calls calls, $ms ms (target/manual/$t.out)"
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
    rm -f gears/tests/one-spur.sc gears/tests/turned-d-spur.sc gears/tests/deleted-spur.sc gears/tests/renamed-body-spur.sc gears/tests/same-named-spur.sc gears/tests/turned-double-helical.sc gears/tests/spur-base.sc gears/tests/helical-base.sc gears/tests/herringbone-base.sc gears/tests/double-helical-base.sc gears/tests/spur-pair.sc gears/tests/spur-pair-lost-link.sc gears/tests/shaft-pair.sc gears/tests/spur-300-base.sc gears/tests/x-turned-d-spur.sc gears/tests/crossed-pair.sc gears/tests/shaft-below-train.sc gears/tests/spur-z24.sc gears/tests/helical-z12-none.sc gears/tests/train-deleted-shaft-gear.sc gears/tests/ring-base.sc gears/tests/rack-base.sc gears/tests/rack-moved.sc gears/tests/rack-x-slid.sc gears/tests/ring-pair.sc gears/tests/ring-400-base.sc gears/tests/ring-400-pa25-base.sc gears/tests/x-turned-spur.sc gears/tests/spur-386-pa25-base.sc gears/tests/helical-398-short-base.sc gears/tests/spur-400-base.sc gears/tests/spur-400-backlash-0-base.sc gears/tests/rack-pair.sc gears/tests/spur-m03-400-tall-backlash-0-base.sc gears/tests/spur-m03-400-pa30-backlash-0-base.sc gears/tests/spur-m04-400-pa25-tall-backlash-0-base.sc gears/tests/helical-m03-400-hx45-tall-backlash-0-base.sc gears/tests/helical-m03-400-pa25-tall-backlash-0-base.sc gears/tests/rack-20-with-pinion.sc gears/tests/spur-m03-400-pa25-tall-backlash-0-base.sc gears/tests/spur-m05-400-three-heavy.sc gears/tests/ring-400-pa25-pinion-395.sc gears/tests/spur-m03-z30-tight-base.sc
    fill one-spur && solidcraft-cli run target/test-designs/one-spur.json --quiet --save gears/tests/one-spur.sc
    fill turned-d-spur && solidcraft-cli run target/test-designs/turned-d-spur.json --quiet --save gears/tests/turned-d-spur.sc
    fill turned-double-helical && solidcraft-cli run target/test-designs/turned-double-helical.json --quiet --save gears/tests/turned-double-helical.sc
    fill x-turned-d-spur && solidcraft-cli run target/test-designs/x-turned-d-spur.json --quiet --save gears/tests/x-turned-d-spur.sc
    fill x-turned-spur && solidcraft-cli run target/test-designs/x-turned-spur.json --quiet --save gears/tests/x-turned-spur.sc
    for d in deleted-spur renamed-body-spur same-named-spur; do fill $d && solidcraft-cli run target/test-designs/$d.json --in gears/tests/one-spur.sc --quiet --save gears/tests/$d.sc; done
    for d in spur-base helical-base herringbone-base double-helical-base spur-300-base helical-z12-none ring-base rack-base rack-x-slid ring-400-base ring-400-pa25-base spur-386-pa25-base helical-398-short-base spur-400-base spur-400-backlash-0-base spur-m03-400-tall-backlash-0-base spur-m03-400-pa30-backlash-0-base spur-m04-400-pa25-tall-backlash-0-base helical-m03-400-hx45-tall-backlash-0-base helical-m03-400-pa25-tall-backlash-0-base spur-m03-400-pa25-tall-backlash-0-base spur-m05-400-three-heavy spur-m03-z30-tight-base; do fill $d && solidcraft-cli run target/test-designs/$d.json --quiet --save gears/tests/$d.sc; done
    fill spur-pair && solidcraft-cli run target/test-designs/spur-pair.json --in gears/tests/spur-base.sc --quiet --save gears/tests/spur-pair.sc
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

# Run every mesh script in gears/tests/mesh/ (create, mate, then motion.interference over one tooth
# pitch of the picked gear) and every control in gears/tests/mesh/control/. Real solids judge a
# pair by the exact shared volume (stage 2b, Decision 14): a script passes when every
# motion.interference result is clear, or is complete (not truncated) with collisions that all
# have a volume_mm3 of exactly 0 (a ring pair touches its pinion through the contact meshes of its
# concave hole and is reported clear: false with volume 0). A control (a partner turned half a
# pitch off, a wrong hand, a ring turned past its backlash) passes only when some result is
# clear: false with a collision of a measured volume above 0, or, when SolidCraft could not
# measure the volume (null), of a depth above 0.5 mm: touching contact is at most about 0.09 mm
# deep, the controls' collisions 1.89 mm or more. `run --json-out` writes the step results as a JSON array (an object
# with `results` under --timings), and a collision does not fail the run, so the results are
# read from the file. A study that did not finish (`truncated`: motion.interference ran out of its
# `budget_s`, as a kept herringbone ring pair can when the machine is busy) is reported UNFINISHED
# (UNFINISHED and COLLIDES when it had already found a collision of volume above 0) and fails the
# run, never taken for a plain collision or a pass; a control that found its collision
# before stopping still passes. Run mesh-check alone, not alongside `just test` or another
# SolidCraft run: it takes about 40 minutes and its studies are timed.
mesh-check: build
    #!/bin/sh
    gears="$PWD/gears"
    approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
    mkdir -p target/mesh
    failed=""
    results='[(if type == "array" then .[] else .results[] end) | objects | select(has("clear"))]'
    touching='((.truncated | not) and (.collisions | length > 0) and all(.collisions[]; (.volume_mm3 | type) == "number" and .volume_mm3 == 0))'
    for script in gears/tests/mesh/*.json; do
        name=$(basename "$script" .json)
        sed -e "s|@GEARS@|$gears|g" -e "s|@APPROVAL@|$approval|g" "$script" > "target/mesh/$name.json"
        if ! solidcraft-cli run "target/mesh/$name.json" --results --json-out "target/mesh/$name.out" --quiet; then
            echo "$name: RUN FAILED (target/mesh/$name.out)"
            failed="$failed $name"
        elif jq -e "$results | length > 0 and all(.clear)" "target/mesh/$name.out" > /dev/null; then
            echo "$name: clear"
        elif jq -e "$results | length > 0 and all(.clear or $touching)" "target/mesh/$name.out" > /dev/null; then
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
            && jq -e "$results | length > 0 and any((.clear | not) and any(.collisions[]?; ((.volume_mm3 | type) == \"number\" and .volume_mm3 > 0) or (.volume_mm3 == null and .depth_mm > 0.5)))" "target/mesh/$name.out" > /dev/null; then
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
