// Copyright (c) 2022 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Context, Result, bail};
use whatsrust_engine::{
    Jid, Server,
    chrono::Utc,
    wacore::{
        poll::compute_option_hash,
        secret_enc_addon::{AddonContext, ModificationType, decrypt_addon, encrypt_addon},
    },
};

use crate::{
    Client,
    proto::{
        Message as _, MessageField,
        WACommon::MessageKey,
        WAWebProtobufsE2E::{
            EncCommentMessage, EncReactionMessage, Message, MessageContextInfo,
            PollCreationMessage, PollEncValue, PollUpdateMessage, PollVoteMessage, ReactionMessage,
            SecretEncryptedMessage, poll_creation_message, secret_encrypted_message,
        },
    },
    types::message::MessageInfo,
};

pub fn hash_poll_options(options: &[String]) -> Vec<Vec<u8>> {
    options
        .iter()
        .map(|option| compute_option_hash(option).to_vec())
        .collect()
}

pub fn build_poll_creation(
    name: impl Into<String>,
    options: &[String],
    selectable: i32,
) -> Message {
    let selectable = u32::try_from(selectable)
        .ok()
        .filter(|count| *count as usize <= options.len())
        .unwrap_or_default();
    let options = options
        .iter()
        .map(|name| poll_creation_message::Option {
            option_name: Some(name.clone()),
            ..Default::default()
        })
        .collect();
    Message {
        poll_creation_message: MessageField::some(PollCreationMessage {
            name: Some(name.into()),
            options,
            selectable_options_count: Some(selectable),
            ..Default::default()
        }),
        message_context_info: MessageField::some(MessageContextInfo {
            message_secret: Some(rand::random::<[u8; 32]>().to_vec()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

impl Client {
    pub async fn build_poll_vote(&self, poll: &MessageInfo, choices: &[String]) -> Result<Message> {
        let vote = PollVoteMessage {
            selected_options: hash_poll_options(choices),
            ..Default::default()
        };
        let update = self.encrypt_poll_vote(poll, &vote).await?;
        Ok(Message {
            poll_update_message: MessageField::some(update),
            ..Default::default()
        })
    }

    pub async fn encrypt_poll_vote(
        &self,
        poll: &MessageInfo,
        vote: &PollVoteMessage,
    ) -> Result<PollUpdateMessage> {
        let identity = if poll.source.sender.server == Server::Pn {
            self.pn()
        } else {
            self.lid()
        };
        let own = identity.context("missing identity for poll vote")?;
        let (payload, iv) = self
            .encrypt_message_addon(
                poll,
                &own,
                ModificationType::PollVote,
                &vote.encode_to_vec(),
            )
            .await?;
        Ok(PollUpdateMessage {
            poll_creation_message_key: MessageField::some(target_key(poll, poll.source.is_group)),
            vote: MessageField::some(PollEncValue {
                enc_payload: Some(payload),
                enc_iv: Some(iv.to_vec()),
                ..Default::default()
            }),
            sender_timestamp_ms: Some(Utc::now().timestamp_millis()),
            ..Default::default()
        })
    }

    pub async fn encrypt_comment(
        &self,
        parent: &MessageInfo,
        comment: &Message,
    ) -> Result<Message> {
        let own = self.lid().context("missing linked identity for comment")?;
        let (payload, iv) = self
            .encrypt_message_addon(
                parent,
                &own,
                ModificationType::EncComment,
                &comment.encode_to_vec(),
            )
            .await?;
        Ok(Message {
            enc_comment_message: MessageField::some(EncCommentMessage {
                target_message_key: MessageField::some(target_key(parent, true)),
                enc_payload: Some(payload),
                enc_iv: Some(iv.to_vec()),
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    pub async fn encrypt_reaction(
        &self,
        parent: &MessageInfo,
        mut reaction: ReactionMessage,
    ) -> Result<EncReactionMessage> {
        let own = self.lid().context("missing linked identity for reaction")?;
        let target_message_key = std::mem::take(&mut reaction.key);
        let (payload, iv) = self
            .encrypt_message_addon(
                parent,
                &own,
                ModificationType::EncReaction,
                &reaction.encode_to_vec(),
            )
            .await?;
        Ok(EncReactionMessage {
            target_message_key,
            enc_payload: Some(payload),
            enc_iv: Some(iv.to_vec()),
            ..Default::default()
        })
    }

    pub async fn decrypt_comment(
        &self,
        info: &MessageInfo,
        comment: &EncCommentMessage,
    ) -> Result<Message> {
        self.decrypt_message_addon(
            info,
            &comment.target_message_key,
            ModificationType::EncComment,
            comment.enc_payload.as_deref(),
            comment.enc_iv.as_deref(),
        )
        .await
    }

    pub async fn decrypt_reaction(
        &self,
        info: &MessageInfo,
        reaction: &EncReactionMessage,
    ) -> Result<ReactionMessage> {
        let mut body: ReactionMessage = self
            .decrypt_message_addon(
                info,
                &reaction.target_message_key,
                ModificationType::EncReaction,
                reaction.enc_payload.as_deref(),
                reaction.enc_iv.as_deref(),
            )
            .await?;
        if body.key.is_unset() {
            body.key = reaction.target_message_key.clone();
        }
        Ok(body)
    }

    pub async fn decrypt_poll_vote(
        &self,
        info: &MessageInfo,
        update: &PollUpdateMessage,
    ) -> Result<PollVoteMessage> {
        let vote = update
            .vote
            .as_option()
            .context("poll update has no encrypted vote")?;
        self.decrypt_message_addon(
            info,
            &update.poll_creation_message_key,
            ModificationType::PollVote,
            vote.enc_payload.as_deref(),
            vote.enc_iv.as_deref(),
        )
        .await
    }

    pub async fn decrypt_secret_encrypted_message(
        &self,
        info: &MessageInfo,
        message: &Message,
    ) -> Result<Message> {
        use secret_encrypted_message::SecretEncType as WireType;
        let encrypted: &SecretEncryptedMessage = message
            .secret_encrypted_message
            .as_option()
            .context("message has no encrypted addon")?;
        let kind = match encrypted.secret_enc_type {
            Some(WireType::EVENT_EDIT) => ModificationType::EventEdit,
            Some(WireType::POLL_EDIT) => ModificationType::PollEdit,
            Some(WireType::POLL_ADD_OPTION) => ModificationType::PollAddOption,
            Some(WireType::MESSAGE_EDIT) => ModificationType::MessageEdit,
            _ => bail!("unsupported encrypted addon type"),
        };
        let mut body: Message = self
            .decrypt_message_addon(
                info,
                &encrypted.target_message_key,
                kind,
                encrypted.enc_payload.as_deref(),
                encrypted.enc_iv.as_deref(),
            )
            .await?;
        if body.message_context_info.is_unset() {
            body.message_context_info = message.message_context_info.clone();
        }
        Ok(body)
    }

    async fn encrypt_message_addon(
        &self,
        parent: &MessageInfo,
        own: &Jid,
        kind: ModificationType,
        plaintext: &[u8],
    ) -> Result<(Vec<u8>, [u8; 12])> {
        let (sender, secret) = self
            .parent_secret(&parent.source.chat, &parent.source.sender, &parent.id)
            .await?;
        encrypt_addon(
            plaintext,
            &secret,
            &AddonContext {
                stanza_id: &parent.id,
                parent_msg_original_sender: &sender,
                modification_sender: &own.to_non_ad_string(),
                modification_type: kind,
            },
        )
    }

    async fn decrypt_message_addon<T: crate::proto::Message>(
        &self,
        event: &MessageInfo,
        key: &MessageField<MessageKey>,
        kind: ModificationType,
        payload: Option<&[u8]>,
        iv: Option<&[u8]>,
    ) -> Result<T> {
        let key = key
            .as_option()
            .context("encrypted addon has no target key")?;
        let id = key
            .id
            .as_deref()
            .filter(|id| !id.is_empty())
            .context("encrypted addon has no target ID")?;
        let sender = original_sender(event, key)?;
        let (stored_sender, secret) = self.parent_secret(&event.source.chat, &sender, id).await?;
        let payload = payload.context("encrypted addon has no payload")?;
        let iv = iv.context("encrypted addon has no IV")?;
        let modifier = event.source.sender.to_non_ad_string();
        let original = sender.to_non_ad_string();
        let mut context = AddonContext {
            stanza_id: id,
            parent_msg_original_sender: &original,
            modification_sender: &modifier,
            modification_type: kind,
        };
        let plaintext = match decrypt_addon(payload, iv, &secret, &context) {
            Err(_) if stored_sender != original => {
                context.parent_msg_original_sender = &stored_sender;
                decrypt_addon(payload, iv, &secret, &context)?
            }
            result => result?,
        };
        Ok(T::decode_from_slice(&plaintext)?)
    }

    async fn parent_secret(&self, chat: &Jid, sender: &Jid, id: &str) -> Result<(String, Vec<u8>)> {
        let backend = self.persistence_manager().backend();
        let chat = chat.to_non_ad_string();
        let canonical = sender.to_non_ad_string();
        if let Some(secret) = backend.get_msg_secret(&chat, &canonical, id).await? {
            return Ok((canonical, secret));
        }
        if let Some(entry) = self.get_lid_pn_entry(sender).await? {
            let alternate = match sender.server {
                Server::Pn => Jid::lid(entry.lid.as_ref()),
                Server::Lid => Jid::pn(entry.phone_number.as_ref()),
                _ => bail!("no stored secret for the target message"),
            }
            .to_non_ad_string();
            if let Some(secret) = backend.get_msg_secret(&chat, &alternate, id).await? {
                return Ok((alternate, secret));
            }
        }
        bail!("no stored secret for the target message")
    }
}

fn target_key(info: &MessageInfo, participant: bool) -> MessageKey {
    MessageKey {
        remote_jid: Some(info.source.chat.to_string()),
        id: Some(info.id.clone()),
        from_me: Some(info.source.is_from_me),
        participant: participant.then(|| info.source.sender.to_non_ad_string()),
        ..Default::default()
    }
}

fn original_sender(event: &MessageInfo, key: &MessageKey) -> Result<Jid> {
    if key.from_me.unwrap_or_default() {
        return Ok(event.source.sender.clone());
    }
    let direct = matches!(event.source.chat.server, Server::Pn | Server::Lid);
    let address = if direct {
        key.remote_jid.as_deref()
    } else {
        key.participant.as_deref()
    };
    let sender: Jid = address
        .context("encrypted addon target has no sender")?
        .parse()?;
    anyhow::ensure!(
        matches!(sender.server, Server::Pn | Server::Lid) && !sender.user.is_empty(),
        "invalid encrypted addon sender"
    );
    Ok(sender)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Session, types::message::MessageSource};

    #[test]
    fn builds_poll_options_and_a_message_secret() {
        let poll = build_poll_creation("Choose", &["one".into()], 2);
        assert_eq!(
            poll.poll_creation_message
                .as_option()
                .unwrap()
                .selectable_options_count,
            Some(0)
        );
        assert_eq!(
            poll.message_context_info
                .as_option()
                .unwrap()
                .message_secret
                .as_ref()
                .unwrap()
                .len(),
            32
        );
    }

    #[tokio::test]
    async fn encrypts_and_decrypts_a_comment_with_the_session_store() {
        let dir = tempfile::tempdir().unwrap();
        let session = Session::open(dir.path().join("secrets.db"), None, |_| {})
            .await
            .unwrap();
        let client = session.client();
        let chat = Jid::group("1203630001");
        let author = Jid::lid("10001");
        let commenter = Jid::lid("10002");
        let persistence = client.persistence_manager();
        persistence
            .modify_device(|device| device.lid = Some(commenter.clone()))
            .await;
        persistence
            .backend()
            .put_msg_secret(&chat.to_string(), &author.to_string(), "parent", &[42; 32])
            .await
            .unwrap();
        let parent = MessageInfo {
            id: "parent".into(),
            source: MessageSource {
                chat: chat.clone(),
                sender: author,
                is_group: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let event = MessageInfo {
            source: MessageSource {
                chat,
                sender: commenter,
                is_group: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let body = Message {
            conversation: Some("comment".into()),
            ..Default::default()
        };
        let encrypted = client.encrypt_comment(&parent, &body).await.unwrap();
        let parsed = client
            .decrypt_comment(&event, encrypted.enc_comment_message.as_option().unwrap())
            .await
            .unwrap();
        assert_eq!(parsed, body);
    }
}
