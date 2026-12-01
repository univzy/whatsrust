# WhatsRust library

Use the async Rust library to link a WhatsApp device, receive events, send messages, and work with WhatsApp groups, media, and channels. A `Session` owns the connection and SQLite session. A cloneable `Client` gives application tasks access to that session.

## Table of contents

- [Getting started](#getting-started)
  - [Add the dependency](#add-the-dependency)
  - [Open and run a session](#open-and-run-a-session)
    - [Pair inside your application](#pair-inside-your-application)
- [Receive events](#receive-events)
  - [Message summaries](#message-summaries)
  - [Typed protocol events](#typed-protocol-events)
  - [Event categories](#event-categories)
- [Send and manage messages](#send-and-manage-messages)
  - [Validate a destination](#validate-a-destination)
  - [Send text](#send-text)
  - [Interactive messages](#interactive-messages)
  - [Read receipts and message actions](#read-receipts-and-message-actions)
- [Send and download media](#send-and-download-media)
  - [Upload an attachment](#upload-an-attachment)
  - [Download attachments](#download-attachments)
- [Groups, contacts, and presence](#work-with-groups-contacts-and-presence)
- [Protobufs, polls, and history](#use-protobufs-polls-and-history)
  - [Protobuf schemas](#protobuf-schemas)
  - [Polls and encrypted add-ons](#polls-and-encrypted-add-ons)
  - [History sync](#history-sync)
- [Channels and newsletters](#channels-and-newsletters)
- [Function reference](#function-reference)
  - [Account and app state](#account-and-app-state)
  - [Business and bots](#business-and-bots)
  - [Calls and push notifications](#calls-and-push-notifications)
  - [Message helpers](#message-helpers)
- [Generated API documentation](#generated-api-documentation)

## Getting started

### Add the dependency

Once the repository is available on GitHub, add this to your application's `Cargo.toml`. The examples use Tokio and return standard Rust errors.

```toml
[dependencies]
whatsrust = { git = "https://github.com/univzy/whatsrust.git", default-features = false }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "signal", "sync"] }
```

For a local checkout, replace the `git` field with `path = "../whatsrust"`. Use `rev` or `tag` when pinning a Git version. `default-features = false` selects the library build. The checkout enables the CLI and local HTTP API by default.

You need Rust 1.95 or newer and a native compiler and linker for SQLite. The engine, transports, and protobuf crates come from the same checkout. [Build requirements](../README.md#requirements)

### Open and run a session

For the first run, link a device with `cargo run --locked -- listen` from the WhatsRust checkout. Stop the CLI before opening its database from your application. Pass the same SQLite path to resume a linked session. Relative paths resolve from your application's working directory. [CLI pairing guide](cli.md#pair-a-device)

1. Call `Session::open(path, pair_phone, on_pairing)` to prepare and lock the database.
2. Get a handle with `session.client()`. Register event subscriptions before starting the connection.
3. Run `session.run_until(stop)`. The connection starts when this future is polled.
4. Signal shutdown by resolving `stop`. `SessionEnd::Stopped` means shutdown completed. `SessionEnd::ConnectionEnded` means the engine exited first.
5. Drop every cloned `Client` before reopening that database in another process.

Keep the SQLite file private because it contains linked-device credentials. Call `run_until` to disconnect cleanly and preserve the link for the next run. Use `client.raw().logout().await` when you intend to unlink the device.

#### Pair inside your application

Pass `None` for QR pairing. Pass an international phone number as `Some(number)` to request a linking code. Handle the following events in the callback to `Session::open`.

| `PairingEvent` | What to do |
| --- | --- |
| `Qr { payload, expires_in }` | Render the payload as a QR code in the local pairing interface. Replace it when a fresh payload arrives. |
| `Code { code, expires_in }` | Show the code and expiry while the user opens phone-number linking on their phone. |
| `CodeFailed` | Offer QR pairing using the QR event. |

Keep the callback short and forward events to your UI task when needed. Pairing codes and QR payloads are credentials. Keep them out of persistent logs.

## Receive events

| Interface | Use it for |
| --- | --- |
| `client.subscribe()` | Incoming message summaries, including chat and sender addresses and optional text |
| `client.raw().subscribe(interest, handler)` | Typed connection, message, receipt, group, history, and other protocol events |
| `Session::open(..., on_pairing)` | QR and phone-code prompts for the linked-device flow |

### Message summaries

Each subscriber receives `Arc<MessageEvent>` values through a Tokio broadcast channel. Subscriptions start at the time of registration. The buffer holds 256 messages and `RecvError::Lagged(n)` reports a gap when the receiver falls behind.

| Field | Meaning |
| --- | --- |
| `id` | Message ID |
| `chat`, `sender` | Chat and sender JIDs, serialized as strings |
| `from_me` | The message came from your account, including another linked device |
| `is_group` | The message belongs to a group |
| `timestamp` | Unix seconds |
| `text` | Plain or extended text, when present |

This program runs a previously paired session, prints incoming text, and disconnects on Ctrl+C.

```rust,no_run
use tokio::sync::broadcast::error::RecvError;
use whatsrust::{Session, SessionEnd};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let session = Session::open(".whatsrust/session.db", None, |_| {
        eprintln!("Pair this device through the WhatsRust CLI.");
    })
    .await?;
    let client = session.client();
    let mut messages = client.subscribe();

    let stop = async {
        let interrupt = tokio::signal::ctrl_c();
        tokio::pin!(interrupt);

        loop {
            tokio::select! {
                signal = &mut interrupt => {
                    if let Err(error) = signal {
                        eprintln!("Could not listen for Ctrl+C: {error}");
                    }
                    break;
                }
                event = messages.recv() => match event {
                    Ok(message) if !message.from_me => {
                        if let Some(text) = &message.text {
                            println!("{} {} {}", message.chat, message.id, text);
                        }
                    }
                    Ok(_) => {}
                    Err(RecvError::Lagged(missed)) => eprintln!("Missed {missed} messages"),
                    Err(RecvError::Closed) => break,
                }
            }
        }
    };

    if session.run_until(stop).await == SessionEnd::ConnectionEnded {
        eprintln!("The WhatsApp session ended. Check Linked devices.");
    }
    Ok(())
}
```

For an automatic reply handler, check the chat and `from_me` first. Use the typed events when you need attachments or message metadata.

### Typed protocol events

Use `EventInterest::of` to select the event kinds your application handles. A `Subscription` unregisters its handler on drop, so hold it for the lifetime of the listener. The engine calls `EventHandler::handle_event` synchronously. `ChannelEventHandler` forwards events to an unbounded async receiver. Keep that receiver draining. If you need a bounded queue, implement `EventHandler` with your application's queue and choose how to handle overflow.

```rust,no_run
use whatsrust::{
    Session, SessionEnd,
    protocol::types::events::{ChannelEventHandler, Event, EventInterest, EventKind},
};

async fn observe_protocol(session: Session) -> SessionEnd {
    let client = session.client();
    let (handler, events) = ChannelEventHandler::new();
    let interest = EventInterest::of(&[
        EventKind::Connected,
        EventKind::Disconnected,
        EventKind::LoggedOut,
        EventKind::Messages,
        EventKind::Receipt,
    ]);
    let _subscription = client.raw().subscribe(interest, handler);

    session.run_until(async {
        let interrupt = tokio::signal::ctrl_c();
        tokio::pin!(interrupt);

        loop {
            let event = tokio::select! {
                _ = &mut interrupt => break,
                message = events.recv() => match message {
                    Ok(event) => event,
                    Err(_) => break,
                },
            };
            match &*event {
                Event::Connected(_) => println!("Session ready"),
                Event::Disconnected(_) => eprintln!("Transport disconnected"),
                Event::LoggedOut(_) => eprintln!("Device link ended"),
                Event::Messages(batch) => {
                    for item in batch {
                        println!("{} {}", item.info.source.chat, item.info.id);
                        // item.message holds the native protobuf payload.
                    }
                }
                Event::Receipt(receipt) => {
                    for id in &receipt.message_ids {
                        println!("Receipt {:?} for {id}", receipt.r#type);
                    }
                }
                _ => {}
            }
        }
    })
    .await
}
```

Iterate the whole `Event::Messages` batch. Live traffic usually delivers one message per batch. Offline sync can deliver several. Use `item.info.source` for chat, sender, and account direction, and `item.message` for attachments and the native protobuf payload. Persist message IDs with their chat when downstream processing needs deduplication.

### Event categories

| Additional event kinds | What to read |
| --- | --- |
| `ServerAck` | Server acknowledgment or rejection by stanza class and ID |
| `Presence`, `ChatPresence` | Contact availability or a chat typing or recording update |
| `GroupUpdate`, `ContactUpdated`, `PictureUpdate` | Updates to group, contact, or profile state |
| `HistorySync`, `OfflineSyncCompleted` | History payloads and the end of the offline queue drain |
| `NewsletterLiveUpdate` | Channel message updates and reaction counts |
| `IncomingCall`, `MissedCall`, `CallEndedElsewhere` | Call signaling and outcomes |
| `UndecryptableMessage`, `AppStateSyncFailed`, `ConnectFailure` | Protocol failures to surface in diagnostics |

## Send and manage messages

### Validate a destination

`parse_recipient` accepts an international phone number or a user, LID, or group JID. `TextMessage::validate` checks it and enforces a nonblank text body of at most 4,096 UTF-8 bytes. You can validate a destination before opening a session.

```rust
use whatsrust::parse_recipient;

let recipient = parse_recipient("+628123456789")?;
assert_eq!(recipient.to_string(), "628123456789@s.whatsapp.net");
# Ok::<(), whatsrust::InvalidRecipient>(())
```

### Send text

`client.status().await` reports `connected`, `logged_in`, and `ready`. Wait for readiness before sending. `client.raw()` exposes native methods when names overlap, such as `status`, `subscribe`, and `send_text`.

```rust,no_run
use std::time::Duration;
use whatsrust::{Client, TextMessage};

async fn send_text(
    client: &Client,
    destination: &str,
    text: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let message = TextMessage {
        to: destination.to_owned(),
        text: text.to_owned(),
    };
    message.validate()?;
    client.raw().wait_for_connected(Duration::from_secs(30)).await?;
    let receipt = client.send_text(message).await?;
    Ok(receipt.id)
}
```

`SendError::NotReady` means the library could not send while initializing or disconnected. A successful send yields an ID and recipient. To observe delivery or reads, match that ID against a typed `Receipt` event. When a send times out or a protocol error occurs, check whether it reached the destination before retrying.

### Interactive messages

Send interactive messages to a direct chat or group after the session is ready. Use the methods on `Client` for an immediate send, or the builders in `whatsrust::features::interactive` to create native protobuf payloads for `client.raw().send_message`. A native bot handler can pass the same payload to `MessageContext::send_message` to reply in the current chat.

| Format | Client method | Builder |
| --- | --- | --- |
| Native-flow quick replies and links | `send_interactive` | `build_interactive` |
| Legacy reply buttons | `send_buttons` | `build_buttons` |
| Single-select list with sections and rows | `send_list` | `build_list` |

Use stable choice IDs so your bot can match a selection to an action. IDs must be unique within the message. Button URLs must use HTTP or HTTPS.

```rust,no_run
use whatsrust::{
    Client, Jid,
    features::interactive::{InteractiveButton, ReplyButton},
};

async fn send_actions(client: &Client, chat: &Jid) -> Result<(), Box<dyn std::error::Error>> {
    let actions = [
        InteractiveButton::QuickReply(ReplyButton { id: "confirm", label: "Confirm" }),
        InteractiveButton::Url {
            label: "Help",
            url: "https://example.com/help",
        },
    ];
    let receipt = client.send_interactive(chat, "Choose an action", None, &actions).await?;
    println!("Sent {}", receipt.message_id);
    Ok(())
}

async fn send_reply_buttons(client: &Client, chat: &Jid) -> Result<(), Box<dyn std::error::Error>> {
    let buttons = [ReplyButton { id: "help", label: "Help" }];
    client.send_buttons(chat, "Need help?", Some("Support"), &buttons).await?;
    Ok(())
}
```

```rust,no_run
use whatsrust::{Client, Jid, features::interactive::{ListRow, ListSection}};

async fn send_menu(client: &Client, chat: &Jid) -> Result<(), Box<dyn std::error::Error>> {
    let rows = [
        ListRow { id: "hours", title: "Opening hours", description: None },
        ListRow { id: "support", title: "Support", description: Some("Contact our team") },
    ];
    let sections = [ListSection { title: "Information", rows: &rows }];
    client.send_list(chat, "Menu", "Choose a topic", "Open menu", None, &sections).await?;
    Ok(())
}
```

Handle selections through [typed protocol events](#typed-protocol-events). In each `Event::Messages` batch, inspect `item.message` for the response payload.

| Response field | Where to read the selection |
| --- | --- |
| `interactive_response_message` | `NativeFlowResponseMessage.params_json` carries the quick-reply ID. |
| `buttons_response_message` | `selected_button_id` carries the reply ID. |
| `list_response_message` | `single_select_reply.selected_row_id` carries the row ID. |

The engine builds the stanza metadata for each format. Verify rendering and replies on the WhatsApp clients you plan to support, especially for legacy buttons and lists. [Protocol reference and attribution](https://github.com/tulir/whatsmeow/pull/1146)

### Read receipts and message actions

```rust,no_run
use whatsrust::{Client, types::message::MessageInfo};

async fn mark_read(client: &Client, info: &MessageInfo) -> Result<(), Box<dyn std::error::Error>> {
    let source = &info.source;
    if !source.is_from_me {
        let sender = source.is_group.then_some(&source.sender);
        client.raw().mark_as_read(&source.chat, sender, &[info.id.as_str()]).await?;
    }
    Ok(())
}
```

When modifying messages, use `raw().edit_message` with your original message ID or `raw().revoke_message` with the applicable `RevokeType`. For `raw().send_reaction`, build a native `protocol::waproto::whatsapp::MessageKey` from the original message's chat, ID, and direction. Include the original sender as `participant` for group reactions.

`build_message_key` produces a reference-schema key. `build_edit`, `build_revoke`, and `build_reaction` produce reference-schema messages and are available when you need those payloads for your own protocol handling.

`send_protocol_message_receipt` sends a receipt to the primary device using the original protocol message ID and receipt kind.

## Send and download media

### Upload an attachment

Use the native protobuf types at `whatsrust::protocol::waproto::whatsapp` for media messages. Upload a new attachment with the matching `MediaType`, copy the upload metadata into the payload, and then send the payload.

```rust,no_run
use whatsrust::{
    Client, Jid,
    protocol::{
        UploadOptions,
        download::MediaType,
        waproto::whatsapp::{Message, message::DocumentMessage},
    },
};

async fn send_pdf(
    client: &Client,
    to: Jid,
    file_name: String,
    bytes: Vec<u8>,
) -> Result<String, Box<dyn std::error::Error>> {
    let upload = client.raw().upload(bytes, MediaType::Document, UploadOptions::default()).await?;
    let document = DocumentMessage {
        url: Some(upload.url),
        direct_path: Some(upload.direct_path),
        mimetype: Some("application/pdf".into()),
        file_name: Some(file_name),
        media_key: Some(upload.media_key.to_vec()),
        file_sha256: Some(upload.file_sha256.to_vec()),
        file_enc_sha256: Some(upload.file_enc_sha256.to_vec()),
        file_length: Some(upload.file_length),
        media_key_timestamp: Some(upload.media_key_timestamp),
        ..Default::default()
    };
    let message = Message {
        document_message: Some(document).into(),
        ..Default::default()
    };
    let result = client.raw().send_message(to, message).await?;
    Ok(result.message_id)
}
```

### Download attachments

Use `client.download_any(&message)` to download the first image, video, audio, document, or sticker. For a known attachment, call `client.raw().download(attachment)` for bytes or `client.raw().download_to_writer(attachment, writer)` for streaming. Open file writers with write access so the downloader can truncate them. Use `download_thumbnail` on a native extended text message with a thumbnail path. Use `delete_media` to remove an attachment from the CDN.

A native `MessageHistoryBundle` from `message.message_history_bundle.as_option()` can be passed to either download method. Encrypted bundles use the `Group History` key derivation label. Message attachments and link thumbnails with a missing encrypted hash or identical hashes use plaintext SHA-256 verification. With raw `DownloadParams`, supplying a media key selects encrypted mode.

## Work with groups, contacts, and presence

Use a group JID for group methods and a user or LID JID for contact operations. Check group metadata before performing admin operations.

```rust,no_run
use whatsrust::{Client, parse_recipient};

async fn inspect_group(
    client: &Client,
    group_jid: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let group = parse_recipient(group_jid)?;
    let metadata = client.groups().get_metadata(&group).await?;
    println!("{metadata:?}");
    Ok(())
}
```

| Task | Methods |
| --- | --- |
| List or inspect groups | `groups().get_participating`, `groups().get_metadata` |
| Preview an invitation | `get_group_info_from_invite`, with group, inviter, code, and expiration |
| Query contacts | `contacts().is_on_whatsapp` and `contacts().get_user_info` accept JID slices |
| Publish availability | `presence().set_available`, `presence().set_unavailable` |
| Observe a contact's availability | `presence().subscribe` with the contact JID, then handle `Event::Presence` |
| Send typing or recording state | `chatstate().send_composing`, `send_recording`, `send_paused` |
| Pin, mute, or archive a chat | `chat_actions().pin_chat`, `mute_chat`, `archive_chat` |

The table shows method names on a `Client` or its feature handles. Use `raw()` when an application method shadows the native one.

## Use protobufs, polls, and history

### Protobuf schemas

The native `protocol::waproto` types are used by the engine and typed events. `whatsrust::proto` exposes all 60 original reference schemas and preserves unknown fields during encoding and decoding. Use `send_schema_message` to send a reference-schema message after checking that the engine codec can represent its fields. The `encode_subprotocol` and `decode_subprotocol` helpers handle versioned Armadillo payloads.

```rust,no_run
use whatsrust::{Client, Jid, proto::WAWebProtobufsE2E::Message};

async fn send_reference_message(client: &Client, recipient: &Jid) -> Result<(), Box<dyn std::error::Error>> {
    let message = Message {
        conversation: Some("Hello from the reference schema".into()),
        ..Default::default()
    };
    client.send_schema_message(recipient, &message).await?;
    Ok(())
}
```

### Polls and encrypted add-ons

For a poll, construct a reference-schema message with `features::build_poll_creation` and send it with `send_schema_message`. For votes, encrypted comments, and encrypted reactions, use the original message's `MessageInfo` when building the addon and the addon event's `MessageInfo` when decoding it. The engine retrieves the stored original message secret. Missing or expired secrets return an error.

```rust,no_run
use whatsrust::{Client, Jid, features::build_poll_creation};

async fn send_poll(
    client: &Client,
    chat: Jid,
) -> Result<String, Box<dyn std::error::Error>> {
    let options = ["Monday".to_owned(), "Tuesday".to_owned()];
    let poll = build_poll_creation("Which day works?", &options, 1);
    let result = client.send_schema_message(&chat, &poll).await?;
    Ok(result.message_id)
}
```

### History sync

For history, listen for native `Event::HistorySync` when you need the engine's session-storage updates. `download_history_sync` decodes a reference-schema notification from its inline or CDN payload. `parse_web_message` borrows a saved reference-schema message and unwraps its envelopes. `build_history_sync_request` and `build_unavailable_message_request` construct protocol payloads.

## Channels and newsletters

Use a newsletter JID from the protocol client.

| Task | Methods and events |
| --- | --- |
| Check channel metadata | `newsletter().get_metadata` |
| Listen for live updates | `newsletter().subscribe_live_updates` and `Event::NewsletterLiveUpdate` |
| Read channel history | `get_newsletter_messages`, `get_newsletter_message_updates` |
| Mark channel posts as viewed | `newsletter_mark_viewed` |
| Upload and send channel media | `upload_newsletter`, `upload_newsletter_reader`, `send_newsletter_media` |

For channel media, upload plaintext bytes or a seekable reader and use the returned path, hash, length, and handle when constructing the native channel message. Then call `send_newsletter_media` with the handle.

```rust,no_run
use whatsrust::{Client, Jid};

async fn read_channel(
    client: &Client,
    channel: &Jid,
) -> Result<(), Box<dyn std::error::Error>> {
    let messages = client.get_newsletter_messages(channel, Some(10), None).await?;
    for message in messages {
        println!("{} {}", message.server_id, message.kind);
    }
    Ok(())
}
```

## Function reference

See the complete WhatsMeow method mapping for native methods and compatibility notes. [Client API coverage](coverage.md)

### Account and app state

| Task | Entry points |
| --- | --- |
| Update your profile status | `set_status_message` |
| Query or change the blocklist | `get_blocklist`, `update_blocklist` |
| Store a LID and phone-number mapping | `store_lid_pn_mapping` |
| Read status privacy or use native status operations | `get_status_privacy`, `raw().status()` |
| Fetch app state or acknowledge a dirty notification | `fetch_app_state`, `mark_not_dirty` |
| Build app-state recovery payloads | `features::build_app_state_recovery_request`, `features::build_fatal_app_state_exception_notification` |
| Accept a terms notice | `accept_tos_notice` with the notice ID and stage |

### Business and bots

| Task | Entry points |
| --- | --- |
| Get an order's details | `get_order_details` |
| Resolve business and contact links | `resolve_business_message_link`, `resolve_contact_qr_link` |
| Get or revoke your contact QR link | `get_contact_qr_link` |
| Discover bots or load their profiles | `get_bot_list_v2`, `get_bot_profiles` |

### Calls and push notifications

| Task | Entry points |
| --- | --- |
| Handle call signals | `reject_call` with the caller JID and call ID, `features::parse_call_signal` for decoded stanzas |
| Load push configuration | `get_server_push_notification_config` |
| Register for push notifications | `register_for_push_notifications`, `PushConfig`, `ApnsPushConfig::new` |

### Message helpers

| Task | Entry points |
| --- | --- |
| Parse a disappearing-message timer | `features::parse_disappearing_timer` |
| Build or decode poll votes | `features::hash_poll_options`, `build_poll_vote`, `encrypt_poll_vote`, `decrypt_poll_vote` |
| Handle encrypted comments or reactions | `encrypt_comment`, `decrypt_comment`, `encrypt_reaction`, `decrypt_reaction` |
| Decode a secret-encrypted message | `decrypt_secret_encrypted_message` |

## Generated API documentation

Build the Rust API documentation to browse function signatures and full event payload definitions.

```sh
cargo doc --locked --no-deps -p whatsrust -p whatsrust-engine
```

See also the [migration guide](migration.md), [CLI guide](cli.md), and [engine crate](../crates/whatsrust-engine/README.md).
