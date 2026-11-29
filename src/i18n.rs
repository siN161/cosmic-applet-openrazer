//! Zweisprachigkeit (Deutsch/Englisch): Sprache bestimmen, Wahl speichern, Texte.
//!
//! Standard ist die Systemsprache; im Fenster lässt sich Deutsch oder Englisch fest
//! wählen. Die Wahl liegt in `$XDG_CONFIG_HOME/razer-battery-applet/language`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::device::{ApplyError, RejectReason};

/// Verzeichnis unter `$XDG_CONFIG_HOME` bzw. `~/.config`.
const CONFIG_DIR: &str = "razer-battery-applet";
const CONFIG_FILE: &str = "language";

/// Sprache der Oberfläche.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    De,
    #[default]
    En,
}

/// Gespeicherte Wahl; `Auto` folgt der Systemsprache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LangSetting {
    #[default]
    Auto,
    De,
    En,
}

impl LangSetting {
    /// Reihenfolge der Einträge in der Auswahl im Fenster.
    pub const ALL: [LangSetting; 3] = [LangSetting::Auto, LangSetting::De, LangSetting::En];

    fn as_str(self) -> &'static str {
        match self {
            LangSetting::Auto => "auto",
            LangSetting::De => "de",
            LangSetting::En => "en",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == s)
    }
}

/// Systemsprache aus Umgebungsvariablen (`vars` liefert den Wert einer Variable).
/// Geprüft in der Reihenfolge `LANGUAGE` (Liste mit `:`, erster Eintrag), `LC_ALL`,
/// `LC_MESSAGES`, `LANG`; leere Werte werden übersprungen. Sprachcode `de` → Deutsch,
/// alles andere (auch `C`/`POSIX`) → Englisch.
pub fn system_lang_from(vars: impl Fn(&str) -> Option<String>) -> Lang {
    let locale = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|name| {
            let value = vars(name)?;
            let first = value.split(':').find(|v| !v.is_empty())?;
            Some(first.to_string())
        });
    match locale {
        Some(l) if language_code(&l) == "de" => Lang::De,
        _ => Lang::En,
    }
}

/// `de_DE.UTF-8` → `de`, `de_AT@euro` → `de`.
fn language_code(locale: &str) -> &str {
    locale
        .split(['_', '.', '@', '-'])
        .next()
        .unwrap_or_default()
}

/// Systemsprache aus der echten Umgebung.
pub fn system_lang() -> Lang {
    system_lang_from(|name| std::env::var(name).ok())
}

/// Pfad der gespeicherten Wahl aus `XDG_CONFIG_HOME` bzw. `HOME`.
/// Leeres oder relatives `XDG_CONFIG_HOME` wird (wie in der XDG-Spezifikation) ignoriert;
/// ohne absolutes `XDG_CONFIG_HOME` und ohne `HOME` gibt es keinen Pfad (kein relativer Ersatz).
fn setting_path_from(vars: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let base = vars("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            vars("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        })?;
    Some(base.join(CONFIG_DIR).join(CONFIG_FILE))
}

/// Pfad der gespeicherten Wahl für diesen Benutzer; `None` ohne Konfigurationsverzeichnis.
pub fn setting_path() -> Option<PathBuf> {
    setting_path_from(|name| std::env::var(name).ok())
}

/// Gespeicherte Wahl lesen; fehlender Pfad, fehlende Datei oder ungültiger Inhalt → `Auto`.
pub fn load_setting(path: Option<&Path>) -> LangSetting {
    path.and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| LangSetting::parse(s.trim()))
        .unwrap_or_default()
}

/// Wahl speichern (legt das Verzeichnis an).
/// Schreibt erst eine temporäre Datei und benennt sie dann um, damit das Applet nie
/// eine halb geschriebene Datei liest.
pub fn save_setting(path: Option<&Path>, setting: LangSetting) -> io::Result<()> {
    let path =
        path.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no config directory"))?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, format!("{}\n", setting.as_str()))?;
    fs::rename(&tmp, path)
}

