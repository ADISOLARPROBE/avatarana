#!/usr/bin/env bash
set -uo pipefail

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

chmod +x "$HOST_BIN" 2>/dev/null || true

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

REGISTERED=0
SKIPPED=0

register_target() {
  local LABEL="$1"
  local DIR="$2"
  local FILE="$3"
  local CONTENT="$4"

  if mkdir -p "$DIR" 2>/dev/null && printf '%s\n' "$CONTENT" > "$DIR/$FILE" 2>/dev/null; then
    echo "  [OK] $LABEL -> $DIR/$FILE"
    REGISTERED=$((REGISTERED + 1))
  else
    echo "  [SKIPPED] $LABEL (no permission or not accessible: $DIR)"
    SKIPPED=$((SKIPPED + 1))
  fi
}

echo "Registering Avatarana Native Messaging Host..."
register_target "Google Chrome" "$HOME/Library/Application Support/Google/Chrome/NativeMessagingHosts" "org.avatarana.host.json" "$CHROMIUM_JSON"
register_target "Brave" "$HOME/Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts" "org.avatarana.host.json" "$CHROMIUM_JSON"
register_target "Microsoft Edge" "$HOME/Library/Application Support/Microsoft Edge/NativeMessagingHosts" "org.avatarana.host.json" "$CHROMIUM_JSON"
register_target "Opera GX" "$HOME/Library/Application Support/com.operasoftware.OperaGX/NativeMessagingHosts" "org.avatarana.host.json" "$CHROMIUM_JSON"
register_target "Chromium" "$HOME/Library/Application Support/Chromium/NativeMessagingHosts" "org.avatarana.host.json" "$CHROMIUM_JSON"
register_target "Mozilla Firefox" "$HOME/Library/Application Support/Mozilla/NativeMessagingHosts" "org.avatarana.host.firefox.json" "$FIREFOX_JSON"

echo "Done: registered $REGISTERED browser(s), skipped $SKIPPED."
if [[ "$SKIPPED" -gt 0 ]]; then
  echo ""
  echo "Tip: If macOS blocked a browser folder with 'Operation not permitted', grant Full Disk Access to Terminal:"
  echo "  System Settings -> Privacy & Security -> Full Disk Access -> enable Terminal, then restart Terminal and re-run this script."
fi
