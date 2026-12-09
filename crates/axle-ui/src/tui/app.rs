use std::fmt;
use std::num::NonZeroU16;
use std::time::Duration;

use axle_run::{Control, Event, Size, Status, history, transcript};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const SCROLLBACK: usize = 10_000;
pub(crate) const PINS: usize = 4;
const RESTARTED: &[u8] = b"\x1b[2m-- restarted --\x1b[0m\r\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub name: String,
    pub description: Option<String>,
    pub persistent: bool,
    pub interactive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Running,
    Cached,
    Passed,
    Failed,
    Stopped,
    Skipped,
}

impl State {
    pub(crate) const fn done(self) -> bool {
        !matches!(self, Self::Waiting | Self::Running)
    }

    const fn section(self) -> Section {
        match self {
            Self::Running => Section::Running,
            Self::Failed => Section::Failed,
            Self::Waiting => Section::Waiting,
            Self::Cached | Self::Passed | Self::Stopped | Self::Skipped => Section::Done,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Running,
    Failed,
    Done,
    Waiting,
}

impl Section {
    const ALL: [Self; 4] = [Self::Running, Self::Failed, Self::Done, Self::Waiting];

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Failed => "Failed",
            Self::Done => "Done",
            Self::Waiting => "Waiting",
        }
    }
}

pub(crate) struct Task {
    pub(crate) planned: Planned,
    pub(crate) state: State,
    pub(crate) ready: bool,
    pub(crate) began: Option<Duration>,
    pub(crate) took: Option<Duration>,
    pub(crate) screen: vt100::Parser,
    pub(crate) scroll: usize,
}

impl Task {
    fn restarted(&mut self) {
        self.screen.process(RESTARTED);
        let row = self.screen.screen().cursor_position().0;
        if row > 0 {
            self.screen.process(format!("\x1b[{row}S\x1b[H").as_bytes());
            if self.scroll > 0 {
                self.scroll += usize::from(row);
            }
        }
    }
}

impl fmt::Debug for Task {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Task")
            .field("planned", &self.planned)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Search(String),
    Typing(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) query: String,
    pub(crate) place: usize,
    pub(crate) rows: Vec<usize>,
    pub(crate) current: usize,
}

#[derive(Debug)]
pub struct App {
    pub(crate) title: String,
    pub(crate) tasks: Vec<Task>,
    pub(crate) order: Vec<usize>,
    pub(crate) started: usize,
    pub(crate) selected: usize,
    pub(crate) pinned: Vec<usize>,
    pub(crate) mode: Mode,
    pub(crate) found: Option<Found>,
    pub(crate) now: Duration,
    pub(crate) ended: Option<Duration>,
    pub(crate) size: Size,
    pub(crate) finished: bool,
}

impl App {
    #[must_use]
    pub fn new(title: String, planned: Vec<Planned>, size: Size) -> Self {
        Self {
            title,
            order: (0..planned.len()).collect(),
            tasks: planned
                .into_iter()
                .map(|planned| Task {
                    planned,
                    state: State::Waiting,
                    ready: false,
                    began: None,
                    took: None,
                    screen: parser(size),
                    scroll: 0,
                })
                .collect(),
            started: 0,
            selected: 0,
            pinned: Vec::new(),
            mode: Mode::Normal,
            found: None,
            now: Duration::ZERO,
            ended: None,
            size,
            finished: false,
        }
    }

    #[must_use]
    pub fn sections(&self) -> Vec<(Section, Vec<usize>)> {
        Section::ALL
            .into_iter()
            .map(|section| {
                let places = self
                    .order
                    .iter()
                    .copied()
                    .filter(|&place| self.tasks[place].state.section() == section)
                    .collect::<Vec<_>>();
                (section, places)
            })
            .filter(|(_, places)| !places.is_empty())
            .collect()
    }

    fn shown(&self) -> Vec<usize> {
        self.sections()
            .into_iter()
            .flat_map(|(_, places)| places)
            .collect()
    }

    #[must_use]
    pub fn elapsed(&self) -> Duration {
        self.ended.unwrap_or(self.now)
    }

    pub(crate) fn transcript(&self, place: usize) -> Vec<String> {
        transcript(self.tasks[place].screen.screen())
    }

    #[must_use]
    pub fn longest(&self) -> usize {
        longest(self.tasks.iter().map(|task| &task.planned))
    }

