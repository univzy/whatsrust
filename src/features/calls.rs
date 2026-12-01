// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Context, Result, ensure};
use whatsrust_engine::{Jid, NodeBuilder, Server, wacore_binary::NodeRef};

use crate::Client;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallSignalKind {
    Offer,
    OfferNotice,
    RelayLatency,
    Accept,
    PreAccept,
    Transport,
    Terminate,
    Reject,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallMetadata {
    pub from: Jid,
    pub call_creator: Jid,
    pub call_creator_alt: Option<Jid>,
    pub call_id: String,
    pub group: Option<Jid>,
    pub timestamp: i64,
}

#[derive(Debug)]
pub struct CallSignal<'node, 'wire> {
    pub kind: CallSignalKind,
    pub metadata: Option<CallMetadata>,
    /// Call-specific fields, including media and termination reason, remain on this node.
    pub data: &'node NodeRef<'wire>,
}

impl Client {
    /// Rejects an incoming call using the caller and ID from its signaling event.
    pub async fn reject_call(&self, caller: &Jid, id: &str) -> Result<()> {
        ensure!(
            !id.is_empty() && !caller.user.is_empty(),
            "call ID and caller are required"
        );
        let own = self
            .pn()
            .context("session has no linked phone number")?
            .to_non_ad();
        let caller = caller.to_non_ad();
        let reject = NodeBuilder::new("reject")
            .attr("call-id", id)
            .attr("call-creator", caller.clone())
            .attr("count", "0")
            .build();
        let call = NodeBuilder::new("call")
            .attr("id", self.generate_message_id())
            .attr("from", own)
            .attr("to", caller)
            .children([reject])
            .build();
        self.send_node(call).await?;
        Ok(())
    }
}

/// Interprets a raw call stanza while retaining its original payload.
pub fn parse_call_signal<'node, 'wire>(
    node: &'node NodeRef<'wire>,
) -> Result<CallSignal<'node, 'wire>> {
    ensure!(node.tag.as_ref() == "call", "expected a call stanza");
    let unknown = || CallSignal {
        kind: CallSignalKind::Unknown,
        metadata: None,
        data: node,
    };
    let [data] = node.children().unwrap_or_default() else {
        return Ok(unknown());
    };
    let kind = match data.tag.as_ref() {
        "offer" => CallSignalKind::Offer,
        "offer_notice" => CallSignalKind::OfferNotice,
        "relaylatency" => CallSignalKind::RelayLatency,
        "accept" => CallSignalKind::Accept,
        "preaccept" => CallSignalKind::PreAccept,
        "transport" => CallSignalKind::Transport,
        "terminate" => CallSignalKind::Terminate,
        "reject" => CallSignalKind::Reject,
        _ => return Ok(unknown()),
    };
    let mut attrs = data.attrs();
    let call_creator = attrs.required_jid("call-creator")?;
    let alt = if call_creator.server == Server::Lid {
        "caller_pn"
    } else {
        "caller_lid"
    };
    let metadata = CallMetadata {
        from: node.attrs().required_jid("from")?,
        call_creator_alt: attrs.optional_jid(alt),
        call_creator,
        call_id: attrs.required_string("call-id")?.into_owned(),
        group: attrs.optional_jid("group-jid"),
        timestamp: node
            .attrs()
            .required_string("t")?
            .parse()
            .context("invalid call timestamp")?,
    };
    Ok(CallSignal {
        kind,
        metadata: Some(metadata),
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_call_offer_with_linked_and_phone_addresses() {
        let node = NodeBuilder::new("call")
            .attr("from", Jid::lid("123"))
            .attr("t", "100")
            .children([NodeBuilder::new("offer")
                .attr("call-id", "offer")
                .attr("call-creator", Jid::lid("123"))
                .attr("caller_pn", Jid::pn("456"))
                .build()])
            .build();
        let node = node.as_node_ref();
        let signal = parse_call_signal(&node).unwrap();
        assert_eq!(signal.kind, CallSignalKind::Offer);
        assert_eq!(
            signal.metadata.unwrap().call_creator_alt,
            Some(Jid::pn("456"))
        );
    }
}
