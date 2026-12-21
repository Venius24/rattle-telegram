//! The parts of the Bot API's objects that the library reads.
//!
//! Every `read` gives `None` if a required field is missing. Unknown fields are skipped.

use crate::Error;
use crate::json::Json;

#[derive(Debug, Clone)]
pub struct User {
    pub id: i64,
    pub is_bot: bool,
    pub first_name: String,
    pub username: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Chat {
    pub id: i64,
    /// `private`, `group`, `supergroup` or `channel`.
    pub kind: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PhotoSize {
    pub file_id: String,
    pub width: i64,
    pub height: i64,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub file_id: String,
    pub file_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub id: i64,
    pub chat: Chat,
    /// Missing in channel posts.
    pub from: Option<User>,
    pub text: Option<String>,
    pub caption: Option<String>,
    /// The sizes of one photo, smallest first. Empty if there is none.
    pub photo: Vec<PhotoSize>,
    pub document: Option<Document>,
}

/// A press of an inline button.
#[derive(Debug, Clone)]
pub struct CallbackQuery {
    pub id: String,
    pub from: User,
    /// The message that has the button.
    pub message: Option<Message>,
    pub data: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateKind {
    Message(Message),
    EditedMessage(Message),
    Callback(CallbackQuery),
    /// A kind of update that the library doesn't read.
    Other,
}

#[derive(Debug, Clone)]
pub struct Update {
    pub id: i64,
    pub kind: UpdateKind,
}

fn number(json: &Json, key: &str) -> Option<i64> {
    json.get(key)?.as_i64()
}

fn text(json: &Json, key: &str) -> Option<String> {
    Some(json.get(key)?.as_str()?.to_string())
}

impl User {
    pub fn read(json: &Json) -> Option<User> {
        Some(User {
            id: number(json, "id")?,
            is_bot: json.get("is_bot").and_then(Json::as_bool).unwrap_or(false),
            first_name: text(json, "first_name")?,
            username: text(json, "username"),
        })
    }
}

impl Chat {
    pub fn read(json: &Json) -> Option<Chat> {
        Some(Chat {
            id: number(json, "id")?,
            kind: text(json, "type").unwrap_or_default(),
            title: text(json, "title"),
        })
    }
}

impl PhotoSize {
    pub fn read(json: &Json) -> Option<PhotoSize> {
        Some(PhotoSize {
            file_id: text(json, "file_id")?,
            width: number(json, "width").unwrap_or(0),
            height: number(json, "height").unwrap_or(0),
        })
    }
}

impl Document {
    pub fn read(json: &Json) -> Option<Document> {
        Some(Document { file_id: text(json, "file_id")?, file_name: text(json, "file_name") })
    }
}

impl Message {
    pub fn read(json: &Json) -> Option<Message> {
        let mut photo = Vec::new();
        if let Some(sizes) = json.get("photo").and_then(Json::as_array) {
            for size in sizes {
                if let Some(size) = PhotoSize::read(size) {
                    photo.push(size);
                }
            }
        }

        Some(Message {
            id: number(json, "message_id")?,
            chat: Chat::read(json.get("chat")?)?,
            from: json.get("from").and_then(User::read),
            text: text(json, "text"),
            caption: text(json, "caption"),
            photo,
            document: json.get("document").and_then(Document::read),
        })
    }

    /// The command that the text starts with: its name, the bot that it names, and the rest.
    pub fn command(&self) -> Option<(&str, Option<&str>, &str)> {
        let rest = self.text.as_ref()?.as_str().strip_prefix('/')?;
        let (head, args) = match rest.split_once(char::is_whitespace) {
            Some((head, args)) => (head, args.trim()),
            None => (rest, ""),
        };
        let (name, mention) = match head.split_once('@') {
            Some((name, mention)) => (name, Some(mention)),
            None => (head, None),
        };

        if name.is_empty() { None } else { Some((name, mention, args)) }
    }

    /// What follows the command, or nothing.
    pub fn command_args(&self) -> &str {
        match self.command() {
            Some((_, _, args)) => args,
            None => "",
        }
    }
}

impl CallbackQuery {
    pub fn read(json: &Json) -> Option<CallbackQuery> {
        Some(CallbackQuery {
            id: text(json, "id")?,
            from: User::read(json.get("from")?)?,
            message: json.get("message").and_then(Message::read),
            data: text(json, "data"),
        })
    }
}

fn read_kind(update: &Json) -> UpdateKind {
    if let Some(message) = update.get("message").and_then(Message::read) {
        UpdateKind::Message(message)
    } else if let Some(message) = update.get("edited_message").and_then(Message::read) {
        UpdateKind::EditedMessage(message)
    } else if let Some(query) = update.get("callback_query").and_then(CallbackQuery::read) {
        UpdateKind::Callback(query)
    } else {
        UpdateKind::Other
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
        let id = match number(item, "update_id") {
            Some(id) => id,
            None => return Err(Error::BadResponse("an update has no update_id")),
        };
        updates.push(Update { id, kind: read_kind(item) });
    }

    Ok(updates)
}

/// The offset that confirms `update`. It never moves backwards.
pub fn next_offset(current: i64, update: &Update) -> i64 {
    current.max(update.id.saturating_add(1))
}
