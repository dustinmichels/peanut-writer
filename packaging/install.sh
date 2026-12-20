#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

dest=/Applications/PW.app
if [[ -e "$dest" || -L "$dest" ]]; then
  if [[ -L "$dest" || $(plutil -extract CFBundleIdentifier raw "$dest/Contents/Info.plist") != com.dustinmichels.pw ]]; then
    echo "Refusing to replace an unrelated $dest" >&2
    exit 1
  fi
  if pgrep -f "^$dest/Contents/MacOS/pw( |$)" >/dev/null; then
    echo 'Quit PW before reinstalling.' >&2
    exit 1
  fi
fi
stage=$(mktemp -d /Applications/.pw-install.XXXXXX)
trap 'if [[ ! -e "$stage/old.app" ]]; then rm -rf "$stage"; fi' EXIT
ditto target/release/bundle/PW.app "$stage/PW.app"
codesign --verify --deep --strict "$stage/PW.app"
if [[ -e "$dest" ]]; then mv "$dest" "$stage/old.app"; fi
if ! mv "$stage/PW.app" "$dest"; then
  if [[ -e "$stage/old.app" ]]; then mv "$stage/old.app" "$dest"; fi
  exit 1
fi
rm -rf "$stage/old.app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$dest"
echo "Installed $dest"
