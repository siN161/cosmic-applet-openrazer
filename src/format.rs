//! Texte für Panel und Popup, unabhängig von der Oberfläche.

use crate::battery::{Dpi, MouseInfo};
use std::fmt::Write as _;

/// Warnschwelle, wenn die Maus keine eigene meldet: darunter Warnfarbe.
pub const LOW_PERCENT: u8 = 20;

pub fn panel_label(info: Option<&MouseInfo>) -> String {
    match info {
        None => "–".to_string(),
        Some(m) if m.charging => format!("{}% ⚡", m.percent),
        Some(m) => format!("{}%", m.percent),
    }
}

pub fn is_low(info: Option<&MouseInfo>) -> bool {
    info.is_some_and(|m| m.percent < m.low_threshold_percent.unwrap_or(LOW_PERCENT))
}

pub fn title(info: Option<&MouseInfo>) -> String {
    match info {
        None => "Maus nicht erreichbar".to_string(),
        Some(m) => m.name.clone().unwrap_or_else(|| "Razer-Maus".to_string()),
    }
}

pub fn status_line(m: &MouseInfo) -> String {
    let state = if m.charging { "lädt" } else { "entlädt" };
    format!("{} %  · {}", m.percent, state)
}

fn fmt_dpi(d: Dpi) -> String {
    if d.x == d.y {
        d.x.to_string()
    } else {
        format!("{}×{}", d.x, d.y)
    }
}

pub fn dpi_line(m: &MouseInfo) -> Option<String> {
    let dpi = m.dpi?;
    let mut line = format!("DPI {}", fmt_dpi(dpi));
    if let Some(s) = &m.stages {
        let all: Vec<String> = s.stages.iter().map(|d| fmt_dpi(*d)).collect();
        let _ = write!(
            line,
            " · Stufe {}/{}  ({})",
            s.active,
            s.stages.len(),
            all.join(" · ")
        );
    }
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battery::DpiStages;

    fn mouse() -> MouseInfo {
        MouseInfo {
            name: Some("DeathAdder V3 HyperSpeed".into()),
            percent: 35,
            charging: false,
            dpi: Some(Dpi { x: 900, y: 900 }),
            stages: Some(DpiStages {
                active: 2,
                stages: vec![
                    Dpi { x: 700, y: 700 },
                    Dpi { x: 900, y: 900 },
                    Dpi { x: 1600, y: 1600 },
                ],
            }),
            low_threshold_percent: None,
        }
    }

    #[test]
    fn panel_labels() {
        assert_eq!(panel_label(None), "–");
        assert_eq!(panel_label(Some(&mouse())), "35%");
        let charging = MouseInfo {
            charging: true,
            ..mouse()
        };
        assert_eq!(panel_label(Some(&charging)), "35% ⚡");
    }

    #[test]
    fn low_threshold() {
        assert!(!is_low(None));
        assert!(!is_low(Some(&MouseInfo {
            percent: 20,
            ..mouse()
        })));
        assert!(is_low(Some(&MouseInfo {
            percent: 19,
            ..mouse()
        })));
    }

    #[test]
    fn low_threshold_follows_device() {
        let m = MouseInfo {
            low_threshold_percent: Some(10),
            ..mouse()
        };
        assert!(!is_low(Some(&MouseInfo {
            percent: 12,
            ..m.clone()
        })));
        assert!(!is_low(Some(&MouseInfo {
            percent: 10,
            ..m.clone()
        })));
        assert!(is_low(Some(&MouseInfo { percent: 9, ..m })));
    }

    #[test]
    fn titles() {
        assert_eq!(title(None), "Maus nicht erreichbar");
        assert_eq!(title(Some(&mouse())), "DeathAdder V3 HyperSpeed");
        assert_eq!(
            title(Some(&MouseInfo {
                name: None,
                ..mouse()
            })),
            "Razer-Maus"
        );
    }

    #[test]
    fn status_lines() {
        assert_eq!(status_line(&mouse()), "35 %  · entlädt");
        assert_eq!(
            status_line(&MouseInfo {
                charging: true,
                ..mouse()
            }),
            "35 %  · lädt"
        );
    }

    #[test]
    fn dpi_lines() {
        assert_eq!(
            dpi_line(&mouse()).unwrap(),
            "DPI 900 · Stufe 2/3  (700 · 900 · 1600)"
        );
        assert_eq!(
            dpi_line(&MouseInfo {
                stages: None,
                ..mouse()
            })
            .unwrap(),
            "DPI 900"
        );
        assert_eq!(
            dpi_line(&MouseInfo {
                dpi: Some(Dpi { x: 900, y: 800 }),
                stages: None,
                ..mouse()
            })
            .unwrap(),
            "DPI 900×800"
        );
        assert_eq!(
            dpi_line(&MouseInfo {
                dpi: None,
                ..mouse()
            }),
            None
        );
    }
}
