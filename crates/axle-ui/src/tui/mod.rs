mod app;
mod view;

use std::io;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use axle_run::{Control, Event, Observer, Size, Status, Stream};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event as Input, KeyEventKind, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;

pub use app::{App, Mode, Planned, Section, State};
pub use view::{draw, output_size};

const FRAME: Duration = Duration::from_millis(33);
const WHEEL: usize = 3;

#[derive(Debug)]
pub struct Tui {
    events: Sender<Event>,
    thread: JoinHandle<io::Result<Vec<Event>>>,
}

impl Observer for Tui {
    fn event(&mut self, event: &Event) {
        let _ = self.events.send(event.clone());
    }

    fn idle(&mut self) {}
}

impl Tui {
    pub fn start(
        title: String,
        tasks: Vec<Planned>,
        size: Size,
        controls: Sender<Control>,
    ) -> io::Result<Self> {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = execute!(io::stdout(), DisableMouseCapture);
            hook(info);
        }));
        let mut terminal = ratatui::try_init()?;
        if let Err(error) = execute!(io::stdout(), EnableMouseCapture) {
            ratatui::restore();
            return Err(error);
        }
        let (events, received) = channel();
        let app = App::new(title, tasks, size);
        let thread = thread::spawn(move || {
            let shown = follow(&mut terminal, app, &received, &controls);
            let _ = execute!(io::stdout(), DisableMouseCapture);
            ratatui::restore();
            shown
        });
        Ok(Self { events, thread })
    }

    pub fn finish(self) -> io::Result<Vec<Event>> {
        drop(self.events);
        self.thread
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("the terminal UI stopped")))
    }
}

fn keep(kept: &mut Vec<Event>, event: &Event, app: &App) {
    match event {
        Event::TaskFinished {
            place,
            task,
            status: Status::Failed,
            ..
        } => {
            let lines = app.transcript(*place).into_iter();
            kept.extend(lines.map(|line| Event::Output {
                place: *place,
                task: task.clone(),
                stream: Stream::Stdout,
                line: line.into_bytes(),
            }));
            kept.push(event.clone());
        }
        Event::Warning { .. } | Event::InputWarning { .. } => kept.push(event.clone()),
        _ => {}
    }
}

pub fn size(tasks: &[Planned]) -> io::Result<Size> {
    let (columns, rows) = ratatui::crossterm::terminal::size()?;
    Ok(output_size(
        Rect::new(0, 0, columns, rows),
        app::longest(tasks.iter()),
    ))
}

fn follow(
    terminal: &mut DefaultTerminal,
    mut app: App,
    events: &Receiver<Event>,
    controls: &Sender<Control>,
) -> io::Result<Vec<Event>> {
    let mut kept = Vec::new();
    let mut clock = None;
    loop {
        loop {
            match events.try_recv() {
                Ok(event) => {
                    if matches!(event, Event::RunStarted { .. }) {
                        clock = Some(Instant::now());
                    }
                    app.event(&event);
                    keep(&mut kept, &event, &app);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(kept),
            }
        }
        if app.finished() {
            return Ok(kept);
        }
        app.tick(clock.map_or(Duration::ZERO, |clock| clock.elapsed()));
        terminal.draw(|frame| draw(frame, &mut app))?;
        if event::poll(FRAME)? {
            let control = match event::read()? {
                Input::Key(key) if key.kind != KeyEventKind::Release => app.key(key),
                Input::Mouse(mouse) => {
                    match mouse.kind {
                        MouseEventKind::ScrollUp => app.scroll(true, WHEEL),
                        MouseEventKind::ScrollDown => app.scroll(false, WHEEL),
                        _ => {}
                    }
                    None
                }
                Input::Resize(columns, rows) => {
                    app.resize(output_size(Rect::new(0, 0, columns, rows), app.longest()))
                }
                _ => None,
            };
            if let Some(control) = control {
                let _ = controls.send(control);
            }
        }
    }
}
