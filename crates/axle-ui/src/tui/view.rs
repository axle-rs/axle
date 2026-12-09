use std::time::Duration;

use axle_run::Size;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding, Paragraph};

use super::app::{App, Mode, PINS, Section, State, Task};
use crate::{BLUE, PINK, VIOLET};

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const FRAME: u128 = 80;
const SIDE_BY_SIDE: u16 = 60;
const BAR: usize = 16;
const KEY: Style = Style::new()
    .bg(Color::Indexed(238))
    .fg(Color::White)
    .add_modifier(Modifier::BOLD);
const BORDER: Style = Style::new().fg(Color::DarkGray);
const MUTED: Style = Style::new().fg(Color::DarkGray);
const TITLE: Style = Style::new().add_modifier(Modifier::BOLD);
const SELECTED: Style = Style::new().bg(Color::Indexed(236));
const MATCH: Style = Style::new().bg(Color::Indexed(PINK)).fg(Color::Black);

struct Areas {
    header: Rect,
    list: Rect,
    output: Rect,
    footer: Rect,
}

fn areas(area: Rect, longest: usize) -> Areas {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);
    let wanted = u16::try_from(longest + 14).unwrap_or(u16::MAX);
    let width = wanted.clamp(20, (body.width / 2).max(20)).min(body.width);
    let [list, output] =
        Layout::horizontal([Constraint::Length(width), Constraint::Fill(1)]).areas(body);
    Areas {
        header,
        list,
        output: overlapping(output, Direction::Horizontal),
        footer,
    }
}

#[must_use]
pub fn output_size(area: Rect, longest: usize) -> Size {
    let inner = pane_block().inner(areas(area, longest).output);
    Size {
        rows: inner.height.max(1),
        columns: inner.width.max(1),
    }
}

pub fn draw(frame: &mut Frame<'_>, app: &mut App) {
    let areas = areas(frame.area(), app.longest());
    header(frame, app, areas.header);
    list(frame, app, areas.list);
    let mut boxes = vec![areas.list];
    let selected = panes(frame, app, areas.output, &mut boxes);
    join(frame.buffer_mut(), &boxes, selected);
    footer(frame, app, areas.footer);
}

fn overlapping(area: Rect, direction: Direction) -> Rect {
    match direction {
        Direction::Horizontal if area.x > 0 => Rect {
            x: area.x - 1,
            width: area.width + 1,
            ..area
        },
        Direction::Vertical if area.y > 0 => Rect {
            y: area.y - 1,
            height: area.height + 1,
            ..area
        },
        _ => area,
    }
}

const LINES: &str = "─│╭╮╰╯├┤┬┴┼";

const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const UP: u8 = 4;
const DOWN: u8 = 8;

#[derive(Clone, Copy, Default)]
struct Ends(u8);

impl Ends {
    fn add(&mut self, area: Rect, x: u16, y: u16) {
        if area.width < 2 || area.height < 2 {
            return;
        }
        let (left, top) = (area.x, area.y);
        let (right, bottom) = (area.right() - 1, area.bottom() - 1);
        if (y == top || y == bottom) && (left..=right).contains(&x) {
            if x > left {
                self.0 |= LEFT;
            }
            if x < right {
                self.0 |= RIGHT;
            }
        }
        if (x == left || x == right) && (top..=bottom).contains(&y) {
            if y > top {
                self.0 |= UP;
            }
            if y < bottom {
                self.0 |= DOWN;
            }
        }
    }

    const fn symbol(self) -> Option<&'static str> {
        const ACROSS: u8 = LEFT | RIGHT;
        const DOWNWARD: u8 = UP | DOWN;
        const TOP_LEFT: u8 = RIGHT | DOWN;
        const TOP_RIGHT: u8 = LEFT | DOWN;
        const BOTTOM_LEFT: u8 = RIGHT | UP;
        const BOTTOM_RIGHT: u8 = LEFT | UP;
        const TOP: u8 = ACROSS | DOWN;
        const BOTTOM: u8 = ACROSS | UP;
        const START: u8 = DOWNWARD | RIGHT;
        const END: u8 = DOWNWARD | LEFT;
        Some(match self.0 {
            0 => return None,
            LEFT | RIGHT | ACROSS => "─",
            UP | DOWN | DOWNWARD => "│",
            TOP_LEFT => "╭",
            TOP_RIGHT => "╮",
            BOTTOM_LEFT => "╰",
            BOTTOM_RIGHT => "╯",
            TOP => "┬",
            BOTTOM => "┴",
            START => "├",
            END => "┤",
            _ => "┼",
        })
    }
}

