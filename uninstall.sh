#!/usr/bin/env bash
# Entfernt die installierten Dateien. Die Panel-Konfiguration bleibt unverändert.
set -euo pipefail

APPID=io.github.siN161.CosmicAppletRazerBattery
rm -f "$HOME/.local/bin/cosmic-applet-razer-battery" \
      "$HOME/.local/share/applications/$APPID.desktop" \
      "$HOME/.local/share/applications/io.github.siN161.RazerSettings.desktop" \
      "$HOME/.local/share/icons/hicolor/scalable/apps/$APPID-symbolic.svg"
echo "Entfernt. Den Eintrag $APPID ggf. noch aus dem Panel nehmen."
