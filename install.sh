#!/usr/bin/env bash
# Baut das Applet und installiert es für den aktuellen Benutzer.
set -euo pipefail
cd "$(dirname "$0")"

APPID=io.github.siN161.CosmicAppletRazerBattery
BIN="$HOME/.local/bin/cosmic-applet-razer-battery"
APPS="$HOME/.local/share/applications"
ICONS="$HOME/.local/share/icons/hicolor/scalable/apps"

cargo build --release
install -Dm0755 target/release/cosmic-applet-razer-battery "$BIN"
mkdir -p "$APPS"
sed "s|@BIN@|$BIN|" "res/$APPID.desktop" > "$APPS/$APPID.desktop"
sed "s|@BIN@|$BIN|" "res/io.github.siN161.RazerSettings.desktop" \
    > "$APPS/io.github.siN161.RazerSettings.desktop"
install -Dm0644 res/icon-battery-symbolic.svg "$ICONS/$APPID-symbolic.svg"

echo "Installiert / Installed: $BIN"
echo "Panel-Eintrag / Panel entry: siehe README.de.md / see README.md"
