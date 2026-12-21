//! An example bot on top of the `telegram` crate.

use std::net::SocketAddr;

use telegram::{
    Bot, CallbackQuery, Dispatcher, Error, InlineKeyboard, InputFile, Markup, Message, ReplyKeyboard, SendOptions,
};

/// The default port of a local `telegram-bot-api` server.
const DEFAULT_SERVER: &str = "127.0.0.1:8081";

fn connect() -> Result<Bot, Error> {
    let token = std::env::var("TELEGRAM_BOT_TOKEN").map_err(|_| Error::Config("TELEGRAM_BOT_TOKEN is not set"))?;
    let address = std::env::var("TELEGRAM_API_ADDR").unwrap_or_else(|_| DEFAULT_SERVER.to_string());
    let server = address.parse::<SocketAddr>().map_err(|_| Error::Config("TELEGRAM_API_ADDR is not ip:port"))?;
    Bot::new(server, &token)
}

fn start(bot: &Bot, message: &Message) -> Result<(), Error> {
    let keyboard = ReplyKeyboard::new().button("Голосование").button("Файл").row().button("Помощь");
    let options = SendOptions::new().markup(Markup::Reply(keyboard));
    bot.send_with(message.chat.id, "Привет! Это пример бота на Rattle. Нажми кнопку или напиши что-нибудь.", &options)?;
    Ok(())
}

fn votes(up: u32, down: u32) -> InlineKeyboard {
    InlineKeyboard::new()
        .button(&format!("👍 {}", up), "vote:up")
        .button(&format!("👎 {}", down), "vote:down")
}

fn help(bot: &Bot, message: &Message) -> Result<(), Error> {
    let text = "/start — меню\n/vote — голосование\n/file — пришлю файл\nНа фото отвечу его размером, текст повторю.";
    bot.send_message(message.chat.id, text)?;
    Ok(())
}

fn vote(bot: &Bot, message: &Message) -> Result<(), Error> {
    let options = SendOptions::new().markup(Markup::Inline(votes(0, 0)));
    bot.send_with(message.chat.id, "Как тебе бот?", &options)?;
    Ok(())
}

fn file(bot: &Bot, message: &Message) -> Result<(), Error> {
    bot.send_chat_action(message.chat.id, "upload_document")?;
    let data = "Этот файл собрал и отправил бот на Rattle.\n".as_bytes().to_vec();
    let upload = InputFile::Upload { name: String::from("hello.txt"), data };
    bot.send_document(message.chat.id, &upload, "Вот файл", &SendOptions::new())?;
    Ok(())
}

fn photo(bot: &Bot, message: &Message) -> Result<(), Error> {
    // The last size is the largest.
    if let Some(size) = message.photo.last() {
        bot.reply(message, &format!("Фото {}×{}", size.width, size.height))?;
    }
    Ok(())
}

fn main() {
    let bot = match connect() {
        Ok(bot) => bot,
        Err(error) => {
            eprintln!("{}", error);
            return;
        }
    };

    let mut dispatcher = Dispatcher::new();
    dispatcher.command("start", start);
    dispatcher.command("help", help);
    dispatcher.text_is("Помощь", help);
    dispatcher.command("vote", vote);
    dispatcher.text_is("Голосование", vote);
    dispatcher.command("file", file);
    dispatcher.text_is("Файл", file);

    // The counts belong to the handler, and last as long as the bot runs.
    let (mut up, mut down) = (0u32, 0u32);
    dispatcher.callback("vote:", move |bot: &Bot, query: &CallbackQuery| {
        match query.data.as_ref().map(|data| data.as_str()) {
            Some("vote:up") => up = up.saturating_add(1),
            _ => down = down.saturating_add(1),
        }
        bot.answer_callback(&query.id, Some("Голос принят"))?;
        if let Some(message) = &query.message {
            bot.edit_message_text(message.chat.id, message.id, "Как тебе бот?", Some(&votes(up, down)))?;
        }
        Ok(())
    });

    dispatcher.photo(photo);
    dispatcher.text(|bot: &Bot, message: &Message| {
        if let Some(text) = &message.text {
            bot.send_message(message.chat.id, text)?;
        }
        Ok(())
    });

    if let Err(error) = bot.set_my_commands(&[("start", "Меню"), ("vote", "Голосование"), ("file", "Прислать файл")]) {
        eprintln!("{}", error);
    }
    if let Err(error) = dispatcher.run(&bot) {
        eprintln!("{}", error);
    }
}
