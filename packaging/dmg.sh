#!/usr/bin/env bash
# Pack target/release/bundle/PW.app (run packaging/bundle.sh first) with a link to
# Applications into target/release/bundle/PW.dmg, the file releases publish and the
# updater downloads. Signed with $CODESIGN_IDENTITY if set.
set -euo pipefail
cd "$(dirname "$0")/.."

name="PW"
out=target/release/bundle
app="$out/$name.app"
dmg="$out/PW.dmg"
[ -d "$app" ] || { echo "dmg: no $app; run mise run bundle first" >&2; exit 1; }

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/$name.app"
ln -s /Applications "$stage/Applications"
rm -f "$dmg"
hdiutil create -quiet -volname "$name" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dmg"
if [ -n "${CODESIGN_IDENTITY:-}" ]; then
  codesign --force --timestamp --sign "$CODESIGN_IDENTITY" "$dmg"
fi
echo "built $dmg"
