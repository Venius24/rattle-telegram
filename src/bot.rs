//! The calls of the Bot API.
//!
//! The common methods have functions of their own. [`Bot::call`] reaches all the others.

use std::net::SocketAddr;
use std::time::Duration;

use crate::Error;
use crate::http::{self, Request, Response};
use crate::json::Json;
use crate::keyboard::{InlineKeyboard, Markup};
use crate::types::{Message, Update, User, read_updates};

const CALL_TIMEOUT: Duration = Duration::from_secs(15);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_REPLY: usize = 8 * 1024 * 1024;
/// Telegram serves files of up to 20 MB, and the headers come on top.
const MAX_FILE: usize = 21 * 1024 * 1024;
const HOST: &str = "api.telegram.org";

#[derive(Debug, Clone, Copy)]
pub enum ParseMode {
    Html,
    MarkdownV2,
}

/// What a message can be sent with, besides its content.
#[derive(Debug, Clone, Default)]
pub struct SendOptions {
    /// The message of the same chat that this one answers.
    pub reply_to: Option<i64>,
    pub markup: Option<Markup>,
    pub parse_mode: Option<ParseMode>,
    /// Sends without a sound.
    pub silent: bool,
}

impl SendOptions {
    pub fn new() -> SendOptions {
        SendOptions::default()
    }

    pub fn reply_to(mut self, message_id: i64) -> SendOptions {
        self.reply_to = Some(message_id);
        self
    }

    pub fn markup(mut self, markup: Markup) -> SendOptions {
        self.markup = Some(markup);
        self
    }

    pub fn parse_mode(mut self, mode: ParseMode) -> SendOptions {
        self.parse_mode = Some(mode);
        self
    }

    pub fn silent(mut self) -> SendOptions {
        self.silent = true;
        self
    }

    fn fields(&self) -> Vec<(&'static str, Json)> {
        let mut fields = Vec::new();
        if let Some(id) = self.reply_to {
            fields.push(("reply_parameters", Json::object(vec![("message_id", Json::int(id))])));
        }
        if let Some(markup) = &self.markup {
            fields.push(("reply_markup", markup.to_json()));
        }
        match self.parse_mode {
            Some(ParseMode::Html) => fields.push(("parse_mode", Json::str("HTML"))),
            Some(ParseMode::MarkdownV2) => fields.push(("parse_mode", Json::str("MarkdownV2"))),
            None => {}
        }
        if self.silent {
            fields.push(("disable_notification", Json::Bool(true)));
        }
        fields
    }
}

/// A file to send.
#[derive(Debug, Clone)]
pub enum InputFile {
    /// A file that Telegram already has.
    Id(String),
    /// A file that Telegram fetches itself.
    Url(String),
    Upload { name: String, data: Vec<u8> },
}

/// `text` with the characters that the HTML parse mode reads escaped.
pub fn escape_html(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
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

fn read_reply(response: &Response) -> Result<Json, Error> {
    match std::str::from_utf8(&response.body) {
        Ok(text) => read_result(text),
        Err(_) => Err(Error::BadResponse("body is not UTF-8")),
    }
}

fn sent_message(result: &Json) -> Result<Message, Error> {
    Message::read(result).ok_or(Error::BadResponse("the result is not a message"))
}

fn contains(data: &[u8], part: &[u8]) -> bool {
    data.windows(part.len()).any(|window| window == part)
}

/// A boundary that the file doesn't hold.
fn boundary_for(data: &[u8]) -> String {
    let mut boundary = String::from("rattle-telegram-boundary");
    while contains(data, boundary.as_bytes()) {
        boundary.push('x');
    }
    boundary
}

/// The body of a `multipart/form-data` request with one file.
fn multipart(boundary: &str, fields: &[(&str, Json)], file_field: &str, name: &str, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    for (key, value) in fields {
        // Text goes as it is, and everything else as JSON.
        let value = match value {
            Json::String(text) => text.clone(),
            other => other.dump(),
        };
        let part = format!("--{}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{}\r\n", boundary, key, value);
        body.extend_from_slice(part.as_bytes());
    }

    // A quote or a line break would end the header early.
    let name: String = name.chars().map(|c| if c == '"' || c == '\\' || c < ' ' { '_' } else { c }).collect();
    let head = format!(
        "--{}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
        boundary, file_field, name
    );
    body.extend_from_slice(head.as_bytes());
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());
    body
}

