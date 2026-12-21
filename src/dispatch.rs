//! Hands each update to the first handler that matches it, in the order of registration.

use std::thread;
use std::time::Duration;

use crate::Error;
use crate::bot::Bot;
use crate::types::{CallbackQuery, Message, Update, UpdateKind, next_offset};

type MessageHandler = Box<dyn FnMut(&Bot, &Message) -> Result<(), Error>>;
type CallbackHandler = Box<dyn FnMut(&Bot, &CallbackQuery) -> Result<(), Error>>;

enum Filter {
    Command(String),
    Exact(String),
    Text,
    Photo,
    Document,
    Any,
    Custom(Box<dyn Fn(&Message) -> bool>),
}

impl Filter {
    fn matches(&self, message: &Message, username: &str) -> bool {
        match self {
            Filter::Command(name) => match message.command() {
                // In a group, a command may name another bot.
                Some((command, Some(mention), _)) => {
                    command == name.as_str() && (username.is_empty() || mention.eq_ignore_ascii_case(username))
                }
                Some((command, None, _)) => command == name.as_str(),
                None => false,
            },
            Filter::Exact(text) => match &message.text {
                Some(sent) => sent.as_str() == text.as_str(),
                None => false,
            },
            Filter::Text => message.text.is_some(),
            Filter::Photo => !message.photo.is_empty(),
            Filter::Document => message.document.is_some(),
            Filter::Any => true,
            Filter::Custom(accepts) => accepts(message),
        }
    }
}

#[derive(Default)]
pub struct Dispatcher {
    /// The bot's own name, without `@`. Empty accepts a command for any bot.
    username: String,
    messages: Vec<(Filter, MessageHandler)>,
    callbacks: Vec<(String, CallbackHandler)>,
}

impl Dispatcher {
    pub fn new() -> Dispatcher {
        Dispatcher::default()
    }

    /// [`Dispatcher::run`] sets this itself.
    pub fn set_username(&mut self, username: &str) {
        self.username = username.to_string();
    }

    fn add(&mut self, filter: Filter, handler: impl FnMut(&Bot, &Message) -> Result<(), Error> + 'static) {
        self.messages.push((filter, Box::new(handler)));
    }

    /// Handles `/name`, with or without arguments.
    pub fn command(&mut self, name: &str, handler: impl FnMut(&Bot, &Message) -> Result<(), Error> + 'static) {
        self.add(Filter::Command(name.to_string()), handler);
    }

    /// Handles a message with exactly this text, such as a press of a reply button.
    pub fn text_is(&mut self, text: &str, handler: impl FnMut(&Bot, &Message) -> Result<(), Error> + 'static) {
        self.add(Filter::Exact(text.to_string()), handler);
    }

    /// Handles any text, commands included.
    pub fn text(&mut self, handler: impl FnMut(&Bot, &Message) -> Result<(), Error> + 'static) {
        self.add(Filter::Text, handler);
    }

    pub fn photo(&mut self, handler: impl FnMut(&Bot, &Message) -> Result<(), Error> + 'static) {
        self.add(Filter::Photo, handler);
    }

    pub fn document(&mut self, handler: impl FnMut(&Bot, &Message) -> Result<(), Error> + 'static) {
        self.add(Filter::Document, handler);
    }

    pub fn any(&mut self, handler: impl FnMut(&Bot, &Message) -> Result<(), Error> + 'static) {
        self.add(Filter::Any, handler);
    }

    /// Handles the messages that `filter` accepts.
    pub fn message(
        &mut self,
        filter: impl Fn(&Message) -> bool + 'static,
        handler: impl FnMut(&Bot, &Message) -> Result<(), Error> + 'static,
    ) {
        self.add(Filter::Custom(Box::new(filter)), handler);
    }

    /// Handles a press of an inline button whose data starts with `prefix`.
    pub fn callback(
        &mut self,
        prefix: &str,
        handler: impl FnMut(&Bot, &CallbackQuery) -> Result<(), Error> + 'static,
    ) {
        self.callbacks.push((prefix.to_string(), Box::new(handler)));
    }

    /// Runs the handler of one update, and says whether there was one.
    ///
    /// Edited messages have no handlers yet.
    pub fn dispatch(&mut self, bot: &Bot, update: &Update) -> Result<bool, Error> {
        match &update.kind {
            UpdateKind::Message(message) => {
                for entry in self.messages.iter_mut() {
                    if entry.0.matches(message, &self.username) {
                        (entry.1)(bot, message)?;
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            UpdateKind::Callback(query) => {
                let data = match &query.data {
                    Some(data) => data.as_str(),
                    None => "",
                };
                for entry in self.callbacks.iter_mut() {
                    if data.starts_with(entry.0.as_str()) {
                        (entry.1)(bot, query)?;
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            UpdateKind::EditedMessage(_) | UpdateKind::Other => Ok(false),
        }
    }

    /// Polls for updates and handles them, until Telegram refuses the token.
    ///
    /// A handler's error is printed, and its update is not handled again.
    pub fn run(&mut self, bot: &Bot) -> Result<(), Error> {
        let me = bot.get_me()?;
        if let Some(name) = &me.username {
            self.set_username(name);
            println!("running as @{}", name);
        }

        let mut offset = 0;
        let mut pause = 1;
        loop {
            match bot.get_updates(offset, 30) {
                Ok(updates) => {
                    pause = 1;
                    for update in &updates {
                        if let Err(error) = self.dispatch(bot, update) {
                            eprintln!("{}", error);
                        }
                        offset = next_offset(offset, update);
                    }
                }
                Err(error) => {
                    let seconds = match &error {
                        // The token was revoked, so no later call can succeed.
                        Error::Api { code: 401, .. } => return Err(error),
                        Error::Api { retry_after: Some(asked), .. } => *asked,
                        _ => pause,
                    };
                    eprintln!("{}", error);
                    thread::sleep(Duration::from_secs(seconds));
                    pause = (pause * 2).min(60);
                }
            }
        }
    }
}
