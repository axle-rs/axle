pub mod ask;
mod log;
mod run;
pub mod tui;

use std::io::Write;

use anstream::{AutoStream, ColorChoice};
use anstyle::{Ansi256Color, AnsiColor, Style};

pub const BOLD: Style = Style::new().bold();
pub const DIM: Style = Style::new().dimmed();
const ERROR: Style = AnsiColor::Red.on_default().bold();
const WARNING: Style = AnsiColor::Yellow.on_default().bold();
const HINT: Style = Ansi256Color(VIOLET).on_default().bold();

pub(crate) const PINK: u8 = 205;
pub(crate) const VIOLET: u8 = 141;
pub(crate) const BLUE: u8 = 75;

pub use log::{LogFile, RunLog};
pub use run::{RunPrinter, duration, passed, rerun_hint, run_summary};

#[must_use]
pub fn coloured() -> bool {
    AutoStream::choice(&std::io::stdout()) != ColorChoice::Never
}

fn tag(style: Style, icon: &str, word: &str) -> String {
    if AutoStream::choice(&std::io::stderr()) == ColorChoice::Never {
        format!("{word}:")
    } else {
        format!("{style}{icon} {word}:{style:#}")
    }
}

const FULL: usize = 64 * 1024;

#[derive(Debug, Default)]
pub struct Output {
    waiting: Vec<u8>,
}

impl Output {
    pub fn write(&mut self, parts: &[&[u8]]) {
        for part in parts {
            self.waiting.extend_from_slice(part);
        }
        if self.waiting.len() >= FULL {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        let _ = anstream::stdout().lock().write_all(&self.waiting);
        self.waiting.clear();
    }
}

pub fn line(text: &str) {
    let _ = writeln!(anstream::stdout().lock(), "{text}");
}

pub fn shutting_down() {
    anstream::eprintln!(
        "\n{DIM}Waiting for the tasks to shut down. Press Ctrl+C again to end them at once.{DIM:#}"
    );
}

pub fn error(message: &str, hint: &str) {
    anstream::eprintln!(
        "{} {message}\n{} {hint}",
        tag(ERROR, "✗", "error"),
        tag(HINT, "→", "hint")
    );
}

pub fn warning(message: &str, hint: &str) {
    anstream::eprintln!("{} {message}", tag(WARNING, "⚠", "warning"));
    if !hint.is_empty() {
        anstream::eprintln!("{} {hint}", tag(HINT, "→", "hint"));
    }
}
