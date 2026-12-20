#!/usr/bin/env bash
# Build the release files into target/release/bundle: Peanut-Writer.dmg (signed, notarized and
# stapled when credentials are set) and checksums.txt (its SHA-256, which the updater checks), and
# fill packaging/peanut-writer.rb (the Homebrew cask for dustinmichels/tap) with the version and
# hash. With --publish, also tags v<version> and publishes a GitHub release with both files (gh).
#
# Signing and notarizing, all optional (without them the DMG is ad-hoc signed and not notarized:
# Gatekeeper blocks it on other Macs):
#   CODESIGN_IDENTITY  "Developer ID Application: Name (TEAMID)", in the login Keychain
#   NOTARY_PROFILE     a notarytool Keychain profile (xcrun notarytool store-credentials NAME), or
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD   an app-specific password instead
#
# Usage: packaging/release.sh [--publish]
set -euo pipefail
cd "$(dirname "$0")/.."

out=target/release/bundle
dmg="$out/Peanut-Writer.dmg"
version=$(cargo pkgid | sed 's/.*[#@]//')

packaging/bundle.sh
packaging/dmg.sh

notary=()
if [ -n "${NOTARY_PROFILE:-}" ]; then
  notary=(--keychain-profile "$NOTARY_PROFILE")
elif [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
  notary=(--apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD")
fi
if [ -z "${CODESIGN_IDENTITY:-}" ]; then
  echo "release: warning: no CODESIGN_IDENTITY; the app is ad-hoc signed and not notarized" >&2
elif [ ${#notary[@]} -eq 0 ]; then
  echo "release: warning: no NOTARY_PROFILE or APPLE_ID/APPLE_TEAM_ID/APPLE_APP_PASSWORD; not notarized" >&2
else
  echo "==> Notarizing (this can take a few minutes)"
  xcrun notarytool submit "$dmg" "${notary[@]}" --wait
  xcrun stapler staple "$dmg"
  spctl -a -t open --context context:primary-signature -vv "$dmg"
fi

(cd "$out" && shasum -a 256 Peanut-Writer.dmg >checksums.txt)
sha=$(awk '{ print $1 }' "$out/checksums.txt")
sed -E -i '' -e "s/^(  version ).*/\1\"$version\"/" -e "s/^(  sha256 ).*/\1\"$sha\"/" packaging/peanut-writer.rb
echo "release files for $version in $out; cask packaging/peanut-writer.rb updated"

if [ "${1:-}" = --publish ]; then
  gh release create "v$version" "$dmg" "$out/checksums.txt" --title "Peanut Writer $version" --generate-notes
  echo "published v$version; copy packaging/peanut-writer.rb to Casks/ in dustinmichels/homebrew-tap"
fi
