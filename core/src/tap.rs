// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Asks the Tap for a stream.
//!
//! Why: the Tap makes the ring of a stream only when someone wants it, and sleeps 20 seconds after the last want. The audio
//! does not go over HTTP (HyperText Transfer Protocol): it is read from shared memory (follow.rs). This is only the want.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// The address of the Tap. Why: the Tap serves on this port on every machine.
pub const TAP: &str = "127.0.0.1:8467";

/// Asks for the levels of `flow`: the Tap wakes and gives the stream its ring. Gives false when no Tap answers.
pub fn want(tap: &str, flow: &str) -> bool {
    if !crate::names::safe_id(flow) {
        return false;
    }
    let run = || -> std::io::Result<bool> {
        let address = tap.to_socket_addrs()?.next().ok_or(std::io::ErrorKind::AddrNotAvailable)?;
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(300))?;
        stream.set_read_timeout(Some(Duration::from_millis(1500)))?;
        stream.set_write_timeout(Some(Duration::from_millis(500)))?;
        // One write: a server that answers after the first piece would close on the rest (reset).
        stream.write_all(format!("GET /api/mxl/flow/{flow}/levels HTTP/1.1\r\nHost: {tap}\r\nConnection: close\r\n\r\n").as_bytes())?;
        let mut status_bytes = [0u8; 12];
        stream.read_exact(&mut status_bytes)?;
        let ok = status_bytes.ends_with(b"200");
        let _ = stream.take(1 << 20).read_to_end(&mut Vec::new());
        Ok(ok)
    };
    run().unwrap_or(false)
}

/// Reads the body of `GET path` from the Tap (None when no Tap answers or it does not say 200). Why: the score source asks
/// for the games (/api/sports/outputs); the body is small JSON (JavaScript Object Notation).
pub fn get_text(tap: &str, path: &str) -> Option<String> {
    if !path.starts_with("/api/") || path.contains(' ') || path.contains("..") {
        return None;
    }
    let run = || -> std::io::Result<Option<String>> {
        let address = tap.to_socket_addrs()?.next().ok_or(std::io::ErrorKind::AddrNotAvailable)?;
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(300))?;
        stream.set_read_timeout(Some(Duration::from_millis(1500)))?;
        stream.set_write_timeout(Some(Duration::from_millis(500)))?;
        stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: {tap}\r\nConnection: close\r\n\r\n").as_bytes())?;
        let mut reply = Vec::new();
        stream.take(1 << 20).read_to_end(&mut reply)?;
        let text = String::from_utf8_lossy(&reply).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else { return Ok(None) };
        Ok(head.starts_with("HTTP/1.1 200").then(|| body.to_string()))
    };
    run().ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asks_for_the_flow_and_takes_no_path() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let mut request_bytes = [0u8; 256];
            let byte_count = connection.read(&mut request_bytes).unwrap();
            connection.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").unwrap();
            String::from_utf8_lossy(&request_bytes[..byte_count]).into_owned()
        });
        assert!(want(&address, "wbs-faders-aux"));
        assert!(server.join().unwrap().starts_with("GET /api/mxl/flow/wbs-faders-aux/levels HTTP/1.1\r\n"));
        assert!(!want(&address, "../x"));
        assert!(!want("127.0.0.1:1", "wbs-faders-aux"), "no Tap: false, no wait");
    }

    #[test]
    fn reads_the_body_and_refuses_other_paths() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let mut request_bytes = [0u8; 256];
            let _ = connection.read(&mut request_bytes).unwrap();
            connection.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"games\":[]}").unwrap();
        });
        assert_eq!(get_text(&address, "/api/sports/outputs").as_deref(), Some("{\"games\":[]}"));
        server.join().unwrap();
        assert_eq!(get_text(&address, "/etc/passwd"), None);
        assert_eq!(get_text(&address, "/api/../x"), None);
    }
}
