use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

const HEAD_LIMIT: usize = 64 * 1024;
const DROPPED: [&str; 3] = ["connection", "keep-alive", "proxy-connection"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub path: String,
    pub host: String,
    pub port: u16,
}

#[derive(Debug)]
pub struct Proxy {
    pub address: SocketAddr,
}

pub fn start(port: u16, routes: Vec<Route>) -> io::Result<Proxy> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let address = listener.local_addr()?;
    let found = Arc::new(Found {
        routes,
        reached: Mutex::default(),
    });
    thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let found = Arc::clone(&found);
            thread::spawn(move || serve(client, &found));
        }
    });
    Ok(Proxy { address })
}

struct Found {
    routes: Vec<Route>,
    reached: Mutex<Vec<(String, SocketAddr)>>,
}

impl Found {
    fn connect(&self, route: &Route) -> Option<TcpStream> {
        let key = format!("{}:{}", route.host, route.port);
        let last = self
            .reached
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(found, _)| *found == key)
            .map(|(_, address)| *address);
        if let Some(stream) = last.and_then(|address| TcpStream::connect(address).ok()) {
            return Some(stream);
        }
        let addresses = (route.host.as_str(), route.port).to_socket_addrs().ok()?;
        let (address, stream) = addresses
            .filter(|address| Some(*address) != last)
            .find_map(|address| {
                TcpStream::connect(address)
                    .ok()
                    .map(|stream| (address, stream))
            })?;
        let mut reached = self.reached.lock().unwrap_or_else(PoisonError::into_inner);
        reached.retain(|(found, _)| *found != key);
        reached.push((key, address));
        Some(stream)
    }
}

fn matches(prefix: &str, path: &str) -> bool {
    let prefix = prefix.trim_end_matches('/');
    prefix.is_empty()
        || path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[must_use]
pub fn route<'a>(routes: &'a [Route], target: &str) -> Option<&'a Route> {
    let path = target.split(['?', '#']).next().unwrap_or(target);
    routes
        .iter()
        .filter(|route| matches(&route.path, path))
        .max_by_key(|route| route.path.trim_end_matches('/').len())
}

fn head(client: &mut TcpStream) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut read = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let count = client.read(&mut buffer).ok().filter(|count| *count > 0)?;
        read.extend_from_slice(&buffer[..count]);
        if let Some(end) = read.windows(4).position(|window| window == b"\r\n\r\n") {
            let rest = read.split_off(end + 4);
            return Some((read, rest));
        }
        if read.len() > HEAD_LIMIT {
            return None;
        }
    }
}

fn respond(mut client: &TcpStream, status: &str, message: &str) {
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Axle proxy</title><p style=\"font: 16px system-ui; margin: 2em\">{}</p>\n",
        message.replace('&', "&amp;").replace('<', "&lt;")
    );
    let _ = write!(
        client,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn rewritten(head: &str, client: Option<SocketAddr>) -> String {
    let mut lines = head.trim_end().split("\r\n");
    let request = lines.next().unwrap_or_default();
    let headers: Vec<(&str, &str)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim(), value.trim()))
        .collect();
    let upgrade = headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("upgrade"));
    let host = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("host"))
        .map_or("", |(_, value)| *value);
    let mut text = format!("{request}\r\n");
    for (name, value) in &headers {
        let dropped = DROPPED
            .iter()
            .any(|dropped| name.eq_ignore_ascii_case(dropped));
        if upgrade || !dropped {
            let _ = write!(text, "{name}: {value}\r\n");
        }
    }
    if !upgrade {
        text.push_str("Connection: close\r\n");
    }
    if let Some(client) = client {
        let _ = write!(text, "X-Forwarded-For: {}\r\n", client.ip());
    }
    let _ = write!(
        text,
        "X-Forwarded-Host: {host}\r\nX-Forwarded-Proto: http\r\n\r\n"
    );
    text
}

fn serve(mut client: TcpStream, found: &Found) {
    let Some((head, rest)) = head(&mut client) else {
        return;
    };
    let head = String::from_utf8_lossy(&head).into_owned();
    let target = head.split(' ').nth(1).unwrap_or("/");
    let Some(chosen) = route(&found.routes, target) else {
        respond(
            &client,
            "404 Not Found",
            &format!("No route in the [proxy] section of axle.toml matches {target}."),
        );
        return;
    };
    let Some(mut backend) = found.connect(chosen) else {
        respond(
            &client,
            "502 Bad Gateway",
            &format!(
                "Nothing is listening on {}:{} for {} yet. If its dev server is starting, reload in a moment.",
                chosen.host, chosen.port, chosen.path
            ),
        );
        return;
    };
    let text = rewritten(&head, client.peer_addr().ok());
    if backend.write_all(text.as_bytes()).is_err() || backend.write_all(&rest).is_err() {
        return;
    }
    let (Ok(mut from_client), Ok(mut to_backend), Ok(mut to_client)) =
        (client.try_clone(), backend.try_clone(), client.try_clone())
    else {
        return;
    };
    thread::spawn(move || {
        let _ = io::copy(&mut from_client, &mut to_backend);
        let _ = to_backend.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut backend, &mut to_client);
    let _ = client.shutdown(Shutdown::Both);
}

#[cfg(test)]
mod tests {
    use super::{Route, rewritten, route};

    fn to(path: &str, port: u16) -> Route {
        Route {
            path: path.to_owned(),
            host: "localhost".to_owned(),
            port,
        }
    }

    #[test]
    fn picks_the_longest_path_that_matches() {
        let routes = [to("/", 1), to("/api", 2), to("/api/admin/", 3)];
        let port = |target| route(&routes, target).map(|found| found.port);
        assert_eq!(port("/"), Some(1));
        assert_eq!(port("/apiary"), Some(1));
        assert_eq!(port("/api"), Some(2));
        assert_eq!(port("/api?page=2"), Some(2));
        assert_eq!(port("/api/users"), Some(2));
        assert_eq!(port("/api/admin"), Some(3));
        assert_eq!(port("/api/admin/users"), Some(3));
        assert_eq!(route(&routes[1..], "/docs"), None);
    }

    #[test]
    fn closes_plain_requests_and_keeps_upgrades() {
        let head = "GET /app HTTP/1.1\r\nHost: localhost:3000\r\nConnection: keep-alive\r\nAccept: */*\r\n\r\n";
        let text = rewritten(head, None);
        assert_eq!(
            text,
            "GET /app HTTP/1.1\r\nHost: localhost:3000\r\nAccept: */*\r\nConnection: close\r\nX-Forwarded-Host: localhost:3000\r\nX-Forwarded-Proto: http\r\n\r\n"
        );
        let socket = "GET /hmr HTTP/1.1\r\nHost: localhost:3000\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n";
        let text = rewritten(socket, None);
        assert!(
            text.contains("Connection: Upgrade\r\nUpgrade: websocket\r\n"),
            "{text}"
        );
        assert!(!text.contains("Connection: close"), "{text}");
    }
}
