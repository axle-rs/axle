use std::collections::BTreeSet;
use std::io::{self, BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use axle_config::{Check, Timeout};

use super::cache::{Cache, Checked, Line, Notice, Saved};
use super::event::{CacheSource, InputProblem, Stream};
use super::ready::{self, Watch};
use super::terminal::{self, Console, Recorder, Size};

pub(crate) const RUNNING: u8 = 0;
pub(crate) const INTERRUPTED: u8 = 1;
pub(crate) const TERMINATED: u8 = 2;
pub(crate) const KILLED: u8 = 3;

const LAST_OUTPUT: Duration = Duration::from_millis(300);
const LONGEST_DRAIN: Duration = Duration::from_secs(5);
const LONGEST_LINE: u64 = 1024 * 1024;
const PROBE: Duration = Duration::from_millis(250);
const GRACE: Duration = Duration::from_secs(5);
const BATCH_PROMPT: &str = "Terminate batch job (Y/N)?";

pub(crate) enum Message {
    Undeclared {
        place: usize,
        reason: InputProblem,
        file: Option<String>,
    },
    Line {
        place: usize,
        stream: Stream,
        line: Vec<u8>,
    },
    Hit {
        place: usize,
        saved: Duration,
        source: CacheSource,
    },
    Stored {
        place: usize,
        remote: bool,
    },
    Ready {
        place: usize,
    },
    Notice {
        place: usize,
        notice: Notice,
    },
    Finished {
        place: usize,
        exit_code: i32,
        cached: bool,
    },
}

pub(crate) type Log = Option<Arc<Mutex<Vec<Line>>>>;

pub(crate) struct Ended {
    pub(crate) exit_code: i32,
    pub(crate) read: Option<BTreeSet<PathBuf>>,
    pub(crate) timed_out: bool,
}

type Pipe = (Stream, Box<dyn Read + Send>);

enum Running {
    Plain(Child),
    #[cfg(target_os = "linux")]
    Traced(axle_task_access::Traced),
    Terminal(Box<dyn portable_pty::Child + Send + Sync>),
}

impl Running {
    fn spawn(mut command: Command, way: &Way) -> io::Result<(Self, Vec<Pipe>)> {
        if let Some(console) = &way.terminal {
            #[cfg_attr(not(windows), expect(unused_mut))]
            let mut builder = terminal::builder(&command, way.strict);
            #[cfg(windows)]
            if let Some(line) = &way.shell {
                terminal::shell(&mut builder, line);
            }
            let (child, reader) = console.spawn(builder)?;
            #[cfg(windows)]
            if let Some(process) = child.as_raw_handle().filter(|_| way.persistent) {
                super::job::hold(process);
            }
            return Ok((Self::Terminal(child), vec![(Stream::Stdout, reader)]));
        }
        #[cfg(target_os = "linux")]
        if way.trace {
            let mut traced = axle_task_access::Traced::spawn(command)?;
            let pipes = pipes(traced.stdout.take(), traced.stderr.take());
            return Ok((Self::Traced(traced), pipes));
        }
        let mut child = command.spawn()?;
        #[cfg(windows)]
        if way.persistent {
            super::job::hold(std::os::windows::io::AsRawHandle::as_raw_handle(&child));
        }
        let pipes = pipes(child.stdout.take(), child.stderr.take());
        Ok((Self::Plain(child), pipes))
    }

    fn try_wait(&mut self) -> io::Result<Option<i32>> {
        Ok(match self {
            Self::Plain(child) => child.try_wait()?.map(code),
            #[cfg(target_os = "linux")]
            Self::Traced(traced) => traced.try_wait()?.map(code),
            Self::Terminal(child) => child
                .try_wait()?
                .map(|status| status.exit_code().cast_signed()),
        })
    }

    fn id(&self) -> u32 {
        match self {
            Self::Plain(child) => child.id(),
            #[cfg(target_os = "linux")]
            Self::Traced(traced) => traced.id(),
            Self::Terminal(child) => child.process_id().unwrap_or_default(),
        }
    }

    fn kill(&mut self) {
        match self {
            Self::Plain(child) => {
                let _ = child.kill();
            }
            #[cfg(target_os = "linux")]
            Self::Traced(traced) => {
                if let Some(pid) = rustix::process::Pid::from_raw(traced.id().cast_signed()) {
                    let _ = rustix::process::kill_process(pid, rustix::process::Signal::KILL);
                }
            }
            Self::Terminal(child) => {
                let _ = child.kill();
            }
        }
    }

    fn read(self) -> Option<BTreeSet<PathBuf>> {
        match self {
            Self::Plain(_) | Self::Terminal(_) => None,
            #[cfg(target_os = "linux")]
            Self::Traced(traced) => Some(traced.into_files()),
        }
    }
}

fn pipes(stdout: Option<ChildStdout>, stderr: Option<ChildStderr>) -> Vec<Pipe> {
    let stdout = stdout.map(|pipe| (Stream::Stdout, Box::new(pipe) as Box<dyn Read + Send>));
    let stderr = stderr.map(|pipe| (Stream::Stderr, Box::new(pipe) as Box<dyn Read + Send>));
    stdout.into_iter().chain(stderr).collect()
}

#[derive(Default)]
pub(crate) struct Way {
    pub(crate) watch: Option<Watch>,
    pub(crate) limit: Option<Duration>,
    pub(crate) interactive: bool,
    #[cfg(target_os = "linux")]
    pub(crate) trace: bool,
    pub(crate) terminal: Option<Arc<Console>>,
    pub(crate) strict: bool,
    #[cfg(windows)]
    pub(crate) shell: Option<String>,
    #[cfg(windows)]
    pub(crate) persistent: bool,
}

#[derive(Clone)]
struct Reader {
    place: usize,
    messages: SyncSender<Message>,
    log: Log,
    screen: Option<Size>,
    looking_for: Option<Arc<str>>,
    ready: Arc<AtomicBool>,
    progress: Arc<Progress>,
    done: Sender<()>,
}

#[derive(Default)]
struct Progress {
    lines: AtomicUsize,
    busy: AtomicUsize,
    prompted: AtomicBool,
}

pub(crate) fn execute(
    place: usize,
    mut command: Command,
    way: &Way,
    stop: &AtomicU8,
    messages: &SyncSender<Message>,
    log: &Log,
) -> Ended {
    if way.interactive {
        command
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
    } else {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    }
    #[cfg(unix)]
    if !way.interactive {
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
    }
    let ended = Running::spawn(command, way)
        .and_then(|(running, pipes)| supervise(place, running, pipes, way, stop, messages, log));
    if let Some(console) = &way.terminal {
        console.close();
    }
    ended.unwrap_or_else(|error| {
        say(
            place,
            messages,
            &format!("Axle couldn't run this task: {error}"),
        );
        Ended {
            exit_code: 1,
            read: None,
            timed_out: false,
        }
    })
}

pub(crate) fn say(place: usize, messages: &SyncSender<Message>, text: &str) {
    let _ = messages.send(Message::Line {
        place,
        stream: Stream::Stderr,
        line: text.as_bytes().to_vec(),
    });
}

pub(crate) enum Lookup {
    Replayed,
    Missed,
    Off,
}

pub(crate) fn lookup(
    place: usize,
    cache: Option<&dyn Cache>,
    messages: &SyncSender<Message>,
) -> Lookup {
    match cache.map_or(Checked::Off, |cache| cache.check(place)) {
        Checked::Hit { log, saved, source } => {
            let _ = messages.send(Message::Hit {
                place,
                saved,
                source,
            });
            for line in log {
                let _ = messages.send(Message::Line {
                    place,
                    stream: line.stream,
                    line: line.text,
                });
            }
            let _ = messages.send(Message::Finished {
                place,
                exit_code: 0,
                cached: true,
            });
            Lookup::Replayed
        }
        Checked::Miss(notice) => {
            if let Some(notice) = notice {
                let _ = messages.send(Message::Notice { place, notice });
            }
            Lookup::Missed
        }
        Checked::Off => Lookup::Off,
    }
}

pub(crate) fn saved(place: usize, messages: &SyncSender<Message>, saved: Saved) {
    if let Some(stored) = saved.stored {
        let remote = stored.remote;
        let _ = messages.send(Message::Stored { place, remote });
    }
    if let Some(notice) = saved.notice {
        let _ = messages.send(Message::Notice { place, notice });
    }
}

fn supervise(
    place: usize,
    mut child: Running,
    pipes: Vec<Pipe>,
    way: &Way,
    stop: &AtomicU8,
    messages: &SyncSender<Message>,
    log: &Log,
) -> io::Result<Ended> {
    let (ended, ready, progress) = start_reading(place, pipes, way, messages, log);
    let mut clock = Clock::new();
    let started = clock.started;
    let mut handled = RUNNING;
    let exit_code = loop {
        match child.try_wait() {
            Ok(Some(exit_code)) => break exit_code,
            Ok(None) => {}
            Err(error) => {
                signal(&mut child, KILLED);
                return Err(error);
            }
        }
        let wanted = stop.load(Ordering::Relaxed);
        if wanted > handled {
            handled = wanted;
            match &way.terminal {
                Some(console) if cfg!(windows) && wanted == INTERRUPTED => console.interrupt(),
                _ => signal(&mut child, wanted),
            }
        }
        if handled != RUNNING && handled < KILLED && progress.prompted.load(Ordering::Relaxed) {
            handled = KILLED;
            signal(&mut child, KILLED);
        }
        if handled == RUNNING
            && let Some(reason) = clock.overdue(place, way, &ready, messages)
        {
            handled = TERMINATED;
            say(place, messages, &reason);
            signal(&mut child, TERMINATED);
        }
        if handled == TERMINATED
            && clock
                .stopped
                .is_some_and(|stopped| stopped.elapsed() > GRACE)
        {
            handled = KILLED;
            signal(&mut child, KILLED);
        }
        thread::sleep(if started.elapsed() < Duration::from_millis(100) {
            Duration::from_millis(1)
        } else {
            Duration::from_millis(5)
        });
    };
    if let Some(console) = &way.terminal {
        console.close();
    }
    drain(&ended, &progress);
    if handled != RUNNING {
        signal(&mut child, KILLED);
    }
    Ok(Ended {
        exit_code: if clock.late || clock.timed_out {
            1
        } else {
            exit_code
        },
        read: child.read(),
        timed_out: clock.timed_out,
    })
}

fn start_reading(
    place: usize,
    pipes: Vec<Pipe>,
    way: &Way,
    messages: &SyncSender<Message>,
    log: &Log,
) -> (Receiver<()>, Arc<AtomicBool>, Arc<Progress>) {
    let (done, ended) = channel::<()>();
    let ready = Arc::new(AtomicBool::new(way.watch.is_none()));
    let progress = Arc::new(Progress::default());
    let reader = Reader {
        place,
        messages: messages.clone(),
        log: log.clone(),
        screen: way.terminal.as_ref().map(|console| console.size()),
        looking_for: match &way.watch {
            Some(Watch {
                check: Check::Log(text),
                ..
            }) => Some(text.as_str().into()),
            _ => None,
        },
        ready: Arc::clone(&ready),
        progress: Arc::clone(&progress),
        done,
    };
    for (stream, pipe) in pipes {
        read(stream, pipe, reader.clone());
    }
    (ended, ready, progress)
}

struct Clock {
    started: Instant,
    probed: Instant,
    stopped: Option<Instant>,
    late: bool,
    timed_out: bool,
}

impl Clock {
    fn new() -> Self {
        let started = Instant::now();
        Self {
            started,
            probed: started,
            stopped: None,
            late: false,
            timed_out: false,
        }
    }

    fn overdue(
        &mut self,
        place: usize,
        way: &Way,
        ready: &AtomicBool,
        messages: &SyncSender<Message>,
    ) -> Option<String> {
        if let Some(watch) = &way.watch
            && !ready.load(Ordering::Relaxed)
        {
            if self.probed.elapsed() >= PROBE {
                self.probed = Instant::now();
                if ready::passes(&watch.check) && !ready.swap(true, Ordering::Relaxed) {
                    let _ = messages.send(Message::Ready { place });
                }
            }
            if self.started.elapsed() > watch.timeout && !ready.load(Ordering::Relaxed) {
                self.late = true;
                self.stopped = Some(Instant::now());
                return Some(format!(
                    "Axle stopped this task: it wasn't ready after {} seconds, waiting for {}",
                    watch.timeout.as_secs(),
                    watch.check
                ));
            }
        }
        let limit = way.limit?;
        if self.started.elapsed() <= limit {
            return None;
        }
        self.timed_out = true;
        self.stopped = Some(Instant::now());
        Some(format!(
            "Axle stopped this task: it ran longer than its timeout of {}",
            Timeout(limit)
        ))
    }
}

fn drain(ended: &Receiver<()>, progress: &Progress) {
    let started = Instant::now();
    let mut seen = progress.lines.load(Ordering::Relaxed);
    while started.elapsed() < LONGEST_DRAIN {
        match ended.recv_timeout(LAST_OUTPUT) {
            Ok(()) => {}
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let lines = progress.lines.load(Ordering::Relaxed);
                if lines == seen && progress.busy.load(Ordering::Relaxed) == 0 {
                    return;
                }
                seen = lines;
            }
        }
    }
}

