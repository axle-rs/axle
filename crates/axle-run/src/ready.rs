use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use axle_config::Check;

const TRY: Duration = Duration::from_millis(200);

#[derive(Debug, Clone)]
pub(crate) struct Watch {
    pub(crate) check: Check,
    pub(crate) timeout: Duration,
}

pub(crate) fn passes(check: &Check) -> bool {
    match check {
        Check::Port(port) => [
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
        ]
        .into_iter()
        .any(|ip| TcpStream::connect_timeout(&SocketAddr::new(ip, *port), TRY).is_ok()),
        Check::Url(url) => answers(url),
        Check::Log(_) => false,
    }
}

fn answers(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let (host, path) = rest
        .find('/')
        .map_or((rest, "/"), |slash| (&rest[..slash], &rest[slash..]));
    let address = if host.rsplit(']').next().is_some_and(|end| end.contains(':')) {
        host.to_owned()
    } else {
        format!("{host}:80")
    };
    let Ok(addresses) = address.to_socket_addrs() else {
        return false;
    };
    addresses.into_iter().any(|address| {
        let Ok(mut stream) = TcpStream::connect_timeout(&address, TRY) else {
            return false;
        };
        let _ = stream.set_read_timeout(Some(TRY * 5));
        let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        if stream.write_all(request.as_bytes()).is_err() {
            return false;
        }
        let mut status = String::new();
        if BufReader::new(stream).read_line(&mut status).is_err() {
            return false;
        }
        status
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse::<u16>().ok())
            .is_some_and(|code| (200..400).contains(&code))
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use axle_config::Check;

    use super::passes;

    fn serve(status: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("an address").port();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut request = [0; 512];
                let _ = stream.read(&mut request);
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
            }
        });
        port
    }

    #[test]
    fn passes_when_the_port_listens_and_the_address_answers_without_an_error() {
        let healthy = serve("200 OK");
        let broken = serve("503 Service Unavailable");
        assert!(passes(&Check::Port(healthy)));
        assert!(passes(&Check::Url(format!(
            "http://127.0.0.1:{healthy}/health"
        ))));
        assert!(!passes(&Check::Url(format!(
            "http://127.0.0.1:{broken}/health"
        ))));
        let closed = TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("a free port")
            .port();
        assert!(!passes(&Check::Port(closed)));
        assert!(!passes(&Check::Log("ready".to_owned())));
    }
}
