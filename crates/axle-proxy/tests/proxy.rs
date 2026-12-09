use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use axle_proxy::{Route, start};

const PATIENCE: Duration = Duration::from_secs(10);

fn server(name: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
    let port = listener.local_addr().expect("an address").port();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut read = Vec::new();
            let mut buffer = [0; 4096];
            let end = loop {
                if let Some(end) = read.windows(4).position(|window| window == b"\r\n\r\n") {
                    break end + 4;
                }
                match stream.read(&mut buffer) {
                    Ok(count) if count > 0 => read.extend_from_slice(&buffer[..count]),
                    _ => break read.len(),
                }
            };
            let mut message = read.split_off(end);
            let request = String::from_utf8_lossy(&read).into_owned();
            let target = request.split(' ').nth(1).unwrap_or_default().to_owned();
            if request.contains("Upgrade: websocket") {
                let _ = stream.write_all(
                    b"HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n",
                );
                let mut more = vec![0; 5usize.saturating_sub(message.len())];
                if stream.read_exact(&mut more).is_ok() {
                    message.extend_from_slice(&more);
                    let _ = stream.write_all(&message.to_ascii_uppercase());
                }
                continue;
            }
            let closed = request.contains("Connection: close");
            let body = format!("{name} {target} closed={closed}");
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port
}

fn get(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("the proxy listens");
    stream.set_read_timeout(Some(PATIENCE)).expect("a timeout");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: keep-alive\r\n\r\n"
    )
    .expect("the request is sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("an answer");
    answer
}

fn route(path: &str, port: u16) -> Route {
    Route {
        path: path.to_owned(),
        host: "localhost".to_owned(),
        port,
    }
}

#[test]
fn sends_each_request_to_the_dev_server_for_its_path() {
    let (web, api) = (server("web"), server("api"));
    let proxy = start(0, vec![route("/", web), route("/api", api)]).expect("the proxy starts");
    let port = proxy.address.port();
    assert!(get(port, "/").ends_with("web / closed=true"));
    assert!(get(port, "/about").ends_with("web /about closed=true"));
    assert!(get(port, "/api/users?page=2").ends_with("api /api/users?page=2 closed=true"));
}

#[test]
fn says_why_when_it_cannot_send_a_request() {
    let free = TcpListener::bind("127.0.0.1:0")
        .expect("a port is free")
        .local_addr()
        .expect("an address")
        .port();
    let proxy = start(0, vec![route("/api", free)]).expect("the proxy starts");
    let port = proxy.address.port();
    let missing = get(port, "/docs");
    assert!(missing.starts_with("HTTP/1.1 404"), "{missing}");
    assert!(missing.contains("No route in the [proxy] section of axle.toml matches /docs."));
    let down = get(port, "/api");
    assert!(down.starts_with("HTTP/1.1 502"), "{down}");
    assert!(down.contains(&format!(
        "Nothing is listening on localhost:{free} for /api yet"
    )));
}

#[test]
fn passes_websocket_upgrades_through() {
    let web = server("web");
    let proxy = start(0, vec![route("/", web)]).expect("the proxy starts");
    let mut stream =
        TcpStream::connect(("127.0.0.1", proxy.address.port())).expect("the proxy listens");
    stream.set_read_timeout(Some(PATIENCE)).expect("a timeout");
    stream
        .write_all(b"GET /hmr HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\nhello")
        .expect("the request is sent");
    let mut answer = vec![0; 256];
    let mut read = 0;
    while !String::from_utf8_lossy(&answer[..read]).contains("HELLO") {
        let count = stream.read(&mut answer[read..]).expect("an answer");
        assert!(count > 0, "{}", String::from_utf8_lossy(&answer[..read]));
        read += count;
    }
    assert!(String::from_utf8_lossy(&answer[..read]).starts_with("HTTP/1.1 101"));
}

#[test]
fn refuses_a_port_another_program_has() {
    let taken = TcpListener::bind("127.0.0.1:0").expect("a port is free");
    let port = taken.local_addr().expect("an address").port();
    assert!(start(port, Vec::new()).is_err());
}
