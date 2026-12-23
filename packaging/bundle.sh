#!/usr/bin/env bash
# Build "target/release/bundle/Peanut Writer.app": the release `pw` binary and oxfmt (for Auto
# format), packaging/Info.plist (document types for .peanut packages and .md files) stamped with
# Cargo's version, and AppIcon.icns made from packaging/appicon.png (1024×1024) with iconutil.
# macOS only.
#
# Usage: packaging/bundle.sh [--universal]
#   --universal  arm64 + x86_64 (releases), built for LSMinimumSystemVersion; default: this Mac's arch
#
# Signs with $CODESIGN_IDENTITY (a "Developer ID Application: …" identity, hardened runtime) if
# set, otherwise ad hoc: fine on this Mac, blocked by Gatekeeper elsewhere.
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "bundle: $*" >&2; exit 1; }
[ "$(uname -s)" = Darwin ] || die "the app only builds on macOS"
[ $# -eq 0 ] || [ "$1" = --universal ] || die "usage: packaging/bundle.sh [--universal]"

name="Peanut Writer"
out=target/release/bundle
app="$out/$name.app"
macos="$app/Contents/MacOS"
version=$(cargo pkgid | sed 's/.*[#@]//')
min_macos=$(plutil -extract LSMinimumSystemVersion raw packaging/Info.plist)

rm -rf "$app"
mkdir -p "$macos" "$app/Contents/Resources/licenses/oxfmt"

if [ $# -eq 1 ]; then
  triples=(aarch64-apple-darwin x86_64-apple-darwin)
  rustup target add "${triples[@]}" >/dev/null
  for t in "${triples[@]}"; do
    MACOSX_DEPLOYMENT_TARGET=$min_macos cargo build --locked --release --target "$t"
  done
  lipo -create -output "$macos/pw" target/{aarch64,x86_64}-apple-darwin/release/pw

  # oxfmt's release archives hold the bare binary.
  oxfmt_version=$(mise current aqua:oxc-project/oxc/oxfmt)
  cache=target/downloads
  mkdir -p "$cache"
  for t in "${triples[@]}"; do
    archive=$cache/oxfmt-$oxfmt_version-$t.tar.gz
    if [ ! -f "$archive" ]; then
      curl -fsSL -o "$archive.part" "https://github.com/oxc-project/oxc/releases/download/oxfmt_v$oxfmt_version/oxfmt-$t.tar.gz"
      mv "$archive.part" "$archive"
    fi
    tar -xzf "$archive" -C "$cache"
  done
  lipo -create -output "$macos/oxfmt" "$cache"/oxfmt-{aarch64,x86_64}-apple-darwin
  rm -f "$cache"/oxfmt-{aarch64,x86_64}-apple-darwin

  # Each binary must run on every macOS the app claims to ("minos", or "version" in older binaries).
  for bin in pw oxfmt; do
    for arch in arm64 x86_64; do
      needs=$(vtool -arch "$arch" -show-build "$macos/$bin" | awk '$1 == "minos" || $1 == "version" { print $2; exit }')
      [ "$(printf '%s\n%s\n' "$needs" "$min_macos" | sort -V | tail -1)" = "$min_macos" ] ||
        die "$bin ($arch) needs macOS $needs, newer than LSMinimumSystemVersion $min_macos"
    done
  done
else
  cargo build --locked --release
  cp target/release/pw "$macos/pw"
  formatter=$(mise which oxfmt)
  file -L "$formatter" | grep -q 'Mach-O' || die "run mise install to get native oxfmt"
  cp -L "$formatter" "$macos/oxfmt"
fi
cp packaging/oxfmt.LICENSE "$app/Contents/Resources/licenses/oxfmt/LICENSE"
install -m 755 packaging/pw.sh "$app/Contents/Resources/pw"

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
  sign=(codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY")
else
  sign=(codesign --force --sign -)
fi
"${sign[@]}" "$macos/oxfmt"
"${sign[@]}" "$app"
codesign --verify --deep --strict "$app"

echo "built $app ($version)"
