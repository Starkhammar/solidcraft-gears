#!/bin/sh
# The option icons as a dialog's dropdown draws them: every painted pixel one flat colour, at 22 px
# (and 16 px), light on the dark theme and dark on the light theme, enlarged 8x to judge them.
# Compares sets of icons, one block of rows each: today's (gears/icons) and the candidates of
# `python3 tools/icons/icons.py --options A|B` (target/icons-candidates/A, B), into
# target/icons-candidates/sheet.png, and the same at true size into actual-size.png.
# Needs rsvg-convert (librsvg) and ImageMagick's magick, as contact-sheet.sh does.
set -e
out=target/icons-candidates
tmp=$out/sheet-parts
rm -rf "$tmp"
mkdir -p "$tmp"
names="spur helical herringbone double-helical worm-wheel ring rack worm mesh crossed shaft worm-drive"
font=/System/Library/Fonts/Helvetica.ttc
label() {   # label TEXT WIDTH HEIGHT OUT
    magick -size "$2x$3" xc:'#ffffff' -font $font -pointsize 20 -fill '#34465b' -gravity center \
        -annotate +0+0 "$1" "$4"
}
blocks=""
small=""
for set in today:gears/icons A:$out/A B:$out/B; do
    key=${set%%:*}; dir=${set#*:}
    [ -d "$dir" ] || continue
    for n in $names; do
        for s in 22 16; do
            rsvg-convert -w $s -h $s "$dir/$n.svg" -o "$tmp/$key-$n-$s.png"
            magick "$tmp/$key-$n-$s.png" -fill '#dfe3ea' -colorize 100 -background '#1e222b' -flatten \
                "$tmp/$key-$n-$s-d1.png"
            magick "$tmp/$key-$n-$s.png" -fill '#2b303b' -colorize 100 -background '#f4f6f9' -flatten \
                "$tmp/$key-$n-$s-l1.png"
            for t in d l; do
                bg='#1e222b'; [ $t = l ] && bg='#f4f6f9'
                magick "$tmp/$key-$n-$s-${t}1.png" -filter point -resize 800% -bordercolor "$bg" -border 8 \
                    -gravity center -background "$bg" -extent 192x192 "$tmp/$key-$n-$s-$t.png"
            done
        done
    done
    for row in 22-d 22-l 16-d; do
        magick $(for n in $names; do echo "$tmp/$key-$n-$row.png"; done) +append "$tmp/$key-$row.png"
    done
    label "$key" 120 576 "$tmp/$key-label.png"
    magick "$tmp/$key-22-d.png" "$tmp/$key-22-l.png" "$tmp/$key-16-d.png" -append "$tmp/$key-rows.png"
    magick "$tmp/$key-label.png" "$tmp/$key-rows.png" +append "$tmp/$key-block.png"
    blocks="$blocks $tmp/$key-block.png"
    magick $(for n in $names; do echo "$tmp/$key-$n-22-d1.png"; done) -bordercolor '#1e222b' -border 6 +append "$tmp/$key-small.png"
    small="$small $tmp/$key-small.png"
done
for n in $names; do label "$n" 192 36 "$tmp/head-$n.png"; done
label "" 120 36 "$tmp/head-.png"
magick "$tmp/head-.png" $(for n in $names; do echo "$tmp/head-$n.png"; done) +append "$tmp/head.png"
magick "$tmp/head.png" $blocks -background '#ffffff' -splice 0x0 -append "$out/sheet.png"
magick $small -append "$out/actual-size.png"
echo "$out/sheet.png"
echo "$out/actual-size.png"
