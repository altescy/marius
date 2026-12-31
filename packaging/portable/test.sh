#!/usr/bin/env bash
# Check that a portable archive works outside the build tree.
set -euo pipefail
archive=$1
dir=$(mktemp -d)
trap 'rm -rf "$dir" || true' EXIT

case "$archive" in
    *.zip)
        exe=.exe
        "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -x -f "$archive" -C "$(cygpath -w "$dir")"
        ;;
    *)
        exe=''
        tar -xzf "$archive" -C "$dir"
        ;;
esac
app="$dir/$(basename "$archive" | sed 's/\.zip$//; s/\.tar\.gz$//')"
"$app/editor-tools/ty$exe" --version
"$app/editor-tools/ruff$exe" --version
for license in LICENSE licenses/{katex,ty,ruff}-LICENSE; do
    test -s "$app/$license"
done

# The app has no command to exit, so a timeout means it started and kept running.
run=()
if [ -z "$exe" ]; then
    run=(xvfb-run -a)
elif grep -aqi 'vcruntime140' "$app/marius.exe"; then
    echo "marius.exe depends on the Visual C++ Redistributable" >&2
    exit 1
fi
status=0
timeout 15 "${run[@]}" "$app/marius$exe" || status=$?
if [ "$status" -ne 124 ]; then
    echo "Marius exited early with status $status" >&2
    exit 1
fi
echo "Marius started and kept running"
