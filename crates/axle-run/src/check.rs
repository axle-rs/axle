use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, SystemTime};

use super::ROOT_VARIABLE;
use super::event::{InputProblem, Stream};
use super::process::{self, Message, RUNNING, Way};

const HEARD_LINES: usize = 4096;

pub trait Inputs: Send + Sync + fmt::Debug {
    fn undeclared(&self, place: usize, read: &BTreeSet<PathBuf>, since: SystemTime) -> Vec<String>;

    fn trial(&self, place: usize) -> Option<Box<dyn Trial + '_>>;
}

pub trait Reads: Send + Sync + fmt::Debug {
    fn seen(&self, place: usize, read: &BTreeSet<PathBuf>, since: SystemTime);
}

pub trait Trial {
    fn copy(&mut self) -> io::Result<PathBuf>;

    fn differences(&mut self) -> io::Result<Vec<String>>;
}

#[derive(Debug, Clone)]
pub struct CheckInputs {
    pub fail: bool,
    pub sandbox: bool,
    pub inputs: Arc<dyn Inputs>,
}

pub(crate) type Found = (InputProblem, Option<String>);

pub(crate) struct Again {
    pub(crate) command: Command,
    pub(crate) way: Way,
    pub(crate) folder: String,
}

pub(crate) fn again(
    place: usize,
    again: Again,
    trial: &mut dyn Trial,
    stop: &AtomicU8,
    messages: &SyncSender<Message>,
) -> Vec<Found> {
    let couldnt = |error: io::Error| {
        process::say(
            place,
            messages,
            &format!("Axle couldn't check this task's inputs: {error}"),
        );
        Vec::new()
    };
    let root = match trial.copy() {
        Ok(root) => root,
        Err(error) => return couldnt(error),
    };
    let Again {
        mut command,
        way,
        folder,
    } = again;
    command
        .current_dir(root.join(folder))
        .env(ROOT_VARIABLE, &root);
    let (exit_code, heard) = quietly(place, command, way, stop);
    if stop.load(Ordering::Relaxed) != RUNNING {
        return Vec::new();
    }
    if exit_code != 0 {
        process::say(
            place,
            messages,
            &format!(
                "Axle ran this task again with only its inputs, and it failed with exit code {exit_code}:"
            ),
        );
        for (stream, line) in heard {
            let _ = messages.send(Message::Line {
                place,
                stream,
                line,
            });
        }
        return vec![(InputProblem::Failed, None)];
    }
    match trial.differences() {
        Ok(files) => files
            .into_iter()
            .map(|file| (InputProblem::Differs, Some(file)))
            .collect(),
        Err(error) => couldnt(error),
    }
}

fn quietly(
    place: usize,
    command: Command,
    way: Way,
    stop: &AtomicU8,
) -> (i32, Vec<(Stream, Vec<u8>)>) {
    let (sender, receiver) = sync_channel(HEARD_LINES);
    thread::scope(|scope| {
        let running =
            scope.spawn(move || process::execute(place, command, &way, stop, &sender, &None));
        let mut heard = Vec::new();
        let mut keep = |message| {
            if let Message::Line { stream, line, .. } = message {
                heard.push((stream, line));
            }
        };
        loop {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(message) => keep(message),
                Err(RecvTimeoutError::Timeout) if running.is_finished() => break,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        receiver.try_iter().for_each(&mut keep);
        let exit_code = running.join().map_or(1, |ended| ended.exit_code);
        (exit_code, heard)
    })
}
