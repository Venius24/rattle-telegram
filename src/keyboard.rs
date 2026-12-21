//! Keyboards. Buttons fill a row from the left, and `row` starts the next one.

use crate::json::Json;

/// Buttons under a message.
#[derive(Debug, Clone, Default)]
pub struct InlineKeyboard {
    rows: Vec<Vec<Json>>,
    current: Vec<Json>,
}

/// Buttons that replace the user's keyboard. A press sends the button's text.
#[derive(Debug, Clone, Default)]
pub struct ReplyKeyboard {
    rows: Vec<Vec<Json>>,
    current: Vec<Json>,
    one_time: bool,
}

#[derive(Debug, Clone)]
pub enum Markup {
    Inline(InlineKeyboard),
    Reply(ReplyKeyboard),
    /// Takes a reply keyboard away.
    Remove,
}

/// The rows, with the unfinished one.
fn all_rows(rows: &[Vec<Json>], current: &[Json]) -> Json {
    let mut all = Vec::new();
    for row in rows {
        all.push(Json::Array(row.clone()));
    }
    if !current.is_empty() {
        all.push(Json::Array(current.to_vec()));
    }
    Json::Array(all)
}

impl InlineKeyboard {
    pub fn new() -> InlineKeyboard {
        InlineKeyboard::default()
    }

    /// A button that sends `data` back as a callback query. Telegram takes at most 64 bytes of it.
    pub fn button(mut self, text: &str, data: &str) -> InlineKeyboard {
        self.current.push(Json::object(vec![("text", Json::str(text)), ("callback_data", Json::str(data))]));
        self
    }

    /// A button that opens a link.
    pub fn url(mut self, text: &str, url: &str) -> InlineKeyboard {
        self.current.push(Json::object(vec![("text", Json::str(text)), ("url", Json::str(url))]));
        self
    }

    pub fn row(mut self) -> InlineKeyboard {
        if !self.current.is_empty() {
            self.rows.push(self.current);
            self.current = Vec::new();
        }
        self
    }

    pub fn to_json(&self) -> Json {
        Json::object(vec![("inline_keyboard", all_rows(&self.rows, &self.current))])
    }
}

impl ReplyKeyboard {
    pub fn new() -> ReplyKeyboard {
        ReplyKeyboard::default()
    }

    pub fn button(mut self, text: &str) -> ReplyKeyboard {
        self.current.push(Json::object(vec![("text", Json::str(text))]));
        self
    }

    pub fn row(mut self) -> ReplyKeyboard {
        if !self.current.is_empty() {
            self.rows.push(self.current);
            self.current = Vec::new();
        }
        self
    }

    /// Hides the keyboard after a press.
    pub fn one_time(mut self) -> ReplyKeyboard {
        self.one_time = true;
        self
    }

    pub fn to_json(&self) -> Json {
        Json::object(vec![
            ("keyboard", all_rows(&self.rows, &self.current)),
            ("resize_keyboard", Json::Bool(true)),
            ("one_time_keyboard", Json::Bool(self.one_time)),
        ])
    }
}

impl Markup {
    pub fn to_json(&self) -> Json {
        match self {
            Markup::Inline(keyboard) => keyboard.to_json(),
            Markup::Reply(keyboard) => keyboard.to_json(),
            Markup::Remove => Json::object(vec![("remove_keyboard", Json::Bool(true))]),
        }
    }
}
