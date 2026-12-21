#!/usr/bin/env bash
# Point the Homebrew cask in dustinmichels/homebrew-tap at a published GitHub release: writes
# packaging/peanut-writer.rb.in, with the version and the sha256 of Peanut-Writer.dmg as GitHub
# serves it, to Casks/peanut-writer.rb. Does nothing if the tap already has exactly that.
#
# Usage: packaging/update-cask.sh [X.Y.Z | --check]   (default: the latest release)
#   --check only verifies that gh can push to the tap.
set -euo pipefail
cd "$(dirname "$0")/.."

TAP_REPO=dustinmichels/homebrew-tap
CASK=Casks/peanut-writer.rb
ASSET=Peanut-Writer.dmg
api="repos/$TAP_REPO/contents/$CASK"

die() { echo "update-cask: $*" >&2; exit 1; }
[ $# -le 1 ] || die "usage: packaging/update-cask.sh [X.Y.Z | --check]"

if [ "${1:-}" = --check ]; then
  [ "$(gh api "repos/$TAP_REPO" --jq .permissions.push 2>/dev/null)" = true ] || die "gh can't push to $TAP_REPO"
  exit 0
fi

if [ $# -eq 1 ]; then
  [[ "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "bad version '$1'"
  tag="v$1"
else
  tag=$(gh release view --json tagName --jq .tagName) || die "couldn't find the latest release"
fi
version=${tag#v}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
gh release download "$tag" --pattern "$ASSET" --dir "$tmp" || die "couldn't download $ASSET from release $tag"
sha=$(shasum -a 256 "$tmp/$ASSET" | awk '{ print $1 }')
sed -e "s/@VERSION@/$version/" -e "s/@SHA256@/$sha/" packaging/peanut-writer.rb.in >"$tmp/new.rb"

blob=()
if old=$(gh api "$api" --jq .sha 2>/dev/null); then
  gh api "$api" -H "Accept: application/vnd.github.raw+json" >"$tmp/old.rb"
  if cmp -s "$tmp/old.rb" "$tmp/new.rb"; then
    echo "$TAP_REPO already points at Peanut Writer $version"
    exit 0
  fi
  blob=(-f sha="$old")
fi
gh api -X PUT "$api" --silent -f message="peanut-writer $version" \
  -f content="$(base64 -i "$tmp/new.rb")" "${blob[@]}"
echo "Updated $TAP_REPO to Peanut Writer $version"
