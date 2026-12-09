use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::Instant;
use std::{fmt, iter};

use serde::Serialize;

use super::cache::{Cache, Line};
use super::event::Stream;
use super::process::{self, Lookup, Message, RUNNING};

pub trait Batcher: Send + Sync + fmt::Debug {
    fn run(
        &self,
        jobs: &[Job],
        output: &mut dyn FnMut(usize, Stream, Vec<u8>),
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<i32>, String>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Job {
    pub task: String,
    pub project: String,
    pub folder: String,
    pub command: String,
    pub arguments: Vec<String>,
    pub env: BTreeMap<String, String>,
}

pub(crate) struct Member {
    pub(crate) place: usize,
    pub(crate) job: Job,
    pub(crate) stop: Arc<AtomicU8>,
}

pub(crate) fn work(
    batcher: &dyn Batcher,
    mut members: Vec<Member>,
    cache: Option<&dyn Cache>,
    messages: &SyncSender<Message>,
) {
    members.retain(|member| {
        !matches!(
            process::lookup(member.place, cache, messages),
            Lookup::Replayed
        )
    });
    if members.is_empty() {
        return;
    }
    let jobs: Vec<Job> = members.iter().map(|member| member.job.clone()).collect();
    let mut logs: Vec<Vec<Line>> = members.iter().map(|_| Vec::new()).collect();
    let started = Instant::now();
    let mut output = |position: usize, stream: Stream, text: Vec<u8>| {
        let (Some(member), Some(log)) = (members.get(position), logs.get_mut(position)) else {
            return;
        };
        log.push(Line {
            stream,
            text: text.clone(),
        });
        let _ = messages.send(Message::Line {
            place: member.place,
            stream,
            line: text,
        });
    };
    let stopped = || {
        members
            .iter()
            .any(|member| member.stop.load(Ordering::Relaxed) != RUNNING)
    };
    let exit_codes = batcher
        .run(&jobs, &mut output, &stopped)
        .unwrap_or_else(|error| {
            if !stopped() {
                for member in &members {
                    process::say(member.place, messages, &error);
                }
            }
            vec![1; members.len()]
        });
    let elapsed = started.elapsed();
    for ((member, log), exit_code) in members
        .iter()
        .zip(logs)
        .zip(exit_codes.into_iter().chain(iter::repeat(1)))
    {
        let place = member.place;
        if exit_code == 0
            && member.stop.load(Ordering::Relaxed) == RUNNING
            && let Some(cache) = cache
        {
            process::saved(place, messages, cache.store(place, &log, elapsed));
        }
        let _ = messages.send(Message::Finished {
            place,
            exit_code,
            cached: false,
        });
    }
}
