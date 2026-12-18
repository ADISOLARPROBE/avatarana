#!/usr/bin/env bash
set -euo pipefail

EXT_ID="${1:-ahibigeaehglcmkelnhbafchppenbahp}"
FIREFOX_EXT_ID="${2:-extension@avatarana.org}"
HOST_BIN="${3:-/Applications/Avatarana.app/Contents/MacOS/avatarana-native-host}"

if [[ ! -f "$HOST_BIN" ]]; then
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  FALLBACK="$SCRIPT_DIR/../../target/release/avatarana-native-host"
  if [[ -f "$FALLBACK" ]]; then
    HOST_BIN="$FALLBACK"
  else
    echo "Error: avatarana-native-host binary not found at '$HOST_BIN' or '$FALLBACK'" >&2
    exit 1
  fi
fi

chmod +x "$HOST_BIN"

CHROMIUM_JSON=$(cat <<EOF
{
  "name": "org.avatarana.host",
  "description": "Avatarana Native Messaging Host (macOS Chromium)",
  "path": "$HOST_BIN",
  "type": "stdio",
  "allowed_origins": [
    "chrome-extension://$EXT_ID/"
  ]
}
EOF
)

FIREFOX_JSON=$(cat <<EOF
{
  "name": "org.avatarana.host",
  "description": "Avatarana Native Messaging Host (macOS Firefox)",
  "path": "$HOST_BIN",
  "type": "stdio",
  "allowed_extensions": [
    "$FIREFOX_EXT_ID"
  ]
}
EOF
)

for DIR in \
  "$HOME/Library/Application Support/Google/Chrome/NativeMessagingHosts" \
  "$HOME/Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts" \
  "$HOME/Library/Application Support/Microsoft Edge/NativeMessagingHosts" \
  "$HOME/Library/Application Support/com.operasoftware.OperaGX/NativeMessagingHosts" \
  "$HOME/Library/Application Support/Chromium/NativeMessagingHosts"; do
  mkdir -p "$DIR"
  printf '%s\n' "$CHROMIUM_JSON" > "$DIR/org.avatarana.host.json"
done

FF_DIR="$HOME/Library/Application Support/Mozilla/NativeMessagingHosts"
mkdir -p "$FF_DIR"
printf '%s\n' "$FIREFOX_JSON" > "$FF_DIR/org.avatarana.host.firefox.json"

echo "Registered Avatarana Native Messaging Host for Chrome, Brave, Edge, Opera GX, Chromium, and Firefox."