pub struct Bot {
    server: SocketAddr,
    token: String,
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

    fn post(&self, method: &str, content_type: &str, body: &[u8], timeout: Duration) -> Result<Json, Error> {
        if method.is_empty() || !method.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(Error::Config("a method name has only letters and digits"));
        }

        let path = format!("/bot{}/{}", self.token, method);
        let request = Request { method: "POST", host: HOST, path: &path, content_type, body };
        let response = http::send(self.server, &request, timeout, MAX_REPLY)?;
        read_reply(&response)
    }

    fn call_within(&self, method: &str, params: &Json, timeout: Duration) -> Result<Json, Error> {
        self.post(method, "application/json", params.dump().as_bytes(), timeout)
    }

    /// Calls any method of the Bot API, and gives its `result`.
    pub fn call(&self, method: &str, params: &Json) -> Result<Json, Error> {
        self.call_within(method, params, CALL_TIMEOUT)
    }

    pub fn get_me(&self) -> Result<User, Error> {
        let result = self.call("getMe", &Json::object(Vec::new()))?;
        User::read(&result).ok_or(Error::BadResponse("the result is not a user"))
    }

    /// Waits up to `wait_seconds` for updates whose id is at least `offset`.
    pub fn get_updates(&self, offset: i64, wait_seconds: u32) -> Result<Vec<Update>, Error> {
        let wait = wait_seconds.min(50);
        let kinds = vec![Json::str("message"), Json::str("edited_message"), Json::str("callback_query")];
        let params = Json::object(vec![
            ("offset", Json::int(offset)),
            ("timeout", Json::int(i64::from(wait))),
            ("allowed_updates", Json::Array(kinds)),
        ]);
        let result = self.call_within("getUpdates", &params, Duration::from_secs(u64::from(wait)) + CALL_TIMEOUT)?;
        read_updates(&result)
    }

    pub fn send_message(&self, chat_id: i64, text: &str) -> Result<Message, Error> {
        self.send_with(chat_id, text, &SendOptions::new())
    }

    pub fn send_with(&self, chat_id: i64, text: &str, options: &SendOptions) -> Result<Message, Error> {
        let mut params = Json::object(vec![("chat_id", Json::int(chat_id)), ("text", Json::str(text))]);
        for (key, value) in options.fields() {
            params.set(key, value);
        }
        sent_message(&self.call("sendMessage", &params)?)
    }

    /// Sends `text` as a reply to `message`.
    pub fn reply(&self, message: &Message, text: &str) -> Result<Message, Error> {
        self.send_with(message.chat.id, text, &SendOptions::new().reply_to(message.id))
    }

    /// Replaces the text of a message that the bot sent. Without a keyboard, the old one goes away.
    pub fn edit_message_text(
        &self,
        chat_id: i64,
        message_id: i64,
        text: &str,
        keyboard: Option<&InlineKeyboard>,
    ) -> Result<(), Error> {
        let mut params = Json::object(vec![
            ("chat_id", Json::int(chat_id)),
            ("message_id", Json::int(message_id)),
            ("text", Json::str(text)),
        ]);
        if let Some(keyboard) = keyboard {
            params.set("reply_markup", keyboard.to_json());
        }
        self.call("editMessageText", &params)?;
        Ok(())
    }

    pub fn delete_message(&self, chat_id: i64, message_id: i64) -> Result<(), Error> {
        let params = Json::object(vec![("chat_id", Json::int(chat_id)), ("message_id", Json::int(message_id))]);
        self.call("deleteMessage", &params)?;
        Ok(())
    }

    /// Ends the wait that a press of an inline button shows. A `notice` pops up for the user.
    pub fn answer_callback(&self, query_id: &str, notice: Option<&str>) -> Result<(), Error> {
        let mut params = Json::object(vec![("callback_query_id", Json::str(query_id))]);
        if let Some(notice) = notice {
            params.set("text", Json::str(notice));
        }
        self.call("answerCallbackQuery", &params)?;
        Ok(())
    }

    /// Shows for a few seconds what the bot is doing, such as `typing` or `upload_document`.
    pub fn send_chat_action(&self, chat_id: i64, action: &str) -> Result<(), Error> {
        let params = Json::object(vec![("chat_id", Json::int(chat_id)), ("action", Json::str(action))]);
        self.call("sendChatAction", &params)?;
        Ok(())
    }

    /// Sets the menu of commands, as pairs of a name and its description.
    pub fn set_my_commands(&self, commands: &[(&str, &str)]) -> Result<(), Error> {
        let mut list = Vec::new();
        for (name, description) in commands {
            list.push(Json::object(vec![("command", Json::str(name)), ("description", Json::str(description))]));
        }
        self.call("setMyCommands", &Json::object(vec![("commands", Json::Array(list))]))?;
        Ok(())
    }

    fn send_file(
        &self,
        method: &str,
        field: &str,
        chat_id: i64,
        file: &InputFile,
        caption: &str,
        options: &SendOptions,
    ) -> Result<Message, Error> {
        let mut fields = vec![("chat_id", Json::int(chat_id))];
        if !caption.is_empty() {
            fields.push(("caption", Json::str(caption)));
        }
        for entry in options.fields() {
            fields.push(entry);
        }

        let result = match file {
            InputFile::Id(source) | InputFile::Url(source) => {
                fields.push((field, Json::str(source)));
                self.call(method, &Json::object(fields))?
            }
            InputFile::Upload { name, data } => {
                let boundary = boundary_for(data);
                let body = multipart(&boundary, &fields, field, name, data);
                let content_type = format!("multipart/form-data; boundary={}", boundary);
                self.post(method, &content_type, &body, UPLOAD_TIMEOUT)?
            }
        };
        sent_message(&result)
    }

    /// An empty `caption` is left out.
    pub fn send_photo(
        &self,
        chat_id: i64,
        photo: &InputFile,
        caption: &str,
        options: &SendOptions,
    ) -> Result<Message, Error> {
        self.send_file("sendPhoto", "photo", chat_id, photo, caption, options)
    }

    pub fn send_document(
        &self,
        chat_id: i64,
        document: &InputFile,
        caption: &str,
        options: &SendOptions,
    ) -> Result<Message, Error> {
        self.send_file("sendDocument", "document", chat_id, document, caption, options)
    }

    /// Where a file can be downloaded from, for [`Bot::download`].
    pub fn get_file(&self, file_id: &str) -> Result<String, Error> {
        let result = self.call("getFile", &Json::object(vec![("file_id", Json::str(file_id))]))?;
        match result.get("file_path").and_then(Json::as_str) {
            Some(path) => Ok(path.to_string()),
            None => Err(Error::BadResponse("getFile has no file_path")),
        }
    }

    pub fn download(&self, file_path: &str) -> Result<Vec<u8>, Error> {
        // The path goes into the request line as it is.
        if file_path.is_empty() || file_path.contains("..") || !file_path.bytes().all(|b| b > b' ' && b < 127) {
            return Err(Error::Config("not a file path from getFile"));
        }

        let path = format!("/file/bot{}/{}", self.token, file_path);
        let request = Request {
            method: "GET",
            host: HOST,
            path: &path,
            content_type: "application/octet-stream",
            body: &[],
        };
        let response = http::send(self.server, &request, UPLOAD_TIMEOUT, MAX_FILE)?;
        if response.status != 200 {
            return Err(Error::Api {
                code: i64::from(response.status),
                description: String::from("the file was not served"),
                retry_after: None,
            });
        }
        Ok(response.body)
    }
}
