use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::net::TcpListener;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::http::{parameter, request, respond};

const KEY: &str = "AKIAAXLETEST";
const SECRET: &str = "axle-test-secret";
const PAGE: usize = 2;

type Objects = Arc<Mutex<BTreeMap<String, (Vec<u8>, SystemTime)>>>;

#[derive(Debug)]
pub struct FakeS3 {
    pub endpoint: String,
    objects: Objects,
    unsigned: Arc<Mutex<usize>>,
}

fn signed(query: &str) -> bool {
    let has = |start: &str| query.split('&').any(|pair| pair.starts_with(start));
    has("X-Amz-Signature=")
        && has("X-Amz-Algorithm=AWS4-HMAC-SHA256")
        && has(&format!("X-Amz-Credential={KEY}"))
}

fn listed(objects: &BTreeMap<String, (Vec<u8>, SystemTime)>, path: &str, query: &str) -> Vec<u8> {
    let bucket = format!("{}/", path.trim_end_matches('/'));
    let prefix = format!("{bucket}{}", parameter(query, "prefix").unwrap_or_default());
    let after = parameter(query, "continuation-token").unwrap_or_default();
    let matching: Vec<_> = objects
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix) && key.as_str() >= after.as_str())
        .collect();
    let mut text = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">"#,
    );
    for (key, (bytes, stored)) in matching.iter().take(PAGE) {
        let modified = jiff::Timestamp::try_from(*stored).expect("a time jiff can hold");
        let _ = write!(
            text,
            "<Contents><Key>{}</Key><LastModified>{modified}</LastModified><Size>{}</Size></Contents>",
            &key[bucket.len()..],
            bytes.len()
        );
    }
    match matching.get(PAGE) {
        Some((next, _)) => {
            let _ = write!(
                text,
                "<IsTruncated>true</IsTruncated><NextContinuationToken>{next}</NextContinuationToken>"
            );
        }
        None => text.push_str("<IsTruncated>false</IsTruncated>"),
    }
    text.push_str("<EncodingType>url</EncodingType></ListBucketResult>");
    text.into_bytes()
}

fn answer(
    objects: &mut BTreeMap<String, (Vec<u8>, SystemTime)>,
    method: &str,
    path: &str,
    query: &str,
    body: Vec<u8>,
) -> (&'static str, Vec<u8>) {
    match method {
        "PUT" => {
            objects.insert(path.to_owned(), (body, SystemTime::now()));
            ("200 OK", Vec::new())
        }
        "GET" if query.contains("list-type=2") => ("200 OK", listed(objects, path, query)),
        "GET" => objects
            .get(path)
            .map_or(("404 Not Found", Vec::new()), |(found, _)| {
                ("200 OK", found.clone())
            }),
        "HEAD" if objects.contains_key(path) => ("200 OK", Vec::new()),
        "HEAD" => ("404 Not Found", Vec::new()),
        "DELETE" => {
            objects.remove(path);
            ("204 No Content", Vec::new())
        }
        _ => ("405 Method Not Allowed", Vec::new()),
    }
}

impl FakeS3 {
    #[must_use]
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
        let endpoint = format!(
            "http://{}",
            listener.local_addr().expect("the server has an address")
        );
        let objects: Objects = Arc::default();
        let unsigned = Arc::new(Mutex::new(0));
        let (stored, refused) = (Arc::clone(&objects), Arc::clone(&unsigned));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let Some(asked) = request(&stream) else {
                    continue;
                };
                let (path, query) = asked.target.split_once('?').unwrap_or((&asked.target, ""));
                let (status, body) = if signed(query) {
                    answer(
                        &mut stored.lock().unwrap_or_else(PoisonError::into_inner),
                        &asked.method,
                        path,
                        query,
                        asked.body,
                    )
                } else {
                    *refused.lock().unwrap_or_else(PoisonError::into_inner) += 1;
                    ("403 Forbidden", Vec::new())
                };
                respond(&stream, status, &body);
            }
        });
        Self {
            endpoint,
            objects,
            unsigned,
        }
    }

    #[must_use]
    pub fn objects(&self) -> Vec<String> {
        self.objects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    }

    pub fn backdate(&self, key: &str, by: Duration) {
        if let Some((_, stored)) = self
            .objects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(key)
        {
            *stored -= by;
        }
    }

    #[must_use]
    pub fn unsigned(&self) -> usize {
        *self.unsigned.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[must_use]
    pub fn variables(&self) -> [(&'static str, String); 4] {
        [
            ("AWS_ENDPOINT_URL", self.endpoint.clone()),
            ("AWS_REGION", "eu-west-1".to_owned()),
            ("AWS_ACCESS_KEY_ID", KEY.to_owned()),
            ("AWS_SECRET_ACCESS_KEY", SECRET.to_owned()),
        ]
    }
}
