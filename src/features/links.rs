// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Result, ensure};
use whatsrust_engine::{Jid, NodeBuilder, OwnedNodeRef, wacore_binary::NodeRef};

use super::{child, iq, text};
use crate::Client;

pub const BUSINESS_MESSAGE_LINK_PREFIX: &str = "https://wa.me/message/";
pub const CONTACT_QR_LINK_PREFIX: &str = "https://wa.me/qr/";
const BUSINESS_DIRECT: &str = "https://api.whatsapp.com/message/";
const CONTACT_DIRECT: &str = "https://api.whatsapp.com/qr/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusinessMessageLinkTarget {
    pub jid: Jid,
    pub push_name: String,
    pub message: String,
    pub is_signed: bool,
    pub verified_name: Option<String>,
    pub verified_level: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactQrLinkTarget {
    pub jid: Jid,
    pub push_name: Option<String>,
    pub kind: String,
}

impl Client {
    /// Resolves a business short link without opening the associated chat.
    pub async fn resolve_business_message_link(
        &self,
        link: &str,
    ) -> Result<BusinessMessageLinkTarget> {
        let code = link_code(link, [BUSINESS_MESSAGE_LINK_PREFIX, BUSINESS_DIRECT]);
        let response = self.resolve_qr_link(code).await?;
        parse_business_link(child(response.get(), "qr")?)
    }

    pub async fn resolve_contact_qr_link(&self, link: &str) -> Result<ContactQrLinkTarget> {
        let code = link_code(link, [CONTACT_QR_LINK_PREFIX, CONTACT_DIRECT]);
        let response = self.resolve_qr_link(code).await?;
        let mut attrs = child(response.get(), "qr")?.attrs();
        Ok(ContactQrLinkTarget {
            jid: attrs.required_jid("jid")?,
            push_name: attrs
                .optional_string("notify")
                .map(|name| name.into_owned()),
            kind: attrs.required_string("type")?.into_owned(),
        })
    }

    pub async fn get_contact_qr_link(&self, revoke: bool) -> Result<String> {
        let request = iq(
            "w:qr",
            "set",
            None,
            NodeBuilder::new("qr")
                .attr("type", "contact")
                .attr("action", if revoke { "revoke" } else { "get" })
                .build(),
        );
        let response = self.send_iq_node(request.build(), None).await?;
        Ok(child(response.get(), "qr")?
            .attrs()
            .required_string("code")?
            .into_owned())
    }

    async fn resolve_qr_link(&self, code: &str) -> Result<std::sync::Arc<OwnedNodeRef>> {
        ensure!(!code.is_empty(), "link code cannot be empty");
        let request = iq(
            "w:qr",
            "get",
            None,
            NodeBuilder::new("qr").attr("code", code).build(),
        );
        Ok(self.send_iq_node(request.build(), None).await?)
    }
}

fn link_code<'a>(link: &'a str, prefixes: [&str; 2]) -> &'a str {
    for prefix in prefixes {
        if let Some(code) = link.strip_prefix(prefix) {
            return code.split_once('?').map_or(code, |(code, _)| code);
        }
    }
    link
}

fn parse_business_link(qr: &NodeRef<'_>) -> Result<BusinessMessageLinkTarget> {
    let mut attrs = qr.attrs();
    let mut business = qr.get_optional_child("business").map(NodeRef::attrs);
    let is_signed = business
        .as_mut()
        .is_some_and(|attrs| attrs.optional_bool("is_signed"));
    let verified_name = business
        .as_mut()
        .and_then(|attrs| attrs.optional_string("verified_name"));
    let verified_level = business
        .as_mut()
        .and_then(|attrs| attrs.optional_string("verified_level"));
    Ok(BusinessMessageLinkTarget {
        jid: attrs.required_jid("jid")?,
        push_name: attrs.required_string("notify")?.into_owned(),
        message: text(qr, "message"),
        is_signed,
        verified_name: verified_name.map(|name| name.into_owned()),
        verified_level: verified_level.map(|level| level.into_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_both_business_link_hosts() {
        for link in [
            "ABC",
            "https://wa.me/message/ABC?src=test",
            "https://api.whatsapp.com/message/ABC",
        ] {
            assert_eq!(
                link_code(link, [BUSINESS_MESSAGE_LINK_PREFIX, BUSINESS_DIRECT]),
                "ABC"
            );
        }
        assert_eq!(
            link_code("ABC?literal", [CONTACT_QR_LINK_PREFIX, CONTACT_DIRECT]),
            "ABC?literal"
        );
    }

    #[test]
    fn parses_the_business_qr_response() {
        let node = NodeBuilder::new("qr")
            .attr("jid", Jid::pn("628123456789"))
            .attr("notify", "Example Store")
            .children([
                NodeBuilder::new("message").bytes(b"Hello").build(),
                NodeBuilder::new("business")
                    .attr("is_signed", "true")
                    .attr("verified_name", "Example")
                    .build(),
            ])
            .build();
        let target = parse_business_link(&node.as_node_ref()).unwrap();
        assert_eq!(target.message, "Hello");
        assert_eq!(target.verified_name.as_deref(), Some("Example"));
        assert!(target.is_signed);
    }
}
