# telegram: модуль Telegram Bot API на Rattle

[English](README.md)

Библиотека для Telegram Bot API в духе aiogram, без сторонних зависимостей.
Код лежит в `.rs`-файлах, то есть в [Rust-диалекте Rattle](https://github.com/anthropics/rattle/blob/main/rattle/tests/dialect/README.md),
поэтому собирается и обычным cargo.

## Пример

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

Этот код лежит в [examples/minimal.rs](examples/minimal.rs). Бот побольше (клавиатура, голосование,
отправка файла) в [src/main.rs](src/main.rs).

## Подключение в свой проект

Через cargo:

```toml
# Cargo.toml
[dependencies]
telegram = { git = "https://github.com/Venius24/rattle-telegram", tag = "v0.2.0" }
```

Через Rattle, если клон `rattle` с собранным компилятором лежит рядом с проектом:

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

**Обработчики.** `Dispatcher` отдаёт обновление первому подходящему обработчику в порядке
регистрации: `command`, `text_is`, `text`, `photo`, `document`, `any`, `message` (свой фильтр) и
`callback` (по началу данных кнопки). Это замыкания `FnMut`, так что они могут хранить состояние.

**Методы `Bot`.** `send_message`, `send_with` (ответ, клавиатура, разметка, без звука), `reply`,
`edit_message_text`, `delete_message`, `answer_callback`, `send_photo`, `send_document`, `get_file`,
`download`, `send_chat_action`, `set_my_commands`, `get_me`, `get_updates`. Любой другой метод
[Bot API](https://core.telegram.org/bots/api): `call("имя", &параметры)`.

**Ограничения.**
- Обновления обрабатываются по одному, медленный обработчик задерживает остальные. Async нет.
- Только long polling, без вебхуков.
- Читаются только сообщения, их правки и нажатия кнопок. Для правок обработчиков пока нет.
- Встроенного состояния диалога (FSM) нет.

## Состояние (2026-12-21)

| Что | Проверено |
|---|---|
| `cargo test` (16 тестов) | да, Windows |
| `bazel build //...`: сборка и проверки доказательств компилятором Rattle | да, WSL |
| Те же 16 тестов на коде, собранном Rattle | да |
| Пример бота из сборки Rattle против поддельного Bot API: клавиатуры, кнопки, файл, фото | да |
| Версия 0.1 (эхо-бот) в настоящем Telegram через stunnel | да, вручную |
| Пример бота 0.2 в настоящем Telegram через stunnel | да, вручную |

Функциональных контрактов пока нет, поэтому о поведении библиотеки ничего не доказано.
От Rattle здесь есть только доказательство безопасности (без неопределённого поведения),
паника и зацикливание им не исключаются, а паника в обработчике останавливает бота.

## TLS

В стандартной библиотеке Rattle нет TLS, а FFI лишает программу сквозного доказательства.
Поэтому клиент говорит по обычному HTTP только с loopback-адресом, а шифрует отдельный процесс:

- локальный [telegram-bot-api](https://github.com/tdlib/telegram-bot-api) (нужны `api_id` и `api_hash` с my.telegram.org);
- или stunnel с конфигурацией [stunnel.conf](stunnel.conf).

## Запуск

```powershell
cargo test
```

```powershell
$env:TELEGRAM_BOT_TOKEN = "<токен от @BotFather>"; cargo run --bin bot
```

Компилятором Rattle (x86-64 Linux, здесь WSL): папка должна лежать рядом с клоном `rattle`,
в котором уже собран `build/rattle`.

```bash
bazel build //...
bazel test //:test
```

Бинарник бота после сборки: `bazel-bin/bot`.

Запуск против настоящего Telegram (нужен `stunnel4`; скрипт сам поднимает и гасит туннель
и спрашивает токен, не показывая его):

```bash
bash run.sh
```

Берите отдельного бота: он забирает все входящие сообщения.

Адрес сервера задаёт `TELEGRAM_API_ADDR`, по умолчанию `127.0.0.1:8081`.
Обновление, на котором обработчик вернул ошибку, повторно не обрабатывается.
