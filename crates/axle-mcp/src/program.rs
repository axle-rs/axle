use std::io::{self, BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

use crate::{Axle, Finished};

#[derive(Debug)]
pub struct Program {
    path: PathBuf,
}

impl Program {
    #[must_use]
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Axle for Program {
    fn run(&mut self, arguments: &[String], line: &mut dyn FnMut(&str)) -> io::Result<Finished> {
        let mut child = Command::new(&self.path)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = child.stderr.take().map(|mut stderr| {
            thread::spawn(move || {
                let mut text = Vec::new();
                let _ = stderr.read_to_end(&mut text);
                String::from_utf8_lossy(&text).into_owned()
            })
        });
        if let Some(stdout) = child.stdout.take() {
            for read in BufReader::new(stdout).split(b'\n') {
                let Ok(read) = read else {
                    let _ = child.kill();
                    break;
                };
                let text = String::from_utf8_lossy(&read);
                line(text.strip_suffix('\r').unwrap_or(&text));
            }
        }
        let status = child.wait()?;
        let stderr = stderr
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        Ok(Finished {
            success: status.success(),
            stderr,
        })
    }
}
