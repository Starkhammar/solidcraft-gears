#!/bin/sh
# The option pictures as a dialog's dropdown draws them: every painted pixel one flat colour, at
# 22 px (and 16 px), light on the dark theme and dark on the light theme, enlarged 8x to judge them,
# into target/icons-check/option-sheet.png, and at true size into option-actual-size.png.
# Each argument is a set to show, one block of rows each, as label=directory (default: the icons
# of gears/icons). Needs rsvg-convert (librsvg) and ImageMagick's magick, as contact-sheet.sh does.
#   sh tools/icons/option-sheet.sh                      # today's option pictures
#   sh tools/icons/option-sheet.sh before=old/icons now=gears/icons
set -e
out=target/icons-check
tmp=$out/option-sheet-parts
rm -rf "$tmp"
mkdir -p "$tmp"
[ $# -gt 0 ] || set -- "gears/icons=gears/icons"
names="spur helical herringbone double-helical worm-wheel ring rack worm mesh crossed shaft worm-drive same"
font=/System/Library/Fonts/Helvetica.ttc
label() {   # label TEXT WIDTH HEIGHT OUT
    magick -size "$2x$3" xc:'#ffffff' -font $font -pointsize 20 -fill '#34465b' -gravity center \
        -annotate +0+0 "$1" "$4"
}
blocks=""
small=""
k=0
for set in "$@"; do
    k=$((k + 1)); key=${set%%=*}; dir=${set#*=}
    for n in $names; do
        [ -f "$dir/$n.svg" ] || continue
        for s in 22 16; do
            rsvg-convert -w $s -h $s "$dir/$n.svg" -o "$tmp/$k-$n-$s.png"
            magick "$tmp/$k-$n-$s.png" -fill '#dfe3ea' -colorize 100 -background '#1e222b' -flatten "$tmp/$k-$n-$s-d1.png"
            magick "$tmp/$k-$n-$s.png" -fill '#2b303b' -colorize 100 -background '#f4f6f9' -flatten "$tmp/$k-$n-$s-l1.png"
            for t in d l; do
                bg='#1e222b'; [ $t = l ] && bg='#f4f6f9'
                magick "$tmp/$k-$n-$s-${t}1.png" -filter point -resize 800% -gravity center -background "$bg" \
                    -extent 192x192 "$tmp/$k-$n-$s-$t.png"
            done
        done
    done
    present=$(for n in $names; do if [ -f "$dir/$n.svg" ]; then echo $n; fi; done)
    for row in 22-d 22-l 16-d; do
        magick $(for n in $present; do echo "$tmp/$k-$n-$row.png"; done) +append "$tmp/$k-$row.png"
    done
    label "$key" 160 576 "$tmp/$k-label.png"
    magick "$tmp/$k-22-d.png" "$tmp/$k-22-l.png" "$tmp/$k-16-d.png" -append "$tmp/$k-rows.png"
    magick "$tmp/$k-label.png" "$tmp/$k-rows.png" -background '#ffffff' +append "$tmp/$k-block.png"
    blocks="$blocks $tmp/$k-block.png"
    magick $(for n in $present; do echo "$tmp/$k-$n-22-d1.png"; done) -bordercolor '#1e222b' -border 6 +append "$tmp/$k-small.png"
    small="$small $tmp/$k-small.png"
done
for n in $names; do label "$n" 192 36 "$tmp/head-$n.png"; done
label "" 160 36 "$tmp/head-.png"
magick "$tmp/head-.png" $(for n in $names; do echo "$tmp/head-$n.png"; done) +append "$tmp/head.png"
magick "$tmp/head.png" $blocks -background '#ffffff' -append "$out/option-sheet.png"
magick $small -background '#1e222b' -append "$out/option-actual-size.png"
rm -rf "$tmp"
echo "$out/option-sheet.png"
echo "$out/option-actual-size.png"
