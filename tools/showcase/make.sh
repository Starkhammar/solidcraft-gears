#!/bin/sh
# Build the README's pictures of real gears with the plugin, headless, and draw them to
# docs/images/: showcase.png (the hero), types.png, ring-pair.png, rack-pair.png and worm-drive.png.
# Run from the repository root after `just build`. Each scene is a script of plugin.run steps
# (tools/showcase/*.json, with @GEARS@ and @APPROVAL@ filled in here, as the justfile's recipes do).
set -e
gears="$PWD/gears"
approval=$(solidcraft-cli exec plugin.inspect "{\"path\": \"$gears\"}" | jq -r .approval)
mkdir -p target/showcase docs/images
iso='"yaw": -0.7853981633974483, "pitch": 0.6154797086703874'
blue='color=#328bd3'
dark='color=#236ead'
grey='color=#8e9faf'
scene() {
    sed -e "s|@GEARS@|$gears|g" -e "s|@APPROVAL@|$approval|g" "tools/showcase/$1.json" > "target/showcase/$1.json"
    rm -f "target/showcase/$1.sc"
    solidcraft-cli run "target/showcase/$1.json" --quiet --save "target/showcase/$1.sc"
}
snap() {
    name=$1 width=$2 height=$3 camera=$4
    shift 4
    solidcraft-cli snapshot "target/showcase/$name.sc" --out "docs/images/$name.png" --width "$width" --height "$height" \
        --camera "$camera" --no-grid --no-axes --quality fine "$@" > /dev/null
    echo "docs/images/$name.png"
}
scene showcase
snap showcase 1600 1000 "{\"target\": [20, 16, 5], $iso, \"distance\": 262}" \
    --body "g1 Gear:$blue" --body "g2 Gear:$grey" --body "g3 Gear:$blue" --body "g4 Gear:$grey" --body "g5 Gear:$dark" \
    --body "g6 Gear:$blue" --body "g7 Gear:$grey" --body "g8 Gear:$grey" --body "g9 Gear:$blue" \
    --body "g10 Gear:$dark" --body "g11 Gear:$grey"
scene types
snap types 1600 900 "{\"target\": [0, 0, 5], $iso, \"distance\": 228}" \
    --body "g1 Gear:$blue" --body "g2 Gear:$blue" --body "g3 Gear:$blue" --body "g4 Gear:$blue" --body "g5 Gear:$grey" --body "g6 Gear:$grey" \
    --body "g7 Gear:$blue"
scene ring-pair
snap ring-pair 1200 750 "{\"target\": [36, 0, 5], $iso, \"distance\": 160}" --body "g1 Gear:$blue" --body "g2 Gear:$grey"
scene rack-pair
snap rack-pair 1200 750 "{\"target\": [63, 3, 5], $iso, \"distance\": 125}" --body "g1 Gear:$grey" --body "g2 Gear:$blue"
# the turntable pair: a worm along X and its strong wheel (SolidCraft takes about a minute to
# calculate it); the scene hides the sketches and joint glyphs the strong wheel's build leaves shown
scene worm-drive
snap worm-drive 1200 750 "{\"target\": [26, 40, 0], \"yaw\": 0.7853981633974483, \"pitch\": 0.5, \"distance\": 130}" \
    --body "g1 Gear:$dark" --body "g2 Gear:$grey"
