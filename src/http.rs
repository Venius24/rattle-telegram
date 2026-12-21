//! One HTTP request per connection, which is all that the client needs.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use crate::Error;

/// A larger answer is refused, so that a broken server can't exhaust the heap.
const MAX_RESPONSE: usize = 8 * 1024 * 1024;

pub struct Response {
    pub status: u16,
    pub body: String,
}

pub fn post_json(
    server: SocketAddr,
    host: &str,
    path: &str,
    body: &str,
    timeout: Duration,
) -> Result<Response, Error> {
    let mut stream = TcpStream::connect_timeout(&server, timeout).map_err(network)?;
    stream.set_read_timeout(Some(timeout)).map_err(network)?;
    stream.set_write_timeout(Some(timeout)).map_err(network)?;

    // HTTP/1.0 keeps the server from answering in chunks.
    let request = format!(
        "POST {} HTTP/1.0\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        path,
        host,
        body.len(),
        body
    );
    stream.write_all(request.as_bytes()).map_err(network)?;

    let mut received = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let count = stream.read(&mut chunk).map_err(network)?;
        if count == 0 {
            break;
        }
        received.extend_from_slice(&chunk[..count]);
        if received.len() > MAX_RESPONSE {
            return Err(Error::BadResponse("too large"));
        }
        if is_complete(&received) {
            break;
        }
    }

    parse_response(&received)
}

fn network(error: std::io::Error) -> Error {
    Error::Network(error.to_string())
}

/// Where the body starts.
fn body_start(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w[0] == b'\r' && w[1] == b'\n' && w[2] == b'\r' && w[3] == b'\n').map(|at| at + 4)
}

fn content_length(head: &str) -> Option<usize> {
    head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            value.trim().parse::<usize>().ok()
        } else {
            None
        }
    })
}

/// Whether the whole body that `Content-Length` promises has arrived.
fn is_complete(bytes: &[u8]) -> bool {
    let Some(start) = body_start(bytes) else {
        return false;
    };
    match std::str::from_utf8(&bytes[..start]).ok().and_then(content_length) {
        Some(length) => bytes.len() - start >= length,
        None => false,
    }
}

pub fn parse_response(bytes: &[u8]) -> Result<Response, Error> {
    let start = body_start(bytes).ok_or(Error::BadResponse("no end of headers"))?;
    let head = std::str::from_utf8(&bytes[..start]).map_err(|_| Error::BadResponse("headers are not text"))?;
    let status = head
        .strip_prefix("HTTP/1.")
        .and_then(|rest| rest.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or(Error::BadResponse("no status line"))?;

    let mut body = &bytes[start..];
    if let Some(length) = content_length(head) {
        if body.len() < length {
            return Err(Error::BadResponse("cut off"));
        }
        body = &body[..length];
    }

    let body = std::str::from_utf8(body).map_err(|_| Error::BadResponse("body is not UTF-8"))?;
    Ok(Response { status, body: body.to_string() })
}
