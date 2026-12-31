#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
version=$(cargo metadata --locked --no-deps --format-version 1 | plutil -extract packages.0.version raw -o - -)
if [ "$#" -gt 0 ] && [ "$1" != "v$version" ]; then
    echo "Expected tag v$version from Cargo.toml, got $1" >&2
    exit 1
fi
cargo build --release --locked --bin marius
target="${CARGO_TARGET_DIR:-target}"
contents="$target/Marius.app/Contents"
iconset="$target/Marius.iconset"
mkdir -p "$contents/MacOS" "$contents/Resources" "$contents/Helpers" "$iconset"
cp LICENSE "$contents/Resources/LICENSE"
cp packaging/katex.LICENSE.txt "$contents/Resources/katex-LICENSE"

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

install_plist() {
    cp "$1" "$2"
    plutil -insert CFBundleVersion -string "$version" "$2"
    plutil -insert CFBundleShortVersionString -string "$version" "$2"
}

install_plist packaging/macos/Info.plist "$contents/Info.plist"
install -m 755 "$target/release/marius" "$contents/MacOS/Marius"

preview=packaging/macos/quicklook
extension="$contents/PlugIns/MariusQuickLook.appex"
mkdir -p "$extension/Contents/MacOS"
install_plist "$preview/Info.plist" "$extension/Contents/Info.plist"
xcrun swiftc -O -application-extension -target "$(uname -m)-apple-macos14.0" \
    -module-cache-path "$target/swift-cache" -module-name MariusQuickLook \
    -Xlinker -e -Xlinker _NSExtensionMain "$preview"/*.swift \
    -o "$extension/Contents/MacOS/MariusQuickLook"

# Sign nested code first so local builds and release archives use the same bundle.
codesign --force --sign - --entitlements "$preview/QuickLook.entitlements" "$extension"
codesign --force --sign - "$contents/Helpers/ty"
codesign --force --sign - "$contents/Helpers/ruff"
codesign --force --sign - "$target/Marius.app"
codesign --verify --deep --strict "$target/Marius.app"
