// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use whatsrust_engine::{
    Jid, MexRequest, NodeBuilder, Server,
    request::InfoQuery,
    types::LearningSource,
    wacore_binary::{NodeContent, NodeRef},
};

use super::{child, iq};
use crate::Client;

pub use whatsrust_engine::wacore::iq::blocklist::BlocklistAction;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocklist {
    pub hash: String,
    pub addressing_mode: String,
    pub items: Vec<BlocklistItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlocklistItem {
    pub jid: Jid,
    pub phone: Option<Jid>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileStatus {
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emoji: Option<StatusEmoji>,
    #[serde(rename = "ephemeral_duration_sec")]
    pub duration_seconds: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusEmoji {
    pub content: String,
}

impl Client {
    /// Updates profile About text and its optional emoji and expiration.
    pub async fn set_status_message(&self, status: &ProfileStatus) -> Result<()> {
        self.mex()
            .mutate(MexRequest::new(
                "UpdateTextStatus",
                "9152604461510864",
                serde_json::json!({ "input": status }),
            ))
            .await?;
        Ok(())
    }

    /// Returns `None` when the supplied hash still matches the server state.
    pub async fn get_blocklist(&self, hash: Option<&str>) -> Result<Option<Blocklist>> {
        let hash = hash.filter(|hash| !hash.is_empty());
        let request = InfoQuery::get(
            "blocklist",
            Jid::pn(""),
            hash.map(|value| {
                NodeContent::Nodes(vec![NodeBuilder::new("item").attr("dhash", value).build()])
            }),
        );
        let response = self.send_iq(request).await?;
        let Some(list) = response.get_optional_child("list") else {
            if hash.is_some() {
                return Ok(None);
            }
            bail!("response is missing blocklist");
        };
        let list = parse_blocklist(list)?;
        let mappings: Vec<_> = list
            .items
            .iter()
            .filter_map(|item| {
                let pn = item.phone.as_ref()?;
                (item.active && item.jid.server == Server::Lid && pn.server == Server::Pn)
                    .then(|| (item.jid.user.to_string(), pn.user.to_string()))
            })
            .collect();
        if !mappings.is_empty() {
            self.add_lid_pn_mappings(mappings, LearningSource::BlocklistActive)
                .await?;
        }
        Ok(Some(list))
    }

    pub async fn update_blocklist(
        &self,
        who: &Jid,
        action: BlocklistAction,
        hash: Option<&str>,
    ) -> Result<Option<Blocklist>> {
        ensure!(!who.user.is_empty(), "blocklist user is required");
        let who = who.to_non_ad();
        let (lid, phone) = match who.server {
            Server::Pn => {
                let lid = if let Some(entry) = self.get_lid_pn_entry(&who).await? {
                    Jid::lid(entry.lid.as_ref())
                } else {
                    self.contacts()
                        .get_user_info(std::slice::from_ref(&who))
                        .await?
                        .remove(&who)
                        .and_then(|info| info.lid)
                        .context("no linked ID for blocklist user")?
                };
                (lid, Some(who))
            }
            Server::Lid => {
                let phone = if action == BlocklistAction::Block {
                    self.get_lid_pn_entry(&who)
                        .await?
                        .map(|entry| Jid::pn(entry.phone_number.as_ref()))
                } else {
                    None
                };
                (who, phone)
            }
            _ => bail!("blocklist user must be a phone-number or linked-ID JID"),
        };
        let mut node = NodeBuilder::new("item").attr("jid", lid).attr(
            "action",
            match action {
                BlocklistAction::Block => "block",
                BlocklistAction::Unblock => "unblock",
            },
        );
        if let Some(phone) = phone.filter(|_| action == BlocklistAction::Block) {
            node = node.attr("pn_jid", phone);
        }
        let hash = hash.filter(|hash| !hash.is_empty());
        if let Some(hash) = hash {
            node = node.attr("dhash", hash);
        }
        let response = self
            .send_iq_node(
                iq("blocklist", "set", Some(Jid::pn("")), node.build()).build(),
                None,
            )
            .await?;
        let list = child(response.get(), "list")?;
        if hash.is_some() && list.attrs().optional_bool("matched") {
            return Ok(None);
        }
        Ok(Some(parse_blocklist(list)?))
    }

    pub async fn store_lid_pn_mapping(&self, first: &Jid, second: &Jid) -> Result<()> {
        let (lid, phone) = match (first.server, second.server) {
            (Server::Lid, Server::Pn) => (first, second),
            (Server::Pn, Server::Lid) => (second, first),
            _ => bail!("a linked ID and a phone-number JID are required"),
        };
        ensure!(
            !lid.user.is_empty() && !phone.user.is_empty(),
            "both mapping users are required"
        );
        self.add_lid_pn_mapping(&lid.user, &phone.user, LearningSource::Other)
            .await
    }
}

fn parse_blocklist(node: &NodeRef<'_>) -> Result<Blocklist> {
    let mut attrs = node.attrs();
    Ok(Blocklist {
        hash: attrs.required_string("dhash")?.into_owned(),
        addressing_mode: attrs.required_string("addressing_mode")?.into_owned(),
        items: node
            .get_children_by_tag("item")
            .filter_map(|item| {
                let mut attrs = item.attrs();
                Some(BlocklistItem {
                    jid: attrs.optional_jid("jid")?,
                    phone: attrs.optional_jid("pn_jid"),
                    active: attrs.optional_bool("active"),
                })
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blocklist_hash_and_active_identity() {
        let list = NodeBuilder::new("list")
            .attr("dhash", "hash")
            .attr("addressing_mode", "lid")
            .children([
                NodeBuilder::new("item")
                    .attr("jid", Jid::lid("123"))
                    .attr("pn_jid", Jid::pn("456"))
                    .attr("active", "true")
                    .build(),
                NodeBuilder::new("item").build(),
            ])
            .build();
        let list = parse_blocklist(&list.as_node_ref()).unwrap();
        assert_eq!(list.hash, "hash");
        assert_eq!(
            list.items,
            [BlocklistItem {
                jid: Jid::lid("123"),
                phone: Some(Jid::pn("456")),
                active: true
            }]
        );
    }
}
