// Copyright (c) 2024 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Result, ensure};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use whatsrust_engine::{Jid, NodeBuilder, OwnedNodeRef, wacore_binary::Node};

use super::iq;
use crate::Client;

pub enum PushConfig<'a> {
    Fcm {
        token: &'a str,
    },
    Apns(&'a ApnsPushConfig),
    Web {
        endpoint: &'a str,
        auth: &'a [u8],
        p256dh: &'a [u8],
    },
}

pub struct ApnsPushConfig {
    pub token: String,
    pub voip_token: Option<String>,
    /// Persist this key with the APNs registration to decrypt push message IDs.
    pub message_id_key: [u8; 32],
}

impl ApnsPushConfig {
    pub fn new(token: String, voip_token: Option<String>) -> Self {
        Self {
            token,
            voip_token,
            message_id_key: rand::random(),
        }
    }
}

impl Client {
    pub async fn get_server_push_notification_config(
        &self,
    ) -> Result<std::sync::Arc<OwnedNodeRef>> {
        let request = iq(
            "urn:xmpp:whatsapp:push",
            "get",
            Some(Jid::pn("")),
            NodeBuilder::new("settings").build(),
        );
        Ok(self.send_iq_node(request.build(), None).await?)
    }

    pub async fn register_for_push_notifications(&self, config: PushConfig<'_>) -> Result<()> {
        let request = iq(
            "urn:xmpp:whatsapp:push",
            "set",
            Some(Jid::pn("")),
            config_node(config)?,
        );
        self.send_iq_node(request.build(), None).await?;
        Ok(())
    }
}

fn config_node(config: PushConfig<'_>) -> Result<Node> {
    let node = NodeBuilder::new("config");
    Ok(match config {
        PushConfig::Fcm { token } => {
            ensure!(!token.is_empty(), "FCM token is required");
            node.attrs([("id", token), ("num_acc", "1"), ("platform", "gcm")])
        }
        PushConfig::Apns(config) => {
            ensure!(!config.token.is_empty(), "APNs token is required");
            let mut node = node
                .attrs([
                    ("id", config.token.as_str()),
                    ("platform", "apple"),
                    ("version", "2"),
                    ("reg_push", "1"),
                    ("preview", "1"),
                    ("background_location", "1"),
                    ("call", "Opening.m4r"),
                    ("default", "note.m4r"),
                    ("groups", "note.m4r"),
                    ("lg", "en"),
                    ("lc", "US"),
                    ("nse_call", "0"),
                    ("nse_ver", "2"),
                    ("nse_read", "0"),
                    ("voip_payload_type", "2"),
                ])
                .attr("pkey", URL_SAFE_NO_PAD.encode(config.message_id_key));
            if let Some(token) = config
                .voip_token
                .as_deref()
                .filter(|token| !token.is_empty())
            {
                node = node.attr("voip", token);
            }
            node
        }
        PushConfig::Web {
            endpoint,
            auth,
            p256dh,
        } => {
            ensure!(
                !endpoint.is_empty() && !auth.is_empty() && !p256dh.is_empty(),
                "Web Push endpoint and keys are required"
            );
            node.attr("platform", "web")
                .attr("endpoint", endpoint)
                .attr("auth", STANDARD.encode(auth))
                .attr("p256dh", STANDARD.encode(p256dh))
        }
    }
    .build())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_the_apns_key_and_encodes_it_without_padding() {
        let config = ApnsPushConfig {
            token: "test".into(),
            voip_token: Some("voice".into()),
            message_id_key: [255; 32],
        };
        let node = config_node(PushConfig::Apns(&config)).unwrap();
        let mut attrs = node.attrs();
        assert_eq!(attrs.required_string("voip").unwrap(), "voice");
        let key = attrs.required_string("pkey").unwrap();
        assert!(!key.contains('='));
        assert_eq!(
            URL_SAFE_NO_PAD.decode(key.as_bytes()).unwrap(),
            config.message_id_key
        );
    }
}