pub fn resolve(setting: LangSetting) -> Lang {
    match setting {
        LangSetting::Auto => system_lang(),
        LangSetting::De => Lang::De,
        LangSetting::En => Lang::En,
    }
}

/// Gespeicherte Wahl lesen und auflösen; liest die Datei bei jedem Aufruf neu.
pub fn current() -> Lang {
    resolve(load_setting(setting_path().as_deref()))
}

/// Alle Texte der Oberfläche in einer Sprache.
pub struct Texts {
    pub lang: Lang,
    pub mouse_fallback: &'static str,
    pub unreachable: &'static str,
    pub charging: &'static str,
    pub discharging: &'static str,
    pub open_settings: &'static str,
    pub section_stages: &'static str,
    pub remove: &'static str,
    pub add_stage: &'static str,
    pub dpi: &'static str,
    pub section_performance: &'static str,
    pub poll_rate: &'static str,
    pub expert_unlock: &'static str,
    pub expert_leave: &'static str,
    pub hyperpolling_hint: &'static str,
    pub sleep_timer: &'static str,
    pub low_battery: &'static str,
    pub dialog_title: &'static str,
    pub dialog_body: &'static str,
    pub dialog_confirm: &'static str,
    pub dialog_cancel: &'static str,
    pub loading: &'static str,
    pub retry: &'static str,
    pub no_permission: &'static str,
    pub err_unreachable: &'static str,
    pub err_not_taken: &'static str,
    pub reason_stages_unreadable: &'static str,
    pub reason_stage_op: &'static str,
    pub section_language: &'static str,
    pub lang_auto: &'static str,
    pub lang_de: &'static str,
    pub lang_en: &'static str,
    pub app_name: &'static str,
}

impl Texts {
    /// Popup-Zeile: `35 %  · entlädt`.
    pub fn status_line(&self, percent: u8, state: &str) -> String {
        format!("{percent} %  · {state}")
    }

    /// Anhang der DPI-Zeile: ` · Stufe 2/3  (700 · 900 · 1600)`.
    pub fn dpi_line_stage(&self, active: u8, count: usize, all: &str) -> String {
        match self.lang {
            Lang::De => format!(" · Stufe {active}/{count}  ({all})"),
            Lang::En => format!(" · stage {active}/{count}  ({all})"),
        }
    }

    pub fn updated(&self, time: &str) -> String {
        match self.lang {
            Lang::De => format!("aktualisiert {time}"),
            Lang::En => format!("updated {time}"),
        }
    }

    /// Fenster-Kopf.
    pub fn battery(&self, percent: u8) -> String {
        match self.lang {
            Lang::De => format!("Akku {percent} %"),
            Lang::En => format!("Battery {percent} %"),
        }
    }

    /// Stufe `n` (1-basiert).
    pub fn stage(&self, n: usize) -> String {
        match self.lang {
            Lang::De => format!("Stufe {n}"),
            Lang::En => format!("Stage {n}"),
        }
    }

    pub fn current_rate(&self, rate: u16) -> String {
        match self.lang {
            Lang::De => format!("aktuell {rate} Hz"),
            Lang::En => format!("currently {rate} Hz"),
        }
    }

    pub fn minutes(&self, minutes: u16) -> String {
        format!("{minutes} min")
    }

    pub fn percent(&self, percent: u8) -> String {
        format!("{percent} %")
    }

    pub fn err_poll(&self, requested: u16, actual: u16) -> String {
        match self.lang {
            Lang::De => format!(
                "Die Maus hat {requested} Hz nicht übernommen – sie läuft jetzt mit {actual} Hz."
            ),
            Lang::En => {
                format!(
                    "The mouse did not accept {requested} Hz – it is now running at {actual} Hz."
                )
            }
        }
    }

    pub fn err_rejected(&self, reason: &str) -> String {
        match self.lang {
            Lang::De => format!("Änderung abgelehnt: {reason}"),
            Lang::En => format!("Change rejected: {reason}"),
        }
    }

