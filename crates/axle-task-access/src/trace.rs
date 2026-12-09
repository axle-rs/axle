use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{ChildStderr, ChildStdout, Command, ExitStatus};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use pete::{Ptracer, Restart, Stop, Tracee};

#[cfg(target_arch = "x86_64")]
const OPENS: [u64; 3] = [2, 257, 437];
#[cfg(target_arch = "aarch64")]
const OPENS: [u64; 2] = [56, 437];

const ACCESS_MODE: u32 = 0o3;
const READ_ONLY: u32 = 0;

type Finished = io::Result<(ExitStatus, BTreeSet<PathBuf>)>;

#[derive(Debug)]
pub struct Traced {
    id: u32,
    pub stdout: Option<ChildStdout>,
    pub stderr: Option<ChildStderr>,
    finished: Receiver<Finished>,
    files: BTreeSet<PathBuf>,
}

impl Traced {
    pub fn spawn(command: Command) -> io::Result<Self> {
        let (started, starting) = channel();
        let (finish, finished) = channel();
        thread::spawn(move || {
            let mut tracer = Ptracer::new();
            let mut child = match tracer.spawn(command) {
                Ok(child) => child,
                Err(error) => {
                    let _ = started.send(Err(io::Error::other(error)));
                    return;
                }
            };
            let _ = started.send(Ok((child.id(), child.stdout.take(), child.stderr.take())));
            let files = follow(&mut tracer);
            let _ = finish.send(files.and_then(|files| Ok((child.wait()?, files))));
        });
        let (id, stdout, stderr) = starting
            .recv()
            .map_err(|_| io::Error::other("the task's tracer stopped"))??;
        Ok(Self {
            id,
            stdout,
            stderr,
            finished,
            files: BTreeSet::new(),
        })
    }

    #[must_use]
    pub const fn id(&self) -> u32 {
        self.id
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        match self.finished.try_recv() {
            Ok(result) => {
                let (status, files) = result?;
                self.files = files;
                Ok(Some(status))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(io::Error::other("the task's tracer stopped")),
        }
    }

    #[must_use]
    pub fn into_files(self) -> BTreeSet<PathBuf> {
        self.files
    }
}

fn follow(tracer: &mut Ptracer) -> io::Result<BTreeSet<PathBuf>> {
    let mut files = BTreeSet::new();
    while let Some(tracee) = tracer.wait().map_err(io::Error::other)? {
        if tracee.stop == Stop::SyscallExit
            && let Some(file) = opened(&tracee)
        {
            files.insert(file);
        }
        tracer
            .restart(tracee, Restart::Syscall)
            .map_err(io::Error::other)?;
    }
    Ok(files)
}

fn opened(tracee: &Tracee) -> Option<PathBuf> {
    let registers = tracee.registers().ok()?;
    #[cfg(target_arch = "x86_64")]
    let (call, result) = (registers.orig_rax, registers.rax);
    #[cfg(target_arch = "aarch64")]
    let (call, result) = (registers.regs[8], registers.regs[0]);
    let descriptor = i32::try_from(result.cast_signed()).ok()?;
    if !OPENS.contains(&call) || descriptor < 0 {
        return None;
    }
    let process = format!("/proc/{}", tracee.pid);
    let details = fs::read_to_string(format!("{process}/fdinfo/{descriptor}")).ok()?;
    let flags = details
        .lines()
        .find_map(|line| line.strip_prefix("flags:"))
        .and_then(|flags| u32::from_str_radix(flags.trim(), 8).ok())?;
    if flags & ACCESS_MODE != READ_ONLY {
        return None;
    }
    let path = fs::read_link(format!("{process}/fd/{descriptor}")).ok()?;
    path.is_file().then_some(path)
}
