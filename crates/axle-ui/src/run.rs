use std::time::Duration;

use anstyle::{Ansi256Color, AnsiColor, Style};
use axle_config::{LogOrder, OutputLogs};
use axle_run::{CacheSource, Event, Failure, InputProblem, Status, Summary};

use super::{BLUE, BOLD, DIM, Output, PINK, VIOLET, error, line};

const COLORS: [Ansi256Color; 6] = [
    Ansi256Color(PINK),
    Ansi256Color(VIOLET),
    Ansi256Color(BLUE),
    Ansi256Color(218),
    Ansi256Color(183),
    Ansi256Color(117),
];
const PASSED: Style = AnsiColor::Green.on_default().bold();
const UNDECLARED_INPUT: &str =
    "Add it to the task's inputs in axle.toml, so that changing it runs the task again.";
const NEEDS_MORE_INPUTS: &str =
    "Its output from that run is above. Add the files it needs to the task's inputs in axle.toml.";
const DIFFERENT_OUTPUT: &str = "Add the files it's made from to the task's inputs in axle.toml, or make the task write the same file every time.";

#[derive(Debug)]
pub struct RunPrinter {
    labels: Vec<String>,
    order: LogOrder,
    logs: OutputLogs,
    held: Vec<Vec<u8>>,
    hits: Vec<bool>,
    output: Output,
}

impl RunPrinter {
    #[must_use]
    pub fn new(tasks: &[String], order: LogOrder, logs: OutputLogs) -> Self {
        Self {
            labels: padded(tasks)
                .zip(COLORS.iter().cycle())
                .map(|(task, color)| {
                    let style = color.on_default();
                    format!("{style}{task}{style:#}  ")
                })
                .collect(),
            order,
            logs,
            held: vec![Vec::new(); tasks.len()],
            hits: vec![false; tasks.len()],
            output: Output::default(),
        }
    }

    pub fn print(&mut self, event: &Event) {
        match event {
            Event::TaskStarted {
                place,
                hash: Some(hash),
                ..
            } if self.logs == OutputLogs::HashOnly => {
                let text = format!("{DIM}hash {}{DIM:#}", short(hash));
                self.show(*place, text.as_bytes());
            }
            Event::TaskReady { place, .. } if self.shows_all() => {
                let text = format!("{DIM}ready{DIM:#}");
                self.show(*place, text.as_bytes());
            }
            Event::CacheHit {
                place,
                hash,
                source,
                ..
            } => {
                self.hits[*place] = true;
                if matches!(self.logs, OutputLogs::Full | OutputLogs::NewOnly) {
                    let found = match source {
                        CacheSource::Local => "cached",
                        CacheSource::Remote => "cached remotely",
                    };
                    let text = format!("{DIM}{found}, replaying output ({}){DIM:#}", short(hash));
                    self.show(*place, text.as_bytes());
                }
            }
            Event::Warning {
                task,
                message,
                hint,
                ..
            } => {
                self.output.flush();
                match task {
                    Some(task) => super::warning(&format!("{task}: {message}"), hint),
                    None => super::warning(message, hint),
                }
            }
            Event::InputWarning {
                task, reason, file, ..
            } => {
                self.output.flush();
                let (message, hint) = input_warning(task, *reason, file.as_deref());
                super::warning(&message, hint);
            }
            Event::Output { place, line, .. } => match self.logs {
                OutputLogs::None | OutputLogs::HashOnly => {}
                OutputLogs::NewOnly if self.hits[*place] => {}
                _ => self.show(*place, line),
            },
            Event::TaskFinished { place, status, .. } => {
                let held = std::mem::take(&mut self.held[*place]);
                if self.shows_all() || *status == Status::Failed {
                    self.output.write(&[&held]);
                }
            }
            _ => {}
        }
    }

    const fn shows_all(&self) -> bool {
        matches!(
            self.logs,
            OutputLogs::Full | OutputLogs::NewOnly | OutputLogs::HashOnly
        )
    }

    fn show(&mut self, place: usize, text: &[u8]) {
        let label = self.labels[place].as_bytes();
        if self.shows_all() && self.order == LogOrder::Stream {
            self.output.write(&[label, text, b"\n"]);
        } else {
            let held = &mut self.held[place];
            for part in [label, text, b"\n"] {
                held.extend_from_slice(part);
            }
        }
    }

    pub fn flush(&mut self) {
        self.output.flush();
    }
}

