#!/usr/bin/env bash
# Local builds use `mise run install-app` or `mise run dmg`, never the notary service.
set -euo pipefail
cd "$(dirname "$0")/.."

: "${CODESIGN_IDENTITY:?Set CODESIGN_IDENTITY to your Developer ID Application identity}"
out=target/release/bundle
dmg="$out/PW.dmg"
version=$(cargo pkgid | sed 's/.*[#@]//')
packaging/bundle.sh
packaging/dmg.sh

if [[ -z ${NOTARY_PROFILE:-} && -n ${APPLE_ID:-} && -n ${APPLE_TEAM_ID:-} && -n ${APPLE_APP_PASSWORD:-} ]]; then
  notary=(--apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD")
else
  notary=(--keychain-profile "${NOTARY_PROFILE:-peanut-writer}")
fi
xcrun notarytool submit "$dmg" "${notary[@]}" --wait
xcrun stapler staple "$dmg"
spctl -a -t open --context context:primary-signature -vv "$dmg"
(cd "$out" && shasum -a 256 PW.dmg >checksums.txt)
sha=$(awk '{ print $1 }' "$out/checksums.txt")
sed -e "s/@VERSION@/$version/" -e "s/@SHA256@/$sha/" packaging/pw.rb.in >"$out/pw.rb"
echo "Release files and cask for $version in $out"

if [[ ${1:-} == --publish ]]; then
  gh release create "v$version" "$dmg" "$out/checksums.txt" --repo dustinmichels/peanut-writer-gpui --target "$(git rev-parse HEAD)" --title "PW $version" --generate-notes
  echo "Copy $out/pw.rb to Casks/pw.rb in dustinmichels/homebrew-tap"
fi
