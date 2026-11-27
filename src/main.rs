mod app;
mod battery;
mod device;
mod format;
mod settings;

use std::path::Path;

/// `--check`: gelesene Werte im Terminal ausgeben (Diagnose ohne Panel).
fn check() {
    let m = battery::read_mouse(Path::new(battery::DRIVER_DIR));
    println!("{}", format::title(m.as_ref()));
    println!("Panel: {}", format::panel_label(m.as_ref()));
    if let Some(m) = &m {
        println!("{}", format::status_line(m));
        if let Some(line) = format::dpi_line(m) {
            println!("{line}");
        }
    }
}

fn main() -> cosmic::iced::Result {
    if std::env::args().any(|a| a == "--settings") {
        return settings::run();
    }
    if std::env::args().any(|a| a == "--check") {
        check();
        return Ok(());
    }
    cosmic::applet::run::<app::Applet>(())
}