    #[must_use]
    pub const fn finished(&self) -> bool {
        self.finished
    }

    #[must_use]
    pub fn state(&self, place: usize) -> State {
        self.tasks[place].state
    }

    #[must_use]
    pub const fn mode(&self) -> &Mode {
        &self.mode
    }

    #[must_use]
    pub fn selected(&self) -> &str {
        &self.tasks[self.selected].planned.name
    }

    #[must_use]
    pub fn order(&self) -> Vec<&str> {
        self.shown()
            .into_iter()
            .map(|place| self.tasks[place].planned.name.as_str())
            .collect()
    }

    pub const fn tick(&mut self, now: Duration) {
        self.now = now;
    }

    pub fn event(&mut self, event: &Event) {
        match event {
            Event::TaskStarted { place, at, .. } => {
                let task = &mut self.tasks[*place];
                task.state = State::Running;
                task.ready = false;
                task.began = Some(*at);
                task.took = None;
                if let Some(position) = self.order.iter().position(|other| other == place)
                    && position >= self.started
                {
                    self.order.remove(position);
                    self.order.insert(self.started, *place);
                    self.started += 1;
                }
            }
            Event::TaskReady { place, .. } => self.tasks[*place].ready = true,
            Event::CacheHit { place, .. } => self.tasks[*place].state = State::Cached,
            Event::TaskRestarted { place, .. } => self.tasks[*place].restarted(),
            Event::Output { place, line, .. } => {
                let task = &mut self.tasks[*place];
                task.screen.process(line);
                task.screen.process(b"\r\n");
                if task.scroll > 0 {
                    task.scroll += 1;
                }
            }
            Event::TaskFinished {
                place,
                status,
                duration,
                ..
            } => {
                let task = &mut self.tasks[*place];
                task.took = Some(*duration);
                task.state = match status {
                    Status::Passed if task.state == State::Cached => State::Cached,
                    Status::Passed => State::Passed,
                    Status::Cached => State::Cached,
                    Status::Failed => State::Failed,
                    Status::Stopped => State::Stopped,
                };
                if self.mode == Mode::Typing(*place) {
                    self.mode = Mode::Normal;
                }
            }
            Event::TaskSkipped { place, .. } => self.tasks[*place].state = State::Skipped,
            Event::RunFinished { .. } => {
                self.finished = true;
                self.ended.get_or_insert(self.now);
            }
            _ => {}
        }
    }

    pub fn resize(&mut self, size: Size) -> Option<Control> {
        if size == self.size {
            return None;
        }
        self.size = size;
        let (rows, columns) = dimensions(size);
        for task in &mut self.tasks {
            task.screen.screen_mut().set_size(rows, columns);
        }
        Some(Control::Resize(size))
    }

    pub fn scroll(&mut self, up: bool, rows: usize) {
        let task = &mut self.tasks[self.selected];
        task.scroll = if up {
            task.scroll
                .saturating_add(rows)
                .min(task.screen.screen().scrollback_len())
        } else {
            task.scroll.saturating_sub(rows)
        };
    }

    pub fn key(&mut self, key: KeyEvent) -> Option<Control> {
        match self.mode.clone() {
            Mode::Normal => self.normal(key),
            Mode::Search(query) => self.search(query, key),
            Mode::Typing(place) => self.typing(place, key),
        }
    }

    fn normal(&mut self, key: KeyEvent) -> Option<Control> {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let place = self.selected;
        let task = &self.tasks[place];
        match key.code {
            KeyCode::Char('c') if control => return Some(Control::Stop),
            KeyCode::Char('q') => return Some(Control::Stop),
            KeyCode::Up | KeyCode::Char('k') => self.step(false),
            KeyCode::Down | KeyCode::Char('j') => self.step(true),
            KeyCode::PageUp => self.scroll(true, usize::from(self.size.rows / 2)),
            KeyCode::PageDown => self.scroll(false, usize::from(self.size.rows / 2)),
            KeyCode::Char('/') => self.mode = Mode::Search(String::new()),
            KeyCode::Char('n') => self.next_match(true),
            KeyCode::Char('N') => self.next_match(false),
            KeyCode::Esc => self.found = None,
            KeyCode::Char('p') => self.pin(place),
            KeyCode::Char('r') if task.planned.persistent && task.state == State::Running => {
                return Some(Control::Restart(place));
            }
            KeyCode::Enter if task.planned.interactive && task.state == State::Running => {
                self.tasks[place].scroll = 0;
                self.mode = Mode::Typing(place);
            }
            _ => {}
        }
        None
    }

