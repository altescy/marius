#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
target="${CARGO_TARGET_DIR:-target}"
preview=packaging/macos/quicklook
mkdir -p "$target"
plutil -lint packaging/macos/Info.plist "$preview/Info.plist" "$preview/QuickLook.entitlements"
xcrun swiftc -application-extension -target "$(uname -m)-apple-macos14.0" \
    -module-cache-path "$target/swift-cache" -warnings-as-errors \
    "$preview"/*.swift "$preview/tests/main.swift" -o "$target/quicklook-tests"
"$target/quicklook-tests"
