// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Asks the Tap for a stream.
//!
//! Why: the Tap makes the ring of a stream only when someone wants it, and sleeps 20 s after the last want. The audio
//! does not go over HTTP: it is read from shared memory (follow.rs). This is only the want.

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
        let addr = tap.to_socket_addrs()?.next().ok_or(std::io::ErrorKind::AddrNotAvailable)?;
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(300))?;
        s.set_read_timeout(Some(Duration::from_millis(1500)))?;
        s.set_write_timeout(Some(Duration::from_millis(500)))?;
        // One write: a server that answers after the first piece would close on the rest (reset).
        s.write_all(format!("GET /api/mxl/flow/{flow}/levels HTTP/1.1\r\nHost: {tap}\r\nConnection: close\r\n\r\n").as_bytes())?;
        let mut b = [0u8; 12];
        s.read_exact(&mut b)?;
        let ok = b.ends_with(b"200");
        let _ = s.take(1 << 20).read_to_end(&mut Vec::new());
        Ok(ok)
    };
    run().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asks_for_the_flow_and_takes_no_path() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap().to_string();
        let t = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut b = [0u8; 256];
            let n = c.read(&mut b).unwrap();
            c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").unwrap();
            String::from_utf8_lossy(&b[..n]).into_owned()
        });
        assert!(want(&a, "wbs-faders-aux"));
        assert!(t.join().unwrap().starts_with("GET /api/mxl/flow/wbs-faders-aux/levels HTTP/1.1\r\n"));
        assert!(!want(&a, "../x"));
        assert!(!want("127.0.0.1:1", "wbs-faders-aux"), "no Tap: false, no wait");
    }
}
