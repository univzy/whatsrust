//! Operations ported from the reference WhatsMeow client that complement the native protocol API.

mod account;
mod app_state;
mod bots;
mod business;
mod calls;
mod groups;
mod history;
pub mod interactive;
mod links;
mod media;
mod messages;
mod newsletters;
mod push;
mod secrets;
mod status;

use anyhow::{Context, Result};
use whatsrust_engine::{
    Jid, NodeBuilder,
    wacore_binary::{Node, NodeRef},
};

pub use account::{Blocklist, BlocklistAction, BlocklistItem, ProfileStatus, StatusEmoji};
pub use app_state::{
    WAPatchName, build_app_state_recovery_request, build_fatal_app_state_exception_notification,
};
pub use bots::{BotListInfo, BotProfile, BotProfileCommand};
pub use business::{OrderDetails, OrderPrice, OrderProduct, VariantInfo};
pub use calls::{CallMetadata, CallSignal, CallSignalKind, parse_call_signal};
pub use links::{BUSINESS_MESSAGE_LINK_PREFIX, CONTACT_QR_LINK_PREFIX};
pub use links::{BusinessMessageLinkTarget, ContactQrLinkTarget};
pub use media::NewsletterUpload;
pub use messages::{MessageWrapper, ParsedWebMessage, parse_disappearing_timer};
pub use newsletters::{NewsletterMediaReceipt, NewsletterMessage, NewsletterUpdates};
pub use push::{ApnsPushConfig, PushConfig};
pub use secrets::{build_poll_creation, hash_poll_options};
pub use status::StatusPrivacy;

fn iq(namespace: &str, kind: &str, to: Option<Jid>, child: Node) -> NodeBuilder {
    let mut builder = NodeBuilder::new("iq")
        .attr("xmlns", namespace)
        .attr("type", kind);
    if let Some(to) = to {
        builder = builder.attr("to", to);
    }
    builder.children([child])
}

fn child<'a, 'wire>(node: &'a NodeRef<'wire>, tag: &str) -> Result<&'a NodeRef<'wire>> {
    node.get_optional_child(tag)
        .with_context(|| format!("response is missing {tag}"))
}

fn text(node: &NodeRef<'_>, tag: &str) -> String {
    node.get_optional_child(tag)
        .and_then(NodeRef::content_as_string)
        .map_or_else(String::new, |text| text.to_string())
}
