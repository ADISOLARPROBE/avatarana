#!/usr/bin/env bash
set -euo pipefail

for DIR in \
  "$HOME/Library/Application Support/Google/Chrome/NativeMessagingHosts" \
  "$HOME/Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts" \
  "$HOME/Library/Application Support/Microsoft Edge/NativeMessagingHosts" \
  "$HOME/Library/Application Support/com.operasoftware.OperaGX/NativeMessagingHosts" \
  "$HOME/Library/Application Support/Chromium/NativeMessagingHosts"; do
  rm -f "$DIR/org.avatarana.host.json"
done

rm -f "$HOME/Library/Application Support/Mozilla/NativeMessagingHosts/org.avatarana.host.firefox.json"
rm -f "$HOME/Library/LaunchAgents/org.avatarana.desktop.plist"

echo "Removed Avatarana Native Messaging Host registrations and LaunchAgent."