fn edge(area: Rect) -> impl Iterator<Item = (u16, u16)> {
    let (right, bottom) = (
        area.right().saturating_sub(1),
        area.bottom().saturating_sub(1),
    );
    let across = (area.x..area.right()).flat_map(move |x| [(x, area.y), (x, bottom)]);
    let down = (area.y..area.bottom()).flat_map(move |y| [(area.x, y), (right, y)]);
    across.chain(down)
}

fn join(buffer: &mut Buffer, boxes: &[Rect], selected: Option<Rect>) {
    for &area in boxes {
        for (x, y) in edge(area) {
            let Some(cell) = buffer.cell_mut((x, y)) else {
                continue;
            };
            if !LINES.contains(cell.symbol()) {
                continue;
            }
            let mut ends = Ends::default();
            for &other in boxes {
                ends.add(other, x, y);
            }
            if let Some(symbol) = ends.symbol() {
                cell.set_symbol(symbol);
            }
        }
    }
    if let Some(area) = selected {
        for (x, y) in edge(area) {
            if let Some(cell) = buffer.cell_mut((x, y))
                && LINES.contains(cell.symbol())
            {
                cell.set_fg(Color::Indexed(VIOLET));
            }
        }
    }
}

fn header(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let count = |state: State| app.tasks.iter().filter(|task| task.state == state).count();
    let total = app.tasks.len();
    let done = app.tasks.iter().filter(|task| task.state.done()).count();
    let (cached, failed) = (count(State::Cached), count(State::Failed));
    let filled = (done * BAR).checked_div(total).unwrap_or(BAR);
    let bar_colour = if failed > 0 {
        Color::Red
    } else if app.finished {
        Color::Green
    } else {
        Color::Indexed(VIOLET)
    };
    let mut spans = vec![
        Span::styled("━".repeat(filled), Style::new().fg(bar_colour)),
        Span::styled("─".repeat(BAR - filled), MUTED),
        Span::styled(format!(" {done}/{total}"), TITLE),
    ];
    if cached > 0 {
        spans.push(Span::styled(
            format!(" · {cached} cached"),
            Style::new().fg(Color::Indexed(BLUE)),
        ));
    }
    if failed > 0 {
        spans.push(Span::styled(
            format!(" · {failed} failed"),
            Style::new().fg(Color::Red),
        ));
    }
    spans.push(Span::styled(
        format!(" · {} ", seconds(app.elapsed())),
        MUTED,
    ));
    let right = Line::from(spans);
    let [title, progress] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(u16::try_from(right.width()).unwrap_or(u16::MAX)),
    ])
    .areas(area);
    let (command, rest) = app
        .title
        .split_once(' ')
        .unwrap_or((app.title.as_str(), ""));
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(format!(" {command} "), TITLE.fg(Color::Indexed(VIOLET))),
            Span::styled(rest.to_owned(), TITLE),
        ])),
        title,
    );
    frame.render_widget(Paragraph::new(right), progress);
}

enum Row {
    Heading(Section, usize),
    Task(usize),
}

fn rows(app: &App) -> Vec<Row> {
    app.sections()
        .into_iter()
        .flat_map(|(section, places)| {
            std::iter::once(Row::Heading(section, places.len()))
                .chain(places.into_iter().map(Row::Task))
        })
        .collect()
}

fn list(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let block = pane_block()
        .border_style(BORDER)
        .title(Span::styled(" Tasks ", TITLE));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let rows = rows(app);
    let height = usize::from(inner.height);
    let position = rows
        .iter()
        .position(|row| matches!(row, Row::Task(place) if *place == app.selected))
        .unwrap_or_default();
    let first = (position + 1).saturating_sub(height);
    for (line, row) in rows.iter().skip(first).take(height).enumerate() {
        let line_area = Rect {
            y: inner.y + u16::try_from(line).unwrap_or_default(),
            height: 1,
            ..inner
        };
        match *row {
            Row::Heading(section, count) => {
                let heading = Line::from(vec![
                    Span::styled(section.title(), TITLE.fg(section_colour(section))),
                    Span::styled(format!(" {count}"), MUTED),
                ]);
                frame.render_widget(Paragraph::new(heading), line_area);
            }
            Row::Task(place) => task_row(frame, app, place, line_area),
        }
    }
}

