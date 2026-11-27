//! Einstellungsfenster („Razer Settings“): normales COSMIC-Fenster, Änderungen wirken sofort.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use cosmic::iced::Length;
use cosmic::prelude::*;
use cosmic::widget;

use crate::battery::{self, DpiStages};
use crate::device::{self, ApplyError, Change, DeviceSettings};
use crate::i18n::{self, Lang, LangSetting, Texts};

/// Zeilenbeschriftung der Sprachwahl, in beiden Sprachen fest: Wer versehentlich umgestellt
/// hat, findet sie trotzdem.
const LANGUAGE_ROW: &str = "Sprache / Language";

pub const APP_ID: &str = "io.github.siN161.RazerSettings";

/// Die Abfrageraten der Auswahl: normal die drei üblichen, im Experten-Modus alle bekannten.
fn poll_rates(expert: bool) -> &'static [u16] {
    if expert {
        &device::KNOWN_POLL_RATES
    } else {
        &device::POLL_RATES
    }
}

/// Beschriftungen („125 Hz“ …) passend zu `poll_rates`.
fn poll_labels(expert: bool) -> &'static [String] {
    static NORMAL: LazyLock<Vec<String>> = LazyLock::new(|| rate_labels(&device::POLL_RATES));
    static EXPERT: LazyLock<Vec<String>> = LazyLock::new(|| rate_labels(&device::KNOWN_POLL_RATES));
    if expert { &EXPERT } else { &NORMAL }
}

fn rate_labels(rates: &[u16]) -> Vec<String> {
    rates.iter().map(|r| format!("{r} Hz")).collect()
}

pub fn run() -> cosmic::iced::Result {
    let settings = cosmic::app::Settings::default()
        .size(cosmic::iced::Size::new(560.0, 640.0))
        .size_limits(
            cosmic::iced::Limits::NONE
                .min_width(420.0)
                .min_height(360.0),
        );
    cosmic::app::run::<SettingsApp>(settings, ())
}

#[derive(Default)]
pub struct SettingsApp {
    core: cosmic::Core,
    /// Geräteverzeichnis und zuletzt gelesene Einstellungen.
    device: Option<(PathBuf, DeviceSettings)>,
    /// Lesen/Schreiben läuft; weitere Änderungen warten solange in `pending`.
    busy: bool,
    /// Änderungen, die während `busy` kamen; werden danach der Reihe nach ausgeführt.
    pending: VecDeque<Message>,
    /// Ein Lesen wurde abgeschlossen (für „Maus nicht erreichbar“).
    loaded: bool,
    /// Eingabetexte der DPI-Stufen (bzw. ein Feld für `dpi` ohne Stufen).
    inputs: Vec<String>,
    error: Option<ApplyError>,
    /// Experten-Modus freigeschaltet (nur für diese Sitzung).
    expert: bool,
    /// Hinweis-Dialog zum Experten-Modus ist offen.
    expert_dialog: bool,
    /// Sprache des Fensters, aufgelöst aus `lang_setting`.
    lang: Lang,
    lang_setting: LangSetting,
    /// Datei der Sprachwahl (`i18n::setting_path`; in Tests ein Temp-Verzeichnis).
    /// `None`, wenn es kein Konfigurationsverzeichnis gibt.
    config: Option<PathBuf>,
    /// Systemtext, falls das Speichern der Sprachwahl scheiterte.
    save_error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Loaded(Option<(PathBuf, DeviceSettings)>),
    Applied(DeviceSettings, Option<ApplyError>),
    Retry,
    SetActive(usize),
    Input(usize, String),
    /// Eingabe abschließen; trägt den Text zum Zeitpunkt des Ereignisses.
    Submit(usize, String),
    AddStage,
    RemoveStage(usize),
    /// Gewählte Abfragerate in Hz.
    PollRate(u16),
    ExpertRequest,
    ExpertConfirm,
    ExpertCancel,
    ExpertLeave,
    IdleMinutes(u16),
    ThresholdPercent(u8),
    /// Sprachwahl; wird sofort gespeichert.
    Language(LangSetting),
}

impl Message {
    /// Nachrichten, die einen Schreibvorgang starten können.
    fn may_write(&self) -> bool {
        matches!(
            self,
            Message::SetActive(_)
                | Message::Submit(..)
                | Message::AddStage
                | Message::RemoveStage(_)
                | Message::PollRate(_)
                | Message::IdleMinutes(_)
                | Message::ThresholdPercent(_)
        )
    }
}

