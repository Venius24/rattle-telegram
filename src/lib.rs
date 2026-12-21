//! A small Telegram Bot API client with no dependencies.
//!
//! It speaks plain HTTP to a server on the loopback interface, which adds TLS:
//! either a local `telegram-bot-api` server or a TLS proxy in front of
//! api.telegram.org. The token therefore never crosses the network unencrypted.
//!
//! A `.rs` file is in Rattle's Rust dialect, so the same code builds with cargo.

pub mod http;
pub mod json;

use std::fmt;
use std::net::SocketAddr;
use std::time::Duration;

use crate::json::Json;

const CALL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub enum Error {
    Config(&'static str),
    Network(String),
    BadResponse(&'static str),
    Api { code: i64, description: String, retry_after: Option<u64> },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Config(what) => write!(f, "configuration: {}", what),
            Error::Network(what) => write!(f, "network: {}", what),
            Error::BadResponse(what) => write!(f, "bad response: {}", what),
            Error::Api { code, description, .. } => write!(f, "Telegram error {}: {}", code, description),
        }
    }
}

#[derive(Debug)]
pub struct Message {
    pub chat_id: i64,
    pub text: String,
}

#[derive(Debug)]
pub struct Update {
    pub id: i64,
    /// Set only for a new text message.
    pub message: Option<Message>,
}

pub struct Bot {
    server: SocketAddr,
    token: String,
}

impl Bot {
    pub fn new(server: SocketAddr, token: &str) -> Result<Bot, Error> {
        if !server.ip().is_loopback() {
            return Err(Error::Config("the API server must be on the loopback interface"));
        }

        if !is_token(token) {
            return Err(Error::Config("the token must look like 123456:ABC-def_0"));
        }

        Ok(Bot { server, token: token.to_string() })
    }

    /// The bot's username.
    pub fn get_me(&self) -> Result<String, Error> {
        let result = self.call("getMe", "{}", CALL_TIMEOUT)?;
        match result.get("username").and_then(Json::as_str) {
            Some(name) => Ok(name.to_string()),
            None => Err(Error::BadResponse("getMe has no username")),
        }
    }

    /// Waits up to `wait_seconds` for updates whose id is at least `offset`.
    pub fn get_updates(&self, offset: i64, wait_seconds: u32) -> Result<Vec<Update>, Error> {
        let wait = wait_seconds.min(50);
        let body = format!(
            "{{\"offset\":{},\"timeout\":{},\"allowed_updates\":[\"message\"]}}",
            offset, wait
        );
        let result = self.call("getUpdates", &body, Duration::from_secs(u64::from(wait)) + CALL_TIMEOUT)?;
        read_updates(&result)
    }

    pub fn send_message(&self, chat_id: i64, text: &str) -> Result<(), Error> {
        let body = format!("{{\"chat_id\":{},\"text\":{}}}", chat_id, json::quote(text));
        self.call("sendMessage", &body, CALL_TIMEOUT)?;
        Ok(())
    }

    fn call(&self, method: &str, body: &str, timeout: Duration) -> Result<Json, Error> {
        let path = format!("/bot{}/{}", self.token, method);
        let response = http::post_json(self.server, "api.telegram.org", &path, body, timeout)?;
        read_result(&response.body)
    }
}

/// Unwraps the `{"ok":..,"result":..}` envelope of the Bot API.
pub fn read_result(body: &str) -> Result<Json, Error> {
    let reply = match Json::parse(body) {
        Some(reply) => reply,
        None => return Err(Error::BadResponse("not JSON")),
    };

    match reply.get("ok").and_then(Json::as_bool) {
        Some(true) => match reply.get("result") {
            Some(result) => Ok(result.clone()),
            None => Err(Error::BadResponse("no result")),
        },
        Some(false) => Err(Error::Api {
            code: reply.get("error_code").and_then(Json::as_i64).unwrap_or(0),
            description: reply.get("description").and_then(Json::as_str).unwrap_or("").to_string(),
            retry_after: reply
                .get("parameters")
                .and_then(|parameters| parameters.get("retry_after"))
                .and_then(Json::as_i64)
                .and_then(|seconds| u64::try_from(seconds).ok()),
        }),
        None => Err(Error::BadResponse("no ok field")),
    }
}

/// Reads the result of getUpdates.
pub fn read_updates(result: &Json) -> Result<Vec<Update>, Error> {
    let items = match result.as_array() {
        Some(items) => items,
        None => return Err(Error::BadResponse("updates are not an array")),
    };

    let mut updates = Vec::new();
    for item in items {
        let id = match item.get("update_id").and_then(Json::as_i64) {
            Some(id) => id,
            None => return Err(Error::BadResponse("an update has no update_id")),
        };
        updates.push(Update { id, message: item.get("message").and_then(read_message) });
    }

    Ok(updates)
}

fn read_message(message: &Json) -> Option<Message> {
    let chat_id = message.get("chat")?.get("id")?.as_i64()?;
    let text = message.get("text")?.as_str()?.to_string();
    Some(Message { chat_id, text })
}

/// The offset that confirms `update`. It never moves backwards.
pub fn next_offset(current: i64, update: &Update) -> i64 {
    current.max(update.id.saturating_add(1))
}

fn is_token(token: &str) -> bool {
    match token.split_once(':') {
        Some((id, secret)) => {
            !id.is_empty()
                && !secret.is_empty()
                && id.bytes().all(|b| b.is_ascii_digit())
                && secret.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        }
        None => false,
    }
}
