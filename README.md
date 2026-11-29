**English** | [Deutsch](README.de.md)

# Mouse battery applet for COSMIC

Shows the battery level and DPI of a Razer mouse (OpenRazer driver) in the COSMIC
panel and comes with a simple settings window for DPI stages, polling rate,
sleep timer and low battery warning.

> **Unofficial:** This project is not affiliated with Razer Inc. and is neither
> supported nor reviewed by Razer. “Razer” is a trademark of Razer Inc.
> The mouse is accessed exclusively through the free
> [OpenRazer](https://openrazer.github.io/) kernel driver.

Requirements: Rust/cargo, the OpenRazer kernel driver (`razermouse`) loaded, the user in the `plugdev` group.

## Install

```bash
./install.sh
```

Add it to the panel once — in
`~/.config/cosmic/com.system76.CosmicPanel.Panel/v1/plugins_center`
add the line `"io.github.siN161.CosmicAppletRazerBattery",` after the weather
applet (or via Settings → Desktop → Panel → Add applets).

## Settings

From “Settings” in the applet popup or from the launcher entry “Razer Settings”
(`cosmic-applet-razer-battery --settings`): DPI stages, polling rate
(125/500/1000 Hz), sleep timer and low battery warning. Changes take effect
immediately.

Tested with the Razer DeathAdder V3 HyperSpeed. Other OpenRazer mice should work
(only what the driver offers is shown), but are untested.
Polling rates above 1000 Hz (HyperPolling) can be selected in expert mode from all
rates known to the driver (125–8000 Hz), after a notice dialog.

## Low-battery notifications

When the battery drops below the mouse's low-battery warning (the same threshold at
which the number in the panel turns red, set in the settings window), the applet shows
a desktop notification – and then again only each time the level drops by another
percent. Charging resets it. The applet checks every minute.

The `openrazer-daemon` has its own battery notifier that repeats every 10 minutes. To
avoid duplicate notifications, disable it in `~/.config/openrazer/razer.conf`
(`battery_notifier = False`) and restart it with
`systemctl --user restart openrazer-daemon`.

## Language

The applet and the window are available in English and German. By default they
follow the system: the first of `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG` that is
set decides (German if it is German, otherwise English). In the window, under
“Language”, you can choose Automatic (system), Deutsch or English instead. The choice
is stored in `$XDG_CONFIG_HOME/razer-battery-applet/language` (usually `~/.config/…`)
and also applies to the panel applet (at the latest the next time its popup is opened).

## Diagnostics

```bash
cosmic-applet-razer-battery --check
```

## Uninstall

```bash
./uninstall.sh
```

## License

MIT – see [LICENSE](LICENSE).
