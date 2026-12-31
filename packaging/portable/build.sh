#!/usr/bin/env bash
# Build a portable archive on Linux, or on Windows from Git Bash.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(cargo pkgid --locked | sed 's/.*[#@]//')
if [ "$#" -gt 0 ] && [ "$1" != "v$version" ]; then
    echo "Expected tag v$version from Cargo.toml, got $1" >&2
    exit 1
fi

case "$(uname -s)" in
    Linux) os=linux exe='' ;;
    MINGW* | MSYS*)
        os=windows exe=.exe
        # Link the C runtime so users do not need the Visual C++ Redistributable.
        export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static"
        ;;
    *)
        echo "Unsupported system: $(uname -s)" >&2
        exit 1
        ;;
esac
arch=$(rustc -vV | sed -n 's/^host: \([^-]*\)-.*/\1/p')
cargo build --release --locked --bin marius

target="${CARGO_TARGET_DIR:-target}"
name="Marius-$os-$arch"
stage="$target/portable/$name"
rm -rf "$stage"
mkdir -p "$stage/editor-tools" "$stage/licenses"
install -m 755 "$target/release/marius$exe" "$stage/marius$exe"
cp LICENSE "$stage/LICENSE"
cp packaging/katex.LICENSE.txt "$stage/licenses/katex-LICENSE"

# Start clean so files from older pins cannot end up in the archive.
tools="$target/portable/tools"
rm -rf "$tools"
uv pip install --no-config --only-binary :all: --no-deps --target "$tools" -r packaging/editor-tools.txt
bin="$tools/bin"
[ -d "$bin" ] || bin="$tools/Scripts"
for tool in ty ruff; do
    install -m 755 "$bin/$tool$exe" "$stage/editor-tools/$tool$exe"
    cp "$tools/$tool"-*.dist-info/licenses/LICENSE "$stage/licenses/$tool-LICENSE"
done

if [ "$os" = windows ]; then
    # Windows ships bsdtar, which selects the ZIP format from the extension.
    rm -f "$target/$name.zip"
    "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -a -c -f "$target/$name.zip" -C "$target/portable" "$name"
else
    tar --owner=0 --group=0 --numeric-owner -czf "$target/$name.tar.gz" -C "$target/portable" "$name"
fi