fn next_line(pipe: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut line = Vec::new();
    match pipe.take(LONGEST_LINE).read_until(b'\n', &mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => {
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            Some(line)
        }
    }
}

fn read(stream: Stream, pipe: impl Read + Send + 'static, reader: Reader) {
    thread::spawn(move || {
        let Reader {
            place,
            messages,
            log,
            screen,
            looking_for,
            ready,
            progress,
            done,
        } = reader;
        let mut recorder = screen.filter(|_| log.is_some()).map(Recorder::new);
        let mut pipe = BufReader::new(pipe);
        while let Some(line) = next_line(&mut pipe) {
            progress.busy.fetch_add(1, Ordering::Relaxed);
            let plain = String::from_utf8_lossy(&anstream::adapter::strip_bytes(&line).into_vec())
                .into_owned();
            if plain.contains(BATCH_PROMPT) {
                progress.prompted.store(true, Ordering::Relaxed);
                progress.busy.fetch_sub(1, Ordering::Relaxed);
                continue;
            }
            keep(&line, stream, recorder.as_mut(), &log);
            let found = looking_for
                .as_deref()
                .is_some_and(|text| plain.contains(text) && !ready.swap(true, Ordering::Relaxed));
            let sent = messages.send(Message::Line {
                place,
                stream,
                line,
            });
            if found {
                let _ = messages.send(Message::Ready { place });
            }
            progress.lines.fetch_add(1, Ordering::Relaxed);
            progress.busy.fetch_sub(1, Ordering::Relaxed);
            if sent.is_err() {
                break;
            }
        }
        if let (Some(recorder), Some(log)) = (recorder, &log)
            && let Ok(mut log) = log.lock()
        {
            log.extend(recorder.finish().into_iter().map(|text| Line {
                stream,
                text: text.into_bytes(),
            }));
        }
        let _ = done.send(());
    });
}

