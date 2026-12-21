#!/usr/bin/env bash
# Install target/release/bundle/Peanut Writer.app (packaging/bundle.sh) in Applications, replacing
# an installed Peanut Writer (the same bundle identifier) but nothing else.
set -euo pipefail
cd "$(dirname "$0")/.."

dest="/Applications/Peanut Writer.app"
if [[ -e "$dest" || -L "$dest" ]]; then
  if [[ -L "$dest" || $(plutil -extract CFBundleIdentifier raw "$dest/Contents/Info.plist") != com.dustinmichels.peanutwriter ]]; then
    echo "Refusing to replace an unrelated $dest" >&2
    exit 1
  fi
  if pgrep -f "^$dest/Contents/MacOS/" >/dev/null; then
    echo 'Quit Peanut Writer before reinstalling.' >&2
    exit 1
  fi
fi
stage=$(mktemp -d /Applications/.peanut-writer-install.XXXXXX)
trap 'if [[ ! -e "$stage/old.app" ]]; then rm -rf "$stage"; fi' EXIT
ditto "target/release/bundle/Peanut Writer.app" "$stage/new.app"
codesign --verify --deep --strict "$stage/new.app"
if [[ -e "$dest" ]]; then mv "$dest" "$stage/old.app"; fi
if ! mv "$stage/new.app" "$dest"; then
  if [[ -e "$stage/old.app" ]]; then mv "$stage/old.app" "$dest"; fi
  exit 1
fi
rm -rf "$stage/old.app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$dest"
echo "Installed $dest"
