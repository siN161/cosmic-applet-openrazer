//! Panel-Button (Icon + Prozent) und Popup mit Details.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use cosmic::iced::platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::{Alignment, Limits, Subscription, window::Id};
use cosmic::prelude::*;
use cosmic::widget;

use crate::battery::{self, MouseInfo};
use crate::format;
use crate::i18n::{self, Lang};
use crate::notify;

const ICON: &[u8] = include_bytes!("../res/icon-battery-symbolic.svg");
const REFRESH: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Applet {
    core: cosmic::Core,
    popup: Option<Id>,
    mouse: Option<MouseInfo>,
    /// Uhrzeit des letzten Lesens, z.B. "17:34".
    updated: String,
    /// Ein Lesevorgang läuft gerade (höchstens einer gleichzeitig).
    reading: bool,
    /// Sprache, bei jedem Lesen neu ermittelt (Wahl im Fenster oder Systemsprache).
    lang: Lang,
}

#[derive(Debug, Clone)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    Tick,
    Read(Option<MouseInfo>, Lang),
    OpenSettings,
}

impl Applet {
    /// Liest die Maus im Hintergrund (jede Datei ist eine USB-Abfrage, ~0,15 s gesamt),
    /// dazu die Sprache: Eine Änderung im Fenster wirkt so spätestens beim nächsten Lesen.
    fn refresh(&mut self) -> Task<cosmic::Action<Message>> {
        if self.reading {
            return Task::none();
        }
        self.reading = true;
        let lang = self.lang;
        cosmic::task::future(async move {
            let (mouse, lang) = tokio::task::spawn_blocking(|| {
                let mouse = battery::read_mouse(Path::new(battery::DRIVER_DIR));
                let lang = i18n::current();
                notify::notify_if_low(mouse.as_ref(), i18n::texts(lang));
                (mouse, lang)
            })
            .await
            .unwrap_or((None, lang));
            Message::Read(mouse, lang)
        })
    }
}

/// Nach einer Neuinstallation zeigt `/proc/self/exe` auf „<Pfad> (deleted)“;
/// gestartet werden soll dann die neue Datei unter dem alten Pfad.
fn strip_deleted(exe: PathBuf) -> PathBuf {
    match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(path) => PathBuf::from(path),
        None => exe,
    }
}

/// Startet das Einstellungsfenster als eigenen Prozess (`--settings`).
fn open_settings() {
    let exe = match std::env::current_exe() {
        Ok(exe) => strip_deleted(exe),
        Err(e) => {
            eprintln!("Einstellungen: eigenes Programm nicht gefunden: {e}");
            return;
        }
    };
    match std::process::Command::new(&exe).arg("--settings").spawn() {
        Ok(mut child) => {
            // Auf das Ende warten, damit kein Zombie-Prozess zurückbleibt.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => eprintln!("Einstellungen: {} konnte nicht starten: {e}", exe.display()),
    }
}

impl cosmic::Application for Applet {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "io.github.siN161.CosmicAppletRazerBattery";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, _flags: ()) -> (Self, Task<cosmic::Action<Message>>) {
        let mut app = Applet {
            core,
            ..Default::default()
        };
        let read = app.refresh();
        (app, read)
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn view(&self) -> Element<'_, Message> {
        let size = self.core.applet.suggested_size(true).0;

        // Symbolisch: in der Textfarbe des Panels einfärben (wie libcosmic::applet::icon_button).
        let icon = widget::icon(widget::icon::from_svg_bytes(ICON).symbolic(true))
            .class(cosmic::theme::Svg::Custom(Rc::new(|theme| {
                cosmic::iced::widget::svg::Style {
                    color: Some(theme.cosmic().background(theme.transparent).on.into()),
                }
            })))
            .size(size);

        let mut text = self
            .core
            .applet
            .text(format::panel_label(self.mouse.as_ref()));
        if format::is_low(self.mouse.as_ref()) {
            text = text.class(cosmic::theme::Text::Custom(|theme| {
                cosmic::iced::widget::text::Style {
                    color: Some(theme.cosmic().destructive_color().into()),
                    ..Default::default()
                }
            }));
        }

        let content = widget::Row::new()
            .push(icon)
            .push(text)
            .spacing(4)
            .align_y(Alignment::Center);

        // Wie das Wetter-Applet: Standard-Padding des AppletIcon-Stils und reines autosize,
        // damit Fenster und Hover-Fläche genau den Inhalt umschließen. Ohne autosize bliebe
        // das Fenster so groß wie ein Icon und der Text würde abgeschnitten.
        let button = widget::button::custom(content)
            .class(cosmic::theme::Button::AppletIcon)
            .on_press(Message::TogglePopup);
        widget::autosize::autosize(button, widget::Id::unique()).into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        let t = i18n::texts(self.lang);
        let m = self.mouse.as_ref();
        let mut col = widget::Column::new()
            .push(widget::text::title4(format::title(t, m)))
            .spacing(4)
            .padding(12);
        if let Some(m) = m {
            col = col.push(widget::text::body(format::status_line(t, m)));
            if let Some(line) = format::dpi_line(t, m) {
                col = col.push(widget::text::body(line));
            }
        }
        if !self.updated.is_empty() {
            col = col.push(widget::text::caption(t.updated(&self.updated)));
        }
        let settings = cosmic::applet::menu_button(widget::text::body(t.open_settings))
            .on_press(Message::OpenSettings);
        let content = widget::Column::new()
            .push(col)
            .push(cosmic::applet::padded_control(
                widget::divider::horizontal::default(),
            ))
            .push(settings)
            .padding([0, 0, 8, 0]);
        self.core.applet.popup_container(content).into()
    }

    fn subscription(&self) -> Subscription<Message> {
        cosmic::iced::time::every(REFRESH).map(|_| Message::Tick)
    }

    fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
        match message {
            Message::Tick => return self.refresh(),
            Message::Read(mouse, lang) => {
                self.reading = false;
                self.mouse = mouse;
                self.lang = lang;
                self.updated = chrono::Local::now().format("%H:%M").to_string();
            }
            Message::OpenSettings => {
                open_settings();
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
            }
            Message::TogglePopup => {
                return if let Some(p) = self.popup.take() {
                    destroy_popup(p)
                } else {
                    // Popup öffnet sofort mit den letzten Werten; frische kommen nach.
                    let read = self.refresh();
                    let new_id = Id::unique();
                    self.popup.replace(new_id);
                    let mut settings = self.core.applet.get_popup_settings(
                        self.core.main_window_id().unwrap(),
                        new_id,
                        None,
                        None,
                        None,
                    );
                    settings.positioner.size_limits =
                        Limits::NONE.min_width(260.0).max_width(372.0);
                    Task::batch([get_popup(settings), read])
                };
            }
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
        }
        Task::none()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::Application;

    #[test]
    fn read_carries_language() {
        let mut app = Applet::default();
        let _ = app.update(Message::Read(None, Lang::De));
        assert_eq!(app.lang, Lang::De);
        assert!(!app.reading);
        let _ = app.update(Message::Read(None, Lang::En));
        assert_eq!(app.lang, Lang::En);
    }

    #[test]
    fn deleted_suffix_is_removed() {
        assert_eq!(
            strip_deleted(PathBuf::from("/home/u/.local/bin/applet (deleted)")),
            PathBuf::from("/home/u/.local/bin/applet")
        );
        assert_eq!(
            strip_deleted(PathBuf::from("/home/u/.local/bin/applet")),
            PathBuf::from("/home/u/.local/bin/applet")
        );
    }
}