fn keep(line: &[u8], stream: Stream, recorder: Option<&mut Recorder>, log: &Log) {
    if let Some(recorder) = recorder {
        recorder.process(line);
        recorder.process(b"\r\n");
    } else if let Some(log) = log
        && let Ok(mut log) = log.lock()
    {
        log.push(Line {
            stream,
            text: line.to_vec(),
        });
    }
}

#[cfg(unix)]
fn signal(child: &mut Running, wanted: u8) {
    use rustix::process::{Pid, Signal, kill_process, kill_process_group};
    let signal = match wanted {
        INTERRUPTED => Signal::INT,
        TERMINATED => Signal::TERM,
        _ => Signal::KILL,
    };
    let pid = Pid::from_raw(child.id().cast_signed());
    if pid.is_some_and(|pid| kill_process_group(pid, signal).is_ok()) {
        return;
    }
    match pid {
        Some(pid) if wanted < KILLED => {
            let _ = kill_process(pid, signal);
        }
        _ => child.kill(),
    }
}

#[cfg(windows)]
fn signal(child: &mut Running, wanted: u8) {
    if wanted == INTERRUPTED {
        return;
    }
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .output();
    child.kill();
}

#[cfg(unix)]
fn code(status: ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

#[cfg(windows)]
fn code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::{LONGEST_LINE, next_line};

    #[test]
    fn reads_lines_without_their_endings_and_splits_one_that_is_too_long() {
        let longest = usize::try_from(LONGEST_LINE).expect("a length");
        let mut text = b"one\r\ntwo\n\n".to_vec();
        text.extend(vec![b'x'; longest + 3]);
        let mut pipe = Cursor::new(text);
        let lengths: Vec<usize> = std::iter::from_fn(|| next_line(&mut pipe))
            .map(|line| line.len())
            .collect();
        assert_eq!(lengths, [3, 3, 0, longest, 3]);
    }
}