fn task_row(frame: &mut Frame<'_>, app: &App, place: usize, area: Rect) {
    let task = &app.tasks[place];
    let (icon, colour) = icon(task, app.now);
    let status = status(task, app.now);
    let pin = if app.pinned.contains(&place) {
        "◆ "
    } else {
        ""
    };
    let width = usize::from(area.width);
    let used = 3 + pin.chars().count() + status.chars().count();
    let name: String = task
        .planned
        .name
        .chars()
        .take(width.saturating_sub(used + 1))
        .collect();
    let gap = width.saturating_sub(used + name.chars().count()).max(1);
    let selected = place == app.selected;
    let name_style = if selected {
        TITLE.fg(Color::Indexed(VIOLET))
    } else if task.state.done() {
        MUTED
    } else {
        Style::new()
    };
    let line = Line::from(vec![
        Span::styled(format!(" {icon} "), Style::new().fg(colour)),
        Span::styled(pin, Style::new().fg(Color::Indexed(PINK))),
        Span::styled(name, name_style),
        Span::raw(" ".repeat(gap)),
        Span::styled(status, Style::new().fg(status_colour(task))),
    ]);
    let style = if selected { SELECTED } else { Style::new() };
    frame.render_widget(Paragraph::new(line).style(style), area);
}

const fn section_colour(section: Section) -> Color {
    match section {
        Section::Running => Color::Indexed(VIOLET),
        Section::Failed => Color::Red,
        Section::Done => Color::Green,
        Section::Waiting => Color::DarkGray,
    }
}

fn icon(task: &Task, now: Duration) -> (&'static str, Color) {
    match task.state {
        State::Waiting => ("·", Color::DarkGray),
        State::Running => {
            let tick = now.as_millis() / FRAME;
            let frame = usize::try_from(tick % 10).unwrap_or_default();
            (SPINNER[frame], Color::Indexed(VIOLET))
        }
        State::Cached => ("✓", Color::Indexed(BLUE)),
        State::Passed => ("✓", Color::Green),
        State::Failed => ("✗", Color::Red),
        State::Stopped => ("■", Color::DarkGray),
        State::Skipped => ("○", Color::DarkGray),
    }
}

fn status(task: &Task, now: Duration) -> String {
    match task.state {
        State::Waiting => String::new(),
        State::Skipped => "skipped".to_owned(),
        State::Cached => "cached".to_owned(),
        State::Running if task.ready => "ready".to_owned(),
        State::Running => seconds(now.saturating_sub(task.began.unwrap_or(now))),
        State::Passed | State::Failed | State::Stopped => task.took.map_or_default(seconds),
    }
}

fn status_colour(task: &Task) -> Color {
    match task.state {
        State::Cached => Color::Indexed(BLUE),
        State::Running if task.ready => Color::Green,
        State::Failed => Color::Red,
        _ => Color::DarkGray,
    }
}

fn seconds(time: Duration) -> String {
    let seconds = time.as_secs();
    if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{:.1}s", time.as_secs_f64())
    }
}

fn panes(frame: &mut Frame<'_>, app: &mut App, area: Rect, boxes: &mut Vec<Rect>) -> Option<Rect> {
    let mut shown = app.pinned.clone();
    if !shown.contains(&app.selected) {
        shown.truncate(PINS - 1);
        shown.push(app.selected);
    }
    let count = u16::try_from(shown.len()).unwrap_or(1);
    let direction = if area.width / count >= SIDE_BY_SIDE {
        Direction::Horizontal
    } else {
        Direction::Vertical
    };
    let parts = Layout::default()
        .direction(direction)
        .constraints(shown.iter().map(|_| Constraint::Fill(1)))
        .split(area);
    let mut selected = None;
    for (index, (&place, &part)) in shown.iter().zip(parts.iter()).enumerate() {
        let part = if index == 0 {
            part
        } else {
            overlapping(part, direction)
        };
        pane(frame, app, place, part);
        boxes.push(part);
        if place == app.selected {
            selected = Some(part);
        }
    }
    selected
}

fn pane(frame: &mut Frame<'_>, app: &mut App, place: usize, area: Rect) {
    let selected = place == app.selected;
    let task = &mut app.tasks[place];
    let border = if selected {
        BORDER.fg(Color::Indexed(VIOLET))
    } else {
        BORDER
    };
    let mut title = vec![Span::styled(format!(" {} ", task.planned.name), TITLE)];
    if selected && let Some(description) = &task.planned.description {
        title.push(Span::styled(format!("{description} "), MUTED));
    }
    let block = pane_block().border_style(border).title(Line::from(title));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let query = app
        .found
        .as_ref()
        .filter(|found| found.place == place)
        .map(|found| found.query.to_lowercase());
    screen(frame.buffer_mut(), task, inner, query.as_deref());
}

