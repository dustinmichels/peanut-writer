#!/bin/sh
# The `pw` command, bundled as Contents/Resources/pw and run through a link to it: hands documents
# and folders to this app through Launch Services, so they open in the running app (or start it)
# and Terminal is free at once. `open` resolves paths from its own directory, so make them absolute.
#   pw [FILE|FOLDER…]     open them (no arguments: just the app)
#   cmd | pw              a new untitled document with the piped text
#   pw --convert FILE.md… make FILE.peanut beside each, printing its path
app=$(readlink -f "$0") || exit 1
app=${app%/Contents/Resources/pw}
if [ "$1" = --convert ]; then
  exec "$app/Contents/MacOS/pw" "$@"
fi
if [ $# -eq 0 ] && [ ! -t 0 ]; then
  # The app's std::env::temp_dir(), where it looks for piped text (src/lib.rs piped_dir).
  dir=${TMPDIR:-$(getconf DARWIN_USER_TEMP_DIR)}/peanut-writer-piped
  mkdir -p "$dir" && f=$(mktemp "$dir/XXXXXX") || exit 1
  cat >"$f"
  if [ -s "$f" ]; then set -- "$f"; else rm -f "$f"; fi
fi
for a; do
  case $a in /*) ;; *) a=$PWD/$a ;; esac
  set -- "$@" "$a"
  shift
done
exec open -a "$app" "$@"
