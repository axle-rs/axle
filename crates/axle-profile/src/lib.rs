use std::collections::HashMap;
use std::io::{self, Write};
use std::time::Duration;

use axle_run::Event;
use serde_json::{Value, json};

#[derive(Debug, Default)]
pub struct Profile {
    lanes: Vec<Option<usize>>,
    running: HashMap<usize, (usize, Duration)>,
    entries: Vec<Value>,
}

impl Profile {
    pub fn record(&mut self, event: &Event) {
        match event {
            Event::TaskStarted { place, at, .. } => {
                let lane = self.free_lane();
                self.lanes[lane] = Some(*place);
                self.running.insert(*place, (lane, *at));
            }
            Event::TaskFinished {
                place,
                at,
                task,
                status,
                ..
            } => {
                let Some((lane, began)) = self.running.remove(place) else {
                    return;
                };
                self.lanes[lane] = None;
                self.entries.push(json!({
                    "name": task,
                    "cat": status,
                    "ph": "X",
                    "ts": microseconds(began),
                    "dur": microseconds(at.saturating_sub(began)),
                    "pid": 1,
                    "tid": lane + 1,
                }));
            }
            _ => {}
        }
    }

    pub fn write(&self, mut output: impl Write) -> io::Result<()> {
        output.write_all(
            json!({ "traceEvents": self.entries })
                .to_string()
                .as_bytes(),
        )
    }

    fn free_lane(&mut self) -> usize {
        self.lanes
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| {
                self.lanes.push(None);
                self.lanes.len() - 1
            })
    }
}

fn microseconds(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axle_run::{Event, Status};

    use super::Profile;

    fn started(place: usize, at: u64) -> Event {
        Event::TaskStarted {
            place,
            at: Duration::from_millis(at),
            task: format!("p{place}#build"),
            hash: None,
        }
    }

    fn finished(place: usize, at: u64) -> Event {
        Event::TaskFinished {
            place,
            at: Duration::from_millis(at),
            task: format!("p{place}#build"),
            status: Status::Passed,
            exit_code: Some(0),
            duration: Duration::ZERO,
        }
    }

    #[test]
    fn gives_tasks_that_overlap_their_own_lanes_and_reuses_free_ones() {
        let mut profile = Profile::default();
        for event in [
            started(0, 0),
            started(1, 5),
            finished(0, 10),
            started(2, 12),
            finished(2, 20),
            finished(1, 30),
        ] {
            profile.record(&event);
        }
        let seen: Vec<_> = profile
            .entries
            .iter()
            .map(|entry| {
                (
                    entry["name"].as_str(),
                    entry["tid"].as_u64(),
                    entry["dur"].as_u64(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (Some("p0#build"), Some(1), Some(10_000)),
                (Some("p2#build"), Some(1), Some(8_000)),
                (Some("p1#build"), Some(2), Some(25_000)),
            ]
        );
    }
}
