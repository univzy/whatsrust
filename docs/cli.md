# WhatsRust CLI

Run these commands from the `whatsrust` directory. After `cargo build --locked --release`, you can also run `target/release/whatsrust` on Linux or macOS, or `target\release\whatsrust.exe` on Windows.

| Command | Purpose |
| --- | --- |
| `whatsrust ping` | Link a device and reply to `ping` in your WhatsApp self-chat |
| `whatsrust listen` | Connect and print incoming message events to stdout as JSON Lines |
| `whatsrust serve [--bind 127.0.0.1] [--port 8765]` | Run the HTTP API and show pairing prompts in the terminal |
| `whatsrust send --to <recipient> --text <text>` | Send one message, print its ID as JSON, and disconnect |
| `whatsrust jid <recipient>` | Validate and print a canonical address without opening SQLite or connecting |
| `whatsrust --help` | Show options and subcommands |

The global option `--db <path>` selects the SQLite file. You can also set `WHATSRUST_DB`. The default `.whatsrust/session.db` is relative to the working directory. Pass `--pair-phone <number>` to a command that connects to request a link code for the account you want to pair.

## Pair a device

```sh
cargo run --locked -- listen
cargo run --locked -- listen --pair-phone +628123456789
```

Choose one command. To use a QR code, open **Linked devices → Link a device** and scan the latest code. To use a phone number, choose the phone-number linking option in that menu and enter the code from your terminal. If the code request fails, scan the QR code instead.

Pairing prompts appear on interactive stderr. You can redirect stdout to a file and still see the QR code. Treat the QR code and link code as session credentials.

## Test with ping

```sh
cargo run --locked -- ping
```

1. If a QR code appears, scan it from **Linked devices → Link a device** on your phone.
2. Wait for `WhatsApp is ready` in the terminal.
3. Open **Message Yourself** in WhatsApp and send `ping` or `/ping`. The reply is `pong` in the same chat.
4. Press `Ctrl+C` when you are done. To run the test again, reuse the SQLite session.

The command acts only on messages you send in your own self-chat. Stop any other WhatsRust process using the same database before starting it. The initial connection can take up to five minutes.

Run the command-matching test without connecting to WhatsApp.

```sh
cargo test --locked --bin whatsrust replies_only_to_ping_in_the_owners_self_chat
```

## Send and receive messages

For a paired session, stop any `listen` or `serve` process that uses the same SQLite file before running `send`.

```sh
cargo run --locked -- jid +628123456789
cargo run --locked -- send --to +628123456789 --text 'Hello from WhatsRust'
cargo run --locked -- listen > events.ndjson
```

Replace the example number with a test number you control. A recipient can be an international phone number without spaces, `628123456789@s.whatsapp.net`, a group JID such as `120363123456789012@g.us`, or a WhatsApp identity JID such as `123456789012345@lid`. Text must contain a non-whitespace character and fit within 4,096 UTF-8 bytes. The `send` command waits up to 90 seconds for the session to become ready.

Example `send` output.

```json
{"id":"MESSAGE_ID","to":"628123456789@s.whatsapp.net"}
```

Example `listen` output. The `timestamp` field uses Unix seconds. The `text` field is `null` when the event has no plain or extended text. Events from another device on the same account can have `from_me: true`.

```json
{"event":"message","data":{"id":"MESSAGE_ID","chat":"628123456789@s.whatsapp.net","sender":"628123456789@s.whatsapp.net","from_me":false,"is_group":false,"timestamp":1795910400,"text":"Hello"}}
{"event":"gap","data":{"missed":12}}
```

A `gap` event means the reader fell behind and messages were evicted from the in-memory buffer. Treat redirected output as conversation data because it contains message text.

## Sessions and troubleshooting

| Symptom | Action |
| --- | --- |
| `lock session` | Close the WhatsRust process using the same SQLite file. The `.whatsrust-lock` file stays on disk and the operating system releases its lock when the process exits. |
| QR code wraps or fails to scan | Widen your terminal and use one that supports Unicode and ANSI colors, then scan the latest code. Try `--pair-phone` if the problem persists. |
| Pairing requires an interactive terminal | Connect stderr to a terminal so that pairing credentials can be displayed locally. |
| Status remains `ready: false` | Wait for login and initial sync. For a new session, check the pairing prompts. For an existing session, check **Linked devices** and your internet connection. |
| `bind HTTP API` | Try another port, such as `serve --port 8766`. |
| The device was revoked | Link again with a new database, such as `--db .whatsrust/new-session.db`. |

While `serve` is running, send messages through `POST /v1/messages`. Store the database in a private directory owned by the application user. On Windows, the database inherits the directory's permissions. To back up the session, stop the process and copy the database along with any SQLite companion files that remain.
