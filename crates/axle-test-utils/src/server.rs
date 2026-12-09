use std::collections::HashMap;
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use flate2::Compression;
use flate2::write::GzEncoder;

use crate::http::{request, respond};

#[derive(Debug)]
pub struct Server {
    pub url: String,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    hits: Arc<Mutex<HashMap<String, usize>>>,
}

impl Server {
    #[must_use]
    pub fn start(files: Vec<(String, Vec<u8>)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
        let url = format!(
            "http://{}",
            listener.local_addr().expect("the server has an address")
        );
        let files = Arc::new(Mutex::new(files.into_iter().collect::<HashMap<_, _>>()));
        let hits = Arc::new(Mutex::new(HashMap::new()));
        let served = Arc::clone(&files);
        let counted = Arc::clone(&hits);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let Some(asked) = request(&stream) else {
                    continue;
                };
                let body = served
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&asked.target)
                    .cloned();
                *counted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .entry(asked.target)
                    .or_insert(0) += 1;
                match body {
                    Some(body) => respond(&stream, "200 OK", &body),
                    None => respond(&stream, "404 Not Found", &[]),
                }
            }
        });
        Self { url, files, hits }
    }

    pub fn add(&self, path: &str, body: Vec<u8>) {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.to_owned(), body);
    }

    #[must_use]
    pub fn hits(&self, path: &str) -> usize {
        self.hits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            .copied()
            .unwrap_or(0)
    }
}

#[derive(Debug)]
pub struct Silent {
    pub url: String,
}

impl Silent {
    #[must_use]
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
        let url = format!(
            "http://{}",
            listener.local_addr().expect("the server has an address")
        );
        thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                held.push(stream);
            }
        });
        Self { url }
    }
}

#[must_use]
pub fn tarball(folder: &Path, top: &str) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    builder
        .append_dir_all(top, folder)
        .expect("the folder is archived");
    builder
        .into_inner()
        .and_then(GzEncoder::finish)
        .expect("the archive is finished")
}
