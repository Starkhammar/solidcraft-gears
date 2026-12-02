#!/bin/sh
# Draw the 18 icons of gears/icons/ as one picture, docs/images/icons.png, for the README, as they
# are seen in the app: the entry icons (the ribbon, the menus, a dialog's header) in colour, and
# the option pictures (a dialog's choices) as the flat light shapes a dropdown draws on the dark
# theme. Needs rsvg-convert (librsvg) and ImageMagick's magick; neither is a dependency of the build.
set -e
out=target/icons
rm -rf "$out"
mkdir -p "$out/tiles" docs/images
entries="gear mate edit list manual"
options="spur helical herringbone double-helical ring rack worm worm-wheel same mesh crossed shaft worm-drive"
for name in $entries $options; do
    rsvg-convert -w 104 -h 104 "gears/icons/$name.svg" -o "$out/$name.png"
done
for name in $entries; do
    magick "$out/$name.png" -background '#f4f6f9' -gravity center -extent 128x128 -flatten "$out/tiles/$name.png"
done
for name in $options; do
    magick "$out/$name.png" -fill '#dfe3ea' -colorize 100 -background '#1e222b' -gravity center -extent 128x128 \
        -flatten "$out/tiles/$name.png"
done
cd "$out/tiles"
magick montage -label '%t' -font /System/Library/Fonts/Helvetica.ttc -pointsize 18 -fill '#34465b' \
    $(for n in $entries $options; do echo "$n.png"; done) \
    -tile 9x2 -geometry 128x128+20+18 -background '#ffffff' ../../../docs/images/icons.png
echo docs/images/icons.png