fn pane_block() -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .padding(Padding::horizontal(1))
}

fn screen(buffer: &mut Buffer, task: &mut Task, area: Rect, query: Option<&str>) {
    let parser = task.screen.screen_mut();
    parser.set_scrollback(task.scroll);
    let (rows, columns) = parser.size();
    let (rows, columns) = (rows.get(), columns.get());
    let first = if task.scroll > 0 {
        0
    } else {
        let cursor = parser.cursor_position().0;
        (cursor + 1).saturating_sub(area.height)
    };
    for row in 0..area.height.min(rows.saturating_sub(first)) {
        for column in 0..area.width.min(columns) {
            let Some(cell) = parser.cell(first + row, column) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            let target = &mut buffer[(area.x + column, area.y + row)];
            let symbol = cell.contents();
            target.set_symbol(if symbol.is_empty() { " " } else { symbol });
            target.set_style(style(cell));
        }
        if let Some(query) = query {
            highlight(
                buffer,
                parser,
                first + row,
                Rect {
                    y: area.y + row,
                    height: 1,
                    ..area
                },
                query,
            );
        }
    }
    parser.set_scrollback(0);
}

fn highlight(buffer: &mut Buffer, screen: &vt100::Screen, row: u16, area: Rect, query: &str) {
    let Some(text) = screen.rows(0, area.width).nth(usize::from(row)) else {
        return;
    };
    let lower = text.to_lowercase();
    let length = query.chars().count();
    for (start, _) in lower.match_indices(query) {
        let column = lower[..start].chars().count();
        for offset in 0..length {
            if let Ok(column) = u16::try_from(column + offset)
                && column < area.width
            {
                buffer[(area.x + column, area.y)].set_style(MATCH);
            }
        }
    }
}

fn style(cell: &vt100::Cell) -> Style {
    let mut style = Style::new()
        .fg(colour(cell.fgcolor()))
        .bg(colour(cell.bgcolor()));
    for (on, modifier) in [
        (cell.bold(), Modifier::BOLD),
        (cell.dim(), Modifier::DIM),
        (cell.italic(), Modifier::ITALIC),
        (cell.underline(), Modifier::UNDERLINED),
        (cell.inverse(), Modifier::REVERSED),
    ] {
        if on {
            style = style.add_modifier(modifier);
        }
    }
    style
}

const fn colour(colour: vt100::Color) -> Color {
    match colour {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(index) => Color::Indexed(index),
        vt100::Color::Rgb(red, green, blue) => Color::Rgb(red, green, blue),
    }
}

fn footer(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let line = match &app.mode {
        Mode::Search(query) => Line::from(vec![
            Span::styled(" /", TITLE),
            Span::raw(query.clone()),
            Span::styled("  enter find  esc cancel", MUTED),
        ]),
        Mode::Typing(place) => Line::from(vec![
            Span::styled(" typing into ", MUTED),
            Span::styled(app.tasks[*place].planned.name.clone(), TITLE),
            Span::styled("  ctrl+z to stop typing", MUTED),
        ]),
        Mode::Normal => {
            let mut spans = Vec::new();
            if let Some(found) = &app.found {
                let text = if found.rows.is_empty() {
                    format!(" no match for {} ", found.query)
                } else {
                    format!(" match {} of {} ", found.current + 1, found.rows.len())
                };
                spans.push(Span::styled(text, TITLE));
            }
            for (key, what) in keys(app) {
                spans.push(Span::raw(" "));
                spans.push(Span::styled(format!(" {key} "), KEY));
                spans.push(Span::styled(format!(" {what} "), MUTED));
            }
            Line::from(spans)
        }
    };
    frame.render_widget(Paragraph::new(line), area);
}

fn keys(app: &App) -> Vec<(&'static str, &'static str)> {
    let task = &app.tasks[app.selected];
    let running = task.state == State::Running;
    let mut keys = vec![("↑↓", "select")];
    if task.planned.interactive && running {
        keys.push(("enter", "type"));
    }
    keys.push(("/", "search"));
    if app.found.is_some() {
        keys.push(("n", "next"));
    }
    keys.push(("p", "pin"));
    if task.planned.persistent && running {
        keys.push(("r", "restart"));
    }
    keys.push(("q", "quit"));
    keys
}
