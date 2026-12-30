use std::net::TcpListener;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use crate::http::{request, respond};

#[derive(Debug, Clone)]
pub struct Received {
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: serde_json::Value,
}

#[derive(Debug)]
pub struct FakeCollector {
    pub endpoint: String,
    received: Arc<Mutex<Vec<Received>>>,
}

impl FakeCollector {
    #[must_use]
    pub fn start() -> Self {
        Self::answering("{}")
    }

    #[must_use]
    pub fn answering(answer: &str) -> Self {
        let answer = answer.to_owned();
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
        let endpoint = format!(
            "http://{}",
            listener.local_addr().expect("the server has an address")
        );
        let received: Arc<Mutex<Vec<Received>>> = Arc::default();
        let kept = Arc::clone(&received);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let Some(asked) = request(&stream) else {
                    continue;
                };
                let body = serde_json::from_slice(&asked.body).unwrap_or_default();
                kept.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(Received {
                        path: asked.target,
                        headers: asked.headers,
                        body,
                    });
                respond(&stream, "200 OK", answer.as_bytes());
            }
        });
        Self { endpoint, received }
    }

    #[must_use]
    pub fn received(&self) -> Vec<Received> {
        self.received
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