#[must_use]
pub fn rerun_hint(task: &str) -> String {
    format!("Run axle run {task} --only to see it by itself.")
}

pub(crate) fn padded(tasks: &[String]) -> impl Iterator<Item = String> {
    let width = tasks
        .iter()
        .map(|task| task.chars().count())
        .max()
        .unwrap_or(0);
    tasks.iter().map(move |task| format!("{task:<width$}"))
}

pub(crate) fn failed(failure: &Failure) -> String {
    format!(
        "{} failed with exit code {}",
        failure.task, failure.exit_code
    )
}

pub(crate) fn closing(summary: &Summary) -> String {
    format!(
        "{BOLD}{}{BOLD:#} in {}{}",
        totals(summary),
        duration(summary.duration),
        from_cache(summary)
    )
}

pub fn run_summary(summary: &Summary, hint: &dyn Fn(&str) -> String) {
    for failure in &summary.failures {
        error(&failed(failure), &hint(&failure.task.to_string()));
    }
    let succeeded = summary.failed == 0 && summary.skipped == 0 && !summary.interrupted;
    let closing = closing(summary);
    line(&format!(
        "\n{}",
        if succeeded { passed(&closing) } else { closing }
    ));
}

#[must_use]
pub fn passed(text: &str) -> String {
    if super::coloured() {
        format!("{PASSED}✓{PASSED:#} {text}")
    } else {
        text.to_owned()
    }
}

fn from_cache(summary: &Summary) -> String {
    let saved = duration(summary.saved);
    match summary.cached {
        0 => String::new(),
        cached if cached == summary.passed && cached > 1 => {
            format!(", all {cached} from the cache, saving {saved}")
        }
        cached => format!(", {cached} from the cache, saving {saved}"),
    }
}

fn totals(summary: &Summary) -> String {
    if summary.interrupted && summary.passed == 0 && summary.failed == 0 {
        let tasks = if summary.skipped == 1 {
            "task"
        } else {
            "tasks"
        };
        return format!("Stopped {} {tasks}", summary.skipped);
    }
    let tasks = if summary.passed == 1 { "task" } else { "tasks" };
    let start = if summary.interrupted { "Stopped: " } else { "" };
    let mut parts = vec![format!("{start}{} {tasks} passed", summary.passed)];
    if summary.failed > 0 {
        parts.push(format!("{} failed", summary.failed));
    }
    if summary.skipped > 0 {
        parts.push(format!("{} didn't run to the end", summary.skipped));
    }
    parts.join(", ")
}

fn input_warning(task: &str, reason: InputProblem, file: Option<&str>) -> (String, &'static str) {
    let file = file.unwrap_or_default();
    match reason {
        InputProblem::Read => (
            format!("{task}: read {file}, which isn't among its inputs"),
            UNDECLARED_INPUT,
        ),
        InputProblem::Failed => (
            format!("{task}: failed when given only its inputs"),
            NEEDS_MORE_INPUTS,
        ),
        InputProblem::Differs => (
            format!("{task}: wrote a different {file} when given only its inputs"),
            DIFFERENT_OUTPUT,
        ),
    }
}

fn short(hash: &str) -> &str {
    hash.get(..8).unwrap_or(hash)
}

#[must_use]
pub fn duration(time: Duration) -> String {
    let seconds = time.as_secs();
    if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else if seconds >= 1 {
        format!("{:.1}s", time.as_secs_f64())
    } else {
        format!("{}ms", time.as_millis())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axle_run::Summary;

    use super::{duration, totals};

    #[test]
    fn says_when_a_run_was_interrupted() {
        let mut summary = Summary {
            passed: 1,
            cached: 0,
            saved: Duration::ZERO,
            failed: 0,
            skipped: 2,
            duration: Duration::ZERO,
            failures: Vec::new(),
            interrupted: false,
        };
        assert_eq!(totals(&summary), "1 task passed, 2 didn't run to the end");
        summary.interrupted = true;
        assert_eq!(
            totals(&summary),
            "Stopped: 1 task passed, 2 didn't run to the end"
        );
        summary.passed = 0;
        summary.skipped = 1;
        assert_eq!(totals(&summary), "Stopped 1 task");
    }

    #[test]
    fn shows_durations_in_the_closest_unit() {
        assert_eq!(duration(Duration::from_millis(812)), "812ms");
        assert_eq!(duration(Duration::from_millis(4210)), "4.2s");
        assert_eq!(duration(Duration::from_secs(125)), "2m 5s");
    }
}
