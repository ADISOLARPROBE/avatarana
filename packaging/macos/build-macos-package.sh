#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This script must be run on macOS (Darwin)." >&2
  exit 1
fi

VERSION="${1:-0.1.0}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$REPO_ROOT"

echo "1/5 Building desktop UI bundle..."
if [[ ! -d apps/desktop/dist ]]; then
  if command -v pnpm >/dev/null 2>&1; then
    pnpm --dir apps/desktop install --frozen-lockfile || pnpm --dir apps/desktop install
    pnpm --dir apps/desktop run build
  else
    npm --prefix apps/desktop install
    npm --prefix apps/desktop run build
  fi
else
  echo "Using existing apps/desktop/dist bundle."
fi

echo "2/5 Building Rust release binaries..."
cargo build --release -p avatarana-desktop -p avatarana-native-host -p avatarana-cli -p avatarana-remote-server

echo "3/5 Packaging Avatarana.app bundle..."
OUT_DIR="$REPO_ROOT/target/release/bundle/macos"
STAGE_DIR="$OUT_DIR/Avatarana-$VERSION-macos"
APP_DIR="$STAGE_DIR/Avatarana.app"
rm -rf "$STAGE_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp target/release/avatarana-desktop "$APP_DIR/Contents/MacOS/avatarana-desktop"
cp target/release/avatarana-native-host "$APP_DIR/Contents/MacOS/avatarana-native-host"
cp target/release/avatarana "$APP_DIR/Contents/MacOS/avatarana"
chmod +x "$APP_DIR/Contents/MacOS/"*

cp -R browser-extensions "$APP_DIR/Contents/Resources/browser-extensions"
cp packaging/macos/register-native-host.sh "$STAGE_DIR/"
cp packaging/macos/unregister-native-host.sh "$STAGE_DIR/"
chmod +x "$STAGE_DIR/"*.sh

# Build macOS .icns app icon from logo.png if sips & iconutil are available.
ICON_KEY=""
LOGO_SRC="$REPO_ROOT/apps/desktop/src/assets/logo.png"
if [[ -f "$LOGO_SRC" ]] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET_DIR="$OUT_DIR/AppIcon.iconset"
  rm -rf "$ICONSET_DIR"
  mkdir -p "$ICONSET_DIR"
  sips -z 16 16     "$LOGO_SRC" --out "$ICONSET_DIR/icon_16x16.png"      >/dev/null 2>&1 || true
  sips -z 32 32     "$LOGO_SRC" --out "$ICONSET_DIR/icon_16x16@2x.png"   >/dev/null 2>&1 || true
  sips -z 32 32     "$LOGO_SRC" --out "$ICONSET_DIR/icon_32x32.png"      >/dev/null 2>&1 || true
  sips -z 64 64     "$LOGO_SRC" --out "$ICONSET_DIR/icon_32x32@2x.png"   >/dev/null 2>&1 || true
  sips -z 128 128   "$LOGO_SRC" --out "$ICONSET_DIR/icon_128x128.png"    >/dev/null 2>&1 || true
  sips -z 256 256   "$LOGO_SRC" --out "$ICONSET_DIR/icon_128x128@2x.png" >/dev/null 2>&1 || true
  sips -z 256 256   "$LOGO_SRC" --out "$ICONSET_DIR/icon_256x256.png"    >/dev/null 2>&1 || true
  sips -z 512 512   "$LOGO_SRC" --out "$ICONSET_DIR/icon_256x256@2x.png" >/dev/null 2>&1 || true
  sips -z 512 512   "$LOGO_SRC" --out "$ICONSET_DIR/icon_512x512.png"    >/dev/null 2>&1 || true
  if iconutil -c icns "$ICONSET_DIR" -o "$APP_DIR/Contents/Resources/AppIcon.icns" >/dev/null 2>&1; then
    ICON_KEY="  <key>CFBundleIconFile</key><string>AppIcon</string>"
  fi
  rm -rf "$ICONSET_DIR"
fi

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Avatarana</string>
  <key>CFBundleDisplayName</key><string>Avatarana</string>
  <key>CFBundleIdentifier</key><string>org.avatarana.desktop</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>avatarana-desktop</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
${ICON_KEY}
</dict>
</plist>
EOF

echo "4/5 Ad-hoc code signing Avatarana.app..."
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP_DIR"
fi

echo "5/5 Creating macOS archive and checksums..."
ARCH="$(uname -m)"
ZIP_PATH="$OUT_DIR/Avatarana-$VERSION-macos-$ARCH.zip"
rm -f "$ZIP_PATH"
(cd "$OUT_DIR" && ditto -c -k --sequesterRsrc --keepParent "Avatarana-$VERSION-macos" "$ZIP_PATH")
shasum -a 256 "$ZIP_PATH" > "$OUT_DIR/SHA256SUMS.txt"

echo "Built macOS bundle: $ZIP_PATH"
cat "$OUT_DIR/SHA256SUMS.txt"
