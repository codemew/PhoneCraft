#!/usr/bin/env bash
# Regenerate every app icon file from assets/app-icon/lightcraft.svg.
#
# Needs: resvg (brew install resvg / cargo install resvg) and python3. The outputs are committed, so
# building and packaging never need these tools. Then run packaging/nightly-icons.py for the Nightly icons.
#
#   packaging/icons.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="$ROOT/assets/app-icon"
SVG="$DIR/lightcraft.svg"
ID="ai.storyteller.lightcraft"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

command -v resvg >/dev/null || { echo "error: resvg not found (brew install resvg)" >&2; exit 1; }

# The SVG is the full-bleed 512 tile (rx=112). Windows and Linux use it as is, so the letters read at
# 16-48 px. macOS icons follow Apple's grid: an 824/1024 body with a transparent margin, made by
# widening the viewBox (512 / 0.805 = 636, so 62 units each side).
MAC="$TMP/macos.svg"
sed 's/viewBox="0 0 512 512"/viewBox="-62 -62 636 636"/' "$SVG" >"$MAC"
grep -q 'viewBox="-62 -62 636 636"' "$MAC" || { echo "error: unexpected viewBox in $SVG" >&2; exit 1; }

render() {
  local src="$1" size="$2" out="$3"
  resvg -w "$size" -h "$size" "$src" "$out" </dev/null
}

render "$SVG" 1024 "$DIR/lightcraft-1024.png"
# Runtime window/Dock icon on macOS (embedded by apps/lightcraft/src/main.rs).
render "$MAC" 512 "$DIR/lightcraft-macos-512.png"

# Linux hicolor theme (also the runtime window icon on Windows and Linux: 256x256).
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "$DIR/hicolor/${s}x${s}/apps"
  render "$SVG" "$s" "$DIR/hicolor/${s}x${s}/apps/$ID.png"
done
mkdir -p "$DIR/hicolor/scalable/apps"
# (flat shapes without clipping or text, which QtSvg draws as well)
cp "$SVG" "$DIR/hicolor/scalable/apps/$ID.svg"

# Windows .ico.
ICO_PNGS=()
for s in 16 20 24 32 40 48 64 128 256; do
  render "$SVG" "$s" "$TMP/ico-$s.png"
  ICO_PNGS+=("$TMP/ico-$s.png")
done
(cd "$ROOT" && cargo run -q -p xtask -- ico "$DIR/lightcraft.ico" "${ICO_PNGS[@]}")

# macOS .icns: each slot rendered at its own size.
for s in 16 32 64 128 256 512 1024; do
  render "$MAC" "$s" "$TMP/mac-$s.png"
done
python3 - "$ROOT/packaging/nightly-icons.py" "$TMP" "$DIR/lightcraft.icns" <<'PY'
import importlib.util
import sys
from pathlib import Path

script, frames, out = map(Path, sys.argv[1:])
spec = importlib.util.spec_from_file_location("nightly_icons", script)
icons = importlib.util.module_from_spec(spec)
spec.loader.exec_module(icons)
sizes = {kind: size for size, kind in icons.ICNS_FROM_MASTER.items()} | icons.ICNS_EXISTING
out.write_bytes(icons.write_icns({kind: (frames / f"mac-{size}.png").read_bytes() for kind, size in sizes.items()}))
PY
echo "icons written to $DIR"
