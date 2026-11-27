//! Einstellungen der Maus lesen und schreiben (OpenRazer-sysfs).
//!
//! Schreibformate geprüft an OpenRazer 3.12.4 (`razermouse_driver.c`):
//! `dpi` und `dpi_stages` binär (u16 big-endian), alle anderen als Dezimaltext.
//! Der Treiber meldet beim Schreiben keinen USB-Fehler; Erfolg zeigt nur das
//! erneute Lesen.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::battery::{self, Dpi, DpiStages, read_trimmed};

pub const DPI_MIN: u16 = 100;
pub const DPI_MAX: u16 = 26000;
pub const MAX_STAGES: usize = 5;
/// Abfrageraten, die der Treiber für alle Mäuse korrekt setzt.
pub const POLL_RATES: [u16; 3] = [125, 500, 1000];
/// Alle Raten, die der Treiber kennt (HyperPolling-Geräte); andere Werte setzt er still auf 500 Hz.
pub const KNOWN_POLL_RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
pub const IDLE_MIN_MINUTES: u16 = 1;
pub const IDLE_MAX_MINUTES: u16 = 15;
pub const THRESHOLD_MIN_PERCENT: u8 = 5;
pub const THRESHOLD_MAX_PERCENT: u8 = 25;
/// Grenzen, auf die der Treiber `charge_low_threshold` klemmt (0x0C–0x3F).
const THRESHOLD_RAW_MIN: u8 = 12;
const THRESHOLD_RAW_MAX: u8 = 63;

