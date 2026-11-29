[English](README.md) | **Deutsch**

# Maus-Akku-Applet für COSMIC

Zeigt Akkustand und DPI einer Razer-Maus (OpenRazer-Treiber) im COSMIC-Panel an
und bringt ein schlichtes Einstellungsfenster für DPI-Stufen, Abfragerate,
Schlaf-Timer und Akku-Warnschwelle mit.

> **Inoffiziell:** Dieses Projekt steht in keiner Verbindung zu Razer Inc. und wird
> von Razer weder unterstützt noch geprüft. „Razer“ ist eine Marke der Razer Inc.
> Die Maus wird ausschließlich über den freien
> [OpenRazer](https://openrazer.github.io/)-Kerneltreiber angesprochen.

Voraussetzung: Rust/cargo, OpenRazer-Kerneltreiber (`razermouse`) geladen, Benutzer in der Gruppe `plugdev`.

## Installieren

```bash
./install.sh
```

Einmalig ins Panel eintragen — in
`~/.config/cosmic/com.system76.CosmicPanel.Panel/v1/plugins_center`
hinter dem Wetter-Applet die Zeile `"io.github.siN161.CosmicAppletRazerBattery",`
ergänzen (oder über Einstellungen → Desktop → Panel → Applets hinzufügen).

## Einstellungen

Im Popup des Applets „Einstellungen“ oder im Starter „Razer Settings“
(`cosmic-applet-razer-battery --settings`): DPI-Stufen, Abfragerate
(125/500/1000 Hz), Schlaf-Timer und Akku-Warnschwelle. Änderungen wirken sofort.

Getestet mit der Razer DeathAdder V3 HyperSpeed. Andere OpenRazer-Mäuse sollten
funktionieren (es wird nur angezeigt, was der Treiber anbietet), sind aber ungetestet.
Abfrageraten über 1000 Hz (HyperPolling) lassen sich im Experten-Modus aus allen
vom Treiber bekannten Raten (125–8000 Hz) auswählen (nach einem Hinweis-Dialog).

## Akku-Benachrichtigung

Fällt der Akku unter die Akku-Warnschwelle der Maus (dieselbe Schwelle, ab der die
Zahl im Panel rot wird, einstellbar im Fenster), zeigt das Applet eine
Desktop-Benachrichtigung – danach nur noch, wenn der Stand um ein weiteres Prozent
sinkt. Laden setzt das zurück. Geprüft wird jede Minute.

Der `openrazer-daemon` hat eine eigene Akku-Meldung, die sich alle 10 Minuten
wiederholt. Um doppelte Meldungen zu vermeiden, in `~/.config/openrazer/razer.conf`
`battery_notifier = False` setzen und ihn mit
`systemctl --user restart openrazer-daemon` neu starten.

## Sprache

Applet und Fenster gibt es auf Deutsch und Englisch. Standardmäßig folgen sie der
Systemsprache: Entscheidend ist die erste gesetzte Variable von `LANGUAGE`, `LC_ALL`,
`LC_MESSAGES`, `LANG` (Deutsch, wenn sie deutsch ist, sonst Englisch). Im Fenster
lässt sich unter „Sprache“ stattdessen Automatisch (System), Deutsch oder English
wählen. Die Wahl liegt in `$XDG_CONFIG_HOME/razer-battery-applet/language` (meist
`~/.config/…`) und gilt auch für das Panel-Applet (spätestens beim nächsten Öffnen
des Popups).

## Diagnose

```bash
cosmic-applet-razer-battery --check
```

## Entfernen

```bash
./uninstall.sh
```

## Lizenz

MIT – siehe [LICENSE](LICENSE).
