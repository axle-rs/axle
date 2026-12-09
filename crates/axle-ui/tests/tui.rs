use std::time::Duration;

use axle_run::{CacheSource, Control, Event, Size, Skipped, Status, Stream};
use axle_ui::tui::{App, Mode, Planned, State, draw, output_size};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;

const WEB: usize = 0;
const API: usize = 1;
const UI: usize = 2;
const UTILS: usize = 3;
const DOCS: usize = 4;
const SITE: usize = 5;
const SHELL: usize = 6;

fn planned(name: &str, persistent: bool, interactive: bool) -> Planned {
    Planned {
        name: name.to_owned(),
        description: None,
        persistent,
        interactive,
    }
}

fn app(width: u16, height: u16) -> App {
    let tasks = vec![
        planned("@acme/web#dev", true, false),
        planned("@acme/api#dev", true, false),
        planned("@acme/ui#build", false, false),
        planned("@acme/utils#build", false, false),
        planned("@acme/docs#build", false, false),
        planned("@acme/site#build", false, false),
        planned("@acme/cli#setup", false, true),
    ];
    let longest = tasks.iter().map(|task| task.name.len()).max().unwrap_or(0);
    let size = output_size(Rect::new(0, 0, width, height), longest);
    App::new("axle run dev build".to_owned(), tasks, size)
}

fn name(place: usize) -> String {
    [
        "@acme/web#dev",
        "@acme/api#dev",
        "@acme/ui#build",
        "@acme/utils#build",
        "@acme/docs#build",
        "@acme/site#build",
        "@acme/cli#setup",
    ][place]
        .to_owned()
}

fn started(app: &mut App, place: usize, seconds: u64) {
    app.event(&Event::TaskStarted {
        place,
        at: Duration::from_secs(seconds),
        task: name(place),
        hash: None,
    });
}

fn output(app: &mut App, place: usize, line: &str) {
    app.event(&Event::Output {
        place,
        task: name(place),
        stream: Stream::Stdout,
        line: line.as_bytes().to_vec(),
    });
}

fn finished(app: &mut App, place: usize, status: Status, millis: u64) {
    app.event(&Event::TaskFinished {
        place,
        at: Duration::ZERO,
        task: name(place),
        status,
        exit_code: Some(i32::from(status == Status::Failed)),
        duration: Duration::from_millis(millis),
    });
}

fn running_run(width: u16, height: u16) -> App {
    let mut app = app(width, height);
    started(&mut app, WEB, 0);
    output(&mut app, WEB, "\x1b[32mVITE v7.2.0\x1b[0m  ready in 312 ms");
    output(&mut app, WEB, "");
    output(&mut app, WEB, "Local:   http://localhost:5173/");
    app.event(&Event::TaskReady {
        place: WEB,
        task: name(WEB),
    });
    started(&mut app, API, 1);
    started(&mut app, UI, 1);
    finished(&mut app, UI, Status::Passed, 1200);
    started(&mut app, UTILS, 2);
    app.event(&Event::CacheHit {
        place: UTILS,
        task: name(UTILS),
        hash: "0123456789abcdef".to_owned(),
        saved: Duration::from_secs(4),
        source: CacheSource::Local,
    });
    finished(&mut app, UTILS, Status::Cached, 30);
    started(&mut app, DOCS, 2);
    output(&mut app, DOCS, "Error: missing page");
    finished(&mut app, DOCS, Status::Failed, 3000);
    app.event(&Event::TaskSkipped {
        place: SITE,
        task: name(SITE),
        reason: Skipped::DependencyFailed,
    });
    app.tick(Duration::from_millis(13_400));
    app
}

fn screen(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a test terminal");
    terminal
        .draw(|frame| draw(frame, app))
        .expect("the screen is drawn");
    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for row in 0..height {
        let line: String = (0..width)
            .map(|column| buffer[(column, row)].symbol())
            .collect();
        text.push_str(line.trim_end());
        text.push('\n');
    }
    text
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn control(letter: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)
}

#[test]
fn shows_each_task_with_its_state_beside_the_selected_tasks_output() {
    let mut app = running_run(80, 15);
    assert_eq!(
        screen(&mut app, 80, 15),
        " axle run dev build          ━━━━━━━━━─────── 4/7 · 1 cached · 1 failed · 13.4s
╭ Tasks ──────────────────────┬ @acme/web#dev ─────────────────────────────────╮
│ Running 2                   │ VITE v7.2.0  ready in 312 ms                   │
│  ⠧ @acme/web#dev      ready │                                                │
│  ⠧ @acme/api#dev      12.4s │ Local:   http://localhost:5173/                │
│ Failed 1                    │                                                │
│  ✗ @acme/docs#build    3.0s │                                                │
│ Done 3                      │                                                │
│  ✓ @acme/ui#build      1.2s │                                                │
│  ✓ @acme/utils#build cached │                                                │
│  ○ @acme/site#build skipped │                                                │
│ Waiting 1                   │                                                │
│  · @acme/cli#setup          │                                                │
╰─────────────────────────────┴────────────────────────────────────────────────╯
  ↑↓  select   /  search   p  pin   r  restart   q  quit
"
    );
}

