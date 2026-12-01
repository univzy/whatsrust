# WhatsRust engine

This crate provides the native WhatsApp client used by the `whatsrust` library, CLI, and HTTP API. It owns connection supervision, pairing, message routing, and synchronization. The supporting crates in `crates/` implement binary stanzas, protobuf serialization, Noise, Signal, app-state patches, SQLite storage, and the default network transports.

The implementation was imported from version 0.7.0 of the MIT-licensed `whatsapp-rust` repository at commit `f8165f282008935732e0b26d6f5cca5038ecd222`. The client and its protocol dependencies resolve through local Cargo paths. This import keeps the published runtime source, build inputs, SQLite migrations, and in-source tests. [Upstream project](https://github.com/oxidezap/whatsapp-rust) · [MIT license](LICENSE)

Applications can depend on `whatsrust` for the session API or on `whatsrust-engine` for the low-level client and protocol types. Local consumers build both crates from this workspace.

```toml
[dependencies]
whatsrust-engine = { path = "../whatsrust/crates/whatsrust-engine" }
```

Import the native client as `whatsrust_engine::Client`. Use its builder to supply a backend and customize the runtime or transport.

The default build uses stable Rust. The optional `simd` feature requires a nightly compiler for portable SIMD. Application defaults use the scalar codec path and enable the SQLite, Tokio WebSocket, and ureq adapters.