    pub fn err_internal(&self, error: &str) -> String {
        match self.lang {
            Lang::De => format!("Interner Fehler: {error}"),
            Lang::En => format!("Internal error: {error}"),
        }
    }

    /// Meldung zu einem Fehler beim Übernehmen einer Änderung.
    pub fn apply_error(&self, error: &ApplyError) -> String {
        match error {
            ApplyError::Unreachable => self.err_unreachable.to_string(),
            ApplyError::NotTaken => self.err_not_taken.to_string(),
            ApplyError::PollRateNotTaken { requested, actual } => {
                self.err_poll(*requested, *actual)
            }
            ApplyError::Rejected(reason) => self.err_rejected(match reason {
                // Systemtext bzw. technischer Grund unverändert.
                RejectReason::Io(e) => e,
                RejectReason::StagesUnreadable => self.reason_stages_unreadable,
                RejectReason::StageOpImpossible => self.reason_stage_op,
            }),
            ApplyError::Internal(e) => self.err_internal(e),
        }
    }

    /// Text der Akku-Benachrichtigung: `Akku bei 19 % – bitte bald laden`.
    pub fn notify_body(&self, percent: u8) -> String {
        match self.lang {
            Lang::De => format!("Akku bei {percent} % – bitte bald laden"),
            Lang::En => format!("Battery is {percent}% – please charge soon"),
        }
    }

    pub fn save_failed(&self, error: &str) -> String {
        match self.lang {
            Lang::De => format!("Sprache konnte nicht gespeichert werden: {error}"),
            Lang::En => format!("Could not save language: {error}"),
        }
    }
}

static DE: Texts = Texts {
    lang: Lang::De,
    mouse_fallback: "Razer-Maus",
    unreachable: "Maus nicht erreichbar",
    charging: "lädt",
    discharging: "entlädt",
    open_settings: "Einstellungen",
    section_stages: "DPI-Stufen",
    remove: "Entfernen",
    add_stage: "+ Stufe hinzufügen",
    dpi: "DPI",
    section_performance: "Leistung",
    poll_rate: "Abfragerate",
    expert_unlock: "Experten-Modus freischalten",
    expert_leave: "Experten-Modus beenden",
    hyperpolling_hint: "HyperPolling erkannt – Werte über 1000 Hz im Experten-Modus einstellbar.",
    sleep_timer: "Schlaf-Timer",
    low_battery: "Akku-Warnung ab",
    dialog_title: "Experten-Modus freischalten?",
    dialog_body: "Im Experten-Modus stehen alle Abfrageraten zur Wahl, die der Treiber kennt – auch über 1000 Hz (HyperPolling). Nur nutzen, wenn deine Maus diese Raten unterstützt.

• Kann die Maus eine Rate nicht, läuft sie danach mit einer anderen (meist 500 Hz) – das Fenster zeigt das an.
• Hohe Raten (2000–8000 Hz) leeren den Akku kabellos deutlich schneller und erhöhen die CPU-Last.",
    dialog_confirm: "Freischalten",
    dialog_cancel: "Abbrechen",
    loading: "Lese Maus …",
    retry: "Erneut versuchen",
    no_permission: "Keine Berechtigung – der Benutzer muss in der Gruppe „plugdev“ sein.",
    err_unreachable: "Maus nicht erreichbar – Änderung nicht übernommen",
    err_not_taken: "Die Maus hat die Änderung nicht übernommen.",
    reason_stages_unreadable: "DPI-Stufen nicht lesbar",
    reason_stage_op: "Stufen-Änderung nicht möglich",
    section_language: "Sprache",
    lang_auto: "Automatisch (System)",
    lang_de: "Deutsch",
    lang_en: "English",
    app_name: "Maus-Akku",
};

