use telegram::{Bot, Dispatcher, Error, InlineKeyboard, Markup, SendOptions};

fn main() -> Result<(), Error> {
    // 127.0.0.1:8081 is where the TLS tunnel listens.
    let bot = Bot::new("127.0.0.1:8081".parse().unwrap(), "123456:your-token")?;
    let mut dp = Dispatcher::new();

    dp.command("start", |bot, message| {
        let keyboard = InlineKeyboard::new().button("Like", "like").url("Source", "https://github.com/Venius24/rattle-telegram");
        bot.send_with(message.chat.id, "Hi!", &SendOptions::new().markup(Markup::Inline(keyboard)))?;
        Ok(())
    });
    dp.callback("like", |bot, query| bot.answer_callback(&query.id, Some("Thanks!")));
    dp.text(|bot, message| {
        bot.reply(message, message.text.as_ref().map_or("", |text| text.as_str()))?;
        Ok(())
    });

    dp.run(&bot)
}
