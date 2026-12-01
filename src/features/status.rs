// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::Result;
use whatsrust_engine::{Jid, NodeBuilder, request::IqError, wacore_binary::NodeRef};

use super::{child, iq};
use crate::Client;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusPrivacy {
    pub kind: String,
    pub list: Vec<Jid>,
    pub is_default: bool,
}

impl Client {
    pub async fn get_status_privacy(&self) -> Result<Vec<StatusPrivacy>> {
        let request = iq(
            "status",
            "get",
            Some(Jid::pn("")),
            NodeBuilder::new("privacy").build(),
        );
        match self.send_iq_node(request.build(), None).await {
            Ok(response) => parse_status_privacy(child(response.get(), "privacy")?),
            Err(IqError::ServerError { code: 404, .. }) => Ok(vec![StatusPrivacy {
                kind: "contacts".into(),
                list: Vec::new(),
                is_default: true,
            }]),
            Err(error) => Err(error.into()),
        }
    }
}

fn parse_status_privacy(privacy: &NodeRef<'_>) -> Result<Vec<StatusPrivacy>> {
    let mut lists = Vec::new();
    for node in privacy.get_children_by_tag("list") {
        let mut attrs = node.attrs();
        let is_default = attrs.optional_bool("default");
        lists.push(StatusPrivacy {
            kind: attrs.required_string("type")?.into_owned(),
            list: node
                .get_children_by_tag("user")
                .filter_map(|item| item.attrs().optional_jid("jid"))
                .collect(),
            is_default,
        });
        if is_default {
            let last = lists.len() - 1;
            lists.swap(0, last);
        }
    }
    Ok(lists)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_default_status_list_first() {
        let node = NodeBuilder::new("privacy")
            .children([
                NodeBuilder::new("list").attr("type", "contacts").build(),
                NodeBuilder::new("list")
                    .attr("type", "whitelist")
                    .attr("default", "true")
                    .children([NodeBuilder::new("user").attr("jid", Jid::pn("123")).build()])
                    .build(),
            ])
            .build();
        let lists = parse_status_privacy(&node.as_node_ref()).unwrap();
        assert_eq!(lists[0].kind, "whitelist");
        assert_eq!(lists[0].list, [Jid::pn("123")]);
        assert_eq!(lists[1].kind, "contacts");
    }
}
