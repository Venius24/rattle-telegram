//! One HTTP request per connection, which is all that the client needs.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use crate::Error;

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

pub struct Request<'a> {
    pub method: &'a str,
    pub host: &'a str,
    pub path: &'a str,
    pub content_type: &'a str,
    pub body: &'a [u8],
}

/// Sends `request` and reads the answer. One over `limit` bytes is refused, so that a broken server
/// can't exhaust the heap.
pub fn send(server: SocketAddr, request: &Request<'_>, timeout: Duration, limit: usize) -> Result<Response, Error> {
    let mut stream = TcpStream::connect_timeout(&server, timeout).map_err(network)?;
    stream.set_read_timeout(Some(timeout)).map_err(network)?;
    stream.set_write_timeout(Some(timeout)).map_err(network)?;

    // HTTP/1.0 keeps the server from answering in chunks.
    let head = format!(
        "{} {} HTTP/1.0\r\nHost: {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        request.method,
        request.path,
        request.host,
        request.content_type,
        request.body.len()
    );
    stream.write_all(head.as_bytes()).map_err(network)?;
    stream.write_all(request.body).map_err(network)?;

    let mut received = Vec::new();
    let mut chunk = [0u8; 4096];
    // Found once, so that a large answer isn't searched again after each chunk.
    let mut expected: Option<usize> = None;
    loop {
        let count = stream.read(&mut chunk).map_err(network)?;
        if count == 0 {
            break;
        }
        received.extend_from_slice(&chunk[..count]);
        if received.len() > limit {
            return Err(Error::BadResponse("too large"));
        }
        if expected.is_none() {
            expected = expected_length(&received);
        }
        if let Some(length) = expected {
            if received.len() >= length {
                break;
            }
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

/// How long the whole answer is, once its headers have arrived and promise a length.
fn expected_length(bytes: &[u8]) -> Option<usize> {
    let start = body_start(bytes)?;
    let head = std::str::from_utf8(&bytes[..start]).ok()?;
    Some(start.saturating_add(content_length(head)?))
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

    Ok(Response { status, body: body.to_vec() })
}
