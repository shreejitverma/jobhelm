#!/bin/sh
# Makes the icon files that `jobhelm shortcut` installs, from web/public/favicon.svg.
# Run on a Mac with: brew install librsvg imagemagick && scripts/icons.sh
set -eu
cd "$(dirname "$0")/.."
svg=web/public/favicon.svg
out=crates/app/icons
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM

rsvg-convert -w 512 -h 512 "$svg" -o "$out/jobhelm.png"

# macOS draws its icons with a margin around them: 824 of 1024 pixels.
mkdir "$work/jobhelm.iconset"
for size in 16 32 128 256 512; do
  for scale in 1 2; do
    pixels=$((size * scale))
    art=$((pixels * 824 / 1024))
    suffix=$([ "$scale" = 2 ] && echo "@2x" || echo "")
    rsvg-convert -w "$art" -h "$art" "$svg" -o "$work/art.png"
    magick "$work/art.png" -background none -gravity center -extent "${pixels}x${pixels}" \
      "$work/jobhelm.iconset/icon_${size}x${size}${suffix}.png"
  done
done
iconutil -c icns "$work/jobhelm.iconset" -o "$out/jobhelm.icns"

for size in 16 32 48 256; do
  rsvg-convert -w "$size" -h "$size" "$svg" -o "$work/$size.png"
done
magick "$work/16.png" "$work/32.png" "$work/48.png" "$work/256.png" "$out/jobhelm.ico"
