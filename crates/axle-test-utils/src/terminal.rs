use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::SETTINGS;

const ROWS: u16 = 40;
const COLUMNS: u16 = 120;
const PATIENCE: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(50);
const CURSOR_QUERY: &[u8] = b"\x1b[6n";

type Shared<T> = Arc<Mutex<T>>;

impl std::fmt::Debug for Terminal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.screen())
    }
}

pub struct Terminal {
    screen: Shared<vt100::Parser>,
    seen: Shared<Vec<u8>>,
    writer: Shared<Box<dyn Write + Send>>,
    child: Box<dyn Child + Send + Sync>,
    master: Box<dyn MasterPty + Send>,
    reader: JoinHandle<()>,
}

#[derive(Debug)]
pub struct Finished {
    pub code: u32,
    pub screen: String,
    pub seen: String,
}

impl Terminal {
    #[must_use]
    pub fn start(binary: &str, folder: &Path, args: &[&str], env: &[(&str, &str)]) -> Self {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: ROWS,
                cols: COLUMNS,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("a pseudo-terminal");
        let mut builder = CommandBuilder::new(binary);
        for (name, value) in std::env::vars_os() {
            builder.env(name, value);
        }
        for name in SETTINGS {
            builder.env_remove(name);
        }
        builder.env("AXLE_CACHE", "none");
        for (name, value) in env {
            builder.env(name, value);
        }
        builder.args(args);
        builder.cwd(folder);
        let child = pair
            .slave
            .spawn_command(builder)
            .expect("axle starts in the pseudo-terminal");
        drop(pair.slave);
        let writer = Arc::new(Mutex::new(
            pair.master.take_writer().expect("the terminal's input"),
        ));
        let source = pair
            .master
            .try_clone_reader()
            .expect("the terminal's output");
        let rows = NonZeroU16::new(ROWS).expect("rows");
        let columns = NonZeroU16::new(COLUMNS).expect("columns");
        let screen = Arc::new(Mutex::new(vt100::Parser::new(rows, columns, 1000)));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let reader = thread::spawn({
            let (screen, seen, writer) =
                (Arc::clone(&screen), Arc::clone(&seen), Arc::clone(&writer));
            move || read(source, &screen, &seen, &writer)
        });
        Self {
            screen,
            seen,
            writer,
            child,
            master: pair.master,
            reader,
        }
    }

    #[must_use]
    pub fn screen(&self) -> String {
        lock(&self.screen).screen().contents()
    }

    #[must_use = "the screen shows what the terminal looked like"]
    pub fn wait_for(&self, text: &str) -> String {
        self.wait_until(text, |screen| screen.contains(text))
    }

    #[must_use = "the screen shows what the terminal looked like"]
    pub fn wait_until(&self, what: &str, shown: impl Fn(&str) -> bool) -> String {
        let started = Instant::now();
        loop {
            let screen = self.screen();
            if shown(&screen) {
                return screen;
            }
            assert!(
                started.elapsed() < PATIENCE,
                "the terminal never showed {what}:\n{screen}"
            );
            thread::sleep(POLL);
        }
    }

    pub fn press(&self, keys: &str) {
        let mut writer = lock(&self.writer);
        writer
            .write_all(keys.as_bytes())
            .and_then(|()| writer.flush())
            .expect("keys reach the terminal");
    }

    #[must_use]
    pub fn finish(mut self) -> Finished {
        let started = Instant::now();
        let status = loop {
            if let Some(status) = self.child.try_wait().expect("the exit status") {
                break status;
            }
            assert!(
                started.elapsed() < PATIENCE,
                "axle never exited:\n{}",
                self.screen()
            );
            thread::sleep(POLL);
        };
        drop(self.master);
        let _ = self.reader.join();
        let screen = lock(&self.screen).screen().contents();
        let seen = String::from_utf8_lossy(&lock(&self.seen)).into_owned();
        Finished {
            code: status.exit_code(),
            screen,
            seen,
        }
    }
}

fn read(
    mut source: Box<dyn Read + Send>,
    screen: &Mutex<vt100::Parser>,
    seen: &Mutex<Vec<u8>>,
    writer: &Mutex<Box<dyn Write + Send>>,
) {
    let mut buffer = [0; 8192];
    while let Ok(read) = source.read(&mut buffer) {
        if read == 0 {
            break;
        }
        let bytes = &buffer[..read];
        if bytes
            .windows(CURSOR_QUERY.len())
            .any(|window| window == CURSOR_QUERY)
        {
            let mut writer = lock(writer);
            let _ = writer.write_all(b"\x1b[1;1R").and_then(|()| writer.flush());
        }
        lock(screen).process(bytes);
        lock(seen).extend_from_slice(bytes);
    }
}

fn lock<T>(shared: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}
