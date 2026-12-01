// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::Result;
use whatsrust_engine::{Jid, NodeBuilder, wacore_binary::NodeRef};

use super::{child, iq, text};
use crate::Client;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotListInfo {
    pub jid: Jid,
    pub persona_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotProfile {
    pub jid: Jid,
    pub persona_id: String,
    pub name: String,
    pub attributes: String,
    pub description: String,
    pub category: String,
    pub is_default: bool,
    pub prompts: Vec<String>,
    pub commands: Vec<BotProfileCommand>,
    pub commands_description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotProfileCommand {
    pub name: String,
    pub description: String,
}

impl Client {
    pub async fn get_bot_list_v2(&self) -> Result<Vec<BotListInfo>> {
        let request = iq(
            "bot",
            "get",
            Some(Jid::pn("")),
            NodeBuilder::new("bot").attr("v", "2").build(),
        );
        let response = self.send_iq_node(request.build(), None).await?;
        parse_bot_list(child(response.get(), "bot")?)
    }

    pub async fn get_bot_profiles(&self, bots: &[BotListInfo]) -> Result<Vec<BotProfile>> {
        if bots.is_empty() {
            return Ok(Vec::new());
        }
        let users = bots.iter().map(|bot| {
            let profile = NodeBuilder::new("profile")
                .attr("persona_id", bot.persona_id.as_str())
                .build();
            NodeBuilder::new("user")
                .attr("jid", bot.jid.to_non_ad())
                .children([NodeBuilder::new("bot").children([profile]).build()])
                .build()
        });
        let profile_query = NodeBuilder::new("bot")
            .children([NodeBuilder::new("profile").attr("v", "1").build()])
            .build();
        let request = NodeBuilder::new("usync")
            .attr("sid", self.generate_message_id())
            .attr("mode", "query")
            .attr("last", "true")
            .attr("index", "0")
            .attr("context", "interactive")
            .children([
                NodeBuilder::new("query").children([profile_query]).build(),
                NodeBuilder::new("list").children(users).build(),
            ])
            .build();
        let response = self
            .send_iq_node(iq("usync", "get", Some(Jid::pn("")), request).build(), None)
            .await?;
        let list = child(child(response.get(), "usync")?, "list")?;
        list.get_children_by_tag("user")
            .map(parse_profile)
            .collect()
    }
}

fn parse_bot_list(node: &NodeRef<'_>) -> Result<Vec<BotListInfo>> {
    node.get_children_by_tag("section")
        .filter(|section| section.attrs().optional_string("type").as_deref() == Some("all"))
        .flat_map(|section| section.get_children_by_tag("bot"))
        .map(|node| {
            let mut attrs = node.attrs();
            Ok(BotListInfo {
                jid: attrs.required_jid("jid")?,
                persona_id: attrs.required_string("persona_id")?.into_owned(),
            })
        })
        .collect()
}

fn parse_profile(user: &NodeRef<'_>) -> Result<BotProfile> {
    let profile = child(child(user, "bot")?, "profile")?;
    let commands = profile.get_optional_child("commands");
    Ok(BotProfile {
        jid: user.attrs().required_jid("jid")?,
        persona_id: profile.attrs().required_string("persona_id")?.into_owned(),
        name: text(profile, "name"),
        attributes: text(profile, "attributes"),
        description: text(profile, "description"),
        category: text(profile, "category"),
        is_default: profile.get_optional_child("default").is_some(),
        prompts: profile
            .get_optional_child("prompts")
            .into_iter()
            .flat_map(|node| node.get_children_by_tag("prompt"))
            .map(|node| format!("{} {}", text(node, "emoji"), text(node, "text")))
            .collect(),
        commands: commands
            .into_iter()
            .flat_map(|node| node.get_children_by_tag("command"))
            .map(|node| BotProfileCommand {
                name: text(node, "name"),
                description: text(node, "description"),
            })
            .collect(),
        commands_description: commands.map_or_else(String::new, |node| text(node, "description")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_profiles_with_optional_commands_and_prompts() {
        let user = NodeBuilder::new("user")
            .attr("jid", Jid::pn("123"))
            .children([NodeBuilder::new("bot")
                .children([NodeBuilder::new("profile")
                    .attr("persona_id", "p")
                    .children([NodeBuilder::new("name").bytes(b"Example").build()])
                    .build()])
                .build()])
            .build();
        let profile = parse_profile(&user.as_node_ref()).unwrap();
        assert_eq!(profile.name, "Example");
        assert_eq!(profile.persona_id, "p");
        assert!(profile.commands.is_empty());
        assert!(profile.prompts.is_empty());
    }
}
