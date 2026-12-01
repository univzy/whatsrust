use std::{fs::File, ops::Deref, sync::Arc, time::Duration};

use serde::Serialize;
use tokio::sync::broadcast;
use whatsrust_engine::{Client as ProtocolClient, Jid, http::UreqHttpClient, prelude::MessageExt};

use crate::{InvalidRecipient, parse_recipient};

const MAX_TEXT_BYTES: usize = 4096;

#[derive(Clone)]
pub struct Client {
    pub(crate) inner: Arc<ClientInner>,
}

impl Deref for Client {
    type Target = Arc<ProtocolClient>;

    fn deref(&self) -> &Self::Target {
        self.raw()
    }
}

pub(crate) struct ClientInner {
    pub raw: Arc<ProtocolClient>,
    pub http: UreqHttpClient,
    pub messages: broadcast::Sender<Arc<MessageEvent>>,
    pub _session_lock: File,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct ConnectionStatus {
    pub connected: bool,
    pub logged_in: bool,
    pub ready: bool,
}

pub struct TextMessage {
    pub to: String,
    pub text: String,
}

impl TextMessage {
    pub fn validate(&self) -> Result<Jid, SendError> {
        let to = parse_recipient(&self.to)?;
        if self.text.trim().is_empty() || self.text.len() > MAX_TEXT_BYTES {
            return Err(SendError::InvalidText);
        }
        Ok(to)
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SendReceipt {
    pub id: String,
    pub to: String,
}

#[derive(Debug, thiserror::Error)]
pub enum SendError {
    #[error(transparent)]
    InvalidRecipient(#[from] InvalidRecipient),
    #[error("text must contain a non-whitespace character and fit within 4096 UTF-8 bytes")]
    InvalidText,
    #[error("WhatsApp session is not ready")]
    NotReady,
    #[error("WhatsApp send failed: {0}")]
    Protocol(#[source] Box<whatsrust_engine::send::SendError>),
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct MessageEvent {
    pub id: String,
    pub chat: String,
    pub sender: String,
    pub from_me: bool,
    pub is_group: bool,
    pub timestamp: i64,
    pub text: Option<String>,
}

impl MessageEvent {
    pub(crate) fn from_context(ctx: whatsrust_engine::bot::MessageContext) -> Self {
        let source = ctx.info.source;
        Self {
            id: ctx.info.id,
            chat: source.chat.to_string(),
            sender: source.sender.to_string(),
            from_me: source.is_from_me,
            is_group: source.is_group,
            timestamp: ctx.info.timestamp.timestamp(),
            text: ctx.message.text_content().map(str::to_owned),
        }
    }
}

impl Client {
    /// Uses the same Rust protocol client and session as the convenience API.
    /// Keep this handle alive while using the underlying client.
    pub fn raw(&self) -> &Arc<ProtocolClient> {
        &self.inner.raw
    }

    /// Subscribes to messages published after this call. Slow receivers may miss messages.
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<MessageEvent>> {
        self.inner.messages.subscribe()
    }

    pub async fn status(&self) -> ConnectionStatus {
        let ready = self.raw().wait_for_connected(Duration::ZERO).await.is_ok();
        ConnectionStatus {
            connected: self.raw().is_connected(),
            logged_in: self.raw().is_logged_in(),
            ready,
        }
    }

    pub async fn send_text(&self, message: TextMessage) -> Result<SendReceipt, SendError> {
        let to = message.validate()?;
        if !self.status().await.ready {
            return Err(SendError::NotReady);
        }
        let result = self
            .raw()
            .send_text(to, message.text)
            .await
            .map_err(|err| SendError::Protocol(Box::new(err)))?;
        Ok(SendReceipt {
            id: result.message_id,
            to: result.to.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_text_without_changing_it() {
        for (text, valid) in [
            (" \n\t".to_owned(), false),
            (" é ".to_owned(), true),
            ("é".repeat(2048), true),
            ("é".repeat(2049), false),
        ] {
            let message = TextMessage {
                to: "628123456789".into(),
                text: text.clone(),
            };
            assert_eq!(message.validate().is_ok(), valid);
            assert_eq!(message.text, text);
        }
    }
}