#[test]
fn shows_the_selected_tasks_description_in_its_title() {
    let tasks = vec![
        Planned {
            description: Some("Serves the site".to_owned()),
            ..planned("web#dev", true, false)
        },
        Planned {
            description: Some("Serves the API".to_owned()),
            ..planned("api#dev", true, false)
        },
    ];
    let size = output_size(Rect::new(0, 0, 160, 6), 7);
    let mut app = App::new("axle run dev".to_owned(), tasks, size);
    app.key(key(KeyCode::Char('p')));
    app.key(key(KeyCode::Down));
    let shown = screen(&mut app, 160, 6);
    let titles = shown.lines().nth(1).expect("a line of titles");
    assert!(titles.contains("┬ api#dev Serves the API ─"), "{shown}");
    assert!(titles.contains("┬ web#dev ─"), "{shown}");
    assert!(!titles.contains("Serves the site"), "{shown}");
}

#[test]
fn lists_tasks_in_the_order_they_started_then_the_waiting_ones() {
    let mut app = app(80, 24);
    started(&mut app, DOCS, 0);
    started(&mut app, API, 1);
    assert_eq!(
        app.order(),
        [
            "@acme/docs#build",
            "@acme/api#dev",
            "@acme/web#dev",
            "@acme/ui#build",
            "@acme/utils#build",
            "@acme/site#build",
            "@acme/cli#setup",
        ]
    );
    assert_eq!(app.state(DOCS), State::Running);
    assert_eq!(app.state(WEB), State::Waiting);
}

#[test]
fn moves_through_the_list_with_the_arrow_keys() {
    let mut app = running_run(80, 24);
    assert_eq!(app.selected(), "@acme/web#dev");
    app.key(key(KeyCode::Up));
    assert_eq!(app.selected(), "@acme/web#dev");
    for _ in 0..4 {
        app.key(key(KeyCode::Down));
    }
    assert_eq!(app.selected(), "@acme/utils#build");
    app.key(key(KeyCode::Char('k')));
    assert_eq!(app.selected(), "@acme/ui#build");
    for _ in 0..10 {
        app.key(key(KeyCode::Char('j')));
    }
    assert_eq!(app.selected(), "@acme/cli#setup");
}

#[test]
fn searches_the_selected_tasks_output_and_highlights_the_matches() {
    let mut app = app(60, 12);
    started(&mut app, WEB, 0);
    for line in 0..30 {
        output(&mut app, WEB, &format!("line {line}"));
    }
    output(&mut app, WEB, "the needle is here");
    for line in 30..60 {
        output(&mut app, WEB, &format!("line {line}"));
    }
    for letter in "/NEEDLE".chars() {
        app.key(key(KeyCode::Char(letter)));
    }
    assert_eq!(app.mode(), &Mode::Search("NEEDLE".to_owned()));
    app.key(key(KeyCode::Enter));
    assert_eq!(app.mode(), &Mode::Normal);
    let text = screen(&mut app, 60, 12);
    assert!(
        text.lines()
            .nth(2)
            .is_some_and(|row| row.contains("the needle is here")),
        "{text}"
    );
    assert!(text.contains("match 1 of 1"), "{text}");
    for letter in "/nothing".chars() {
        app.key(key(KeyCode::Char(letter)));
    }
    app.key(key(KeyCode::Enter));
    assert!(screen(&mut app, 60, 12).contains("no match for nothing"));
    app.key(key(KeyCode::Esc));
    assert!(!screen(&mut app, 60, 12).contains("match"));
}

#[test]
fn shows_pinned_tasks_side_by_side_when_there_is_room_and_stacked_when_there_isnt() {
    let mut app = running_run(160, 20);
    app.key(key(KeyCode::Char('p')));
    for _ in 0..2 {
        app.key(key(KeyCode::Down));
    }
    let wide = screen(&mut app, 160, 20);
    let titles = wide.lines().nth(1).unwrap_or_default();
    assert!(
        titles.contains("@acme/web#dev") && titles.contains("@acme/docs#build"),
        "{wide}"
    );
    assert!(
        wide.lines()
            .nth(2)
            .is_some_and(|row| row.contains("VITE") && row.contains("Error: missing page")),
        "{wide}"
    );
    let narrow = screen(&mut app, 80, 20);
    let stacked = narrow
        .lines()
        .position(|row| row.contains("├ @acme/docs#build"))
        .unwrap_or_default();
    assert!(stacked > 2, "{narrow}");
}

#[test]
fn pins_up_to_four_tasks_and_unpins_with_the_same_key() {
    let mut app = running_run(80, 24);
    let titled = |text: &str| text.matches("┬ @acme").count() + text.matches("├ @acme").count();
    let panes = |app: &mut App| titled(&screen(app, 200, 24));
    app.key(key(KeyCode::Char('p')));
    app.key(key(KeyCode::Down));
    assert_eq!(panes(&mut app), 2);
    app.key(key(KeyCode::Up));
    app.key(key(KeyCode::Char('p')));
    assert_eq!(panes(&mut app), 1);
    for _ in 0..6 {
        app.key(key(KeyCode::Char('p')));
        app.key(key(KeyCode::Down));
    }
    let text = screen(&mut app, 200, 24);
    assert_eq!(titled(&text), 4, "{text}");
    assert!(text.contains("├ @acme/cli#setup"), "{text}");
    assert!(
        text.contains("◆ @acme/ui#build") && !text.contains("◆ @acme/utils#build"),
        "{text}"
    );
}