/// Läuft blockierend (USB) im Hintergrund-Thread.
/// Eine Panik im Hintergrund kommt als `JoinError` zurück statt das Fenster abzubrechen.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    tokio::task::spawn_blocking(f).await
}

fn load() -> Task<cosmic::Action<Message>> {
    cosmic::task::future(async {
        let found = blocking(|| {
            let dev = device::find_settings_device(Path::new(battery::DRIVER_DIR))?;
            let s = device::read_settings(&dev);
            Some((dev, s))
        })
        .await;
        Message::Loaded(found.ok().flatten())
    })
}

impl SettingsApp {
    fn t(&self) -> &'static Texts {
        i18n::texts(self.lang)
    }

    fn settings(&self) -> Option<&DeviceSettings> {
        self.device.as_ref().map(|(_, s)| s)
    }

    /// Eingabefelder aus den gelesenen Werten neu befüllen.
    fn reset_inputs(&mut self) {
        self.inputs = match self.settings() {
            Some(DeviceSettings {
                stages: Some(st), ..
            }) => st.stages.iter().map(|d| d.x.to_string()).collect(),
            Some(DeviceSettings { dpi: Some(d), .. }) => vec![d.x.to_string()],
            _ => Vec::new(),
        };
    }

    fn stages(&self) -> Option<&DpiStages> {
        self.settings().and_then(|s| s.stages.as_ref())
    }

    /// Änderung aus einer Stufen- bzw. DPI-Eingabe; `None`, wenn ungültig oder unverändert.
    /// Das Feld zeigt nur X: unverändert heißt `v == x` (auch bei X ≠ Y).
    fn submit_change(&self, i: usize, text: &str) -> Option<Change> {
        let v = device::parse_dpi_input(text)?;
        match self.stages() {
            Some(st) => st
                .stages
                .get(i)
                .is_some_and(|d| d.x != v)
                .then_some(Change::SetStageValue(i, v)),
            None => self
                .settings()
                .and_then(|s| s.dpi)
                .is_some_and(|d| d.x != v)
                .then_some(Change::Dpi(v)),
        }
    }

    /// Änderung aus der Abfragerate-Auswahl; `None`, wenn unverändert.
    fn poll_change(&self, rate: u16) -> Option<Change> {
        let current = self.settings().and_then(|s| s.poll_rate);
        (current != Some(rate)).then_some(Change::PollRate(rate))
    }

    fn stage_count(&self) -> usize {
        self.settings()
            .and_then(|s| s.stages.as_ref())
            .map_or(0, |st| st.stages.len())
    }

    /// Wartende Änderungen nach Lesen/Schreiben bereinigen.
    fn prune_pending(&mut self, stages_before: usize) {
        if !self.settings().is_some_and(|s| s.is_reachable()) {
            // Maus nicht erreichbar: nichts davon kann ausgeführt werden.
            self.pending.clear();
        } else if self.stage_count() != stages_before {
            // Jede Nachricht in der Warteschlange wurde unter dem Layout vor diesem
            // Schreiben eingereiht; ihre Stufen-Indizes zeigen jetzt auf andere Stufen.
            self.pending.retain(|m| {
                !matches!(
                    m,
                    Message::Submit(..) | Message::SetActive(_) | Message::RemoveStage(_)
                )
            });
        }
    }

    /// Wartende Änderungen ausführen, bis eine davon wieder schreibt.
    fn run_pending(&mut self) -> Task<cosmic::Action<Message>> {
        while let Some(next) = self.pending.pop_front() {
            let task = cosmic::Application::update(self, next);
            if self.busy {
                return task;
            }
        }
        Task::none()
    }

    /// Startet den Schreibvorgang; nur aufrufen, wenn nicht `busy` (siehe `update`).
    fn apply(&mut self, change: Change) -> Task<cosmic::Action<Message>> {
        let Some((dev, old)) = &self.device else {
            return Task::none();
        };
        self.busy = true;
        let dev = dev.clone();
        let old = old.clone();
        cosmic::task::future(async move {
            match blocking(move || device::apply(&dev, &change)).await {
                Ok((s, err)) => Message::Applied(s, err),
                Err(e) => Message::Applied(old, Some(ApplyError::Internal(e.to_string()))),
            }
        })
    }

    fn header(&self, s: &DeviceSettings) -> Element<'_, Message> {
        let t = self.t();
        let mut row = widget::Row::new()
            .push(widget::text::title3(
                s.name
                    .clone()
                    .unwrap_or_else(|| t.mouse_fallback.to_string()),
            ))
            .push(widget::space::horizontal());
        if let Some(p) = s.battery_percent {
            row = row.push(widget::text::body(t.battery(p)));
        }
        row.align_y(cosmic::iced::Alignment::Center).into()
    }

    fn dpi_section(&self, s: &DeviceSettings) -> Option<Element<'_, Message>> {
        let t = self.t();
        let input = |i: usize| {
            let text = self.inputs.get(i).cloned().unwrap_or_default();
            let valid = device::parse_dpi_input(&text).is_some();
            // libcosmic sendet on_unfocus bei jedem Klick außerhalb, für jedes Feld.
            let unfocus = Message::Submit(i, text.clone());
            let field = widget::text_input("100–26000", text)
                .on_input(move |t| Message::Input(i, t))
                .on_submit(move |t| Message::Submit(i, t))
                .on_unfocus(unfocus)
                .width(Length::Fixed(110.0));
            if valid {
                field
            } else {
                field.error("100–26000")
            }
        };

        if let Some(st) = &s.stages {
            let mut section = widget::settings::section().title(t.section_stages);
            for i in 0..st.stages.len() {
                let mut row = widget::Row::new()
                    .push(widget::radio(
                        widget::text::body(t.stage(i + 1)),
                        i,
                        Some(usize::from(st.active) - 1),
                        Message::SetActive,
                    ))
                    .push(widget::space::horizontal())
                    .push(input(i))
                    .spacing(12)
                    .align_y(cosmic::iced::Alignment::Center);
                let remove = widget::button::text(t.remove)
                    .on_press_maybe((st.stages.len() > 1).then_some(Message::RemoveStage(i)));
                row = row.push(remove);
                section = section.add(widget::settings::item_row(vec![row.into()]));
            }
            let add = widget::button::text(t.add_stage).on_press_maybe(
                (st.stages.len() < device::MAX_STAGES).then_some(Message::AddStage),
            );
            section = section.add(widget::settings::item_row(vec![add.into()]));
            return Some(section.into());
        }

        s.dpi.map(|_| {
            widget::settings::section()
                .title(t.dpi)
                .add(widget::settings::item(t.dpi, input(0)))
                .into()
        })
    }

    fn performance_section(&self, s: &DeviceSettings) -> Option<Element<'_, Message>> {
        let t = self.t();
        let mut section = widget::settings::section().title(t.section_performance);
        let mut any = false;

        if let Some(rate) = s.poll_rate {
            any = true;
            // Text-Knopf direkt hinter der Beschriftung, Bedienelement rechts.
            let rates = poll_rates(self.expert);
            let selected = rates.iter().position(|&r| r == rate);
            let (toggle, press) = if self.expert {
                (t.expert_leave, Message::ExpertLeave)
            } else {
                (t.expert_unlock, Message::ExpertRequest)
            };
            let mut row: Vec<Element<'_, Message>> = vec![
                widget::text(t.poll_rate).into(),
                widget::button::text(toggle).on_press(press).into(),
                widget::space::horizontal().into(),
            ];
            if selected.is_none() {
                row.push(widget::text::caption(t.current_rate(rate)).into());
            }
            row.push(
                widget::dropdown(poll_labels(self.expert), selected, move |i| {
                    Message::PollRate(rates[i])
                })
                .into(),
            );
            section = section.add(widget::settings::item_row(row));
            if !self.expert && s.hyperpolling() {
                section = section.add(widget::settings::item_row(vec![
                    widget::text::caption(t.hyperpolling_hint).into(),
                ]));
            }
        }
        if let Some(secs) = s.idle_secs {
            any = true;
            let minutes = device::secs_to_minutes(secs);
            section = section.add(widget::settings::item(
                t.sleep_timer,
                widget::spin_button(
                    t.minutes(minutes),
                    minutes,
                    1,
                    device::IDLE_MIN_MINUTES,
                    device::IDLE_MAX_MINUTES,
                    Message::IdleMinutes,
                ),
            ));
        }
        if let Some(raw) = s.low_threshold_raw {
            any = true;
            let percent = battery::raw_to_percent(raw);
            section = section.add(widget::settings::item(
                t.low_battery,
                widget::spin_button(
                    t.percent(percent),
                    percent,
                    1,
                    device::THRESHOLD_MIN_PERCENT,
                    device::THRESHOLD_MAX_PERCENT,
                    Message::ThresholdPercent,
                ),
            ));
        }
        any.then(|| section.into())
    }

    /// Sprachwahl; Einträge in der aktuellen Sprache, Reihenfolge wie `LangSetting::ALL`.
    fn language_section(&self) -> Element<'_, Message> {
        let t = self.t();
        let selected = LangSetting::ALL
            .iter()
            .position(|&s| s == self.lang_setting);
        widget::settings::section()
            .title(t.section_language)
            .add(widget::settings::item(
                LANGUAGE_ROW,
                widget::dropdown(vec![t.lang_auto, t.lang_de, t.lang_en], selected, |i| {
                    Message::Language(LangSetting::ALL[i])
                }),
            ))
            .into()
    }
}

