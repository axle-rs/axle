use std::io::{self, IsTerminal, Write};

use anstream::{AutoStream, ColorChoice};
use anstyle::{Ansi256Color, Style};
use ratatui::crossterm::cursor::{Hide, MoveToColumn, MoveUp, Show};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::crossterm::terminal::{self, Clear, ClearType};
use ratatui::crossterm::{execute, queue};

use crate::{BLUE, BOLD, DIM, PINK, VIOLET};

const QUESTION: Style = Ansi256Color(VIOLET).on_default().bold();
const POINTER: Style = Ansi256Color(PINK).on_default().bold();
const ANSWER: Style = Ansi256Color(BLUE).on_default();
const PROBLEM: Style = Ansi256Color(PINK).on_default();

thread_local! {
    static HELP: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn helped(text: &str) {
    HELP.with(|help| *help.borrow_mut() = Some(text.to_owned()));
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub hint: String,
}

impl Choice {
    #[must_use]
    pub fn new(label: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            hint: hint.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Waiting,
    Done,
    Cancelled,
}

fn cancelling(key: &KeyEvent) -> bool {
    key.code == KeyCode::Esc
        || (key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c' | 'd')))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Selecting {
    pub chosen: usize,
    count: usize,
}

impl Selecting {
    #[must_use]
    pub(crate) fn new(count: usize, chosen: usize) -> Self {
        Self {
            chosen: chosen.min(count.saturating_sub(1)),
            count,
        }
    }

    pub(crate) fn key(&mut self, key: &KeyEvent) -> Flow {
        if cancelling(key) {
            return Flow::Cancelled;
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.chosen = self.chosen.checked_sub(1).unwrap_or(self.count - 1);
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                self.chosen = (self.chosen + 1) % self.count;
            }
            KeyCode::Home => self.chosen = 0,
            KeyCode::End => self.chosen = self.count - 1,
            KeyCode::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Waiting
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picking {
    pub at: usize,
    pub picked: Vec<bool>,
}

impl Picking {
    #[must_use]
    pub(crate) fn new(count: usize, picked: &[usize]) -> Self {
        Self {
            at: 0,
            picked: (0..count).map(|index| picked.contains(&index)).collect(),
        }
    }

    pub(crate) fn key(&mut self, key: &KeyEvent) -> Flow {
        if cancelling(key) {
            return Flow::Cancelled;
        }
        let count = self.picked.len();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.at = self.at.checked_sub(1).unwrap_or(count - 1);
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.at = (self.at + 1) % count,
            KeyCode::Home => self.at = 0,
            KeyCode::End => self.at = count - 1,
            KeyCode::Char(' ') => self.picked[self.at] = !self.picked[self.at],
            KeyCode::Char('a') => {
                let all = self.picked.iter().all(|picked| *picked);
                self.picked.fill(!all);
            }
            KeyCode::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Waiting
    }

    #[must_use]
    pub(crate) fn chosen(&self) -> Vec<usize> {
        self.picked
            .iter()
            .enumerate()
            .filter_map(|(index, picked)| picked.then_some(index))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Typing {
    pub text: String,
}

impl Typing {
    pub(crate) fn key(&mut self, key: &KeyEvent) -> Flow {
        if cancelling(key) {
            return Flow::Cancelled;
        }
        match key.code {
            KeyCode::Enter => return Flow::Done,
            KeyCode::Backspace => {
                self.text.pop();
            }
            KeyCode::Char(typed) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.text.push(typed);
            }
            _ => {}
        }
        Flow::Waiting
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Confirming {
    pub yes: bool,
}

impl Confirming {
    pub(crate) fn key(&mut self, key: &KeyEvent) -> Flow {
        if cancelling(key) {
            return Flow::Cancelled;
        }
        match key.code {
            KeyCode::Char('y' | 'Y') => {
                self.yes = true;
                return Flow::Done;
            }
            KeyCode::Char('n' | 'N') => {
                self.yes = false;
                return Flow::Done;
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Tab => self.yes = !self.yes,
            KeyCode::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Waiting
    }
}

fn coloured() -> bool {
    AutoStream::choice(&io::stderr()) != ColorChoice::Never
}

fn paint(style: Style, text: &str) -> String {
    if coloured() {
        format!("{style}{text}{style:#}")
    } else {
        text.to_owned()
    }
}

fn asked(question: &str) -> String {
    format!("{} {}", paint(QUESTION, "?"), paint(BOLD, question))
}

pub fn answered(question: &str, answer: &str) {
    anstream::eprintln!(
        "{} {} {}",
        paint(QUESTION, "✔"),
        paint(BOLD, question),
        paint(ANSWER, answer)
    );
}

struct Raw;

impl Raw {
    fn on() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let _ = execute!(io::stderr(), Hide);
        Ok(Self)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = execute!(io::stderr(), Show);
        let _ = terminal::disable_raw_mode();
    }
}

fn draw(lines: &[String], drawn: usize) -> usize {
    let mut stderr = io::stderr().lock();
    if drawn > 1 {
        let _ = queue!(stderr, MoveUp(u16::try_from(drawn - 1).unwrap_or(u16::MAX)));
    }
    let _ = queue!(stderr, MoveToColumn(0), Clear(ClearType::FromCursorDown));
    let _ = write!(stderr, "{}", lines.join("\r\n"));
    let _ = stderr.flush();
    lines.len()
}

fn pressed() -> io::Result<KeyEvent> {
    loop {
        if let Event::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
        {
            return Ok(key);
        }
    }
}

fn asking<T>(
    mut lines: impl FnMut() -> Vec<String>,
    mut key: impl FnMut(&KeyEvent) -> Flow,
    finish: impl FnOnce() -> T,
) -> Option<T> {
    let help = HELP.with(|help| help.borrow_mut().take());
    let mut lines = move || {
        let mut shown = lines();
        if let Some(help) = &help {
            shown.insert(1.min(shown.len()), paint(DIM, help));
        }
        shown
    };
    let raw = Raw::on().ok()?;
    let mut drawn = draw(&lines(), 0);
    let flow = loop {
        let Ok(pressed) = pressed() else {
            break Flow::Cancelled;
        };
        match key(&pressed) {
            Flow::Waiting => drawn = draw(&lines(), drawn),
            flow => break flow,
        }
    };
    draw(&[], drawn);
    drop(raw);
    (flow == Flow::Done).then(finish)
}

#[must_use]
pub fn interactive() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

#[must_use]
pub(crate) fn selecting_lines(
    question: &str,
    choices: &[Choice],
    state: &Selecting,
) -> Vec<String> {
    let width = choices
        .iter()
        .map(|choice| choice.label.chars().count())
        .max()
        .unwrap_or_default();
    let mut lines = vec![format!(
        "{} {}",
        asked(question),
        paint(DIM, "↑↓ to move, enter to choose")
    )];
    lines.extend(choices.iter().enumerate().map(|(index, choice)| {
        let label = format!("{:width$}", choice.label);
        let hint = if choice.hint.is_empty() {
            String::new()
        } else {
            format!("  {}", paint(DIM, &choice.hint))
        };
        if index == state.chosen {
            format!("{} {}{hint}", paint(POINTER, "❯"), paint(POINTER, &label))
        } else {
            format!("  {label}{hint}")
        }
    }));
    lines
}

#[must_use]
pub fn select(question: &str, choices: &[Choice], chosen: usize) -> Option<usize> {
    if choices.is_empty() {
        return None;
    }
    let state = std::cell::RefCell::new(Selecting::new(choices.len(), chosen));
    let picked = asking(
        || selecting_lines(question, choices, &state.borrow()),
        |key| state.borrow_mut().key(key),
        || state.borrow().chosen,
    )?;
    answered(question, &choices[picked].label);
    Some(picked)
}

#[must_use]
pub fn pick(question: &str, choices: &[Choice], picked: &[usize]) -> Option<Vec<usize>> {
    if choices.is_empty() {
        return Some(Vec::new());
    }
    let state = std::cell::RefCell::new(Picking::new(choices.len(), picked));
    let width = choices
        .iter()
        .map(|choice| choice.label.chars().count())
        .max()
        .unwrap_or_default();
    let chosen = asking(
        || {
            let state = state.borrow();
            let mut lines = vec![format!(
                "{} {}",
                asked(question),
                paint(DIM, "space to pick, a for all, enter when done")
            )];
            lines.extend(choices.iter().enumerate().map(|(index, choice)| {
                let mark = if state.picked[index] {
                    paint(POINTER, "◉")
                } else {
                    paint(DIM, "◯")
                };
                let label = format!("{:width$}", choice.label);
                let label = if index == state.at {
                    paint(POINTER, &label)
                } else {
                    label
                };
                let pointer = if index == state.at {
                    paint(POINTER, "❯")
                } else {
                    " ".to_owned()
                };
                let hint = if choice.hint.is_empty() {
                    String::new()
                } else {
                    format!("  {}", paint(DIM, &choice.hint))
                };
                format!("{pointer} {mark} {label}{hint}")
            }));
            lines
        },
        |key| state.borrow_mut().key(key),
        || state.borrow().chosen(),
    )?;
    let labels: Vec<&str> = chosen
        .iter()
        .map(|index| choices[*index].label.as_str())
        .collect();
    answered(
        question,
        &if labels.is_empty() {
            "none".to_owned()
        } else {
            labels.join(", ")
        },
    );
    Some(chosen)
}

#[must_use]
pub fn input(
    question: &str,
    default: &str,
    check: impl Fn(&str) -> Result<(), String>,
) -> Option<String> {
    let mut problem: Option<String> = None;
    let help = HELP.with(|help| help.borrow().clone());
    loop {
        if let Some(help) = &help {
            helped(help);
        }
        let state = std::cell::RefCell::new(Typing {
            text: String::new(),
        });
        let shown = problem.take();
        let typed = asking(
            || {
                let typed = &state.borrow().text;
                let shown_text = if typed.is_empty() {
                    paint(DIM, default)
                } else {
                    typed.clone()
                };
                let mut lines = vec![format!("{} {shown_text}", asked(question))];
                if let Some(problem) = &shown {
                    lines.push(paint(PROBLEM, problem));
                }
                lines
            },
            |key| state.borrow_mut().key(key),
            || state.borrow().text.clone(),
        )?;
        let value = if typed.trim().is_empty() {
            default.to_owned()
        } else {
            typed.trim().to_owned()
        };
        match check(&value) {
            Ok(()) => {
                answered(question, &value);
                return Some(value);
            }
            Err(reason) => problem = Some(reason),
        }
    }
}

#[must_use]
pub fn confirm(question: &str, default: bool) -> Option<bool> {
    let state = std::cell::Cell::new(Confirming { yes: default });
    let choice = |yes: bool, word: &str| {
        if state.get().yes == yes {
            paint(POINTER, &format!("❯ {word}"))
        } else {
            paint(DIM, &format!("  {word}"))
        }
    };
    let yes = asking(
        || {
            vec![format!(
                "{} {} {}",
                asked(question),
                choice(true, "Yes"),
                choice(false, "No")
            )]
        },
        |key| {
            let mut confirming = state.get();
            let flow = confirming.key(key);
            state.set(confirming);
            flow
        },
        || state.get().yes,
    )?;
    answered(question, if yes { "Yes" } else { "No" });
    Some(yes)
}

pub fn note(text: &str) {
    anstream::eprintln!("{}", paint(DIM, text));
}

pub fn done(text: &str) {
    anstream::eprintln!("{} {text}", paint(QUESTION, "✔"));
}

#[derive(Debug)]
pub struct Working {
    shown: bool,
}

#[must_use]
pub fn working(text: &str) -> Working {
    let shown = IsTerminal::is_terminal(&io::stderr());
    if shown {
        anstream::eprint!("{} {}", paint(DIM, "…"), paint(DIM, text));
        let _ = io::stderr().flush();
    }
    Working { shown }
}

impl Working {
    pub fn done(self, text: &str) {
        self.stop();
        done(text);
    }

    pub fn stop(self) {
        if self.shown {
            let _ = execute!(io::stderr(), MoveToColumn(0), Clear(ClearType::CurrentLine));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn selecting_wraps_around_both_ends() {
        let mut state = Selecting::new(3, 0);
        assert_eq!(state.key(&press(KeyCode::Up)), Flow::Waiting);
        assert_eq!(state.chosen, 2);
        state.key(&press(KeyCode::Down));
        assert_eq!(state.chosen, 0);
        state.key(&press(KeyCode::End));
        assert_eq!(state.chosen, 2);
        assert_eq!(state.key(&press(KeyCode::Enter)), Flow::Done);
    }

    #[test]
    fn selecting_starts_within_the_choices() {
        assert_eq!(Selecting::new(2, 9).chosen, 1);
    }

    #[test]
    fn escape_and_ctrl_c_cancel_every_question() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(Selecting::new(2, 0).key(&ctrl_c), Flow::Cancelled);
        assert_eq!(
            Typing {
                text: String::new()
            }
            .key(&press(KeyCode::Esc)),
            Flow::Cancelled
        );
        assert_eq!(Confirming { yes: true }.key(&ctrl_c), Flow::Cancelled);
    }

    #[test]
    fn picking_toggles_one_choice_or_all_of_them() {
        let mut state = Picking::new(3, &[2]);
        state.key(&press(KeyCode::Char(' ')));
        assert_eq!(state.chosen(), [0, 2]);
        state.key(&press(KeyCode::Char('a')));
        assert_eq!(state.chosen(), [0, 1, 2]);
        state.key(&press(KeyCode::Char('a')));
        assert_eq!(state.chosen(), Vec::<usize>::new());
        state.key(&press(KeyCode::Up));
        state.key(&press(KeyCode::Char(' ')));
        assert_eq!(state.chosen(), [2]);
        assert_eq!(state.key(&press(KeyCode::Enter)), Flow::Done);
    }

    #[test]
    fn typing_edits_the_answer() {
        let mut state = Typing {
            text: String::new(),
        };
        for typed in "web!".chars() {
            state.key(&press(KeyCode::Char(typed)));
        }
        state.key(&press(KeyCode::Backspace));
        assert_eq!(state.text, "web");
        assert_eq!(state.key(&press(KeyCode::Enter)), Flow::Done);
    }

    #[test]
    fn confirming_takes_y_n_and_the_arrows() {
        let mut state = Confirming { yes: true };
        state.key(&press(KeyCode::Right));
        assert!(!state.yes);
        assert_eq!(state.key(&press(KeyCode::Char('y'))), Flow::Done);
        assert!(state.yes);
    }

    #[test]
    fn the_chosen_line_is_marked() {
        let choices = [
            Choice::new("Frontend", "a web app"),
            Choice::new("Backend", ""),
        ];
        let lines = selecting_lines("What are you building?", &choices, &Selecting::new(2, 1));
        assert_eq!(lines.len(), 3);
        assert!(lines[2].contains('❯'));
        assert!(!lines[1].contains('❯'));
    }
}