static EN: Texts = Texts {
    lang: Lang::En,
    mouse_fallback: "Razer mouse",
    unreachable: "Mouse not reachable",
    charging: "charging",
    discharging: "discharging",
    open_settings: "Settings",
    section_stages: "DPI stages",
    remove: "Remove",
    add_stage: "+ Add stage",
    dpi: "DPI",
    section_performance: "Performance",
    poll_rate: "Polling rate",
    expert_unlock: "Unlock expert mode",
    expert_leave: "Leave expert mode",
    hyperpolling_hint: "HyperPolling detected – rates above 1000 Hz can be set in expert mode.",
    sleep_timer: "Sleep timer",
    low_battery: "Low battery warning at",
    dialog_title: "Unlock expert mode?",
    dialog_body: "Expert mode offers every polling rate the driver knows – including rates above 1000 Hz (HyperPolling). Only use it if your mouse supports these rates.

• If the mouse cannot do a rate, it will run at a different one afterwards (usually 500 Hz) – the window shows this.
• High rates (2000–8000 Hz) drain the battery much faster when wireless and increase CPU load.",
    dialog_confirm: "Unlock",
    dialog_cancel: "Cancel",
    loading: "Reading mouse …",
    retry: "Try again",
    no_permission: "Permission denied – the user must be in the “plugdev” group.",
    err_unreachable: "Mouse not reachable – change not applied",
    err_not_taken: "The mouse did not accept the change.",
    reason_stages_unreadable: "DPI stages not readable",
    reason_stage_op: "Stage change not possible",
    section_language: "Language",
    lang_auto: "Automatic (system)",
    lang_de: "Deutsch",
    lang_en: "English",
    app_name: "Mouse Battery",
};

