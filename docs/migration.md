# Migrating from WhatsMeow

WhatsRust uses WhatsMeow commit `189ca997a8a88e0ae1b8849164a953993a8053ea` as its migration reference and includes the original protobuf schemas. The local `whatsrust-engine` and supporting crates contain the connection, cryptography, and storage implementation imported from `whatsapp-rust` 0.7.0. Go callers need to adapt to the Rust API, types, and SQLite schema. [Full client API coverage](coverage.md) · [Engine provenance](../crates/whatsrust-engine/README.md)

## API mapping

| WhatsMeow (Go) | WhatsRust (Rust) | Interface |
| --- | --- | --- |
| `whatsmeow.NewClient` with `sqlstore` | `Session::open` | Library, automatic in the CLI |
| `Connect` and `Disconnect` | `Session::run_until(stop)` | Library, automatic in the CLI |
| `GetQRChannel`, `PairPhone` | `PairingEvent` callback | Library, terminal |
| `types.ParseJID` | `parse_recipient` for chat destinations or `protocol::Jid` for protocol addresses | Library, `jid` |
| `SendMessage` for text | `Client::send_text` | Library, CLI, HTTP |
| `AddEventHandler` with `events.Message` | `Client::subscribe` for summaries or `raw().subscribe` for typed protocol events | Library, CLI, SSE |
| `SendMessage` with protobuf | `raw().send_message` and `protocol::waproto` | Protocol library |
| `Upload` and `Download` | `Client::upload` and `Client::download` | Rust library |
| `GetGroupInfo`, `GetJoinedGroups` | `client.groups().get_metadata`, `client.groups().get_participating` | Rust library |
| `GetOrderDetails` and `GetContactQRLink` | `Client::get_order_details` and `Client::get_contact_qr_link` | Rust library |
| `ParseWebMessage` and `DownloadHistorySync` | `Client::parse_web_message` and `Client::download_history_sync` | Rust library |
| Go protobuf packages | `whatsrust::proto` | Rust library |
| `MarkRead`, `SendPresence`, `SendChatPresence` | `raw().mark_as_read`, `raw().presence()`, `raw().chatstate()` | Protocol library |
| `IsOnWhatsApp`, `GetUserInfo` | `raw().contacts().is_on_whatsapp`, `raw().contacts()` | Protocol library |
| Pin, mute, archive, and app state | `raw().chat_actions()` | Protocol library |
| Status and newsletters | `raw().status()`, `raw().newsletter()` | Protocol library |

The mapping shows equivalent integration entry points. Parameters, events, and behavior can differ. The CLI and HTTP API cover text and message event summaries. Use the library for media, groups, receipts, or protobuf access. Optional voice support is available through engine features. [Local protocol engine](../crates/whatsrust-engine/README.md)

## Move an integration

1. Create a fresh database, such as `.whatsrust/session.db`, then link WhatsRust through **Linked devices**. Keep your Go database separate. Its schema and credentials are incompatible with the Rust session store.
2. Validate one destination with `whatsrust jid`, then send one test message through the CLI or API. Rust callers can use `Client::send_text` and save the returned `id` for correlation.
3. Move message handlers to `Client::subscribe`, `GET /v1/events`, or the typed protocol events. Use raw events for media payloads and other protocol metadata.
4. Restart with the same SQLite path to verify session recovery. After the new integration is working, retire the old integration on your schedule.

## Verification scope

Local tests also cover protobuf interoperability and parsing of several responses from the added domains. Verify your required operations against a linked test account before moving an existing integration. Pairing creates a new linked-device identity, so keep legacy credentials and chat history with the Go integration. Messenger and Instagram transports, Argo wire decoding, and generic peer sending remain open. [Client API coverage](coverage.md)