impl cosmic::Application for SettingsApp {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, _flags: ()) -> (Self, Task<cosmic::Action<Message>>) {
        let config = i18n::setting_path();
        let lang_setting = i18n::load_setting(config.as_deref());
        let mut app = SettingsApp {
            core,
            busy: true,
            lang: i18n::resolve(lang_setting),
            lang_setting,
            config,
            ..Default::default()
        };
        app.set_header_title("Razer Settings".to_string());
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title("Razer Settings".to_string(), id),
            None => Task::none(),
        };
        (app, Task::batch([title, load()]))
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        let t = self.t();
        self.expert_dialog.then(|| {
            widget::dialog()
                .title(t.dialog_title)
                .body(t.dialog_body)
                .primary_action(
                    widget::button::destructive(t.dialog_confirm).on_press(Message::ExpertConfirm),
                )
                .secondary_action(
                    widget::button::standard(t.dialog_cancel).on_press(Message::ExpertCancel),
                )
                .into()
        })
    }

    fn view(&self) -> Element<'_, Message> {
        let t = self.t();
        let mut col = widget::Column::new().spacing(24).padding(24);

        if let Some(e) = &self.save_error {
            col = col.push(widget::warning(t.save_failed(e)));
        }
        if let Some(e) = &self.error {
            col = col.push(widget::warning(t.apply_error(e)));
        }

        match self.settings() {
            Some(s) if s.is_reachable() => {
                col = col.push(self.header(s));
                if let Some(sec) = self.dpi_section(s) {
                    col = col.push(sec);
                }
                if let Some(sec) = self.performance_section(s) {
                    col = col.push(sec);
                }
            }
            _ if !self.loaded => {
                col = col.push(widget::text::body(t.loading));
            }
            _ => {
                col = col.push(widget::text::title3(t.unreachable));
                if self.settings().is_some_and(|s| s.permission_denied) {
                    col = col.push(widget::text::body(t.no_permission));
                }
                col = col.push(
                    widget::button::standard(t.retry)
                        .on_press_maybe((!self.busy).then_some(Message::Retry)),
                );
            }
        }
        col = col.push(self.language_section());

        widget::scrollable(col).into()
    }

    fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
        if self.busy && message.may_write() {
            // Eingaben, die zum Zeitpunkt des Ereignisses unverändert sind (jeder Klick
            // sendet on_unfocus für alle Felder), gar nicht erst einreihen: Nach einer
            // entfernten Stufe würden sie sonst mit verschobenen Indizes ausgewertet.
            let unchanged = match &message {
                Message::Submit(i, text) => self.submit_change(*i, text).is_none(),
                Message::PollRate(r) => self.poll_change(*r).is_none(),
                _ => false,
            };
            if !unchanged {
                self.pending.push_back(message);
            }
            return Task::none();
        }
        match message {
            Message::Loaded(found) => {
                let before = self.stage_count();
                self.busy = false;
                self.loaded = true;
                self.device = found;
                self.reset_inputs();
                self.prune_pending(before);
                return self.run_pending();
            }
            Message::Applied(s, err) => {
                let before = self.stage_count();
                self.busy = false;
                self.error = err;
                if let Some((_, old)) = &mut self.device {
                    *old = s;
                }
                self.reset_inputs();
                self.prune_pending(before);
                return self.run_pending();
            }
            Message::Retry => {
                self.busy = true;
                self.error = None;
                self.pending.clear();
                return load();
            }
            // Auch für die angezeigte aktive Stufe senden: Die Maus kann inzwischen per
            // DPI-Taste eine andere haben; ohne Änderung schreibt `apply` nichts.
            Message::SetActive(i) => return self.apply(Change::SetActive(i)),
            Message::Input(i, text) => {
                if let Some(slot) = self.inputs.get_mut(i) {
                    *slot = text;
                }
            }
            Message::Submit(i, text) => {
                if let Some(change) = self.submit_change(i, &text) {
                    return self.apply(change);
                }
            }
            Message::AddStage => return self.apply(Change::AddStage),
            Message::RemoveStage(i) => return self.apply(Change::RemoveStage(i)),
            Message::PollRate(r) => {
                if let Some(change) = self.poll_change(r) {
                    return self.apply(change);
                }
            }
            Message::ExpertRequest => self.expert_dialog = true,
            Message::ExpertConfirm => {
                self.expert_dialog = false;
                self.expert = true;
                self.reset_inputs();
            }
            Message::ExpertCancel => self.expert_dialog = false,
            Message::ExpertLeave => self.expert = false,
            Message::IdleMinutes(m) => return self.apply(Change::IdleMinutes(m)),
            Message::ThresholdPercent(p) => return self.apply(Change::ThresholdPercent(p)),
            Message::Language(setting) => {
                // Fenster wechselt sofort, auch wenn das Speichern scheitert.
                self.lang_setting = setting;
                self.lang = i18n::resolve(setting);
                self.save_error = i18n::save_setting(self.config.as_deref(), setting)
                    .err()
                    .map(|e| e.to_string());
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::Application;
    use std::fs;

    /// Fenster mit gelesener Maus (aktiv 2, Stufen 700/900/1600); kein GUI, kein Schreiben:
    /// Der Pfad zeigt nirgendwohin, die Tasks werden nie ausgeführt.
    fn app() -> SettingsApp {
        let s = DeviceSettings {
            dpi: Some(battery::Dpi { x: 900, y: 900 }),
            stages: Some(DpiStages {
                active: 2,
                stages: [700, 900, 1600]
                    .iter()
                    .map(|&v| battery::Dpi { x: v, y: v })
                    .collect(),
            }),
            poll_rate: Some(1000),
            ..Default::default()
        };
        let mut app = SettingsApp {
            device: Some((PathBuf::from("/nicht/vorhanden"), s)),
            loaded: true,
            ..Default::default()
        };
        app.reset_inputs();
        app
    }

    #[test]
    fn clicks_while_busy_are_queued_not_dropped() {
        let mut app = app();
        let _ = app.update(Message::Submit(2, "3200".into()));
        assert!(app.busy);
        // Ein Klick erzeugt erst on_unfocus für alle Felder, dann die Klick-Nachricht.
        let _ = app.update(Message::Submit(0, "700".into())); // unverändert
        let _ = app.update(Message::PollRate(1000)); // unverändert
        let _ = app.update(Message::SetActive(0));
        assert_eq!(app.pending.len(), 1);
        assert!(matches!(app.pending[0], Message::SetActive(0)));

        let fresh = app.settings().cloned().unwrap();
        let _ = app.update(Message::Applied(fresh.clone(), None));
        assert!(app.busy, "wartende Änderung wird gestartet");
        assert!(app.pending.is_empty());

        let _ = app.update(Message::Applied(fresh, None));
        assert!(!app.busy);
    }

    #[test]
    fn queued_stage_clicks_dropped_when_stage_count_changed() {
        let mut app = app();
        if let Some((_, s)) = &mut app.device {
            s.stages = Some(DpiStages {
                active: 1,
                stages: [700, 900, 1600, 2000]
                    .iter()
                    .map(|&v| battery::Dpi { x: v, y: v })
                    .collect(),
            });
        }
        app.reset_inputs();
        app.busy = true;
        let _ = app.update(Message::RemoveStage(0));
        let _ = app.update(Message::Submit(1, "1200".into()));
        assert_eq!(app.pending.len(), 2);

        let mut fresh = app.settings().cloned().unwrap();
        fresh.stages = Some(DpiStages {
            active: 0,
            stages: [900, 1600, 2000]
                .iter()
                .map(|&v| battery::Dpi { x: v, y: v })
                .collect(),
        });
        let _ = app.update(Message::Applied(fresh, None));
        assert!(app.pending.is_empty());
        assert!(!app.busy, "kein Schreiben auf verschobene Stufen");
    }

    #[test]
    fn non_index_messages_survive_stage_count_change() {
        let mut app = app();
        app.busy = true;
        let _ = app.update(Message::AddStage);
        let _ = app.update(Message::RemoveStage(0));
        let mut fresh = app.settings().cloned().unwrap();
        fresh.stages = Some(DpiStages {
            active: 0,
            stages: [900, 1600]
                .iter()
                .map(|&v| battery::Dpi { x: v, y: v })
                .collect(),
        });
        let _ = app.update(Message::Applied(fresh, None));
        assert!(app.busy, "AddStage läuft weiter");
        assert!(app.pending.is_empty());
    }

    #[test]
    fn queue_cleared_when_mouse_unreachable() {
        let mut app = app();
        app.busy = true;
        let _ = app.update(Message::AddStage);
        let _ = app.update(Message::PollRate(500));
        assert_eq!(app.pending.len(), 2);
        let fresh = DeviceSettings::default();
        let _ = app.update(Message::Applied(fresh, None));
        assert!(app.pending.is_empty());
        assert!(!app.busy);
    }

    #[test]
    fn retry_clears_queue() {
        let mut app = app();
        let _ = app.update(Message::AddStage);
        let _ = app.update(Message::RemoveStage(0));
        assert_eq!(app.pending.len(), 1);
        app.busy = false;
        let _ = app.update(Message::Retry);
        assert!(app.pending.is_empty());
    }

    #[test]
    fn unchanged_x_is_not_a_change_even_if_y_differs() {
        let mut app = app();
        if let Some((_, s)) = &mut app.device {
            s.stages = None;
            s.dpi = Some(battery::Dpi { x: 900, y: 800 });
        }
        assert_eq!(app.submit_change(0, "900"), None);
        assert_eq!(app.submit_change(0, "1000"), Some(Change::Dpi(1000)));
        assert_eq!(app.submit_change(0, "kaputt"), None);
    }

    #[test]
    fn expert_mode_offers_all_known_rates() {
        assert_eq!(poll_rates(false), &[125, 500, 1000]);
        assert_eq!(poll_rates(true), &device::KNOWN_POLL_RATES);
        assert_eq!(poll_labels(false), ["125 Hz", "500 Hz", "1000 Hz"]);
        assert_eq!(poll_labels(true).len(), 7);
        assert_eq!(poll_labels(true)[5], "4000 Hz");
    }

    #[test]
    fn language_switch_saves_and_switches_window() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app();
        app.config = Some(tmp.path().join("razer-battery-applet/language"));
        app.busy = true; // Sprachwahl wartet nicht auf die Maus
        let _ = app.update(Message::Language(LangSetting::De));
        assert_eq!(app.lang, Lang::De);
        assert_eq!(app.lang_setting, LangSetting::De);
        assert_eq!(i18n::load_setting(app.config.as_deref()), LangSetting::De);
        assert!(app.pending.is_empty());
        let _ = app.update(Message::Language(LangSetting::En));
        assert_eq!(app.lang, Lang::En);
        assert_eq!(i18n::load_setting(app.config.as_deref()), LangSetting::En);
        let _ = app.update(Message::Language(LangSetting::Auto));
        assert_eq!(i18n::load_setting(app.config.as_deref()), LangSetting::Auto);
        assert_eq!(app.save_error, None);
    }

    #[test]
    fn language_save_error_is_kept_for_display() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("blocked"), "").unwrap();
        let mut app = app();
        app.config = Some(tmp.path().join("blocked/language"));
        let _ = app.update(Message::Language(LangSetting::De));
        // Fenster wechselt trotzdem; der Hinweis erscheint oben.
        assert_eq!(app.lang, Lang::De);
        assert!(app.save_error.is_some());
        app.config = Some(tmp.path().join("ok/language"));
        let _ = app.update(Message::Language(LangSetting::De));
        assert_eq!(app.save_error, None);
    }

    #[test]
    fn expert_selection_starts_write() {
        let mut app = app();
        app.expert = true;
        let _ = app.update(Message::PollRate(4000));
        assert!(app.busy);
        // Gleiche Rate wie aktuell: kein Schreiben.
        let mut app = self::app();
        let _ = app.update(Message::PollRate(1000));
        assert!(!app.busy);
    }
}
