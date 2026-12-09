use std::fs;
use std::io::{self, BufReader, PipeWriter, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use axle_daemon::{Answers, serve};
use axle_engine::Failed;
use axle_test_utils::{TempDir, repo};
use serde_json::{Value, json};

const PATIENCE: Duration = Duration::from_secs(30);

struct Lines {
    sender: Sender<Value>,
    held: Vec<u8>,
}

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.held.extend_from_slice(bytes);
        while let Some(end) = self.held.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.held.drain(..=end).collect();
            let message = serde_json::from_slice(&line).expect("each line is JSON");
            let _ = self.sender.send(message);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct Fake {
    changed: Vec<String>,
}

impl Answers for Fake {
    fn list(&mut self) -> Result<Value, Failed> {
        Ok(json!({ "packages": [] }))
    }

    fn rehearse(&mut self, tasks: &[String]) -> Result<Value, Failed> {
        if tasks.iter().any(|task| task == "nope") {
            Err(Failed::new(
                "unknown-task",
                &"there's no task named nope",
                "Check the task's name.",
            ))
        } else {
            Ok(json!({ "tasks": tasks }))
        }
    }

    fn changed(&mut self, files: &[String]) {
        self.changed.extend_from_slice(files);
    }
}

struct Daemon {
    dir: TempDir,
    input: PipeWriter,
    output: Receiver<Value>,
    thread: JoinHandle<Fake>,
}

impl Daemon {
    fn start() -> Self {
        let dir = repo(&[("package.json", r#"{ "name": "root" }"#), ("a.txt", "a")]);
        let root = dir.path().to_path_buf();
        let (reader, input) = io::pipe().expect("a pipe");
        let (sender, output) = mpsc::channel();
        let thread = thread::spawn(move || {
            let mut fake = Fake::default();
            let lines = Lines {
                sender,
                held: Vec::new(),
            };
            serve(&root, &[], BufReader::new(reader), lines, &mut fake).expect("it serves");
            fake
        });
        Self {
            dir,
            input,
            output,
            thread,
        }
    }

    fn send(&mut self, message: &str) {
        writeln!(self.input, "{message}").expect("the daemon reads");
    }

    fn next(&self) -> Value {
        self.output
            .recv_timeout(PATIENCE)
            .expect("the daemon answers in time")
    }

    fn ask(&mut self, message: &str) -> Value {
        self.send(message);
        self.next()
    }
}

#[test]
fn answers_questions_and_tells_of_changes() {
    let mut daemon = Daemon::start();
    assert_eq!(
        daemon.ask(r#"{"jsonrpc":"2.0","id":1,"method":"list"}"#),
        json!({ "jsonrpc": "2.0", "id": 1, "result": { "packages": [] } })
    );
    assert_eq!(
        daemon.ask(r#"{"jsonrpc":"2.0","id":2,"method":"rehearse","params":{"tasks":["build"]}}"#),
        json!({ "jsonrpc": "2.0", "id": 2, "result": { "tasks": ["build"] } })
    );
    fs::write(daemon.dir.path().join("a.txt"), "changed").expect("an edit");
    let changed = daemon.next();
    assert_eq!(changed["method"], "changed", "{changed}");
    assert!(
        changed["params"]["files"]
            .as_array()
            .is_some_and(|files| files.contains(&json!("a.txt"))),
        "{changed}"
    );
    assert_eq!(
        daemon.ask(r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#),
        json!({ "jsonrpc": "2.0", "id": 3, "result": null })
    );
    daemon.send(r#"{"jsonrpc":"2.0","method":"exit"}"#);
    let fake = daemon.thread.join().expect("the daemon stops");
    assert!(
        fake.changed.iter().any(|file| file == "a.txt"),
        "{:?}",
        fake.changed
    );
}

#[test]
fn answers_mistakes_with_errors() {
    let mut daemon = Daemon::start();
    assert_eq!(
        daemon.ask(r#"{"jsonrpc":"2.0","id":1,"method":"rehearse","params":{"tasks":["nope"]}}"#)["error"],
        json!({
            "code": -32000,
            "message": "there's no task named nope",
            "data": { "code": "unknown-task", "hint": "Check the task's name." },
        })
    );
    assert_eq!(
        daemon.ask(r#"{"jsonrpc":"2.0","id":2,"method":"rehearse"}"#)["error"]["code"],
        -32602
    );
    assert_eq!(
        daemon.ask(r#"{"jsonrpc":"2.0","id":3,"method":"build"}"#)["error"]["code"],
        -32601
    );
    assert_eq!(daemon.ask("not json")["error"]["code"], -32700);
    let missing = daemon.ask(r#"{"jsonrpc":"2.0","id":4}"#);
    assert_eq!(missing["error"]["code"], -32600);
    assert_eq!(missing["id"], 4);
    drop(daemon.input);
    let fake = daemon
        .thread
        .join()
        .expect("the daemon stops at the end of its input");
    assert_eq!(fake.changed, Vec::<String>::new());
}
