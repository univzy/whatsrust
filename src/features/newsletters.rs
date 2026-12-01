// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use whatsrust_engine::{
    Jid, NodeBuilder, NodeFilter, OwnedNodeRef, Server,
    wacore::send::{media_type_from_message, stanza_type_from_message},
    wacore_binary::{Node, NodeRef},
    waproto::{codec::message_to_vec, whatsapp::Message as NativeMessage},
};

use super::{child, iq};
use crate::{
    Client,
    proto::{Message as _, WAWebProtobufsE2E::Message},
};

#[derive(Debug, Clone, Copy, Default)]
pub struct NewsletterUpdates {
    pub count: Option<u32>,
    /// Unix seconds.
    pub since: Option<i64>,
    pub after: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewsletterMessage {
    pub server_id: u64,
    pub id: String,
    pub kind: String,
    pub timestamp: u64,
    pub views: u64,
    pub forwards: u64,
    pub reactions: BTreeMap<String, u64>,
    pub message: Option<Message>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewsletterMediaReceipt {
    pub id: String,
    pub server_id: Option<u64>,
}

impl Client {
    pub async fn get_newsletter_messages(
        &self,
        channel: &Jid,
        count: Option<u32>,
        before: Option<u64>,
    ) -> Result<Vec<NewsletterMessage>> {
        require_channel(channel)?;
        let node = pagination(
            NodeBuilder::new("messages")
                .attr("type", "jid")
                .attr("jid", channel.clone()),
            count,
            "before",
            before,
        );
        let response = self
            .send_iq_node(
                iq("newsletter", "get", Some(Jid::pn("")), node.build()).build(),
                None,
            )
            .await?;
        parse_messages(child(response.get(), "messages")?)
    }

    pub async fn get_newsletter_message_updates(
        &self,
        channel: &Jid,
        options: NewsletterUpdates,
    ) -> Result<Vec<NewsletterMessage>> {
        require_channel(channel)?;
        let mut node = pagination(
            NodeBuilder::new("message_updates"),
            options.count,
            "after",
            options.after,
        );
        if let Some(since) = options.since {
            node = node.attr("since", since.to_string());
        }
        let response = self
            .send_iq_node(
                iq("newsletter", "get", Some(channel.clone()), node.build()).build(),
                None,
            )
            .await?;
        parse_messages(child(
            child(response.get(), "message_updates")?,
            "messages",
        )?)
    }

    /// Waits for the acknowledgement of a channel view receipt.
    pub async fn newsletter_mark_viewed(&self, channel: &Jid, server_ids: &[u64]) -> Result<()> {
        require_channel(channel)?;
        if server_ids.is_empty() {
            return Ok(());
        }
        let id = self.generate_message_id();
        let items = server_ids.iter().map(|id| {
            NodeBuilder::new("item")
                .attr("server_id", id.to_string())
                .build()
        });
        let receipt = NodeBuilder::new("receipt")
            .attr("to", channel.clone())
            .attr("type", "view")
            .attr("id", id.as_str())
            .children([NodeBuilder::new("list").children(items).build()])
            .build();
        self.send_newsletter_stanza(receipt, "receipt", &id).await?;
        Ok(())
    }

    /// Posts channel media with the handle returned by the plaintext upload.
    pub async fn send_newsletter_media(
        &self,
        channel: &Jid,
        message: &NativeMessage,
        handle: &str,
    ) -> Result<NewsletterMediaReceipt> {
        require_channel(channel)?;
        ensure!(!handle.is_empty(), "newsletter media handle is required");
        let id = self.generate_message_id();
        let stanza = media_stanza(channel, message, handle, &id)?;
        let ack = self.send_newsletter_stanza(stanza, "message", &id).await?;
        Ok(NewsletterMediaReceipt {
            id,
            server_id: ack.attrs().optional_u64("server_id"),
        })
    }

    async fn send_newsletter_stanza(
        &self,
        node: Node,
        class: &str,
        id: &str,
    ) -> Result<Arc<OwnedNodeRef>> {
        ensure!(
            self.is_connected() && self.is_logged_in(),
            "WhatsApp session is not connected"
        );
        let waiter = self.wait_for_node(NodeFilter::tag("ack").attr("id", id).attr("class", class));
        self.send_node(node).await?;
        let ack = tokio::time::timeout(Duration::from_secs(75), waiter)
            .await
            .context("newsletter acknowledgement timed out")??;
        ensure!(
            ack.get_attr("error").is_none(),
            "server rejected the newsletter stanza"
        );
        Ok(ack)
    }

    pub async fn accept_tos_notice(&self, notice_id: &str, stage: &str) -> Result<()> {
        ensure!(
            !notice_id.is_empty() && !stage.is_empty(),
            "notice ID and stage are required"
        );
        let notice = NodeBuilder::new("notice")
            .attr("id", notice_id)
            .attr("stage", stage)
            .build();
        self.send_iq_node(iq("tos", "set", Some(Jid::pn("")), notice).build(), None)
            .await?;
        Ok(())
    }
}

fn media_stanza(channel: &Jid, message: &NativeMessage, handle: &str, id: &str) -> Result<Node> {
    let media = media_type_from_message(message).context("newsletter message has no media")?;
    let plaintext = NodeBuilder::new("plaintext")
        .attr("mediatype", media)
        .bytes(message_to_vec(message))
        .build();
    Ok(NodeBuilder::new("message")
        .attr("to", channel.clone())
        .attr("id", id)
        .attr("type", stanza_type_from_message(message))
        .attr("media_id", handle)
        .children([plaintext])
        .build())
}

fn require_channel(channel: &Jid) -> Result<()> {
    ensure!(
        channel.server == Server::Newsletter && !channel.user.is_empty(),
        "newsletter JID is required"
    );
    Ok(())
}

fn pagination(
    mut node: NodeBuilder,
    count: Option<u32>,
    key: &'static str,
    cursor: Option<u64>,
) -> NodeBuilder {
    if let Some(count) = count.filter(|count| *count > 0) {
        node = node.attr("count", count.to_string());
    }
    if let Some(cursor) = cursor.filter(|cursor| *cursor > 0) {
        node = node.attr(key, cursor.to_string());
    }
    node
}

fn parse_messages(node: &NodeRef<'_>) -> Result<Vec<NewsletterMessage>> {
    node.get_children_by_tag("message")
        .map(|message| {
            let mut attrs = message.attrs();
            let count = |tag| {
                message
                    .get_optional_child(tag)
                    .and_then(|node| node.attrs().optional_u64("count"))
                    .unwrap_or_default()
            };
            let reactions = message
                .get_optional_child("reactions")
                .into_iter()
                .flat_map(|node| node.get_children_by_tag("reaction"))
                .map(|reaction| {
                    let mut attrs = reaction.attrs();
                    Ok((
                        attrs.required_string("code")?.into_owned(),
                        attrs.optional_u64("count").unwrap_or_default(),
                    ))
                })
                .collect::<Result<_>>()?;
            Ok(NewsletterMessage {
                server_id: attrs
                    .required_string("server_id")?
                    .parse()
                    .context("invalid newsletter server ID")?,
                id: attrs
                    .optional_string("id")
                    .map_or_else(String::new, |id| id.into_owned()),
                kind: attrs
                    .optional_string("type")
                    .map_or_else(String::new, |kind| kind.into_owned()),
                timestamp: attrs.optional_u64("t").unwrap_or_default(),
                views: count("views_count"),
                forwards: count("forwards_count"),
                reactions,
                message: message
                    .get_optional_child("plaintext")
                    .and_then(NodeRef::content_bytes)
                    .and_then(|bytes| Message::decode_from_slice(bytes).ok()),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_counts_in_newsletter_updates() {
        let node = NodeBuilder::new("messages")
            .children([NodeBuilder::new("message")
                .attr("server_id", "7")
                .children([
                    NodeBuilder::new("views_count").attr("count", "10").build(),
                    NodeBuilder::new("forwards_count")
                        .attr("count", "3")
                        .build(),
                    NodeBuilder::new("reactions")
                        .children([NodeBuilder::new("reaction")
                            .attr("code", "ok")
                            .attr("count", "2")
                            .build()])
                        .build(),
                ])
                .build()])
            .build();
        let messages = parse_messages(&node.as_node_ref()).unwrap();
        assert_eq!(messages[0].views, 10);
        assert_eq!(messages[0].forwards, 3);
        assert_eq!(messages[0].reactions["ok"], 2);
    }

    #[test]
    fn attaches_the_channel_media_handle_to_the_message() {
        let channel = Jid::new("123", Server::Newsletter);
        let message = NativeMessage {
            image_message: Some(
                whatsrust_engine::waproto::whatsapp::message::ImageMessage::default(),
            )
            .into(),
            ..Default::default()
        };
        let stanza = media_stanza(&channel, &message, "handle", "message-1").unwrap();
        assert_eq!(
            stanza.attrs().required_string("media_id").unwrap(),
            "handle"
        );
        let stanza = stanza.as_node_ref();
        assert_eq!(
            child(&stanza, "plaintext")
                .unwrap()
                .attrs()
                .required_string("mediatype")
                .unwrap(),
            "image"
        );
    }
}
