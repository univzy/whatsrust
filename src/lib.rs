#![doc = include_str!("../docs/library.md")]

mod address;
mod client;
pub mod features;
mod session;

pub use address::{InvalidRecipient, parse_recipient};
pub use client::{Client, ConnectionStatus, MessageEvent, SendError, SendReceipt, TextMessage};
pub use session::{PairingEvent, Session, SessionEnd};
pub use whatsrust_engine as protocol;
pub use whatsrust_engine::{Client as NativeClient, Jid, Server, types};
pub use whatsrust_proto as proto;
