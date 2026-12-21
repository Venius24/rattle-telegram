# rattle-telegram

A Telegram Bot API library in the spirit of aiogram, written in [Rattle](https://github.com/anthropics/rattle),
with no third-party dependencies.

[Русская версия](README.ru.md)

The code is in `.rs` files, Rattle's
[Rust dialect](https://github.com/anthropics/rattle/blob/main/rattle/tests/dialect/README.md),
so cargo builds it too.

## Example

```rust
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
```

The same code is in [examples/minimal.rs](examples/minimal.rs). A fuller bot, with a reply keyboard,
voting buttons and file upload, is in [src/main.rs](src/main.rs).

## Use it in your project

With cargo:

```toml
# Cargo.toml
[dependencies]
telegram = { git = "https://github.com/Venius24/rattle-telegram", tag = "v0.2.0" }
```

With Rattle, where the `rattle` clone with a built compiler lies next to your project:

```python
# MODULE.bazel
bazel_dep(name = "rattle")
bazel_dep(name = "rattle_telegram")

local_path_override(module_name = "rattle", path = "../rattle/rattle")
git_override(
    module_name = "rattle_telegram",
    remote = "https://github.com/Venius24/rattle-telegram.git",
    tag = "v0.2.0",
)
```

```python
# BUILD.bazel
load("@rattle//bazel:rules.bzl", "rattle_binary")

rattle_binary(
    name = "bot",
    deps = [
        "@rattle//library/std",
        "@rattle_telegram//:telegram",
    ],
)
```

## API

**Handlers.** A `Dispatcher` gives each update to the first handler that matches it, in the order of
registration: `command`, `text_is`, `text`, `photo`, `document`, `any`, `message` (your own filter)
and `callback` (by the prefix of the button's data). Handlers are `FnMut` closures, so they can keep state.

**Methods of `Bot`.** `send_message`, `send_with` (reply, keyboard, parse mode, silent), `reply`,
`edit_message_text`, `delete_message`, `answer_callback`, `send_photo`, `send_document`, `get_file`,
`download`, `send_chat_action`, `set_my_commands`, `get_me`, `get_updates`. For any other method of
the [Bot API](https://core.telegram.org/bots/api) use `call("name", &params)`.

**Limits.**
- Updates are handled one at a time, so a slow handler delays the others. There is no async.
- Long polling only, no webhooks.
- Only messages, edited messages and button presses are read. Edited messages have no handlers yet.
- There is no built-in dialog state (FSM).

## Status (2026-12-21)

| What | Checked |
|---|---|
| `cargo test` (16 tests) | yes, Windows |
| `bazel build //...` with the Rattle compiler, including its proof checks | yes, Linux (WSL) |
| The same 16 tests on Rattle-built code | yes |
| The Rattle-built example bot against a fake Bot API: keyboards, buttons, upload, photo | yes |
| Version 0.1 (the echo bot) in real Telegram through stunnel | yes, by hand |
| The 0.2 example bot in real Telegram through stunnel | yes, by hand |

**What is not proved.** There are no functional contracts yet, so nothing is proved about what the library does.
Rattle's proof here covers safety only (no undefined behavior). It does not rule out panics or
non-termination, and a panic in a handler stops the bot. The tests are run, not proved.

## TLS

Rattle's standard library has no TLS, and calling into a C library would lose the end-to-end proof.
So the client speaks plain HTTP to a loopback address only (it refuses any other), and a separate
process encrypts: either [stunnel](stunnel.conf) or a local
[telegram-bot-api](https://github.com/tdlib/telegram-bot-api) server.

## Build and run

Rattle targets x86-64 Linux and has to be built from source, which takes hours and about 32 GiB of RAM.
This module was built against commit `3237c1496`.

Clone this repository next to the `rattle` clone, so that `MODULE.bazel` finds `../rattle/rattle`,
and build the compiler there first (`./bootstrap.sh`). Then:

```bash
bazel build //...
bazel test //:test
bash run.sh
```

`run.sh` needs `stunnel4`. It starts the tunnel, asks for the bot token without showing it,
runs the example bot and stops the tunnel afterwards. Use a separate bot: it takes every incoming message.

Without Rattle:

```bash
cargo test
```

`TELEGRAM_API_ADDR` sets the server address, `127.0.0.1:8081` by default.

## License

[Apache-2.0](LICENSE)