#[test]
fn restarts_only_a_persistent_task_that_is_running() {
    let mut app = running_run(80, 24);
    assert_eq!(
        app.key(key(KeyCode::Char('r'))),
        Some(Control::Restart(WEB))
    );
    for _ in 0..3 {
        app.key(key(KeyCode::Down));
    }
    assert_eq!(app.selected(), "@acme/ui#build");
    assert_eq!(app.key(key(KeyCode::Char('r'))), None);
    app.event(&Event::TaskRestarted {
        place: WEB,
        task: name(WEB),
    });
    output(&mut app, WEB, "VITE v7.2.0  ready in 280 ms");
    for _ in 0..3 {
        app.key(key(KeyCode::Up));
    }
    let text = screen(&mut app, 80, 24);
    assert!(
        text.contains("280 ms") && !text.contains("312 ms"),
        "{text}"
    );
    app.key(key(KeyCode::PageUp));
    let text = screen(&mut app, 80, 24);
    assert!(
        text.contains("312 ms") && text.contains("-- restarted --"),
        "{text}"
    );
}

#[test]
fn types_into_an_interactive_task_until_ctrl_z() {
    let mut app = running_run(80, 24);
    assert_eq!(app.key(key(KeyCode::Enter)), None);
    assert_eq!(app.mode(), &Mode::Normal);
    started(&mut app, SHELL, 3);
    for _ in 0..2 {
        app.key(key(KeyCode::Down));
    }
    assert_eq!(app.selected(), "@acme/cli#setup");
    app.key(key(KeyCode::Enter));
    assert_eq!(app.mode(), &Mode::Typing(SHELL));
    assert!(screen(&mut app, 80, 24).contains("typing into @acme/cli#setup"));
    assert_eq!(
        app.key(key(KeyCode::Char('y'))),
        Some(Control::Input(SHELL, b"y".to_vec()))
    );
    assert_eq!(
        app.key(key(KeyCode::Enter)),
        Some(Control::Input(SHELL, b"\r".to_vec()))
    );
    assert_eq!(app.key(control('c')), Some(Control::Input(SHELL, vec![3])));
    assert_eq!(
        app.key(key(KeyCode::Up)),
        Some(Control::Input(SHELL, b"\x1b[A".to_vec()))
    );
    assert_eq!(app.key(control('z')), None);
    assert_eq!(app.mode(), &Mode::Normal);
    app.key(key(KeyCode::Enter));
    finished(&mut app, SHELL, Status::Passed, 10);
    assert_eq!(app.mode(), &Mode::Normal);
}

#[test]
fn stops_the_run_with_q_or_ctrl_c() {
    let mut app = running_run(80, 24);
    assert_eq!(app.key(key(KeyCode::Char('q'))), Some(Control::Stop));
    assert_eq!(app.key(control('c')), Some(Control::Stop));
    app.key(key(KeyCode::Char('/')));
    assert_eq!(app.key(key(KeyCode::Char('q'))), None);
    assert_eq!(app.mode(), &Mode::Search("q".to_owned()));
    assert_eq!(app.key(control('c')), Some(Control::Stop));
    assert!(!app.finished());
    app.event(&Event::RunFinished {
        passed: 3,
        cached: 1,
        failed: 1,
        skipped: 1,
        duration: Duration::from_secs(14),
    });
    assert!(app.finished());
}

#[test]
fn asks_for_a_new_terminal_size_only_when_the_output_pane_changes() {
    let mut app = app(80, 24);
    let size = output_size(Rect::new(0, 0, 80, 24), app.longest());
    assert_eq!(app.resize(size), None);
    let bigger = output_size(Rect::new(0, 0, 120, 40), app.longest());
    assert_eq!(
        bigger,
        Size {
            rows: 36,
            columns: 86
        }
    );
    assert_eq!(app.resize(bigger), Some(Control::Resize(bigger)));
}

#[test]
fn scrolls_back_through_the_output_and_returns_to_the_end() {
    let mut app = app(60, 12);
    started(&mut app, WEB, 0);
    for line in 0..40 {
        output(&mut app, WEB, &format!("line {line}"));
    }
    assert!(screen(&mut app, 60, 12).contains("line 39"));
    app.key(key(KeyCode::PageUp));
    app.key(key(KeyCode::PageUp));
    let back = screen(&mut app, 60, 12);
    assert!(!back.contains("line 39"), "{back}");
    app.scroll(true, 1000);
    assert!(screen(&mut app, 60, 12).contains("line 0"));
    app.scroll(false, 1000);
    assert!(screen(&mut app, 60, 12).contains("line 39"));
}
