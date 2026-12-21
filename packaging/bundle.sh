#!/usr/bin/env bash
# Build target/release/bundle/PW.app: the release `pw` binary, packaging/Info.plist
# (document types for .peanut packages and .md files) stamped with Cargo's version, and
# AppIcon.icns made from packaging/appicon.png (1024×1024) with iconutil. macOS only.
#
# Signs with $CODESIGN_IDENTITY (a "Developer ID Application: …" identity, hardened runtime) if
# set, otherwise ad hoc: fine on this Mac, blocked by Gatekeeper elsewhere.
set -euo pipefail
cd "$(dirname "$0")/.."

[ "$(uname -s)" = Darwin ] || { echo "bundle: the app only builds on macOS" >&2; exit 1; }

name="PW"
out=target/release/bundle
app="$out/$name.app"
version=$(cargo pkgid | sed 's/.*[#@]//')

cargo build --locked --release

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/pw "$app/Contents/MacOS/pw"
formatter=$(mise which oxfmt)
file -L "$formatter" | grep -q 'Mach-O' || { echo "Run mise install to get native oxfmt" >&2; exit 1; }
cp -L "$formatter" "$app/Contents/MacOS/oxfmt"
mkdir -p "$app/Contents/Resources/licenses/oxfmt"
cp packaging/oxfmt.LICENSE "$app/Contents/Resources/licenses/oxfmt/LICENSE"

iconset=$(mktemp -d)/AppIcon.iconset
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z $size $size packaging/appicon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) packaging/appicon.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
rm -rf "$(dirname "$iconset")"

plist="$app/Contents/Info.plist"
cp packaging/Info.plist "$plist"
plutil -replace CFBundleShortVersionString -string "$version" "$plist"
plutil -replace CFBundleVersion -string "$version" "$plist"
plutil -lint -s "$plist"
xattr -cr "$app"

if [ -n "${CODESIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$app/Contents/MacOS/oxfmt"
  codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$app"
else
  codesign --force --sign - "$app/Contents/MacOS/oxfmt"
  codesign --force --sign - "$app"
fi
codesign --verify --deep --strict "$app"

echo "built $app ($version)"
