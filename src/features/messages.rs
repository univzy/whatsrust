// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use std::{borrow::Cow, time::Duration};

use anyhow::{Context, Result};
use whatsrust_engine::{Jid, NodeBuilder, Server, chrono::Utc, send::SendResult, waproto};

use crate::{
    Client,
    proto::{
        Message as _, MessageField,
        WACommon::MessageKey,
        WAWebProtobufsE2E::{
            FutureProofMessage, Message, PeerDataOperationRequestMessage,
            PeerDataOperationRequestType, ProtocolMessage, ReactionMessage,
            peer_data_operation_request_message, protocol_message,
        },
        WAWebProtobufsWeb::WebMessageInfo,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageWrapper {
    DeviceSent,
    BotInvoke,
    Ephemeral,
    ViewOnce,
    ViewOnceV2,
    ViewOnceV2Extension,
    Spoiler,
    GroupMentioned,
    AudioSticker,
    LottieSticker,
    DocumentWithCaption,
    Edit,
}

#[derive(Debug)]
pub struct ParsedWebMessage<'a> {
    pub source: &'a WebMessageInfo,
    pub chat: Jid,
    pub sender: Jid,
    pub from_me: bool,
    pub id: String,
    pub message: Option<Cow<'a, Message>>,
    pub wrappers: Vec<MessageWrapper>,
}

impl Client {
    /// Sends a receipt to the primary device for a protocol message.
    pub async fn send_protocol_message_receipt(&self, id: &str, kind: &str) -> Result<()> {
        if id.is_empty() {
            return Ok(());
        }
        let own = self
            .pn()
            .context("session has no linked phone number")?
            .to_non_ad();
        let receipt = NodeBuilder::new("receipt")
            .attr("id", id)
            .attr("type", kind)
            .attr("to", own)
            .build();
        self.send_node(receipt).await?;
        Ok(())
    }

    /// Sends a message from the reference schema when the native protocol codec can represent it.
    pub async fn send_schema_message(
        &self,
        recipient: &Jid,
        message: &Message,
    ) -> Result<SendResult> {
        let raw = message.encode_to_vec();
        let native = waproto::codec::message_decode(&raw)?;
        let round_trip = Message::decode_from_slice(&native.encode_to_vec())?;
        anyhow::ensure!(
            round_trip == *message,
            "message contains fields outside the native send codec"
        );
        Ok(self.send_message(recipient, native).await?)
    }

    pub fn build_message_key(&self, chat: &Jid, sender: Option<&Jid>, id: &str) -> MessageKey {
        let snapshot = self.persistence_manager().get_device_snapshot();
        let other = sender.filter(|sender| {
            !sender.user.is_empty()
                && snapshot
                    .pn
                    .iter()
                    .chain(&snapshot.lid)
                    .all(|own| own.user != sender.user)
        });
        MessageKey {
            from_me: Some(other.is_none()),
            id: Some(id.to_owned()),
            remote_jid: Some(chat.to_string()),
            participant: other
                .filter(|_| !matches!(chat.server, Server::Pn | Server::Lid | Server::Messenger))
                .map(Jid::to_non_ad_string),
            ..Default::default()
        }
    }

    pub fn build_revoke(&self, chat: &Jid, sender: Option<&Jid>, id: &str) -> Message {
        protocol(ProtocolMessage {
            r#type: Some(protocol_message::Type::REVOKE),
            key: MessageField::some(self.build_message_key(chat, sender, id)),
            ..Default::default()
        })
    }

    pub fn build_reaction(
        &self,
        chat: &Jid,
        sender: Option<&Jid>,
        id: &str,
        reaction: impl Into<String>,
    ) -> Message {
        Message {
            reaction_message: MessageField::some(ReactionMessage {
                key: MessageField::some(self.build_message_key(chat, sender, id)),
                text: Some(reaction.into()),
                sender_timestamp_ms: Some(Utc::now().timestamp_millis()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    pub fn build_edit(&self, chat: &Jid, id: &str, content: Message) -> Message {
        let inner = protocol(ProtocolMessage {
            key: MessageField::some(self.build_message_key(chat, None, id)),
            r#type: Some(protocol_message::Type::MESSAGE_EDIT),
            edited_message: MessageField::some(content),
            timestamp_ms: Some(Utc::now().timestamp_millis()),
            ..Default::default()
        });
        Message {
            edited_message: MessageField::some(FutureProofMessage {
                message: MessageField::some(inner),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    pub fn build_unavailable_message_request(
        &self,
        chat: &Jid,
        sender: Option<&Jid>,
        id: &str,
    ) -> Message {
        peer_request(PeerDataOperationRequestMessage {
            peer_data_operation_request_type: Some(
                PeerDataOperationRequestType::PLACEHOLDER_MESSAGE_RESEND,
            ),
            placeholder_message_resend_request: vec![
                peer_data_operation_request_message::PlaceholderMessageResendRequest {
                    message_key: MessageField::some(self.build_message_key(chat, sender, id)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
    }

    pub fn build_history_sync_request(
        &self,
        oldest: &crate::types::message::MessageInfo,
        count: i32,
    ) -> Message {
        peer_request(PeerDataOperationRequestMessage {
            peer_data_operation_request_type: Some(
                PeerDataOperationRequestType::HISTORY_SYNC_ON_DEMAND,
            ),
            history_sync_on_demand_request: MessageField::some(
                peer_data_operation_request_message::HistorySyncOnDemandRequest {
                    chat_jid: Some(oldest.source.chat.to_string()),
                    oldest_msg_id: Some(oldest.id.clone()),
                    oldest_msg_from_me: Some(oldest.source.is_from_me),
                    on_demand_msg_count: Some(count),
                    // This legacy field carries Unix seconds despite its name.
                    oldest_msg_timestamp_ms: Some(oldest.timestamp.timestamp()),
                    ..Default::default()
                },
            ),
            ..Default::default()
        })
    }

    /// Interprets a history envelope without re-decoding or dropping unknown protobuf fields.
    pub fn parse_web_message<'a>(
        &self,
        chat: Option<Jid>,
        source: &'a WebMessageInfo,
    ) -> Result<ParsedWebMessage<'a>> {
        let snapshot = self.persistence_manager().get_device_snapshot();
        parse_web_message(chat, source, snapshot.pn.as_ref(), snapshot.lid.as_ref())
    }
}

pub(super) fn protocol(message: ProtocolMessage) -> Message {
    Message {
        protocol_message: MessageField::some(message),
        ..Default::default()
    }
}

pub(super) fn peer_request(request: PeerDataOperationRequestMessage) -> Message {
    protocol(ProtocolMessage {
        r#type: Some(protocol_message::Type::PEER_DATA_OPERATION_REQUEST_MESSAGE),
        peer_data_operation_request_message: MessageField::some(request),
        ..Default::default()
    })
}

pub fn parse_disappearing_timer(value: &str) -> Option<Duration> {
    let seconds = match value.to_ascii_lowercase().replace(' ', "").as_str() {
        "0d" | "0h" | "0s" | "0" | "off" => 0,
        "1day" | "day" | "1d" | "1" | "24h" | "24" | "86400s" | "86400" => 86_400,
        "1week" | "week" | "7d" | "7" | "168h" | "168" | "604800s" | "604800" => 604_800,
        "3months" | "3m" | "3mo" | "90d" | "90" | "2160h" | "2160" | "7776000s" | "7776000" => {
            7_776_000
        }
        _ => return None,
    };
    Some(Duration::from_secs(seconds))
}

fn parse_web_message<'a>(
    chat: Option<Jid>,
    source: &'a WebMessageInfo,
    pn: Option<&Jid>,
    lid: Option<&Jid>,
) -> Result<ParsedWebMessage<'a>> {
    let key = source
        .key
        .as_option()
        .context("history message has no key")?;
    let chat = match chat {
        Some(chat) => chat,
        None => key
            .remote_jid
            .as_deref()
            .context("history message has no chat JID")?
            .parse()?,
    };
    let from_me = key.from_me.unwrap_or(false);
    let sender = if from_me {
        if let Some(author) = source
            .original_self_author_user_jid_string
            .as_deref()
            .filter(|author| !author.is_empty())
        {
            author.parse()?
        } else {
            let own = if chat.server == Server::Lid { lid } else { pn };
            own.context("session has no identity for this history chat")?
                .to_non_ad()
        }
    } else if matches!(
        chat.server,
        Server::Pn | Server::Lid | Server::Newsletter | Server::Bot
    ) {
        chat.clone()
    } else {
        source
            .participant
            .as_deref()
            .filter(|sender| !sender.is_empty())
            .or_else(|| {
                key.participant
                    .as_deref()
                    .filter(|sender| !sender.is_empty())
            })
            .context("history message has no sender")?
            .parse()?
    };

    let mut id = key.id.clone().unwrap_or_default();
    let mut wrappers = Vec::new();
    let message = source.message.as_option().and_then(|raw| {
        let (message, tags) = unwrap(raw);
        wrappers = tags;
        if let Some(edit) = message
            .protocol_message
            .as_option()
            .filter(|protocol| protocol.r#type == Some(protocol_message::Type::MESSAGE_EDIT))
        {
            id = edit
                .key
                .as_option()
                .and_then(|key| key.id.clone())
                .unwrap_or_default();
            return edit.edited_message.as_option().map(Cow::Borrowed);
        }
        if message.message_context_info.as_option().is_none()
            && raw.message_context_info.as_option().is_some()
        {
            let mut message = message.clone();
            message.message_context_info = raw.message_context_info.clone();
            return Some(Cow::Owned(message));
        }
        Some(Cow::Borrowed(message))
    });
    Ok(ParsedWebMessage {
        source,
        chat,
        sender,
        from_me,
        id,
        message,
        wrappers,
    })
}

fn unwrap(raw: &Message) -> (&Message, Vec<MessageWrapper>) {
    use MessageWrapper::*;
    let mut message = raw;
    let mut wrappers = Vec::new();
    if let Some(inner) = raw
        .device_sent_message
        .as_option()
        .and_then(|sent| sent.message.as_option())
    {
        wrappers.push(DeviceSent);
        message = inner;
    }
    macro_rules! unwrap_one {
        ($field:ident, $kind:ident) => {
            if let Some(inner) = message
                .$field
                .as_option()
                .and_then(|wrapper| wrapper.message.as_option())
            {
                wrappers.push($kind);
                message = inner;
            }
        };
    }
    unwrap_one!(bot_invoke_message, BotInvoke);
    unwrap_one!(ephemeral_message, Ephemeral);
    unwrap_one!(view_once_message, ViewOnce);
    unwrap_one!(view_once_message_v2, ViewOnceV2);
    unwrap_one!(view_once_message_v2_extension, ViewOnceV2Extension);
    unwrap_one!(spoiler_message, Spoiler);
    unwrap_one!(group_mentioned_message, GroupMentioned);
    unwrap_one!(audio_sticker_message, AudioSticker);
    unwrap_one!(lottie_sticker_message, LottieSticker);
    unwrap_one!(document_with_caption_message, DocumentWithCaption);
    unwrap_one!(edited_message, Edit);
    (message, wrappers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_reference_schema_message_with_the_native_codec() {
        let exact = Message {
            conversation: Some("hello".into()),
            ..Default::default()
        };
        let native = waproto::codec::message_decode(&exact.encode_to_vec()).unwrap();
        assert_eq!(native.conversation.as_deref(), Some("hello"));
        assert_eq!(
            Message::decode_from_slice(&native.encode_to_vec()).unwrap(),
            exact
        );
    }

    #[test]
    fn unwraps_history_payload_and_selects_the_sender() {
        let source = WebMessageInfo {
            key: MessageField::some(MessageKey {
                remote_jid: Some("120363001@g.us".into()),
                participant: Some("123@s.whatsapp.net".into()),
                id: Some("id".into()),
                ..Default::default()
            }),
            message: MessageField::some(Message {
                ephemeral_message: MessageField::some(FutureProofMessage {
                    message: MessageField::some(Message {
                        conversation: Some("hi".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let message = parse_web_message(None, &source, None, None).unwrap();
        assert_eq!(message.wrappers, [MessageWrapper::Ephemeral]);
        assert_eq!(message.sender, Jid::pn("123"));
        assert_eq!(message.message.unwrap().conversation.as_deref(), Some("hi"));
        assert_eq!(
            parse_disappearing_timer("1 Week"),
            Some(Duration::from_secs(604_800))
        );
        assert_eq!(parse_disappearing_timer("5 days"), None);
    }
}
