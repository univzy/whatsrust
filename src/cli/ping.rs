use std::time::Duration;

use anyhow::{Context, Result};
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;
use whatsrust::{Client, Jid, MessageEvent, TextMessage};

pub(super) async fn run(client: Client, stop: CancellationToken) -> Result<()> {
    eprintln!("Connecting to WhatsApp...");
    tokio::select! {
        _ = stop.cancelled() => return Ok(()),
        connected = client.raw().wait_for_connected(Duration::from_secs(300)) => {
            connected.context("WhatsApp did not finish connecting within 5 minutes")?;
        }
    }
    let mut messages = client.subscribe();
    let persistence = client.raw().persistence_manager();
    eprintln!("WhatsApp is ready. Send ping in your Message Yourself chat.");

    loop {
        let message = tokio::select! {
            _ = stop.cancelled() => return Ok(()),
            event = messages.recv() => match event {
                Ok(message) => message,
                Err(RecvError::Lagged(missed)) => {
                    eprintln!("Skipped {missed} messages while waiting to reply.");
                    continue;
                }
                Err(RecvError::Closed) => return Ok(()),
            },
        };
        let identity = persistence.get_device_snapshot();
        let Some(reply) = ping_reply(&message, [identity.pn.as_ref(), identity.lid.as_ref()])
        else {
            continue;
        };
        tokio::select! {
            _ = stop.cancelled() => return Ok(()),
            result = client.send_text(reply) => match result {
                Ok(_) => eprintln!("Replied with pong."),
                Err(error) => eprintln!("Could not send pong: {error}"),
            },
        }
    }
}

fn ping_reply(message: &MessageEvent, own_jids: [Option<&Jid>; 2]) -> Option<TextMessage> {
    if !message.from_me || message.is_group {
        return None;
    }
    let command = message.text.as_deref()?.trim();
    if !command.eq_ignore_ascii_case("ping") && !command.eq_ignore_ascii_case("/ping") {
        return None;
    }
    let chat = message.chat.parse::<Jid>().ok()?.to_non_ad();
    own_jids
        .into_iter()
        .flatten()
        .any(|jid| jid.to_non_ad() == chat)
        .then(|| TextMessage {
            to: chat.to_string(),
            text: "pong".to_owned(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_only_to_ping_in_the_owners_self_chat() {
        let pn = "628123456789:2@s.whatsapp.net".parse::<Jid>().unwrap();
        let lid = "100000000000001:2@lid".parse::<Jid>().unwrap();
        let own_jids = [Some(&pn), Some(&lid)];
        for (chat, text, from_me, is_group, expected) in [
            (
                "628123456789@s.whatsapp.net",
                Some("ping"),
                true,
                false,
                Some("628123456789@s.whatsapp.net"),
            ),
            (
                "100000000000001:4@lid",
                Some(" /PING "),
                true,
                false,
                Some("100000000000001@lid"),
            ),
            ("100000000000001@lid", Some("pong"), true, false, None),
            ("100000000000001@lid", Some("ping now"), true, false, None),
            ("100000000000001@lid", None, true, false, None),
            ("100000000000001@lid", Some("ping"), false, false, None),
            ("100000000000002@lid", Some("ping"), true, false, None),
            ("120363123456789012@g.us", Some("ping"), true, true, None),
        ] {
            let message = MessageEvent {
                id: String::new(),
                chat: chat.to_owned(),
                sender: pn.to_string(),
                from_me,
                is_group,
                timestamp: 0,
                text: text.map(str::to_owned),
            };
            let reply = ping_reply(&message, own_jids);
            assert_eq!(reply.as_ref().map(|reply| reply.to.as_str()), expected);
            if let Some(reply) = reply {
                assert_eq!(reply.text, "pong");
                assert_eq!(reply.validate().unwrap().to_string(), reply.to);
            }
        }
    }
}
