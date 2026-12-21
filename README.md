# rattle-telegram

A small Telegram Bot API client and echo bot written in [Rattle](https://github.com/anthropics/rattle),
with no third-party dependencies.

[Русская версия](README.ru.md)

The code is in `.rs` files, Rattle's
[Rust dialect](https://github.com/anthropics/rattle/blob/main/rattle/tests/dialect/README.md),
so cargo builds it too.

## Status (2026-12-21)

| What | Checked |
|---|---|
| `cargo test` (10 tests) | yes, Windows |
| `bazel build //...` with the Rattle compiler, including its proof checks | yes, Linux (WSL) |
| The same 10 tests on Rattle-built code | yes |
| The Rattle-built echo bot answering in real Telegram through stunnel | yes, by hand |

**What is not proved.** There are no functional contracts yet, so nothing is proved about what the module does.
Rattle's proof here covers safety only (no undefined behavior). It does not rule out panics or
non-termination. The tests are run, not proved.

## API

- `Bot::new(server, token)`, `get_me`, `get_updates`, `send_message`
- `next_offset` for long polling

Only text messages are read. A reply that fails to send is not retried.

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
runs the bot and stops the tunnel afterwards. Use a separate bot: the echo takes every incoming message.

Without Rattle:

```bash
cargo test
```

`TELEGRAM_API_ADDR` sets the server address, `127.0.0.1:8081` by default.

## License

[Apache-2.0](LICENSE)
