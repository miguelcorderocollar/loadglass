#!/usr/bin/env sh
# Every client logo must look the same size: drawn into a square box, its ink
# fills at least MIN% of the box on its longer side and sits centred. A logo
# whose viewBox carries extra padding (like the landscape xAI mark) fails.
# The website keeps a copy of each logo, and it must be byte-identical.
#
#   sh tools/check-client-icons.sh
#
# Needs rsvg-convert (librsvg) and ImageMagick (`magick`, or `convert` on 6.x).
set -eu
repo=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
src="$repo/apps/omarchy/assets/clients"
site="$repo/site/assets/clients"
min=${MIN_FILL:-90}
size=256
command -v rsvg-convert >/dev/null 2>&1 || { echo "error: rsvg-convert not found; install librsvg" >&2; exit 2; }
if command -v magick >/dev/null 2>&1; then im=magick
elif command -v convert >/dev/null 2>&1; then im=convert
else echo "error: ImageMagick not found; install imagemagick" >&2; exit 2; fi
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail=0
for svg in "$src"/*.svg; do
    name=$(basename "$svg")
    if [ ! -f "$site/$name" ]; then
        echo "FAIL $name: missing from site/assets/clients"; fail=1
    elif ! cmp -s "$svg" "$site/$name"; then
        echo "FAIL $name: site/assets/clients copy differs"; fail=1
    fi
    png="$tmp/$name.png"
    rsvg-convert -w "$size" -h "$size" --keep-aspect-ratio "$svg" -o "$png"
    # Bounding box of visible pixels; a fully opaque tile counts as full.
    bbox=$("$im" "$png" -background none -gravity center -extent ${size}x${size} \
        -alpha extract -threshold 10% -bordercolor black -border 1 \
        -format "%@" info: 2>/dev/null || true)
    case "$bbox" in
        [1-9]*x[1-9]*) ;;
        *) bbox="${size}x${size}+0+0" ;;
    esac
    read -r w h x y <<INFO
$(printf '%s\n' "$bbox" | tr 'x+' '  ')
INFO
    w=${w:-0}; h=${h:-0}
    long=$(( w > h ? w : h ))
    fill=$(( long * 100 / size ))
    # Centre of the ink relative to the box centre, in percent of the box.
    # The 1px border keeps a logo that touches a corner from being read as
    # background; subtract it again.
    x=$(( x - 1 )); y=$(( y - 1 ))
    cx=$(( x + w / 2 - size / 2 )); cy=$(( y + h / 2 - size / 2 ))
    off=$(( (cx < 0 ? -cx : cx) > (cy < 0 ? -cy : cy) ? (cx < 0 ? -cx : cx) : (cy < 0 ? -cy : cy) ))
    off=$(( off * 100 / size ))
    if [ "$fill" -lt "$min" ]; then
        echo "FAIL $name: ink fills ${fill}% of the box (minimum ${min}%); tighten its viewBox"; fail=1
    elif [ "$off" -gt 4 ]; then
        echo "FAIL $name: ink is ${off}% off centre; centre its viewBox"; fail=1
    else
        echo "ok   $name: ${fill}% fill"
    fi
done
exit "$fail"
