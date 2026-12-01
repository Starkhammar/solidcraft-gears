#!/bin/sh
# Draw the 17 icons of gears/icons/ as one picture, docs/images/icons.png, for the README.
# Needs rsvg-convert (librsvg) and ImageMagick's magick; neither is a dependency of the build.
set -e
out=target/icons
rm -rf "$out"
mkdir -p "$out" docs/images
for svg in gears/icons/*.svg; do
    name=$(basename "$svg" .svg)
    rsvg-convert -w 128 -h 128 "$svg" -o "$out/$name.png"
done
magick montage -label '%t' -font /System/Library/Fonts/Helvetica.ttc -pointsize 18 -fill '#34465b' "$out"/*.png \
    -tile 9x2 -geometry 128x128+28+20 -background '#f4f6f9' docs/images/icons.png
echo docs/images/icons.png
