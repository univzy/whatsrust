# WhatsRust

WhatsRust is an async Rust library for the WhatsApp Web multi-device protocol. It ports WhatsMeow workflows and includes all 60 protobuf schemas from the reference checkout. The workspace builds the protocol engine, transports, and SQLite storage from local source. It also provides a CLI and a local HTTP API. [Client API coverage](docs/coverage.md)

| Interface | Features |
| --- | --- |
| CLI | Link a device, receive messages as JSON Lines, send text, and validate chat addresses offline |
| HTTP API | Check session status, send text, and subscribe to message events over SSE |
| Rust library | Manage sessions, handle typed protocol events, and work with groups, media, presence, business, history, and newsletters |

## Requirements

- Rust stable 1.95 or newer and Cargo.
- A native compiler and linker to build SQLite. On Windows MSVC, install Visual Studio Build Tools with the **Desktop development with C++** workload and a Windows SDK.
- An interactive terminal and a WhatsApp account on your phone for initial linking.

## Quick start

From the directory containing `Cargo.toml`, run the message listener.

```sh
cargo run --locked -- listen
```

1. Open WhatsApp on your phone and select **Linked devices → Link a device**.
2. Scan the QR code in the terminal. Once linked, incoming messages appear as JSON Lines on stdout.
3. Press `Ctrl+C` to disconnect. The next run reuses `.whatsrust/session.db`.

