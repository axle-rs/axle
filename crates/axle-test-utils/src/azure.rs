use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::net::TcpListener;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::http::{Request, parameter, request, respond};

const ACCOUNT: &str = "devstoreaccount1";
const KEY: &[u8] = b"axle-test-account-key";
const SIGNATURE: &str = "sv=2025-11-05&sp=rw&sig=axle";

const PAGE: usize = 2;

type Blobs = Arc<Mutex<BTreeMap<String, (Vec<u8>, SystemTime)>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AzureAccess {
    Key,
    Signature,
}

#[derive(Debug)]
pub struct FakeAzure {
    pub endpoint: String,
    access: AzureAccess,
    blobs: Blobs,
    refused: Arc<Mutex<usize>>,
}

fn expected(asked: &Request, path: &str, query: &str) -> String {
    let length = match asked.body.len() {
        0 => String::new(),
        length => length.to_string(),
    };
    let mut headers: Vec<String> = asked
        .headers
        .iter()
        .filter(|(name, _)| name.to_ascii_lowercase().starts_with("x-ms-"))
        .map(|(name, value)| format!("{}:{value}", name.to_ascii_lowercase()))
        .collect();
    headers.sort();
    let text = [
        asked.method.as_str(),
        asked.header("content-encoding").unwrap_or_default(),
        asked.header("content-language").unwrap_or_default(),
        &length,
        asked.header("content-md5").unwrap_or_default(),
        asked.header("content-type").unwrap_or_default(),
        asked.header("date").unwrap_or_default(),
        asked.header("if-modified-since").unwrap_or_default(),
        asked.header("if-match").unwrap_or_default(),
        asked.header("if-none-match").unwrap_or_default(),
        asked.header("if-unmodified-since").unwrap_or_default(),
        asked.header("range").unwrap_or_default(),
    ]
    .join("\n");
    let mut text = format!("{text}\n{}\n/{ACCOUNT}{path}", headers.join("\n"));
    let mut names: Vec<&str> = query
        .split('&')
        .filter_map(|pair| pair.split_once('=').map(|(name, _)| name))
        .collect();
    names.sort_unstable();
    for name in names {
        let _ = write!(
            text,
            "\n{name}:{}",
            parameter(query, name).unwrap_or_default()
        );
    }
    let mut mac = <Hmac<Sha256>>::new_from_slice(KEY).expect("HMAC takes a key of any length");
    mac.update(text.as_bytes());
    format!(
        "SharedKey {ACCOUNT}:{}",
        STANDARD.encode(mac.finalize().into_bytes())
    )
}

fn allowed(access: AzureAccess, asked: &Request, path: &str, query: &str) -> bool {
    let versioned = asked.header("x-ms-version").is_some() && asked.header("x-ms-date").is_some();
    let typed = asked.method != "PUT" || asked.header("x-ms-blob-type") == Some("BlockBlob");
    let signed = match access {
        AzureAccess::Key => {
            asked.header("authorization") == Some(expected(asked, path, query).as_str())
        }
        AzureAccess::Signature => {
            (query == SIGNATURE || query.ends_with(&format!("&{SIGNATURE}")))
                && asked.header("authorization").is_none()
        }
    };
    versioned && typed && signed
}

fn listed(blobs: &BTreeMap<String, (Vec<u8>, SystemTime)>, path: &str, query: &str) -> Vec<u8> {
    let container = format!("{path}/");
    let prefix = format!(
        "{container}{}",
        parameter(query, "prefix").unwrap_or_default()
    );
    let after = parameter(query, "marker").unwrap_or_default();
    let matching: Vec<_> = blobs
        .iter()
        .filter(|(name, _)| name.starts_with(&prefix) && name.as_str() >= after.as_str())
        .collect();
    let mut text =
        String::from(r#"<?xml version="1.0" encoding="utf-8"?><EnumerationResults><Blobs>"#);
    for (name, (bytes, stored)) in matching.iter().take(PAGE) {
        let _ = write!(
            text,
            "<Blob><Name>{}</Name><Properties><Last-Modified>{}</Last-Modified><Content-Length>{}</Content-Length></Properties></Blob>",
            &name[container.len()..],
            httpdate::fmt_http_date(*stored),
            bytes.len()
        );
    }
    text.push_str("</Blobs>");
    match matching.get(PAGE) {
        Some((next, _)) => {
            let _ = write!(text, "<NextMarker>{next}</NextMarker>");
        }
        None => text.push_str("<NextMarker />"),
    }
    text.push_str("</EnumerationResults>");
    text.into_bytes()
}

impl FakeAzure {
    #[must_use]
    pub fn start(access: AzureAccess) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
        let endpoint = format!(
            "http://{}/{ACCOUNT}",
            listener.local_addr().expect("the server has an address")
        );
        let blobs: Blobs = Arc::default();
        let refused = Arc::new(Mutex::new(0));
        let (stored, counted) = (Arc::clone(&blobs), Arc::clone(&refused));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let Some(asked) = request(&stream) else {
                    continue;
                };
                let (path, query) = asked.target.split_once('?').unwrap_or((&asked.target, ""));
                if !allowed(access, &asked, path, query) {
                    *counted.lock().unwrap_or_else(PoisonError::into_inner) += 1;
                    respond(&stream, "403 Forbidden", b"");
                    continue;
                }
                let mut blobs = stored.lock().unwrap_or_else(PoisonError::into_inner);
                let (status, body) = match asked.method.as_str() {
                    "PUT" => {
                        blobs.insert(path.to_owned(), (asked.body, SystemTime::now()));
                        ("201 Created", Vec::new())
                    }
                    "GET" if query.contains("comp=list") => ("200 OK", listed(&blobs, path, query)),
                    "GET" => blobs
                        .get(path)
                        .map_or(("404 Not Found", Vec::new()), |(found, _)| {
                            ("200 OK", found.clone())
                        }),
                    "DELETE" => {
                        blobs.remove(path);
                        ("202 Accepted", Vec::new())
                    }
                    _ => ("405 Method Not Allowed", Vec::new()),
                };
                drop(blobs);
                respond(&stream, status, &body);
            }
        });
        Self {
            endpoint,
            access,
            blobs,
            refused,
        }
    }

    #[must_use]
    pub fn blobs(&self) -> Vec<String> {
        self.blobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    }

    pub fn backdate(&self, name: &str, by: Duration) {
        if let Some((_, stored)) = self
            .blobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(name)
        {
            *stored -= by;
        }
    }

    #[must_use]
    pub fn refused(&self) -> usize {
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[must_use]
    pub fn url(&self, container: &str) -> String {
        format!("azure://{ACCOUNT}/{container}")
    }

    #[must_use]
    pub fn variables(&self) -> [(&'static str, String); 2] {
        match self.access {
            AzureAccess::Key => [
                ("AZURE_STORAGE_ENDPOINT", self.endpoint.clone()),
                ("AZURE_STORAGE_KEY", STANDARD.encode(KEY)),
            ],
            AzureAccess::Signature => [
                ("AZURE_STORAGE_ENDPOINT", self.endpoint.clone()),
                ("AZURE_STORAGE_SAS_TOKEN", format!("?{SIGNATURE}")),
            ],
        }
    }
}
