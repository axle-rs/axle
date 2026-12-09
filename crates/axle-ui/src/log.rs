use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anstream::StripStream;
use axle_run::{Event, Recorder, Size, Summary};

use super::run::{closing, failed, padded};

#[derive(Debug, Clone)]
pub struct LogFile(Arc<Mutex<Writer>>);

#[derive(Debug)]
struct Writer {
    file: BufWriter<StripStream<File>>,
    failed: Option<io::Error>,
}

impl Writer {
    fn write(&mut self, parts: &[&[u8]]) {
        if self.failed.is_none()
            && let Err(error) = parts.iter().try_for_each(|part| self.file.write_all(part))
        {
            self.failed = Some(error);
        }
    }
}

#[derive(Debug)]
pub struct RunLog {
    labels: Vec<String>,
    file: LogFile,
    terminal: Option<Size>,
    screens: Vec<Option<Recorder>>,
}

impl LogFile {
    pub fn create(path: &Path) -> io::Result<Self> {
        let file = File::create(path)?;
        Ok(Self(Arc::new(Mutex::new(Writer {
            file: BufWriter::new(StripStream::new(file)),
            failed: None,
        }))))
    }

    fn writer(&self) -> MutexGuard<'_, Writer> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[must_use]
    pub fn run(&self, tasks: &[String], terminal: Option<Size>) -> RunLog {
        RunLog {
            labels: padded(tasks).map(|label| format!("{label}  ")).collect(),
            file: self.clone(),
            terminal,
            screens: tasks.iter().map(|_| None).collect(),
        }
    }

    pub fn summary(&self, summary: &Summary, hint: &dyn Fn(&str) -> String) {
        let mut writer = self.writer();
        for failure in &summary.failures {
            let task = failure.task.to_string();
            let text = format!("error: {}\nhint: {}\n", failed(failure), hint(&task));
            writer.write(&[text.as_bytes()]);
        }
        writer.write(&[b"\n", closing(summary).as_bytes(), b"\n"]);
        drop(writer);
        self.flush();
    }

    pub fn flush(&self) {
        let mut writer = self.writer();
        if writer.failed.is_none()
            && let Err(error) = writer.file.flush()
        {
            writer.failed = Some(error);
        }
    }

    pub fn finish(&self) -> io::Result<()> {
        self.flush();
        self.writer().failed.take().map_or(Ok(()), Err)
    }
}

impl RunLog {
    pub fn event(&mut self, event: &Event) {
        match event {
            Event::Output { place, line, .. } => match self.terminal {
                Some(size) => {
                    let screen = self.screens[*place].get_or_insert_with(|| Recorder::new(size));
                    screen.process(line);
                    screen.process(b"\r\n");
                }
                None => self.write(*place, line),
            },
            Event::TaskFinished { place, .. }
            | Event::TaskSkipped { place, .. }
            | Event::TaskRestarted { place, .. } => {
                if let Some(screen) = self.screens[*place].take() {
                    for line in screen.finish() {
                        self.write(*place, line.as_bytes());
                    }
                }
            }
            _ => {}
        }
    }

    fn write(&self, place: usize, line: &[u8]) {
        self.file
            .writer()
            .write(&[self.labels[place].as_bytes(), line, b"\n"]);
    }

    pub fn flush(&self) {
        self.file.flush();
    }
}