To link with a code, run `cargo run --locked -- listen --pair-phone +628123456789` with the international number of the account you want to link. Choose phone-number linking in **Linked devices** and enter the code shown in the terminal. [Pairing guide](docs/cli.md#pair-a-device)

## Docker

Build the image with `docker build -t whatsrust:local .`. Use an interactive container for device linking and a named volume to reuse the SQLite session. Docker Compose runs the authenticated HTTP API with its host port bound to localhost. [Docker setup and commands](docs/docker.md)

## CLI

Show the available commands with `cargo run --locked -- --help`. For a standalone executable, run `cargo build --locked --release` and use `target/release/whatsrust` on Linux or macOS, or `target\release\whatsrust.exe` on Windows.

Validate a destination offline with `jid`. To send a message, use an already linked session and stop any listener or server using the same database first. Replace the example number with your test destination.

```sh
cargo run --locked -- jid +628123456789
cargo run --locked -- send --to +628123456789 --text "Hello from WhatsRust"
```

`send` prints the message ID and recipient as JSON, then disconnects. [CLI commands and output examples](docs/cli.md)

### Optional ping test

Run `cargo run --locked -- ping` to check receiving and sending on a linked account. Once the terminal reports that WhatsApp is ready, send `ping` or `/ping` in your **Message Yourself** chat. WhatsRust replies `pong` in that chat. [Ping walkthrough](docs/cli.md#test-with-ping)

## HTTP API

Set `WHATSRUST_API_TOKEN` before running `cargo run --locked -- serve`. The API listens on `127.0.0.1:8765` by default. Use `--port` to choose another port and send `Authorization: Bearer <token>` with requests to the `/v1/` endpoints. [Token setup and request examples](docs/http.md#start-the-server)

| Endpoint | Purpose |
| --- | --- |
| `GET /healthz` | Check that the HTTP server is running |
| `GET /v1/status` | Check connection, login, and send readiness |
| `POST /v1/messages` | Send text to a chat |
| `GET /v1/events` | Subscribe to live message events over SSE |

## Rust library

Once the repository is available on GitHub, add it to your application's `Cargo.toml`.

```toml
[dependencies]
whatsrust = { git = "https://github.com/univzy/whatsrust.git", default-features = false }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "signal", "sync"] }
```

`default-features = false` builds the library without its CLI and HTTP server dependencies. For local development, replace the `git` field with `path = "../whatsrust"`. Pin a Git commit with `rev` or a published Git tag with `tag` when your application needs a fixed version. [Cargo Git dependencies](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#specifying-dependencies-from-git-repositories)

Use `Session::open` to create or restore a session, `Session::run_until` to run the connection, and `Client::subscribe` to receive message summaries. Native protocol types are available through `whatsrust::protocol`. The original reference schemas are available through `whatsrust::proto`. [Library examples](docs/library.md) · [Engine crate](crates/whatsrust-engine/README.md)

## Session files

Use `--db <path>` or `WHATSRUST_DB` to choose a SQLite file. Run one WhatsRust process per session database and keep the file private because it stores linked-device credentials. If a link is revoked, use a fresh database and pair again. [Session troubleshooting and backups](docs/cli.md#sessions-and-troubleshooting)

## Documentation

- [CLI and troubleshooting](docs/cli.md)
- [Docker and Docker Compose](docs/docker.md)
- [HTTP endpoints, responses, and SSE events](docs/http.md)
- [Rust library and protocol access](docs/library.md)
- [Migrating from WhatsMeow and compatibility notes](docs/migration.md)
- [Method-by-method client API coverage](docs/coverage.md)

## Project layout

```text
whatsrust/
├── Cargo.toml       # Library and binary package
├── Cargo.lock       # Locked dependencies for reproducible builds
├── crates/
│   ├── whatsrust-engine/ # Client, protocol, storage, and transport source
│   └── whatsrust-proto/ # Reference schemas and native protobuf generation
├── docs/            # CLI, HTTP, library, migration, and coverage guides
└── src/
    ├── lib.rs       # Library exports
    ├── address.rs   # Recipient validation and normalization
    ├── client.rs    # Status, messages, and send results
    ├── session.rs   # Pairing, SQLite, and connection lifecycle
    ├── features/    # Account, business, group, history, media, and other operations
    ├── main.rs      # Binary entry point
    ├── cli.rs       # Arguments, terminal output, and shutdown
    ├── cli/ping.rs  # Linked-account messaging test
    └── api.rs       # HTTP routes, authentication, and SSE
```

## Build checks

```sh
cargo fmt --all -- --check
cargo test --locked -p whatsrust --no-default-features
cargo clippy --locked -p whatsrust -p whatsrust-proto --all-targets --no-deps -- -D warnings
cargo test --locked --workspace -- --test-threads=1
cargo doc --locked --no-deps
```

Local tests run without a WhatsApp account. They cover session locking, HTTP routes, protobuf interoperability, media downloads with mock responses, and CLI ping matching.

## Contributing

1. Run `git status` and `git branch --show-current`. If you find uncommitted changes you did not make, check with the owner before continuing.
2. Fetch `origin` and branch from its up-to-date default branch. Use `<type>/<short-kebab-description>`, such as `docs/git-workflow` or `fix/media-download`, and keep each branch focused on one task.
3. Make small, focused commits. Stage specific files, review `git diff --staged` for secrets and generated artifacts, and run the [build checks](#build-checks) before committing.
4. Use Conventional Commits in the form `<type>(<scope>): <summary>`. Write the summary in lowercase imperative mood, keep it under 72 characters, and omit the trailing period. For example, `docs(readme): document git workflow`.
5. Push your task branch with `git push -u origin <branch>` and share the branch name, commits, changes, test results, and any follow-ups for review. Leave the merge to the maintainer.

Get explicit approval before destructive Git operations, history rewrites on shared branches, or changes to Git configuration, hooks, or remotes. See the full rules for handling conflicts and correcting mistakes. [Git workflow rules](docs/gitrules.md)

### Automated checks and reviews

GitHub Actions runs formatting, Clippy, workspace tests, and the library-only build on pull requests and pushes to `main`. The workflow is also available from the **Actions** tab. [Rust CI workflow](.github/workflows/ci.yml)

Install the CodeRabbit GitHub App for `univzy/whatsrust` and merge the [repository configuration](.coderabbit.yaml) to the default branch. CodeRabbit then reviews ready pull requests targeting that branch and refreshes reviews after new commits. Issue enrichment adds context such as related issues and possible duplicates. Open a test issue and a ready pull request to verify the app after setup. [CodeRabbit setup](https://docs.coderabbit.ai/getting-started/quickstart) · [Issue enrichment](https://docs.coderabbit.ai/issues/enrichment)

## Hosting the source

Use this `whatsrust` directory as the GitHub repository root. Include `Cargo.lock`, the whole `crates/` directory, and the documentation and license files. Cargo resolves the engine and schema crates from the same checkout. The repository ignores the local `.whatsrust/` session directory and the `target/` build directory.

## Credits

- **Tulir Asokan** created WhatsMeow. His work and the contributions of the WhatsMeow community provide the protocol behavior, API, and protobuf reference for this port. [Tulir Asokan](https://github.com/tulir) · [WhatsMeow](https://github.com/tulir/whatsmeow)
- **whatsapp-rust contributors** developed the MIT-licensed protocol implementation incorporated into `whatsrust-engine` from release 0.7.0. [whatsapp-rust](https://github.com/oxidezap/whatsapp-rust) · [Engine provenance](crates/whatsrust-engine/README.md)

## License

The WhatsRust application uses MPL-2.0. The imported protocol engine and its supporting crates retain their MIT license. [WhatsRust license](LICENSE) · [Engine license](crates/whatsrust-engine/LICENSE)
