//! Benachrichtigung bei sinkendem Akkustand unterhalb der Warnschwelle.
//!
//! Der zuletzt gemeldete Stand liegt in einer Datei, die sich alle Applet-Instanzen
//! (eine pro Monitor) teilen; Entscheiden und Schreiben passiert unter einer
//! exklusiven Dateisperre, damit nur eine Instanz meldet.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::battery::MouseInfo;
use crate::format;
use crate::i18n::Texts;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    /// Prozentwert, für den gemeldet werden soll.
    pub notify: Option<u8>,
    /// Neuer gemerkter Stand.
    pub new_last: Option<u8>,
}

/// Reine Entscheidung (siehe Design: Tabelle „Regel“).
pub fn decide(last: Option<u8>, mouse: Option<&MouseInfo>) -> Decision {
    let Some(m) = mouse else {
        return Decision {
            notify: None,
            new_last: last,
        };
    };
    if m.charging || !format::is_low(mouse) {
        return Decision {
            notify: None,
            new_last: None,
        };
    }
    match last {
        Some(l) if m.percent >= l => Decision {
            notify: None,
            new_last: Some(l),
        },
        _ => Decision {
            notify: Some(m.percent),
            new_last: Some(m.percent),
        },
    }
}

/// Pfad der gemeinsamen Zustandsdatei.
pub fn state_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(std::env::temp_dir);
    base.join("razer-battery-applet").join("notified")
}

/// Zustandsdatei lesen: leer, fehlend oder Müll → `None`.
fn parse_state(s: &str) -> Option<u8> {
    s.trim().parse().ok()
}

/// Liest den Stand, entscheidet und schreibt den neuen Stand; alles unter der Sperre.
fn decide_locked(path: &Path, mouse: Option<&MouseInfo>) -> io::Result<Decision> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.lock()?;
    let result = (|| {
        let mut content = String::new();
        // Nicht lesbarer Inhalt zählt wie Müll: kein gemerkter Stand.
        let last = file
            .read_to_string(&mut content)
            .ok()
            .and_then(|_| parse_state(&content));
        let decision = decide(last, mouse);
        if decision.new_last != last {
            file.set_len(0)?;
            file.rewind()?;
            if let Some(p) = decision.new_last {
                write!(file, "{p}")?;
            }
            file.flush()?;
        }
        Ok(decision)
    })();
    let _ = file.unlock();
    result
}

/// Entscheidet unter Dateisperre, schreibt den neuen Stand und sendet danach.
/// `send(app_name, titel, text)` ist injizierbar (Tests rufen nie `notify-send`).
/// Liefert `true`, wenn eine Meldung gesendet wurde (auch bei Fehlschlag des Sendens).
pub fn check_and_notify(
    state_path: &Path,
    mouse: Option<&MouseInfo>,
    t: &Texts,
    send: impl FnOnce(&str, &str, &str) -> io::Result<()>,
) -> bool {
    let decision = match decide_locked(state_path, mouse) {
        Ok(d) => d,
        Err(e) => {
            eprintln!(
                "Benachrichtigung: Zustandsdatei {}: {e}",
                state_path.display()
            );
            return false;
        }
    };
    let (Some(percent), Some(m)) = (decision.notify, mouse) else {
        return false;
    };
    let name = m.name.as_deref().unwrap_or(t.mouse_fallback);
    if let Err(e) = send(t.app_name, name, &t.notify_body(percent)) {
        eprintln!("Benachrichtigung: notify-send fehlgeschlagen: {e}");
    }
    true
}

/// Meldung über `notify-send`.
fn send_notify_send(app: &str, title: &str, body: &str) -> io::Result<()> {
    let status = Command::new("notify-send")
        .args(["-a", app])
        .args(["-i", "io.github.siN161.CosmicAppletRazerBattery-symbolic"])
        .args(["-u", "normal", "--", title, body])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("Status {status}")))
    }
}

