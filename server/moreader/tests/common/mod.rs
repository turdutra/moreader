//! Shared by the tests that run the real server as a process.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Whether a server answers HTTP on this port. A successful `connect` is not enough: on Linux a client
/// that keeps trying a free port from the ephemeral range can end up connected to itself.
pub fn answers(port: u16) -> bool {
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
        return false;
    };
    let timeout = Some(Duration::from_secs(2));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);
    let mut start = [0; 7];
    stream
        .write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .and_then(|()| stream.read_exact(&mut start))
        .is_ok()
        && &start == b"HTTP/1."
}
