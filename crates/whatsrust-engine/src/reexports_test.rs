//! Compile-shaped proof that a downstream crate can build message literals and
//! implement the async traits using only this crate's re-exports (no direct
//! buffa/bytes/anyhow/async-trait/chrono dependency of its own).
#![cfg(test)]
// Tests/benches exercise the raw buffa API.
#![allow(clippy::disallowed_methods)]
// The `whatsrust_engine::` prefixes ARE the assertion here — spelling a path the way
// a downstream consumer would is the only thing this file checks. Shortening them
// to the direct dependency would leave the test passing with the re-exports gone.
#![allow(unused_qualifications)]

use crate as whatsrust_engine;
use whatsrust_engine::waproto::whatsapp as wa;

#[test]
fn message_literals_build_from_reexports_only() {
    // Explicit MessageField path, as a consumer would write it.
    let explicit = wa::Message {
        extended_text_message: whatsrust_engine::buffa::MessageField::some(
            wa::message::ExtendedTextMessage {
                text: Some("hi".into()),
                ..Default::default()
            },
        ),
        ..Default::default()
    };
    // The From<T> route: no MessageField naming at all.
    let via_into = wa::Message {
        extended_text_message: wa::message::ExtendedTextMessage {
            text: Some("hi".into()),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    assert_eq!(explicit, via_into);

    // Encode/decode through the re-exported Message trait.
    use whatsrust_engine::buffa::Message as _;
    let bytes = explicit.encode_to_vec();
    let back = wa::Message::decode_from_slice(&bytes).unwrap();
    assert_eq!(back, via_into);
}

// An implementable trait built purely from re-exports, the veloz shape.
struct NoopHook;

#[whatsrust_engine::async_trait]
impl whatsrust_engine::InboundDurabilityHook for NoopHook {
    async fn on_messages(
        &self,
        _client: std::sync::Arc<whatsrust_engine::Client>,
        _batch: &[whatsrust_engine::types::events::InboundMessage],
    ) -> whatsrust_engine::anyhow::Result<()> {
        Ok(())
    }
}

#[test]
fn hook_impl_is_object_safe_and_constructible() {
    let hook: Box<dyn whatsrust_engine::InboundDurabilityHook> = Box::new(NoopHook);
    let _ = &hook;
}

// A RetryAdmission policy built purely from re-exports.
struct AdmitAll;

impl whatsrust_engine::RetryAdmission for AdmitAll {
    fn admit(
        &self,
        _chat: &whatsrust_engine::Jid,
        _requester: &whatsrust_engine::Jid,
        _retry_count: u8,
    ) -> bool {
        true
    }
}

#[test]
fn retry_admission_is_object_safe_and_constructible() {
    let policy: Box<dyn whatsrust_engine::RetryAdmission> = Box::new(AdmitAll);
    let _ = &policy;
}

#[test]
fn bytes_and_chrono_reexports_are_usable() {
    let b = whatsrust_engine::bytes::Bytes::from_static(b"frame");
    assert_eq!(b.len(), 5);
    let _ts: whatsrust_engine::chrono::DateTime<whatsrust_engine::chrono::Utc> =
        whatsrust_engine::wacore::time::now_utc();
}
