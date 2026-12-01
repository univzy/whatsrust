// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Result, ensure};
use whatsrust_engine::{
    Jid, NodeBuilder, Server,
    wacore::{
        iq::groups::{GROUP_IQ_NAMESPACE, GroupInfoResponse},
        protocol::ProtocolNode,
    },
};

use super::{child, iq};
use crate::Client;

impl Client {
    /// Previews metadata from an invitation message without joining the group.
    pub async fn get_group_info_from_invite(
        &self,
        group: &Jid,
        inviter: &Jid,
        code: &str,
        expires_at: i64,
    ) -> Result<GroupInfoResponse> {
        ensure!(
            group.server == Server::Group && !group.user.is_empty(),
            "group JID is required"
        );
        ensure!(
            !inviter.user.is_empty() && !code.is_empty(),
            "inviter and invite code are required"
        );
        let invitation = NodeBuilder::new("add_request")
            .attr("code", code)
            .attr("expiration", expires_at.to_string())
            .attr("admin", inviter.clone())
            .build();
        let request = iq(
            GROUP_IQ_NAMESPACE,
            "get",
            Some(group.clone()),
            NodeBuilder::new("query").children([invitation]).build(),
        );
        let response = self.send_iq_node(request.build(), None).await?;
        GroupInfoResponse::try_from_node_ref(child(response.get(), "group")?)
    }
}