/// Echter Aufruf für den Hintergrund-Task des Applets.
pub fn notify_if_low(mouse: Option<&MouseInfo>, t: &Texts) {
    check_and_notify(&state_path(), mouse, t, send_notify_send);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, texts};
    use std::cell::RefCell;
    use std::fs;

    fn mouse(percent: u8, charging: bool, threshold: Option<u8>) -> MouseInfo {
        MouseInfo {
            name: Some("Viper".into()),
            percent,
            charging,
            dpi: None,
            stages: None,
            low_threshold_percent: threshold,
        }
    }

    fn d(notify: Option<u8>, new_last: Option<u8>) -> Decision {
        Decision { notify, new_last }
    }

    #[test]
    fn unreachable_keeps_state() {
        assert_eq!(decide(Some(19), None), d(None, Some(19)));
        assert_eq!(decide(None, None), d(None, None));
    }

    #[test]
    fn charging_resets() {
        let m = mouse(10, true, Some(20));
        assert_eq!(decide(Some(15), Some(&m)), d(None, None));
    }

    #[test]
    fn not_low_resets() {
        let m = mouse(20, false, Some(20));
        assert_eq!(decide(Some(19), Some(&m)), d(None, None));
        let m = mouse(25, false, None);
        assert_eq!(decide(Some(19), Some(&m)), d(None, None));
    }

    #[test]
    fn low_first_time_notifies() {
        let m = mouse(19, false, Some(20));
        assert_eq!(decide(None, Some(&m)), d(Some(19), Some(19)));
        // Ohne Schwelle gilt LOW_PERCENT = 20.
        let m = mouse(19, false, None);
        assert_eq!(decide(None, Some(&m)), d(Some(19), Some(19)));
    }

    #[test]
    fn lower_than_last_notifies() {
        let m = mouse(18, false, Some(20));
        assert_eq!(decide(Some(19), Some(&m)), d(Some(18), Some(18)));
    }

    #[test]
    fn same_or_higher_is_silent() {
        let m = mouse(19, false, Some(20));
        assert_eq!(decide(Some(19), Some(&m)), d(None, Some(19)));
        let m = mouse(19, false, Some(20));
        assert_eq!(decide(Some(15), Some(&m)), d(None, Some(15)));
    }

    #[test]
    fn sequence() {
        let mut last = None;
        let mut sent = Vec::new();
        let steps = [
            (19, false),
            (19, false),
            (20, false),
            (18, true),
            (17, false),
        ];
        for (p, charging) in steps {
            let m = mouse(p, charging, Some(20));
            let r = decide(last, Some(&m));
            if let Some(n) = r.notify {
                sent.push(n);
            }
            last = r.new_last;
        }
        assert_eq!(sent, vec![19, 17]);
    }

    #[test]
    fn parse_state_values() {
        assert_eq!(parse_state(""), None);
        assert_eq!(parse_state("\n"), None);
        assert_eq!(parse_state("abc"), None);
        assert_eq!(parse_state("300"), None);
        assert_eq!(parse_state("-1"), None);
        assert_eq!(parse_state("19"), Some(19));
        assert_eq!(parse_state(" 19\n"), Some(19));
    }

    #[test]
    fn check_missing_file_notifies_and_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sub/notified");
        let m = mouse(19, false, Some(20));
        let calls = RefCell::new(Vec::new());
        let sent = check_and_notify(&path, Some(&m), texts(Lang::De), |a, t, b| {
            calls.borrow_mut().push((a.into(), t.into(), b.into()));
            Ok(())
        });
        assert!(sent);
        assert_eq!(
            calls.into_inner(),
            vec![(
                "Maus-Akku".to_string(),
                "Viper".to_string(),
                "Akku bei 19 % – bitte bald laden".to_string()
            )]
        );
        assert_eq!(fs::read_to_string(&path).unwrap().trim(), "19");
    }

    #[test]
    fn english_title_and_body() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notified");
        let m = mouse(19, false, Some(20));
        let calls = RefCell::new(Vec::new());
        check_and_notify(&path, Some(&m), texts(Lang::En), |a, t, b| {
            calls.borrow_mut().push((a.into(), t.into(), b.into()));
            Ok(())
        });
        assert_eq!(
            calls.into_inner(),
            vec![(
                "Mouse Battery".to_string(),
                "Viper".to_string(),
                "Battery is 19% – please charge soon".to_string()
            )]
        );
    }

    #[test]
    fn two_calls_same_level_notify_once() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notified");
        let m = mouse(19, false, Some(20));
        let count = RefCell::new(0);
        for _ in 0..2 {
            check_and_notify(&path, Some(&m), texts(Lang::En), |_, _, _| {
                *count.borrow_mut() += 1;
                Ok(())
            });
        }
        assert_eq!(*count.borrow(), 1);
    }

    #[test]
    fn name_falls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notified");
        let mut m = mouse(19, false, Some(20));
        m.name = None;
        let title = RefCell::new(String::new());
        check_and_notify(&path, Some(&m), texts(Lang::En), |_, t, _| {
            *title.borrow_mut() = t.into();
            Ok(())
        });
        assert_eq!(*title.borrow(), "Razer mouse");
    }

    #[test]
    fn reset_clears_state_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notified");
        fs::write(&path, "19").unwrap();
        let m = mouse(50, false, Some(20));
        let sent = check_and_notify(&path, Some(&m), texts(Lang::En), |_, _, _| Ok(()));
        assert!(!sent);
        assert_eq!(parse_state(&fs::read_to_string(&path).unwrap()), None);
    }

    #[test]
    fn garbage_state_notifies() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notified");
        fs::write(&path, "müll").unwrap();
        let m = mouse(19, false, Some(20));
        assert!(check_and_notify(
            &path,
            Some(&m),
            texts(Lang::En),
            |_, _, _| Ok(())
        ));
    }

    #[test]
    fn send_failure_keeps_state() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notified");
        let m = mouse(19, false, Some(20));
        check_and_notify(&path, Some(&m), texts(Lang::En), |_, _, _| {
            Err(io::Error::other("kaputt"))
        });
        assert_eq!(fs::read_to_string(&path).unwrap().trim(), "19");
        let again = check_and_notify(&path, Some(&m), texts(Lang::En), |_, _, _| Ok(()));
        assert!(!again);
    }

    #[test]
    fn unreachable_leaves_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notified");
        fs::write(&path, "19").unwrap();
        check_and_notify(&path, None, texts(Lang::En), |_, _, _| Ok(()));
        assert_eq!(fs::read_to_string(&path).unwrap().trim(), "19");
    }
}