/// Warum eine Änderung nicht übernommen wurde. Die Texte dazu erzeugt die Oberfläche
/// (`i18n::Texts`) in der gewählten Sprache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyError {
    /// Nach dem Schreiben antwortet die Maus nicht (schläft, ausgeschaltet).
    Unreachable,
    /// Maus antwortet, hat den Wert aber nicht übernommen.
    NotTaken,
    /// Maus hat die Abfragerate nicht übernommen und läuft mit `actual` Hz.
    PollRateNotTaken { requested: u16, actual: u16 },
    /// Nicht geschrieben oder Schreiben gescheitert.
    Rejected(RejectReason),
    /// Fehler im Hintergrund-Thread (Panik), technischer Text.
    Internal(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectReason {
    /// Systemfehler beim Schreiben, z.B. „Permission denied (os error 13)“.
    Io(String),
    StagesUnreadable,
    /// Ungültiger Index, 5 volle Stufen, letzte Stufe oder Ergebnis nicht schreibbar.
    StageOpImpossible,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceSettings {
    pub name: Option<String>,
    pub battery_percent: Option<u8>,
    pub dpi: Option<Dpi>,
    pub stages: Option<DpiStages>,
    pub poll_rate: Option<u16>,
    pub idle_secs: Option<u16>,
    pub low_threshold_raw: Option<u8>,
    pub hyperpolling_dongle: bool,
    /// Lesen von `dpi` scheiterte an fehlenden Rechten (Benutzer nicht in „plugdev“).
    pub permission_denied: bool,
}

impl DeviceSettings {
    /// Maus antwortet (schlafende Maus liefert DPI 0, das wird beim Lesen verworfen).
    pub fn is_reachable(&self) -> bool {
        self.dpi.is_some()
    }

    /// HyperPolling-Dongle eingesteckt oder Maus läuft gerade über 1000 Hz.
    pub fn hyperpolling(&self) -> bool {
        self.hyperpolling_dongle || self.poll_rate.is_some_and(|r| r > 1000)
    }
}

/// Eine Änderung aus dem Einstellungsfenster. Stufen-Änderungen sind Operationen
/// (Indizes 0-basiert), die `apply` auf den frisch gelesenen Stand anwendet – so bleibt
/// eine inzwischen per DPI-Taste an der Maus gewählte Stufe erhalten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    SetActive(usize),
    SetStageValue(usize, u16),
    AddStage,
    RemoveStage(usize),
    Dpi(u16),
    PollRate(u16),
    IdleMinutes(u16),
    ThresholdPercent(u8),
}

/// Geräteverzeichnis für das Fenster: erstes mit `dpi` (auch Mäuse ohne Akku).
pub fn find_settings_device(root: &Path) -> Option<PathBuf> {
    battery::find_device_with(root, "dpi")
}

/// Liest alle Einstellungen; fehlende oder unlesbare Dateien ergeben `None`.
pub fn read_settings(dev: &Path) -> DeviceSettings {
    let text = |f: &str| read_trimmed(&dev.join(f));
    let dpi = fs::read_to_string(dev.join("dpi"));
    DeviceSettings {
        permission_denied: dpi
            .as_ref()
            .is_err_and(|e| e.kind() == ErrorKind::PermissionDenied),
        name: text("device_type").map(|s| battery::clean_name(&s)),
        battery_percent: battery::read_nonzero(&dev.join("charge_level"))
            .map(battery::raw_to_percent),
        dpi: dpi
            .ok()
            .and_then(|s| battery::parse_dpi(&s))
            .filter(|d| d.x > 0),
        stages: battery::read_stages(&dev.join("dpi_stages")),
        poll_rate: battery::read_nonzero(&dev.join("poll_rate")),
        idle_secs: battery::read_nonzero(&dev.join("device_idle_time")),
        low_threshold_raw: battery::read_nonzero(&dev.join("charge_low_threshold")),
        hyperpolling_dongle: dev.join("hyperpolling_wireless_dongle_pair").exists(),
    }
}

/// Eingabetext für einen DPI-Wert prüfen (100–26000).
pub fn parse_dpi_input(s: &str) -> Option<u16> {
    let v: u16 = s.trim().parse().ok()?;
    (DPI_MIN..=DPI_MAX).contains(&v).then_some(v)
}

pub fn encode_dpi(d: Dpi) -> [u8; 4] {
    let [x0, x1] = d.x.to_be_bytes();
    let [y0, y1] = d.y.to_be_bytes();
    [x0, x1, y0, y1]
}

/// Binärformat wie beim Lesen; prüft 1–5 Stufen und gültige aktive Stufe.
pub fn encode_dpi_stages(s: &DpiStages) -> Result<Vec<u8>, String> {
    let n = s.stages.len();
    if n == 0 || n > MAX_STAGES {
        return Err(format!("{n} DPI-Stufen (erlaubt 1–{MAX_STAGES})"));
    }
    if s.active == 0 || usize::from(s.active) > n {
        return Err(format!("aktive Stufe {} ungültig", s.active));
    }
    let mut out = vec![s.active];
    for d in &s.stages {
        out.extend_from_slice(&encode_dpi(*d));
    }
    Ok(out)
}

/// Prozent (5–25) in den Rohwert, wie ihn der Treiber nach dem Klemmen speichert.
pub fn percent_to_raw(percent: u8) -> u8 {
    let p = u32::from(percent.clamp(THRESHOLD_MIN_PERCENT, THRESHOLD_MAX_PERCENT));
    let raw = ((p * 255 + 50) / 100) as u8;
    raw.clamp(THRESHOLD_RAW_MIN, THRESHOLD_RAW_MAX)
}

pub fn minutes_to_secs(minutes: u16) -> u16 {
    minutes.clamp(IDLE_MIN_MINUTES, IDLE_MAX_MINUTES) * 60
}

pub fn secs_to_minutes(secs: u16) -> u16 {
    ((u32::from(secs) + 30) / 60).clamp(u32::from(IDLE_MIN_MINUTES), u32::from(IDLE_MAX_MINUTES))
        as u16
}

/// Stufe `index` (0-basiert) aktiv machen.
pub fn set_active(s: &DpiStages, index: usize) -> Option<DpiStages> {
    (index < s.stages.len()).then(|| DpiStages {
        active: (index + 1) as u8,
        stages: s.stages.clone(),
    })
}

/// Wert der Stufe `index` (0-basiert) für X und Y setzen.
pub fn set_value(s: &DpiStages, index: usize, value: u16) -> Option<DpiStages> {
    let mut out = s.clone();
    *out.stages.get_mut(index)? = Dpi { x: value, y: value };
    Some(out)
}

/// Neue Stufe am Ende mit dem Wert der letzten Stufe (höchstens 5).
pub fn add_stage(s: &DpiStages) -> Option<DpiStages> {
    if s.stages.len() >= MAX_STAGES {
        return None;
    }
    let mut out = s.clone();
    out.stages.push(*s.stages.last()?);
    Some(out)
}

/// Stufe `index` (0-basiert) entfernen (mindestens 1 bleibt). Die aktive Stufe bleibt
/// dieselbe; wird sie selbst entfernt, wird die vorige aktiv (bzw. die erste).
pub fn remove_stage(s: &DpiStages, index: usize) -> Option<DpiStages> {
    if s.stages.len() <= 1 || index >= s.stages.len() {
        return None;
    }
    let mut out = s.clone();
    out.stages.remove(index);
    let removed = index + 1;
    let active = usize::from(s.active);
    let new_active = if removed < active {
        active - 1
    } else if removed == active {
        active.saturating_sub(1).max(1)
    } else {
        active
    };
    out.active = new_active.min(out.stages.len()) as u8;
    Some(out)
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), RejectReason> {
    fs::write(path, bytes).map_err(|e| RejectReason::Io(e.to_string()))
}

/// Der Zielwert einer Änderung, wie er nach dem Schreiben zurückgelesen werden muss.
enum Target {
    Stages(DpiStages),
    Dpi(Dpi),
    PollRate(u16),
    IdleSecs(u16),
    ThresholdRaw(u8),
}

impl Target {
    fn write(&self, dev: &Path) -> Result<(), RejectReason> {
        match self {
            Target::Stages(s) => encode_dpi_stages(s)
                .map_err(|_| RejectReason::StageOpImpossible)
                .and_then(|b| write_file(&dev.join("dpi_stages"), &b)),
            Target::Dpi(d) => write_file(&dev.join("dpi"), &encode_dpi(*d)),
            Target::PollRate(r) => write_file(&dev.join("poll_rate"), r.to_string().as_bytes()),
            Target::IdleSecs(s) => {
                write_file(&dev.join("device_idle_time"), s.to_string().as_bytes())
            }
            Target::ThresholdRaw(r) => {
                write_file(&dev.join("charge_low_threshold"), r.to_string().as_bytes())
            }
        }
    }

    fn matches(&self, fresh: &DeviceSettings) -> bool {
        match self {
            Target::Stages(s) => fresh.stages.as_ref() == Some(s),
            Target::Dpi(d) => fresh.dpi == Some(*d),
            Target::PollRate(r) => fresh.poll_rate == Some(*r),
            Target::IdleSecs(s) => fresh.idle_secs == Some(*s),
            Target::ThresholdRaw(r) => fresh.low_threshold_raw == Some(*r),
        }
    }
}

/// Stufen-Operation auf `s` anwenden; `None` bei ungültigem Index, 5 vollen Stufen,
/// letzter Stufe oder wenn `change` keine Stufen-Operation ist.
fn apply_stage_op(s: &DpiStages, change: &Change) -> Option<DpiStages> {
    match *change {
        Change::SetActive(i) => set_active(s, i),
        Change::SetStageValue(i, v) => set_value(s, i, v),
        Change::AddStage => add_stage(s),
        Change::RemoveStage(i) => remove_stage(s, i),
        Change::Dpi(_)
        | Change::PollRate(_)
        | Change::IdleMinutes(_)
        | Change::ThresholdPercent(_) => None,
    }
}

/// Zielwert einer Änderung. Stufen-Operationen werden auf die frisch gelesenen Stufen
/// angewendet; `Ok(None)`, wenn sich dadurch nichts ändert (dann nicht schreiben – kein
/// unnötiger Schreibzugriff in den Speicher der Maus).
fn target(dev: &Path, change: &Change) -> Result<Option<Target>, RejectReason> {
    let target = match *change {
        Change::Dpi(v) => Target::Dpi(Dpi { x: v, y: v }),
        Change::PollRate(r) => Target::PollRate(r),
        Change::IdleMinutes(m) => Target::IdleSecs(minutes_to_secs(m)),
        Change::ThresholdPercent(p) => Target::ThresholdRaw(percent_to_raw(p)),
        Change::SetActive(_)
        | Change::SetStageValue(..)
        | Change::AddStage
        | Change::RemoveStage(_) => {
            let current = battery::read_stages(&dev.join("dpi_stages"))
                .ok_or(RejectReason::StagesUnreadable)?;
            let new = apply_stage_op(&current, change)
                .filter(|s| encode_dpi_stages(s).is_ok())
                .ok_or(RejectReason::StageOpImpossible)?;
            if new == current {
                return Ok(None);
            }
            Target::Stages(new)
        }
    };
    Ok(Some(target))
}

/// Nach dem Schreiben: Hat die Maus den Zielwert übernommen?
fn verify(change: &Change, target: &Target, fresh: &DeviceSettings) -> Option<ApplyError> {
    match (change, fresh.poll_rate) {
        _ if target.matches(fresh) => None,
        _ if !fresh.is_reachable() => Some(ApplyError::Unreachable),
        // Maus antwortet, hat die Rate aber nicht übernommen (Treiber fällt auf 500 Hz zurück).
        (Change::PollRate(r), Some(actual)) => Some(ApplyError::PollRateNotTaken {
            requested: *r,
            actual,
        }),
        _ => Some(ApplyError::NotTaken),
    }
}

/// Änderung schreiben, danach neu lesen und vergleichen. Liefert die frisch
/// gelesenen Einstellungen und ggf. den Grund, warum sie nicht übernommen wurde.
pub fn apply(dev: &Path, change: &Change) -> (DeviceSettings, Option<ApplyError>) {
    let target = match target(dev, change) {
        Ok(Some(t)) => t,
        Ok(None) => return (read_settings(dev), None),
        Err(e) => return (read_settings(dev), Some(ApplyError::Rejected(e))),
    };
    let written = target.write(dev);
    let fresh = read_settings(dev);
    if let Err(e) = written {
        return (fresh, Some(ApplyError::Rejected(e)));
    }
    let error = verify(change, &target, &fresh);
    (fresh, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    /// Echte Rohdaten der Maus vom 2026-11-27: aktiv 2, Stufen 700/900/1600.
    const REAL_STAGES: [u8; 13] = [
        0x02, 0x02, 0xbc, 0x02, 0xbc, 0x03, 0x84, 0x03, 0x84, 0x06, 0x40, 0x06, 0x40,
    ];

    fn stages(active: u8, values: &[u16]) -> DpiStages {
        DpiStages {
            active,
            stages: values.iter().map(|&v| Dpi { x: v, y: v }).collect(),
        }
    }

    fn fake_device(dir: &Path, files: &[(&str, &[u8])]) {
        fs::create_dir_all(dir).unwrap();
        for (name, content) in files {
            fs::write(dir.join(name), content).unwrap();
        }
    }

    fn full_device(dir: &Path) {
        fake_device(
            dir,
            &[
                (
                    "device_type",
                    b"Razer DeathAdder V3 HyperSpeed (Wireless)\n",
                ),
                ("charge_level", b"90\n"),
                ("dpi", b"900:900\n"),
                ("dpi_stages", &REAL_STAGES),
                ("poll_rate", b"1000\n"),
                ("device_idle_time", b"600\n"),
                ("charge_low_threshold", b"51\n"),
            ],
        );
    }

    #[test]
    fn dpi_input_limits() {
        assert_eq!(parse_dpi_input("99"), None);
        assert_eq!(parse_dpi_input("100"), Some(100));
        assert_eq!(parse_dpi_input(" 1600 "), Some(1600));
        assert_eq!(parse_dpi_input("26000"), Some(26000));
        assert_eq!(parse_dpi_input("26001"), None);
        assert_eq!(parse_dpi_input("abc"), None);
        assert_eq!(parse_dpi_input(""), None);
    }

    #[test]
    fn encodes_dpi_big_endian() {
        assert_eq!(encode_dpi(Dpi { x: 900, y: 800 }), [0x03, 0x84, 0x03, 0x20]);
    }

    #[test]
    fn encodes_stages_like_driver_reads_them() {
        assert_eq!(
            encode_dpi_stages(&stages(2, &[700, 900, 1600])).unwrap(),
            REAL_STAGES.to_vec()
        );
    }

    #[test]
    fn rejects_invalid_stages() {
        assert!(encode_dpi_stages(&stages(1, &[])).is_err());
        assert!(encode_dpi_stages(&stages(1, &[400, 800, 1600, 3200, 6400, 12800])).is_err());
        assert!(encode_dpi_stages(&stages(0, &[800])).is_err());
        assert!(encode_dpi_stages(&stages(2, &[800])).is_err());
    }

    #[test]
    fn threshold_percent_round_trip() {
        assert_eq!(percent_to_raw(5), 13);
        assert_eq!(percent_to_raw(20), 51);
        assert_eq!(percent_to_raw(25), 63);
        assert_eq!(percent_to_raw(1), 13); // auf 5 % begrenzt
        assert_eq!(percent_to_raw(90), 63); // auf 25 % begrenzt
        for p in THRESHOLD_MIN_PERCENT..=THRESHOLD_MAX_PERCENT {
            assert_eq!(battery::raw_to_percent(percent_to_raw(p)), p, "{p} %");
        }
    }

    #[test]
    fn idle_minutes_and_seconds() {
        assert_eq!(minutes_to_secs(10), 600);
        assert_eq!(minutes_to_secs(0), 60);
        assert_eq!(minutes_to_secs(20), 900);
        assert_eq!(secs_to_minutes(600), 10);
        assert_eq!(secs_to_minutes(89), 1);
        assert_eq!(secs_to_minutes(90), 2);
        assert_eq!(secs_to_minutes(0), 1);
        assert_eq!(secs_to_minutes(5000), 15);
        assert_eq!(secs_to_minutes(65535), 15);
    }

    #[test]
    fn stage_set_active_and_value() {
        let s = stages(2, &[700, 900, 1600]);
        assert_eq!(set_active(&s, 0).unwrap().active, 1);
        assert_eq!(set_active(&s, 3), None);
        assert_eq!(
            set_value(&s, 2, 3200).unwrap(),
            stages(2, &[700, 900, 3200])
        );
        assert_eq!(set_value(&s, 3, 3200), None);
    }

    #[test]
    fn stage_add_copies_last_up_to_five() {
        let s = stages(2, &[700, 900, 1600]);
        assert_eq!(add_stage(&s).unwrap(), stages(2, &[700, 900, 1600, 1600]));
        assert_eq!(add_stage(&stages(1, &[400, 800, 1600, 3200, 6400])), None);
    }

    #[test]
    fn stage_remove_keeps_active_stage() {
        let s = stages(2, &[700, 900, 1600]);
        // vor der aktiven: aktive rückt nach vorn, bleibt dieselbe Stufe (900)
        assert_eq!(remove_stage(&s, 0).unwrap(), stages(1, &[900, 1600]));
        // hinter der aktiven: unverändert
        assert_eq!(remove_stage(&s, 2).unwrap(), stages(2, &[700, 900]));
        // die aktive selbst: die vorige wird aktiv
        assert_eq!(remove_stage(&s, 1).unwrap(), stages(1, &[700, 1600]));
        // aktive erste entfernt: neue erste wird aktiv
        assert_eq!(
            remove_stage(&stages(1, &[700, 900]), 0).unwrap(),
            stages(1, &[900])
        );
        // letzte Stufe bleibt, ungültiger Index
        assert_eq!(remove_stage(&stages(1, &[700]), 0), None);
        assert_eq!(remove_stage(&s, 3), None);
    }

    #[test]
    fn reads_all_settings() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        let s = read_settings(tmp.path());
        assert_eq!(s.name.as_deref(), Some("DeathAdder V3 HyperSpeed"));
        assert_eq!(s.battery_percent, Some(35));
        assert_eq!(s.dpi, Some(Dpi { x: 900, y: 900 }));
        assert_eq!(s.stages, Some(stages(2, &[700, 900, 1600])));
        assert_eq!(s.poll_rate, Some(1000));
        assert_eq!(s.idle_secs, Some(600));
        assert_eq!(s.low_threshold_raw, Some(51));
        assert!(s.is_reachable());
        assert!(!s.hyperpolling());
    }

    #[test]
    fn missing_files_are_none() {
        let tmp = tempfile::tempdir().unwrap();
        fake_device(tmp.path(), &[("dpi", b"1800:1800\n")]);
        let s = read_settings(tmp.path());
        assert_eq!(s.dpi, Some(Dpi { x: 1800, y: 1800 }));
        assert_eq!(s.name, None);
        assert_eq!(s.battery_percent, None);
        assert_eq!(s.stages, None);
        assert_eq!(s.poll_rate, None);
        assert_eq!(s.idle_secs, None);
        assert_eq!(s.low_threshold_raw, None);
    }

    #[test]
    fn sleeping_mouse_is_unreachable() {
        let tmp = tempfile::tempdir().unwrap();
        fake_device(tmp.path(), &[("dpi", b"0:0\n"), ("charge_level", b"0\n")]);
        let s = read_settings(tmp.path());
        assert!(!s.is_reachable());
        assert_eq!(s.battery_percent, None);
    }

    #[test]
    fn zero_values_are_unknown() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        for f in ["charge_low_threshold", "poll_rate", "device_idle_time"] {
            fs::write(tmp.path().join(f), "0\n").unwrap();
        }
        let s = read_settings(tmp.path());
        assert_eq!(s.low_threshold_raw, None);
        assert_eq!(s.poll_rate, None);
        assert_eq!(s.idle_secs, None);
        assert!(s.is_reachable());
    }

    #[test]
    fn unreadable_dpi_reports_permission_denied() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        assert!(!read_settings(tmp.path()).permission_denied);
        let dpi = tmp.path().join("dpi");
        fs::set_permissions(&dpi, fs::Permissions::from_mode(0o000)).unwrap();
        // Als root liest man trotzdem – dann gibt es nichts zu prüfen.
        if fs::read_to_string(&dpi).is_err() {
            let s = read_settings(tmp.path());
            assert!(s.permission_denied);
            assert!(!s.is_reachable());
        }
    }

    #[test]
    fn detects_hyperpolling() {
        let tmp = tempfile::tempdir().unwrap();
        let dongle = tmp.path().join("dongle");
        fake_device(
            &dongle,
            &[
                ("dpi", b"800:800\n"),
                ("hyperpolling_wireless_dongle_pair", b""),
            ],
        );
        assert!(read_settings(&dongle).hyperpolling());
        let fast = tmp.path().join("fast");
        fake_device(&fast, &[("dpi", b"800:800\n"), ("poll_rate", b"4000\n")]);
        assert!(read_settings(&fast).hyperpolling());
    }

    #[test]
    fn finds_device_by_dpi_file() {
        let tmp = tempfile::tempdir().unwrap();
        fake_device(
            &tmp.path().join("0003:1532:00C5.0006"),
            &[("country", b"00\n")],
        );
        fake_device(
            &tmp.path().join("0003:1532:00C5.0005"),
            &[("dpi", b"900:900\n")],
        );
        assert_eq!(
            find_settings_device(tmp.path()).unwrap(),
            tmp.path().join("0003:1532:00C5.0005")
        );
    }

    #[test]
    fn apply_writes_exact_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = tmp.path();
        full_device(dev);

        let (s, err) = apply(dev, &Change::AddStage);
        assert_eq!(err, None);
        let new = stages(2, &[700, 900, 1600, 1600]);
        assert_eq!(s.stages, Some(new.clone()));
        assert_eq!(
            fs::read(dev.join("dpi_stages")).unwrap(),
            encode_dpi_stages(&new).unwrap()
        );

        assert_eq!(apply(dev, &Change::SetStageValue(3, 3200)).1, None);
        assert_eq!(apply(dev, &Change::SetActive(3)).1, None);
        assert_eq!(
            fs::read(dev.join("dpi_stages")).unwrap(),
            encode_dpi_stages(&stages(4, &[700, 900, 1600, 3200])).unwrap()
        );

        assert_eq!(apply(dev, &Change::RemoveStage(0)).1, None);
        assert_eq!(
            fs::read(dev.join("dpi_stages")).unwrap(),
            encode_dpi_stages(&stages(3, &[900, 1600, 3200])).unwrap()
        );

        assert_eq!(apply(dev, &Change::PollRate(500)).1, None);
        assert_eq!(fs::read_to_string(dev.join("poll_rate")).unwrap(), "500");

        assert_eq!(apply(dev, &Change::IdleMinutes(5)).1, None);
        assert_eq!(
            fs::read_to_string(dev.join("device_idle_time")).unwrap(),
            "300"
        );

        assert_eq!(apply(dev, &Change::ThresholdPercent(15)).1, None);
        assert_eq!(
            fs::read_to_string(dev.join("charge_low_threshold")).unwrap(),
            "38"
        );
    }

    #[test]
    fn stage_change_keeps_active_stage_set_on_mouse() {
        // Fenster hat aktiv 2 gelesen, dann wurde die DPI-Taste an der Maus gedrückt.
        let tmp = tempfile::tempdir().unwrap();
        let dev = tmp.path();
        full_device(dev);
        let mut pressed = REAL_STAGES;
        pressed[0] = 3;
        fs::write(dev.join("dpi_stages"), pressed).unwrap();

        let (s, err) = apply(dev, &Change::SetStageValue(0, 800));
        assert_eq!(err, None);
        let expected = stages(3, &[800, 900, 1600]);
        assert_eq!(s.stages, Some(expected.clone()));
        assert_eq!(
            fs::read(dev.join("dpi_stages")).unwrap(),
            encode_dpi_stages(&expected).unwrap()
        );
    }

    #[test]
    fn unchanged_stages_are_not_written() {
        // Prüfung über die Änderungszeit: Sie wird auf einen festen, weit zurückliegenden
        // Zeitpunkt gesetzt; jedes Schreiben setzt sie auf „jetzt“. Unabhängig von root
        // und von der Zeitauflösung des Dateisystems.
        let tmp = tempfile::tempdir().unwrap();
        let dev = tmp.path();
        full_device(dev);
        let path = dev.join("dpi_stages");
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();

        let (s, err) = apply(dev, &Change::SetActive(1)); // Stufe 2 ist schon aktiv
        assert_eq!(err, None);
        assert_eq!(s.stages, Some(stages(2, &[700, 900, 1600])));
        assert_eq!(apply(dev, &Change::SetStageValue(2, 1600)).1, None);
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), old);
        assert_eq!(fs::read(&path).unwrap(), REAL_STAGES.to_vec());
    }

    #[test]
    fn stage_change_without_readable_stages_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        fake_device(tmp.path(), &[("dpi", b"900:900\n")]);
        let (_, err) = apply(tmp.path(), &Change::AddStage);
        assert_eq!(
            err,
            Some(ApplyError::Rejected(RejectReason::StagesUnreadable))
        );
        assert!(!tmp.path().join("dpi_stages").exists());
    }

    const IMPOSSIBLE: ApplyError = ApplyError::Rejected(RejectReason::StageOpImpossible);

    #[test]
    fn impossible_stage_change_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = tmp.path();
        full_device(dev);
        for change in [
            Change::SetActive(3),
            Change::SetStageValue(3, 800),
            Change::RemoveStage(3),
        ] {
            let (_, err) = apply(dev, &change);
            assert_eq!(err, Some(IMPOSSIBLE), "{change:?}");
        }
        fs::write(
            dev.join("dpi_stages"),
            encode_dpi_stages(&stages(1, &[800])).unwrap(),
        )
        .unwrap();
        assert_eq!(apply(dev, &Change::RemoveStage(0)).1, Some(IMPOSSIBLE));
        let full = stages(1, &[400, 800, 1600, 3200, 6400]);
        fs::write(dev.join("dpi_stages"), encode_dpi_stages(&full).unwrap()).unwrap();
        assert_eq!(apply(dev, &Change::AddStage).1, Some(IMPOSSIBLE));
        assert_eq!(
            fs::read(dev.join("dpi_stages")).unwrap(),
            encode_dpi_stages(&full).unwrap()
        );
    }

    #[test]
    fn unwritable_result_is_stage_op_impossible() {
        let tmp = tempfile::tempdir().unwrap();
        let dev = tmp.path();
        full_device(dev);
        // Treiber meldet 6 Stufen (mehr als erlaubt): Ergebnis nicht schreibbar.
        let mut raw = vec![1u8];
        for _ in 0..6 {
            raw.extend_from_slice(&[0x03, 0x20, 0x03, 0x20]);
        }
        fs::write(dev.join("dpi_stages"), &raw).unwrap();
        assert_eq!(apply(dev, &Change::SetActive(0)).1, Some(IMPOSSIBLE));
        assert_eq!(fs::read(dev.join("dpi_stages")).unwrap(), raw);
    }

    #[test]
    fn poll_rate_not_taken_reports_actual_rate() {
        // Treiber setzt unbekannte Raten still auf 500 Hz.
        let fresh = DeviceSettings {
            dpi: Some(Dpi { x: 900, y: 900 }),
            poll_rate: Some(500),
            ..Default::default()
        };
        assert_eq!(
            verify(&Change::PollRate(3000), &Target::PollRate(3000), &fresh),
            Some(ApplyError::PollRateNotTaken {
                requested: 3000,
                actual: 500
            })
        );
        assert_eq!(
            verify(&Change::PollRate(500), &Target::PollRate(500), &fresh),
            None
        );
        // Andere Änderung, die nicht übernommen wurde: allgemeine Meldung.
        assert_eq!(
            verify(&Change::IdleMinutes(5), &Target::IdleSecs(300), &fresh),
            Some(ApplyError::NotTaken)
        );
        // Maus antwortet nicht mehr: unerreichbar, auch bei der Abfragerate.
        let gone = DeviceSettings {
            poll_rate: Some(500),
            ..Default::default()
        };
        assert_eq!(
            verify(&Change::PollRate(3000), &Target::PollRate(3000), &gone),
            Some(ApplyError::Unreachable)
        );
    }

    #[test]
    fn invalid_stages_are_rejected_before_writing() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        let err = Target::Stages(stages(0, &[800])).write(tmp.path());
        assert!(
            matches!(err, Err(RejectReason::StageOpImpossible)),
            "{err:?}"
        );
        assert_eq!(
            fs::read(tmp.path().join("dpi_stages")).unwrap(),
            REAL_STAGES.to_vec()
        );
    }

    #[test]
    fn apply_writes_expert_poll_rate() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        let (s, err) = apply(tmp.path(), &Change::PollRate(4000));
        assert_eq!(err, None);
        assert_eq!(s.poll_rate, Some(4000));
        assert_eq!(
            fs::read_to_string(tmp.path().join("poll_rate")).unwrap(),
            "4000"
        );
    }

    #[test]
    fn apply_reports_unreachable_after_write() {
        // Im Fake-sysfs liest sich die binär geschriebene `dpi` nicht als "X:Y" zurück –
        // genau wie bei einer Maus, die den Wert nicht übernommen hat.
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        let (s, err) = apply(tmp.path(), &Change::Dpi(1200));
        assert_eq!(err, Some(ApplyError::Unreachable));
        assert!(!s.is_reachable());
    }

    #[test]
    fn apply_reports_change_not_taken() {
        // Maus antwortet (dpi lesbar), liest den Wert aber nicht zurück: Symlink auf
        // /dev/null nimmt das Schreiben an und liest sich leer zurück.
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        let idle = tmp.path().join("device_idle_time");
        fs::remove_file(&idle).unwrap();
        std::os::unix::fs::symlink("/dev/null", &idle).unwrap();
        let (s, err) = apply(tmp.path(), &Change::IdleMinutes(5));
        assert!(s.is_reachable());
        assert_eq!(err, Some(ApplyError::NotTaken));
    }

    #[test]
    fn apply_reports_write_error() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        // Verzeichnis statt Datei: Schreiben schlägt fehl.
        fs::remove_file(tmp.path().join("device_idle_time")).unwrap();
        fs::create_dir(tmp.path().join("device_idle_time")).unwrap();
        let (_, err) = apply(tmp.path(), &Change::IdleMinutes(5));
        assert!(
            matches!(err, Some(ApplyError::Rejected(RejectReason::Io(ref e))) if !e.is_empty()),
            "{err:?}"
        );
    }
}
