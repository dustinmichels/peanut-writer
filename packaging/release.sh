#!/usr/bin/env bash
# Test, package, tag, and publish a GitHub release of the universal, signed, notarized Mac app,
# then point the Homebrew cask at it (packaging/update-cask.sh). macOS only. Release files:
#   Peanut-Writer.dmg  to install, and what the app's updater (src/updater.rs) downloads
#   Peanut-Writer.zip  the app alone, which Go-era installs (legacy/go/update.go) update from
#   checksums.txt      SHA-256 of both, which both updaters check
#
# Usage: packaging/release.sh [patch|minor|major|X.Y.Z]
#   Default: Cargo.toml's version if no tag has it yet (and it's newer than the last), else patch.
#   A bump from the latest vX.Y.Z tag is written to Cargo.toml and committed with the release.
#
# Environment:
#   CODESIGN_IDENTITY  signing identity (default: the first "Developer ID Application" one)
#   NOTARY_PROFILE     notarytool keychain profile (default: peanut-writer); or APPLE_ID,
#                      APPLE_TEAM_ID and APPLE_APP_PASSWORD
set -euo pipefail
cd "$(dirname "$0")/.."

die() { echo "release: $*" >&2; exit 1; }
step() { printf '\n==> %s\n' "$*"; }
newer() { [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -1)" = "$1" ]; }

usage="usage: packaging/release.sh [patch|minor|major|X.Y.Z]"
[ $# -le 1 ] || die "$usage"
[[ -z "${1:-}" || "$1" =~ ^(patch|minor|major|[0-9]+\.[0-9]+\.[0-9]+)$ ]] || die "$usage"

# --- Preflight: everything that can fail before anything is published ---

step "Checking git state"
[ "$(uname -s)" = Darwin ] || die "releases are the Mac app, which only builds on macOS"
if [ -n "$(git status --porcelain)" ]; then
  git status --short >&2
  die "the working tree isn't clean; commit or stash first"
fi
branch=$(git symbolic-ref --short HEAD 2>/dev/null) || die "HEAD is detached"
[ "$branch" = main ] || die "on branch '$branch'; release from main"
git fetch --quiet --tags origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || die "main and origin/main differ; push or pull first"
gh auth status >/dev/null 2>&1 || die "gh is not logged in; run 'gh auth login'"
packaging/update-cask.sh --check

step "Checking signing and notarization"
export CODESIGN_IDENTITY=${CODESIGN_IDENTITY:-$(security find-identity -v -p codesigning |
  sed -n 's/^ *[0-9]*) [0-9A-F]* "\(Developer ID Application: .*\)"$/\1/p' | awk 'NR == 1')}
[[ "$CODESIGN_IDENTITY" == "Developer ID Application: "* ]] ||
  die "no Developer ID Application identity in the Keychain (security find-identity -v -p codesigning)"
if [[ -z ${NOTARY_PROFILE:-} && -n ${APPLE_ID:-} && -n ${APPLE_TEAM_ID:-} && -n ${APPLE_APP_PASSWORD:-} ]]; then
  notary=(--apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD")
else
  notary=(--keychain-profile "${NOTARY_PROFILE:-peanut-writer}")
fi
xcrun notarytool history "${notary[@]}" >/dev/null 2>&1 ||
  die "notarytool can't log in; create a profile with: xcrun notarytool store-credentials peanut-writer --apple-id <apple id> --team-id LLM5F36KYW"
echo "Signing as $CODESIGN_IDENTITY"

latest=$(git tag --list 'v[0-9]*.[0-9]*.[0-9]*' --sort=-v:refname | awk 'NR == 1')
latest=${latest#v}
cargo_version=$(cargo pkgid | sed 's/.*[#@]//')
bump=${1:-}
if [ -z "$bump" ]; then
  if [ -z "$latest" ] || newer "$cargo_version" "$latest"; then bump=$cargo_version; else bump=patch; fi
fi
case "$bump" in
  patch | minor | major)
    IFS=. read -r major minor patch <<<"${latest:-0.0.0}"
    case "$bump" in
      patch) version=$major.$minor.$((patch + 1)) ;;
      minor) version=$major.$((minor + 1)).0 ;;
      major) version=$((major + 1)).0.0 ;;
    esac
    ;;
  *) version=$bump ;;
esac
tag=v$version
[ -z "$latest" ] || newer "$version" "$latest" || die "$version isn't newer than the latest release, $latest"
git rev-parse -q --verify "refs/tags/$tag" >/dev/null && die "tag $tag already exists"
gh release view "$tag" >/dev/null 2>&1 && die "GitHub release $tag already exists"
echo "Releasing $tag (previous: ${latest:-none}) from $(git rev-parse --short HEAD)"

if [ "$version" != "$cargo_version" ]; then
  # Undone unless the release gets as far as committing it.
  trap 'git checkout -- Cargo.toml Cargo.lock' EXIT
  sed -i '' -E "s/^version = \"$cargo_version\"$/version = \"$version\"/" Cargo.toml
  cargo update --workspace --offline --quiet
  [ "$(cargo pkgid | sed 's/.*[#@]//')" = "$version" ] || die "couldn't set Cargo.toml's version to $version"
fi

step "Testing"
cargo test --workspace --locked

step "Packaging"
out=target/release/bundle
app="$out/Peanut Writer.app"
packaging/bundle.sh --universal
packaging/dmg.sh
echo "==> Notarizing (this can take a few minutes)"
xcrun notarytool submit "$out/Peanut-Writer.dmg" "${notary[@]}" --wait | tee "$out/notary.log"
grep -q 'status: Accepted' "$out/notary.log" || die "notarization wasn't accepted (see $out/notary.log)"
xcrun stapler staple "$out/Peanut-Writer.dmg"
spctl -a -t open --context context:primary-signature -vv "$out/Peanut-Writer.dmg"
# Notarizing the disk image notarized the app in it too; staple that ticket to the zip's app.
xcrun stapler staple "$app"
spctl -a -t exec -vv "$app"
# The app alone at the top level, as the Go-era updater requires, without AppleDouble files.
ditto -c -k --norsrc --noextattr --noacl --keepParent "$app" "$out/Peanut-Writer.zip"
(cd "$out" && shasum -a 256 Peanut-Writer.dmg Peanut-Writer.zip >checksums.txt)

# --- Commit, tag and publish ---

step "Tagging $tag and publishing the GitHub release"
if [ "$version" != "$cargo_version" ]; then
  git commit --quiet -m "chore(release): $tag" Cargo.toml Cargo.lock
  trap - EXIT
  git push --quiet origin main
fi
git tag -a "$tag" -m "Peanut Writer $version"
git push --quiet origin "$tag"
gh release create "$tag" "$out/Peanut-Writer.dmg" "$out/Peanut-Writer.zip" "$out/checksums.txt" \
  --verify-tag --title "Peanut Writer $version" --generate-notes

step "Updating the Homebrew cask"
packaging/update-cask.sh "$version" ||
  die "$tag is published, but the Homebrew cask wasn't updated; rerun 'mise run cask -- $version'"

echo
echo "Released $(gh release view "$tag" --json url --jq .url)"