    fn step(&mut self, forward: bool) {
        let shown = self.shown();
        let position = shown
            .iter()
            .position(|&place| place == self.selected)
            .unwrap_or_default();
        let next = if forward {
            (position + 1).min(shown.len() - 1)
        } else {
            position.saturating_sub(1)
        };
        self.selected = shown[next];
    }

    fn pin(&mut self, place: usize) {
        if let Some(position) = self.pinned.iter().position(|&other| other == place) {
            self.pinned.remove(position);
        } else if self.pinned.len() < PINS {
            self.pinned.push(place);
        }
    }

    fn search(&mut self, mut query: String, key: KeyEvent) -> Option<Control> {
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return Some(Control::Stop);
            }
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Enter => {
                self.mode = Mode::Normal;
                self.find(query);
            }
            KeyCode::Backspace => {
                query.pop();
                self.mode = Mode::Search(query);
            }
            KeyCode::Char(letter) => {
                query.push(letter);
                self.mode = Mode::Search(query);
            }
            _ => {}
        }
        None
    }

    fn find(&mut self, query: String) {
        if query.is_empty() {
            self.found = None;
            return;
        }
        let place = self.selected;
        let needle = query.to_lowercase();
        let rows: Vec<usize> = history(&mut self.tasks[place].screen)
            .iter()
            .enumerate()
            .filter(|(_, row)| row.to_lowercase().contains(&needle))
            .map(|(row, _)| row)
            .collect();
        let current = rows.len().saturating_sub(1);
        self.found = Some(Found {
            query,
            place,
            rows,
            current,
        });
        self.show_match();
    }

    fn next_match(&mut self, forward: bool) {
        if let Some(found) = &mut self.found
            && !found.rows.is_empty()
        {
            let count = found.rows.len();
            found.current = if forward {
                (found.current + 1) % count
            } else {
                (found.current + count - 1) % count
            };
            self.show_match();
        }
    }

    fn show_match(&mut self) {
        let Some(found) = &self.found else {
            return;
        };
        let Some(&row) = found.rows.get(found.current) else {
            return;
        };
        let place = found.place;
        self.selected = place;
        let task = &mut self.tasks[place];
        task.scroll = task.screen.screen().scrollback_len().saturating_sub(row);
    }

    fn typing(&mut self, place: usize, key: KeyEvent) -> Option<Control> {
        if key.code == KeyCode::Char('z') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.mode = Mode::Normal;
            return None;
        }
        let bytes = bytes(key)?;
        Some(Control::Input(place, bytes))
    }
}

pub(crate) fn longest<'a>(tasks: impl Iterator<Item = &'a Planned>) -> usize {
    tasks
        .map(|task| task.name.chars().count())
        .max()
        .unwrap_or_default()
}

fn parser(size: Size) -> vt100::Parser {
    let (rows, columns) = dimensions(size);
    vt100::Parser::new(rows, columns, SCROLLBACK)
}

fn dimensions(size: Size) -> (NonZeroU16, NonZeroU16) {
    (
        NonZeroU16::new(size.rows).unwrap_or(NonZeroU16::MIN),
        NonZeroU16::new(size.columns).unwrap_or(NonZeroU16::MIN),
    )
}

fn bytes(key: KeyEvent) -> Option<Vec<u8>> {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    Some(match key.code {
        KeyCode::Char(letter) if control && letter.is_ascii_alphabetic() => {
            vec![(letter.to_ascii_lowercase() as u8) & 0x1f]
        }
        KeyCode::Char(letter) => letter.to_string().into_bytes(),
        KeyCode::Enter => b"\r".to_vec(),
        KeyCode::Backspace => vec![0x7f],
        KeyCode::Tab => b"\t".to_vec(),
        KeyCode::Esc => vec![0x1b],
        KeyCode::Up => b"\x1b[A".to_vec(),
        KeyCode::Down => b"\x1b[B".to_vec(),
        KeyCode::Right => b"\x1b[C".to_vec(),
        KeyCode::Left => b"\x1b[D".to_vec(),
        KeyCode::Home => b"\x1b[H".to_vec(),
        KeyCode::End => b"\x1b[F".to_vec(),
        KeyCode::Delete => b"\x1b[3~".to_vec(),
        _ => return None,
    })
}
