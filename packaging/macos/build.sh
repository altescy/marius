#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
cargo build --release --locked --bin marius
target="${CARGO_TARGET_DIR:-target}"
contents="$target/Marius.app/Contents"
iconset="$target/Marius.iconset"
mkdir -p "$contents/MacOS" "$contents/Resources" "$contents/Helpers" "$iconset"

tools="$target/editor-tools"
uv pip install --no-config --only-binary :all: --no-deps --target "$tools" -r packaging/editor-tools.txt
for tool in ty ruff; do
    install -m 755 "$tools/bin/$tool" "$contents/Helpers/$tool"
    cp "$tools/$tool"-*.dist-info/licenses/LICENSE "$contents/Resources/$tool-LICENSE"
done

for size in 16 32 128 256 512; do
    base="$iconset/icon_${size}x${size}"
    sips -Z "$size" packaging/macos/Marius.png --out "$base.png" >/dev/null
    sips -Z "$((size * 2))" packaging/macos/Marius.png --out "$base@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$contents/Resources/Marius.icns"

cp packaging/macos/Info.plist "$contents/Info.plist"
install -m 755 "$target/release/marius" "$contents/MacOS/Marius"
