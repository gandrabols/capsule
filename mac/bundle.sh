#!/bin/bash
# Builds Capsule.app (Apple Silicon + Intel in one) and packs it as Capsule-Mac.zip next to this script.
# Built in a scratch folder: the repository's cargo settings are for the Windows build.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
B="$(mktemp -d)"
mkdir -p "$B/src" && cp -R "$ROOT/mac" "$B/mac" && cp "$ROOT/src/lan.rs" "$B/src/" && rm -rf "$B/mac/target" "$B/mac/dist"
cd "$B/mac"
V=$(grep '^version' Cargo.toml | head -1 | cut -d'"' -f2)
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
APP=dist/Capsule.app
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create target/aarch64-apple-darwin/release/Capsule target/x86_64-apple-darwin/release/Capsule -output "$APP/Contents/MacOS/Capsule"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Capsule</string>
  <key>CFBundleDisplayName</key><string>Capsule</string>
  <key>CFBundleIdentifier</key><string>com.gandrabols.capsule</string>
  <key>CFBundleExecutable</key><string>Capsule</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$V</string>
  <key>CFBundleVersion</key><string>$V</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>Capsule находит твои компьютеры в этой сети, чтобы передавать файлы и общий буфер обмена.</string>
</dict></plist>
PLIST
# no Apple developer certificate: an ad-hoc signature, which Apple Silicon needs to run it at all
codesign --force --deep -s - "$APP"
(cd dist && ditto -c -k --keepParent Capsule.app Capsule-Mac.zip)
mkdir -p "$ROOT/mac/dist" && cp dist/Capsule-Mac.zip "$ROOT/mac/dist/"
echo "built $ROOT/mac/dist/Capsule-Mac.zip ($V)"
