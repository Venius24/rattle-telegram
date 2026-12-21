#!/bin/bash
# Runs the Rattle-built echo bot against the real Telegram, through stunnel. Needs Linux (WSL).
set -u
here=$(cd "$(dirname "$0")" && pwd)
bot=${BOT:-$here/bazel-bin/bot}
config=${STUNNEL_CONF:-$here/stunnel.conf}

# Looks at the socket list: connecting to the port would make stunnel call Telegram.
listening() { ss -Hltn 'sport = :8081' | grep -q .; }

[ -x "$bot" ] || { echo "No bot at $bot. Build it first: bazel build //..." >&2; exit 1; }
if listening; then
    echo "127.0.0.1:8081 is taken. Is the bot already running?" >&2
    exit 1
fi

stunnel4 "$config" &
tunnel=$!
trap 'kill "$tunnel" 2>/dev/null' EXIT
for _ in $(seq 50); do
    kill -0 "$tunnel" 2>/dev/null || { echo "stunnel did not start" >&2; exit 1; }
    listening && break
    sleep 0.1
done

# The token is read without echo and is only passed to the bot's environment.
if [ -z "${TELEGRAM_BOT_TOKEN:-}" ]; then
    read -rsp "Bot token from @BotFather (hidden, then Enter): " TELEGRAM_BOT_TOKEN
    echo
fi
export TELEGRAM_BOT_TOKEN=${TELEGRAM_BOT_TOKEN//[[:space:]]/}
echo "Starting the bot. Ctrl+C stops it."
"$bot"
