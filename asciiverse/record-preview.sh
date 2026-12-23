#!/bin/sh
# Records the catalog preview, asciiverse/calvary.cast, to hub/RECORDING.md:
# 100x30, scripted with hub's tools/castrec.py. The title over the globe and
# mission 1's briefing, then three battles: Al Basrah from above and in the
# follow view, Giza's pyramids, the lake where the Nephilim wake. A build
# without gamepad support, so a pad on the recording machine cannot press
# anything, a throwaway HOME, so no saved campaign progress is used or
# touched, and ten frames a second for a smaller file.
#
#   asciiverse/record-preview.sh
set -eu
cd "$(dirname "$0")/.."
cargo build --release --no-default-features --target-dir target/preview
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cat > "$tmp/show.sh" <<EOF
calvary --mute --no-intro
calvary --mute --at 60.5,78 "$PWD/maps/al-basrah.cmap"
calvary --mute --at 84,47 "$PWD/maps/giza.cmap"
calvary --mute --at 60.5,71 "$PWD/maps/nephilim.cmap"
EOF
title="w3;kenter;w4.5;kesc;w0.4;kesc"
basrah="w0.4;kw;kw;w2.5;kt;r2:space:1.4;km;w0.4;r4:space:1.3;w0.8;kesc"
giza="w0.3;km;kw;kw;w3;kt;r6:space:1.2;w0.8;kesc"
nephilim="w0.3;km;w0.5;kw;kw;w3;kt;r8:space:0.9;w0.5;kesc;w0.3"
HOME=$tmp XDG_DATA_HOME=$tmp CALVARY_DRAW_EVERY=3 PATH="$PWD/target/preview/release:$PATH" \
  python3 ../../hub/tools/castrec.py asciiverse/calvary.cast "$tmp" "$title;$basrah;$giza;$nephilim" -- sh "$tmp/show.sh"
grep -l "/home/\|$(whoami)\|$(hostname)" asciiverse/calvary.cast && echo "personal data in the cast" && exit 1
ls -la asciiverse/calvary.cast
