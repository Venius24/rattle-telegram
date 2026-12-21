//! A Telegram Bot API library with no dependencies.
//!
//! [`Bot`] calls the API, and a [`Dispatcher`] hands each update to the first handler that matches it.
//!
//! It speaks plain HTTP to a server on the loopback interface, which adds TLS:
//! either a local `telegram-bot-api` server or a TLS proxy in front of
//! api.telegram.org. The token therefore never crosses the network unencrypted.
//!
//! A `.rs` file is in Rattle's Rust dialect, so the same code builds with cargo.

pub mod bot;
pub mod dispatch;
pub mod http;
pub mod json;
pub mod keyboard;
pub mod types;

use std::fmt;

pub use crate::bot::{Bot, InputFile, ParseMode, SendOptions, escape_html, read_result};
pub use crate::dispatch::Dispatcher;
pub use crate::keyboard::{InlineKeyboard, Markup, ReplyKeyboard};
pub use crate::types::{
    CallbackQuery, Chat, Document, Message, PhotoSize, Update, UpdateKind, User, next_offset, read_updates,
};

#[derive(Debug)]
pub enum Error {
    /// The caller gave something that can't be sent.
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
