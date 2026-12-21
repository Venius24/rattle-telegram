//! An echo bot on top of the `telegram` crate.

use std::net::SocketAddr;
use std::thread;
use std::time::Duration;

use telegram::{next_offset, Bot, Error};

/// The default port of a local `telegram-bot-api` server.
const DEFAULT_SERVER: &str = "127.0.0.1:8081";

fn answer(text: &str) -> String {
    if text == "/start" {
        String::from("Привет! Пришли любой текст, и я повторю его.")
    } else {
        text.to_string()
    }
}

fn connect() -> Result<Bot, Error> {
    let token = std::env::var("TELEGRAM_BOT_TOKEN").map_err(|_| Error::Config("TELEGRAM_BOT_TOKEN is not set"))?;
    let address = std::env::var("TELEGRAM_API_ADDR").unwrap_or_else(|_| DEFAULT_SERVER.to_string());
    let server = address.parse::<SocketAddr>().map_err(|_| Error::Config("TELEGRAM_API_ADDR is not ip:port"))?;
    Bot::new(server, &token)
}

fn main() {
    let bot = match connect() {
        Ok(bot) => bot,
        Err(error) => {
            eprintln!("{}", error);
            return;
        }
    };

    match bot.get_me() {
        Ok(name) => println!("running as @{}", name),
        Err(error) => {
            eprintln!("{}", error);
            return;
        }
    }

    let mut offset = 0;
    let mut pause = 1;
    loop {
        match bot.get_updates(offset, 30) {
            Ok(updates) => {
                pause = 1;
                for update in &updates {
                    if let Some(message) = &update.message {
                        // A reply that fails is not retried, so one bad chat can't stop the bot.
                        if let Err(error) = bot.send_message(message.chat_id, &answer(&message.text)) {
                            eprintln!("{}", error);
                        }
                    }
                    offset = next_offset(offset, update);
                }
            }
            Err(error) => {
                eprintln!("{}", error);
                let seconds = match error {
                    Error::Api { retry_after: Some(asked), .. } => asked,
                    _ => pause,
                };
                thread::sleep(Duration::from_secs(seconds));
                pause = (pause * 2).min(60);
            }
        }
    }
}