pub fn texts(lang: Lang) -> &'static Texts {
    match lang {
        Lang::De => &DE,
        Lang::En => &EN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Umgebung aus festen Paaren; fehlende Variablen sind `None`.
    fn env<'a>(pairs: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn system_lang_from_lang_variable() {
        assert_eq!(system_lang_from(env(&[("LANG", "de_DE.UTF-8")])), Lang::De);
        assert_eq!(system_lang_from(env(&[("LANG", "de_AT@euro")])), Lang::De);
        assert_eq!(system_lang_from(env(&[("LANG", "de")])), Lang::De);
        assert_eq!(system_lang_from(env(&[("LANG", "en_US.UTF-8")])), Lang::En);
        assert_eq!(system_lang_from(env(&[("LANG", "en_US")])), Lang::En);
        assert_eq!(system_lang_from(env(&[("LANG", "fr_FR.UTF-8")])), Lang::En);
    }

    #[test]
    fn system_lang_c_posix_and_missing_are_english() {
        assert_eq!(system_lang_from(env(&[("LANG", "C")])), Lang::En);
        assert_eq!(system_lang_from(env(&[("LC_ALL", "POSIX")])), Lang::En);
        assert_eq!(system_lang_from(env(&[("LANG", "C.UTF-8")])), Lang::En);
        assert_eq!(system_lang_from(env(&[])), Lang::En);
        assert_eq!(system_lang_from(env(&[("LANG", "")])), Lang::En);
    }

    #[test]
    fn system_lang_order_language_first() {
        assert_eq!(
            system_lang_from(env(&[("LANGUAGE", "de:en"), ("LANG", "en_US.UTF-8")])),
            Lang::De
        );
        assert_eq!(
            system_lang_from(env(&[("LANGUAGE", "en_GB:de"), ("LANG", "de_DE.UTF-8")])),
            Lang::En
        );
        assert_eq!(
            system_lang_from(env(&[("LC_ALL", "en_US.UTF-8"), ("LANG", "de_DE.UTF-8")])),
            Lang::En
        );
        assert_eq!(
            system_lang_from(env(&[
                ("LC_MESSAGES", "de_DE.UTF-8"),
                ("LANG", "en_US.UTF-8")
            ])),
            Lang::De
        );
    }

    #[test]
    fn system_lang_skips_empty_values() {
        assert_eq!(
            system_lang_from(env(&[
                ("LANGUAGE", ""),
                ("LC_ALL", ""),
                ("LC_MESSAGES", ""),
                ("LANG", "de_DE.UTF-8"),
            ])),
            Lang::De
        );
        // Leerer erster Listeneintrag zählt nicht.
        assert_eq!(
            system_lang_from(env(&[("LANGUAGE", ":de"), ("LANG", "en_US.UTF-8")])),
            Lang::De
        );
    }

    #[test]
    fn setting_path_follows_xdg_then_home() {
        let file = Path::new("razer-battery-applet/language");
        assert_eq!(
            setting_path_from(env(&[("XDG_CONFIG_HOME", "/x/cfg"), ("HOME", "/home/u")])),
            Some(Path::new("/x/cfg").join(file))
        );
        assert_eq!(
            setting_path_from(env(&[("HOME", "/home/u")])),
            Some(Path::new("/home/u/.config").join(file))
        );
        // Leer oder relativ: nach XDG-Spezifikation ignorieren.
        assert_eq!(
            setting_path_from(env(&[("XDG_CONFIG_HOME", ""), ("HOME", "/home/u")])),
            Some(Path::new("/home/u/.config").join(file))
        );
        assert_eq!(
            setting_path_from(env(&[("XDG_CONFIG_HOME", "rel"), ("HOME", "/home/u")])),
            Some(Path::new("/home/u/.config").join(file))
        );
    }

    #[test]
    fn setting_path_without_config_dir_is_none() {
        assert_eq!(setting_path_from(env(&[])), None);
        assert_eq!(setting_path_from(env(&[("HOME", "")])), None);
        assert_eq!(setting_path_from(env(&[("XDG_CONFIG_HOME", "rel")])), None);
        assert_eq!(load_setting(None), LangSetting::Auto);
        let err = save_setting(None, LangSetting::De).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert_eq!(err.to_string(), "no config directory");
    }

    #[test]
    fn load_setting_missing_or_invalid_is_auto() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("language");
        assert_eq!(load_setting(Some(&path)), LangSetting::Auto);
        for bad in ["", "fr", "DE ", "deutsch", "auto de"] {
            fs::write(&path, bad).unwrap();
            assert_eq!(load_setting(Some(&path)), LangSetting::Auto, "{bad:?}");
        }
        fs::write(&path, " de\n").unwrap();
        assert_eq!(load_setting(Some(&path)), LangSetting::De);
        fs::write(&path, "en").unwrap();
        assert_eq!(load_setting(Some(&path)), LangSetting::En);
    }

    #[test]
    fn save_and_load_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        // Verzeichnis existiert noch nicht.
        let path = tmp.path().join("cfg/razer-battery-applet/language");
        for s in LangSetting::ALL {
            save_setting(Some(&path), s).unwrap();
            assert_eq!(load_setting(Some(&path)), s);
        }
        save_setting(Some(&path), LangSetting::De).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().trim(), "de");
    }

    #[test]
    fn save_reports_error() {
        let tmp = tempfile::tempdir().unwrap();
        // Eine Datei, wo das Verzeichnis hin müsste.
        fs::write(tmp.path().join("blocked"), "").unwrap();
        let path = tmp.path().join("blocked/language");
        assert!(save_setting(Some(&path), LangSetting::En).is_err());
    }

    #[test]
    fn resolve_setting() {
        assert_eq!(resolve(LangSetting::De), Lang::De);
        assert_eq!(resolve(LangSetting::En), Lang::En);
    }

    #[test]
    fn texts_per_language() {
        assert_eq!(texts(Lang::De).lang, Lang::De);
        assert_eq!(texts(Lang::En).lang, Lang::En);
        assert_eq!(texts(Lang::De).charging, "lädt");
        assert_eq!(texts(Lang::En).charging, "charging");
    }

    #[test]
    fn texts_with_values() {
        let (de, en) = (texts(Lang::De), texts(Lang::En));
        assert_eq!(de.status_line(35, de.discharging), "35 %  · entlädt");
        assert_eq!(en.status_line(35, en.charging), "35 %  · charging");
        assert_eq!(
            de.dpi_line_stage(2, 3, "700 · 900"),
            " · Stufe 2/3  (700 · 900)"
        );
        assert_eq!(
            en.dpi_line_stage(2, 3, "700 · 900"),
            " · stage 2/3  (700 · 900)"
        );
        assert_eq!(de.updated("17:34"), "aktualisiert 17:34");
        assert_eq!(en.updated("17:34"), "updated 17:34");
        assert_eq!(de.battery(35), "Akku 35 %");
        assert_eq!(en.battery(35), "Battery 35 %");
        assert_eq!(de.stage(1), "Stufe 1");
        assert_eq!(en.stage(1), "Stage 1");
        assert_eq!(de.current_rate(250), "aktuell 250 Hz");
        assert_eq!(en.current_rate(250), "currently 250 Hz");
        assert_eq!(de.minutes(10), "10 min");
        assert_eq!(en.minutes(10), "10 min");
        assert_eq!(de.percent(20), "20 %");
        assert_eq!(en.percent(20), "20 %");
        assert_eq!(
            de.err_poll(3000, 500),
            "Die Maus hat 3000 Hz nicht übernommen – sie läuft jetzt mit 500 Hz."
        );
        assert_eq!(
            en.err_poll(3000, 500),
            "The mouse did not accept 3000 Hz – it is now running at 500 Hz."
        );
        assert_eq!(
            de.err_rejected(de.reason_stage_op),
            "Änderung abgelehnt: Stufen-Änderung nicht möglich"
        );
        assert_eq!(
            en.err_rejected(en.reason_stages_unreadable),
            "Change rejected: DPI stages not readable"
        );
        assert_eq!(de.err_internal("x"), "Interner Fehler: x");
        assert_eq!(en.err_internal("x"), "Internal error: x");
        assert_eq!(
            de.save_failed("Permission denied (os error 13)"),
            "Sprache konnte nicht gespeichert werden: Permission denied (os error 13)"
        );
        assert_eq!(
            en.save_failed("Permission denied (os error 13)"),
            "Could not save language: Permission denied (os error 13)"
        );
    }

    #[test]
    fn notify_texts() {
        let (de, en) = (texts(Lang::De), texts(Lang::En));
        assert_eq!(de.app_name, "Maus-Akku");
        assert_eq!(en.app_name, "Mouse Battery");
        assert_eq!(de.notify_body(19), "Akku bei 19 % – bitte bald laden");
        assert_eq!(en.notify_body(19), "Battery is 19% – please charge soon");
    }

    #[test]
    fn apply_error_texts() {
        use crate::device::{ApplyError, RejectReason};
        let (de, en) = (texts(Lang::De), texts(Lang::En));
        assert_eq!(
            de.apply_error(&ApplyError::Unreachable),
            "Maus nicht erreichbar – Änderung nicht übernommen"
        );
        assert_eq!(
            en.apply_error(&ApplyError::Unreachable),
            "Mouse not reachable – change not applied"
        );
        assert_eq!(
            de.apply_error(&ApplyError::NotTaken),
            "Die Maus hat die Änderung nicht übernommen."
        );
        assert_eq!(
            en.apply_error(&ApplyError::NotTaken),
            "The mouse did not accept the change."
        );
        let poll = ApplyError::PollRateNotTaken {
            requested: 4000,
            actual: 500,
        };
        assert_eq!(
            en.apply_error(&poll),
            "The mouse did not accept 4000 Hz – it is now running at 500 Hz."
        );
        let io = ApplyError::Rejected(RejectReason::Io("Permission denied (os error 13)".into()));
        assert_eq!(
            de.apply_error(&io),
            "Änderung abgelehnt: Permission denied (os error 13)"
        );
        assert_eq!(
            en.apply_error(&io),
            "Change rejected: Permission denied (os error 13)"
        );
        assert_eq!(
            de.apply_error(&ApplyError::Rejected(RejectReason::StagesUnreadable)),
            "Änderung abgelehnt: DPI-Stufen nicht lesbar"
        );
        assert_eq!(
            en.apply_error(&ApplyError::Rejected(RejectReason::StageOpImpossible)),
            "Change rejected: Stage change not possible"
        );
        assert_eq!(
            de.apply_error(&ApplyError::Internal("panic".into())),
            "Interner Fehler: panic"
        );
    }

    /// Alle Texte einer Sprache mit Schlüssel; Methoden mit Beispielwerten.
    /// Das Zerlegen schlägt beim Kompilieren fehl, wenn ein neues Feld fehlt.
    fn entries(t: &'static Texts) -> Vec<(&'static str, String)> {
        let Texts {
            lang: _,
            mouse_fallback,
            unreachable,
            charging,
            discharging,
            open_settings,
            section_stages,
            remove,
            add_stage,
            dpi,
            section_performance,
            poll_rate,
            expert_unlock,
            expert_leave,
            hyperpolling_hint,
            sleep_timer,
            low_battery,
            dialog_title,
            dialog_body,
            dialog_confirm,
            dialog_cancel,
            loading,
            retry,
            no_permission,
            err_unreachable,
            err_not_taken,
            reason_stages_unreadable,
            reason_stage_op,
            section_language,
            lang_auto,
            lang_de,
            lang_en,
            app_name,
        } = t;
        let fields = [
            ("mouse_fallback", mouse_fallback),
            ("unreachable", unreachable),
            ("charging", charging),
            ("discharging", discharging),
            ("open_settings", open_settings),
            ("section_stages", section_stages),
            ("remove", remove),
            ("add_stage", add_stage),
            ("dpi", dpi),
            ("section_performance", section_performance),
            ("poll_rate", poll_rate),
            ("expert_unlock", expert_unlock),
            ("expert_leave", expert_leave),
            ("hyperpolling_hint", hyperpolling_hint),
            ("sleep_timer", sleep_timer),
            ("low_battery", low_battery),
            ("dialog_title", dialog_title),
            ("dialog_body", dialog_body),
            ("dialog_confirm", dialog_confirm),
            ("dialog_cancel", dialog_cancel),
            ("loading", loading),
            ("retry", retry),
            ("no_permission", no_permission),
            ("err_unreachable", err_unreachable),
            ("err_not_taken", err_not_taken),
            ("reason_stages_unreadable", reason_stages_unreadable),
            ("reason_stage_op", reason_stage_op),
            ("section_language", section_language),
            ("lang_auto", lang_auto),
            ("lang_de", lang_de),
            ("lang_en", lang_en),
            ("app_name", app_name),
        ];
        let mut out: Vec<(&'static str, String)> =
            fields.iter().map(|(k, v)| (*k, v.to_string())).collect();
        out.extend([
            ("status_line", t.status_line(35, t.charging)),
            ("dpi_line_stage", t.dpi_line_stage(2, 3, "700")),
            ("updated", t.updated("17:34")),
            ("battery", t.battery(35)),
            ("stage", t.stage(1)),
            ("current_rate", t.current_rate(250)),
            ("minutes", t.minutes(10)),
            ("percent", t.percent(20)),
            ("err_poll", t.err_poll(3000, 500)),
            ("err_rejected", t.err_rejected("x")),
            ("err_internal", t.err_internal("x")),
            ("save_failed", t.save_failed("x")),
            ("notify_body", t.notify_body(19)),
        ]);
        out
    }

    #[test]
    fn all_texts_present_and_translated() {
        // Bewusst in beiden Sprachen gleich.
        const SAME: [&str; 5] = ["dpi", "minutes", "percent", "lang_de", "lang_en"];
        let de = entries(texts(Lang::De));
        let en = entries(texts(Lang::En));
        assert_eq!(de.len(), en.len());
        for ((key, d), (_, e)) in de.iter().zip(&en) {
            assert!(!d.trim().is_empty(), "DE {key} leer");
            assert!(!e.trim().is_empty(), "EN {key} leer");
            if SAME.contains(key) {
                assert_eq!(d, e, "{key} soll gleich sein");
            } else {
                assert_ne!(d, e, "{key} nicht übersetzt");
            }
        }
    }
}
