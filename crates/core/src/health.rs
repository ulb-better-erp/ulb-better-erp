//! `ulb health`: the container health check. The image has no shell and no
//! curl, so the binary asks its own server for `/up` over plain HTTP.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Address the probe connects to: the server's host and port, where a
/// wildcard host (`0.0.0.0`, `::`) means the loopback of the same family.
///
/// # Errors
///
/// Fails when host and port do not form an address.
pub fn target(host: &str, port: &str) -> Result<SocketAddr, String> {
    let host = match host {
        "0.0.0.0" | "" => "127.0.0.1",
        "::" | "[::]" => "[::1]",
        other => other,
    };
    format!("{host}:{port}")
        .to_socket_addrs()
        .map_err(|error| format!("`{host}:{port}`: {error}"))?
        .next()
        .ok_or_else(|| format!("`{host}:{port}` resolves to no address"))
}

/// Sends `GET /up` to `addr` and succeeds on status 200.
///
/// # Errors
///
/// Fails on a connection error, a timeout or any other status.
pub fn probe(addr: SocketAddr, timeout: Duration) -> Result<(), String> {
    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|error| format!("{addr}: {error}"))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|error| error.to_string())?;
    stream
        .write_all(b"GET /up HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .map_err(|error| error.to_string())?;
    let mut head = [0_u8; 32];
    let read = stream.read(&mut head).map_err(|error| error.to_string())?;
    let line = String::from_utf8_lossy(&head[..read]);
    match line.split_whitespace().nth(1) {
        Some("200") => Ok(()),
        Some(status) => Err(format!("/up answered {status}")),
        None => Err("no HTTP status line".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn serve_once(answer: &'static [u8]) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 256];
            let read = stream.read(&mut request).unwrap();
            assert!(request[..read].starts_with(b"GET /up HTTP/1.1\r\n"));
            stream.write_all(answer).unwrap();
        });
        addr
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn ok_on_200() {
        let addr = serve_once(b"HTTP/1.1 200 OK\r\n\r\nok");
        assert_eq!(probe(addr, SECOND), Ok(()));
    }

    #[test]
    fn fails_on_other_status() {
        let addr = serve_once(b"HTTP/1.1 503 Service Unavailable\r\n\r\n");
        assert_eq!(probe(addr, SECOND), Err("/up answered 503".to_owned()));
    }

    #[test]
    fn fails_on_garbage() {
        let addr = serve_once(b"");
        assert_eq!(probe(addr, SECOND), Err("no HTTP status line".to_owned()));
    }

    #[test]
    fn fails_when_nothing_listens() {
        // Port 1 is privileged, so no parallel test can listen there (a
        // freed ephemeral port can be taken again at once).
        let addr: SocketAddr = "127.0.0.1:1".parse().unwrap();
        assert!(probe(addr, SECOND).unwrap_err().starts_with(&addr.to_string()));
    }

    #[test]
    fn wildcard_hosts_become_loopback() {
        assert_eq!(target("0.0.0.0", "8000"), Ok("127.0.0.1:8000".parse().unwrap()));
        assert_eq!(target("", "8000"), Ok("127.0.0.1:8000".parse().unwrap()));
        assert_eq!(target("::", "8000"), Ok("[::1]:8000".parse().unwrap()));
        assert_eq!(target("[::]", "8000"), Ok("[::1]:8000".parse().unwrap()));
        assert_eq!(target("10.1.2.3", "81"), Ok("10.1.2.3:81".parse().unwrap()));
        assert!(target("127.0.0.1", "port").is_err());
    }
}
