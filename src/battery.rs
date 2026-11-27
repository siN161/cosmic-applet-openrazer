//! Liest Akku- und DPI-Werte einer Razer-Maus aus dem OpenRazer-Treiber (sysfs).

use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// sysfs-Verzeichnis des OpenRazer-Maustreibers.
pub const DRIVER_DIR: &str = "/sys/bus/hid/drivers/razermouse";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dpi {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpiStages {
    /// Aktive Stufe, 1-basiert.
    pub active: u8,
    pub stages: Vec<Dpi>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MouseInfo {
    pub name: Option<String>,
    pub percent: u8,
    pub charging: bool,
    pub dpi: Option<Dpi>,
    pub stages: Option<DpiStages>,
    /// Akku-Warnschwelle der Maus in Prozent (`charge_low_threshold`).
    pub low_threshold_percent: Option<u8>,
}

/// Rohwert 0–255 aus `charge_level` in Prozent (gerundet).
pub fn raw_to_percent(raw: u8) -> u8 {
    ((u32::from(raw) * 100 + 127) / 255) as u8
}

/// `Razer DeathAdder V3 HyperSpeed (Wireless)` → `DeathAdder V3 HyperSpeed`.
pub fn clean_name(device_type: &str) -> String {
    let name = device_type.trim();
    let name = name.strip_prefix("Razer ").unwrap_or(name);
    let name = match name.rfind(" (") {
        Some(i) if name.ends_with(')') => &name[..i],
        _ => name,
    };
    name.trim().to_string()
}

/// `900:900` → Dpi { 900, 900 }; ein einzelner Wert gilt für X und Y.
pub fn parse_dpi(s: &str) -> Option<Dpi> {
    let s = s.trim();
    match s.split_once(':') {
        Some((x, y)) => Some(Dpi {
            x: x.trim().parse().ok()?,
            y: y.trim().parse().ok()?,
        }),
        None => {
            let v = s.parse().ok()?;
            Some(Dpi { x: v, y: v })
        }
    }
}

/// Binärformat: 1 Byte aktive Stufe (1-basiert), dann je Stufe X und Y als u16 big-endian.
pub fn parse_dpi_stages(bytes: &[u8]) -> Option<DpiStages> {
    let (&active, rest) = bytes.split_first()?;
    if rest.is_empty() || rest.len() % 4 != 0 {
        return None;
    }
    let stages: Vec<Dpi> = rest
        .chunks_exact(4)
        .map(|c| Dpi {
            x: u16::from_be_bytes([c[0], c[1]]),
            y: u16::from_be_bytes([c[2], c[3]]),
        })
        .collect();
    if active == 0 || usize::from(active) > stages.len() {
        return None;
    }
    Some(DpiStages { active, stages })
}

/// Erstes Geräteverzeichnis unter `root`, das eine `charge_level`-Datei hat.
/// Wird bei jedem Lesen neu gesucht, weil sich die HID-ID nach dem Umstecken ändert.
pub fn find_device(root: &Path) -> Option<PathBuf> {
    find_device_with(root, "charge_level")
}

/// Erstes Geräteverzeichnis unter `root` (sortiert), das die Datei `file` hat.
pub fn find_device_with(root: &Path, file: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join(file).is_file())
        .collect();
    // Sortieren macht die Wahl deterministisch (kabelgebundene PID 00C4 vor Dongle 00C5).
    dirs.sort();
    dirs.into_iter().next()
}

pub(crate) fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

/// Liest einen Zahlenwert; 0 oder nicht parsebar ergibt `None`. Der Treiber ignoriert
/// USB-Fehler (schlafende Maus) und liefert dann 0 statt eines Fehlers.
pub(crate) fn read_nonzero<T: FromStr + PartialEq + Default>(path: &Path) -> Option<T> {
    read_trimmed(path)?
        .parse()
        .ok()
        .filter(|v| *v != T::default())
}

/// Liest `dpi_stages` (binär); `None`, wenn nicht lesbar oder ungültig.
pub(crate) fn read_stages(path: &Path) -> Option<DpiStages> {
    fs::read(path).ok().and_then(|b| parse_dpi_stages(&b))
}

/// Liest alle Werte. `None`, wenn kein Gerät gefunden oder der Akkustand nicht lesbar ist.
/// Rohwert 0 gilt als nicht erreichbar: Der Treiber ignoriert den USB-Fehler bei
/// schlafender/ausgeschalteter Maus und liefert dann 0 statt eines Fehlers.
pub fn read_mouse(root: &Path) -> Option<MouseInfo> {
    let dev = find_device(root)?;
    let raw: u8 = read_nonzero(&dev.join("charge_level"))?;
    Some(MouseInfo {
        name: read_trimmed(&dev.join("device_type")).map(|s| clean_name(&s)),
        percent: raw_to_percent(raw),
        charging: read_trimmed(&dev.join("charge_status")).is_some_and(|s| s == "1"),
        dpi: read_trimmed(&dev.join("dpi")).and_then(|s| parse_dpi(&s)),
        stages: read_stages(&dev.join("dpi_stages")),
        low_threshold_percent: read_nonzero(&dev.join("charge_low_threshold")).map(raw_to_percent),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    #[test]
    fn percent_rounding() {
        assert_eq!(raw_to_percent(0), 0);
        assert_eq!(raw_to_percent(1), 0);
        assert_eq!(raw_to_percent(128), 50);
        assert_eq!(raw_to_percent(254), 100);
        assert_eq!(raw_to_percent(90), 35);
        assert_eq!(raw_to_percent(51), 20);
        assert_eq!(raw_to_percent(255), 100);
    }

    #[test]
    fn name_is_cleaned() {
        assert_eq!(
            clean_name("Razer DeathAdder V3 HyperSpeed (Wireless)\n"),
            "DeathAdder V3 HyperSpeed"
        );
        assert_eq!(clean_name("Razer Basilisk V3 (Wired)"), "Basilisk V3");
        assert_eq!(clean_name("Viper Mini"), "Viper Mini");
    }

    #[test]
    fn dpi_parsing() {
        assert_eq!(parse_dpi("900:900\n"), Some(Dpi { x: 900, y: 900 }));
        assert_eq!(parse_dpi("900:800"), Some(Dpi { x: 900, y: 800 }));
        assert_eq!(parse_dpi("1600"), Some(Dpi { x: 1600, y: 1600 }));
        assert_eq!(parse_dpi("abc"), None);
        assert_eq!(parse_dpi("900:"), None);
        assert_eq!(parse_dpi("900:900:1"), None);
        assert_eq!(parse_dpi(""), None);
    }

    /// Echte Rohdaten der Maus vom 2026-11-27.
    const REAL_STAGES: [u8; 13] = [
        0x02, 0x02, 0xbc, 0x02, 0xbc, 0x03, 0x84, 0x03, 0x84, 0x06, 0x40, 0x06, 0x40,
    ];

    #[test]
    fn stages_from_real_bytes() {
        let s = parse_dpi_stages(&REAL_STAGES).unwrap();
        assert_eq!(s.active, 2);
        assert_eq!(
            s.stages,
            vec![
                Dpi { x: 700, y: 700 },
                Dpi { x: 900, y: 900 },
                Dpi { x: 1600, y: 1600 }
            ]
        );
    }

    #[test]
    fn stages_rejects_bad_input() {
        assert_eq!(parse_dpi_stages(&[]), None);
        assert_eq!(parse_dpi_stages(&[0x01]), None); // keine Stufen
        assert_eq!(parse_dpi_stages(&REAL_STAGES[..12]), None); // abgeschnitten
        let mut zero = REAL_STAGES;
        zero[0] = 0; // aktive Stufe 0
        assert_eq!(parse_dpi_stages(&zero), None);
        let mut too_high = REAL_STAGES;
        too_high[0] = 4; // nur 3 Stufen
        assert_eq!(parse_dpi_stages(&too_high), None);
    }

    /// Legt ein Fake-Geräteverzeichnis mit den angegebenen Dateien an.
    fn fake_device(root: &Path, dir: &str, files: &[(&str, &[u8])]) {
        let d = root.join(dir);
        fs::create_dir_all(&d).unwrap();
        for (name, content) in files {
            fs::write(d.join(name), content).unwrap();
        }
    }

    fn full_device(root: &Path) {
        fake_device(
            root,
            "0003:1532:00C5.0005",
            &[
                ("charge_level", b"90\n"),
                ("charge_status", b"0\n"),
                (
                    "device_type",
                    b"Razer DeathAdder V3 HyperSpeed (Wireless)\n",
                ),
                ("dpi", b"900:900\n"),
                ("dpi_stages", &REAL_STAGES),
                ("charge_low_threshold", b"51\n"),
            ],
        );
        // Die anderen Interfaces der Maus haben kein charge_level.
        fake_device(root, "0003:1532:00C5.0006", &[("country", b"00\n")]);
    }

    #[test]
    fn reads_full_device() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        let m = read_mouse(tmp.path()).unwrap();
        assert_eq!(m.name.as_deref(), Some("DeathAdder V3 HyperSpeed"));
        assert_eq!(m.percent, 35);
        assert!(!m.charging);
        assert_eq!(m.dpi, Some(Dpi { x: 900, y: 900 }));
        assert_eq!(m.stages.unwrap().active, 2);
        assert_eq!(m.low_threshold_percent, Some(20));
    }

    #[test]
    fn charging_flag() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        fs::write(tmp.path().join("0003:1532:00C5.0005/charge_status"), "1\n").unwrap();
        assert!(read_mouse(tmp.path()).unwrap().charging);
    }

    #[test]
    fn finds_only_dir_with_charge_level() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        assert_eq!(
            find_device(tmp.path()).unwrap(),
            tmp.path().join("0003:1532:00C5.0005")
        );
    }

    #[test]
    fn first_in_sort_order_wins() {
        let tmp = tempfile::tempdir().unwrap();
        fake_device(
            tmp.path(),
            "0003:1532:00C5.0005",
            &[("charge_level", b"90\n")],
        );
        fake_device(
            tmp.path(),
            "0003:1532:00C4.0001",
            &[("charge_level", b"200\n")],
        );
        assert_eq!(
            find_device(tmp.path()).unwrap(),
            tmp.path().join("0003:1532:00C4.0001")
        );
    }

    #[test]
    fn no_device_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(read_mouse(tmp.path()), None);
        assert_eq!(read_mouse(&tmp.path().join("gibt-es-nicht")), None);
        fake_device(tmp.path(), "0003:1532:00C5.0006", &[("country", b"00\n")]);
        assert_eq!(read_mouse(tmp.path()), None);
    }

    #[test]
    fn garbage_charge_level_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        fake_device(tmp.path(), "dev", &[("charge_level", b"kaputt\n")]);
        assert_eq!(read_mouse(tmp.path()), None);
    }

    #[test]
    fn zero_charge_level_is_unreachable() {
        let tmp = tempfile::tempdir().unwrap();
        fake_device(
            tmp.path(),
            "dev",
            &[
                ("charge_level", b"0\n"),
                ("charge_status", b"0\n"),
                (
                    "device_type",
                    b"Razer DeathAdder V3 HyperSpeed (Wireless)\n",
                ),
                ("dpi", b"900:900\n"),
                ("dpi_stages", &REAL_STAGES),
            ],
        );
        assert_eq!(read_mouse(tmp.path()), None);
    }

    #[test]
    fn zero_threshold_is_unknown() {
        let tmp = tempfile::tempdir().unwrap();
        full_device(tmp.path());
        fs::write(
            tmp.path().join("0003:1532:00C5.0005/charge_low_threshold"),
            "0\n",
        )
        .unwrap();
        assert_eq!(read_mouse(tmp.path()).unwrap().low_threshold_percent, None);
    }

    #[test]
    fn read_nonzero_treats_zero_and_garbage_as_none() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("wert");
        fs::write(&f, "0\n").unwrap();
        assert_eq!(read_nonzero::<u16>(&f), None);
        fs::write(&f, "kaputt\n").unwrap();
        assert_eq!(read_nonzero::<u16>(&f), None);
        fs::write(&f, " 600\n").unwrap();
        assert_eq!(read_nonzero::<u16>(&f), Some(600));
        assert_eq!(read_nonzero::<u16>(&tmp.path().join("fehlt")), None);
    }

    #[test]
    fn missing_optional_files_keep_battery() {
        let tmp = tempfile::tempdir().unwrap();
        fake_device(tmp.path(), "dev", &[("charge_level", b"255\n")]);
        let m = read_mouse(tmp.path()).unwrap();
        assert_eq!(m.percent, 100);
        assert!(!m.charging);
        assert_eq!(m.name, None);
        assert_eq!(m.dpi, None);
        assert_eq!(m.stages, None);
        assert_eq!(m.low_threshold_percent, None);
    }
}
