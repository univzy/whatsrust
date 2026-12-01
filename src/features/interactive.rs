//! Build and send native-flow buttons, legacy reply buttons, and choice lists.

use std::collections::HashSet;

use anyhow::{Context, Result, ensure};
use serde_json::json;
use whatsrust_engine::{
    send::SendResult,
    waproto::whatsapp::{
        Message,
        message::{
            ButtonsMessage, InteractiveMessage, ListMessage,
            buttons_message::{Button, HeaderType, button},
            interactive_message::{
                self, Body, Footer, NativeFlowMessage, native_flow_message::NativeFlowButton,
            },
            list_message::{ListType, Row, Section},
        },
    },
};

use crate::{Client, Jid, Server};

#[derive(Debug, Clone, Copy)]
pub struct ReplyButton<'a> {
    pub id: &'a str,
    pub label: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub enum InteractiveButton<'a> {
    QuickReply(ReplyButton<'a>),
    Url { label: &'a str, url: &'a str },
}

#[derive(Debug, Clone, Copy)]
pub struct ListRow<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: Option<&'a str>,
}

#[derive(Debug, Clone, Copy)]
pub struct ListSection<'a> {
    pub title: &'a str,
    pub rows: &'a [ListRow<'a>],
}

/// Builds a native-flow message with quick replies or URL buttons.
pub fn build_interactive(
    body: &str,
    footer: Option<&str>,
    buttons: &[InteractiveButton<'_>],
) -> Result<Message> {
    require_text(body, "message body")?;
    ensure!(!buttons.is_empty(), "at least one button is required");

    let mut ids = HashSet::new();
    let mut native_buttons = Vec::with_capacity(buttons.len());
    for button in buttons {
        let (name, params) = match button {
            InteractiveButton::QuickReply(reply) => {
                validate_choice(reply.id, reply.label, &mut ids)?;
                (
                    "quick_reply",
                    json!({ "id": reply.id, "display_text": reply.label }),
                )
            }
            InteractiveButton::Url { label, url } => {
                require_text(label, "button label")?;
                let uri = url
                    .parse::<ureq::http::Uri>()
                    .context("invalid button URL")?;
                ensure!(
                    matches!(uri.scheme_str(), Some("http" | "https")) && uri.host().is_some(),
                    "button URL must use HTTP or HTTPS and include a host"
                );
                ("cta_url", json!({ "url": url, "display_text": label }))
            }
        };
        native_buttons.push(NativeFlowButton {
            name: Some(name.to_owned()),
            button_params_json: Some(params.to_string()),
        });
    }

    let flow = NativeFlowMessage {
        buttons: native_buttons,
        message_version: Some(1),
        ..Default::default()
    };
    Ok(Message {
        interactive_message: Some(InteractiveMessage {
            body: Some(Body {
                text: Some(body.to_owned()),
            })
            .into(),
            footer: footer
                .map(|text| Footer {
                    text: Some(text.to_owned()),
                    ..Default::default()
                })
                .into(),
            interactive_message: Some(interactive_message::InteractiveMessage::NativeFlowMessage(
                Box::new(flow),
            )),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    })
}

/// Builds a legacy button message with a text body and reply buttons.
pub fn build_buttons(
    body: &str,
    footer: Option<&str>,
    buttons: &[ReplyButton<'_>],
) -> Result<Message> {
    require_text(body, "message body")?;
    ensure!(!buttons.is_empty(), "at least one button is required");

    let mut ids = HashSet::new();
    let mut reply_buttons = Vec::with_capacity(buttons.len());
    for reply in buttons {
        validate_choice(reply.id, reply.label, &mut ids)?;
        reply_buttons.push(Button {
            button_id: Some(reply.id.to_owned()),
            button_text: Some(button::ButtonText {
                display_text: Some(reply.label.to_owned()),
            })
            .into(),
            r#type: Some(button::Type::Response),
            ..Default::default()
        });
    }
    Ok(Message {
        buttons_message: Some(ButtonsMessage {
            content_text: Some(body.to_owned()),
            footer_text: footer.map(str::to_owned),
            header_type: Some(HeaderType::Empty),
            buttons: reply_buttons,
            ..Default::default()
        })
        .into(),
        ..Default::default()
    })
}

/// Builds a single-select list with caller-defined row IDs.
pub fn build_list(
    title: &str,
    body: &str,
    button_label: &str,
    footer: Option<&str>,
    sections: &[ListSection<'_>],
) -> Result<Message> {
    require_text(title, "list title")?;
    require_text(body, "list description")?;
    require_text(button_label, "list button label")?;
    ensure!(
        !sections.is_empty(),
        "at least one list section is required"
    );

    let mut ids = HashSet::new();
    let mut list_sections = Vec::with_capacity(sections.len());
    for section in sections {
        require_text(section.title, "section title")?;
        ensure!(
            !section.rows.is_empty(),
            "each list section needs at least one row"
        );
        let mut rows = Vec::with_capacity(section.rows.len());
        for row in section.rows {
            validate_choice(row.id, row.title, &mut ids)?;
            rows.push(Row {
                title: Some(row.title.to_owned()),
                description: row.description.map(str::to_owned),
                row_id: Some(row.id.to_owned()),
            });
        }
        list_sections.push(Section {
            title: Some(section.title.to_owned()),
            rows,
        });
    }
    Ok(Message {
        list_message: Some(ListMessage {
            title: Some(title.to_owned()),
            description: Some(body.to_owned()),
            button_text: Some(button_label.to_owned()),
            list_type: Some(ListType::SingleSelect),
            footer_text: footer.map(str::to_owned),
            sections: list_sections,
            ..Default::default()
        })
        .into(),
        ..Default::default()
    })
}

impl Client {
    /// Sends native-flow buttons to a direct chat or group.
    pub async fn send_interactive(
        &self,
        to: &Jid,
        body: &str,
        footer: Option<&str>,
        buttons: &[InteractiveButton<'_>],
    ) -> Result<SendResult> {
        self.send_interactive_payload(to, build_interactive(body, footer, buttons)?)
            .await
    }

    /// Sends a legacy reply-button message to a direct chat or group.
    pub async fn send_buttons(
        &self,
        to: &Jid,
        body: &str,
        footer: Option<&str>,
        buttons: &[ReplyButton<'_>],
    ) -> Result<SendResult> {
        self.send_interactive_payload(to, build_buttons(body, footer, buttons)?)
            .await
    }

    /// Sends a single-select list to a direct chat or group.
    pub async fn send_list(
        &self,
        to: &Jid,
        title: &str,
        body: &str,
        button_label: &str,
        footer: Option<&str>,
        sections: &[ListSection<'_>],
    ) -> Result<SendResult> {
        self.send_interactive_payload(to, build_list(title, body, button_label, footer, sections)?)
            .await
    }

    async fn send_interactive_payload(&self, to: &Jid, message: Message) -> Result<SendResult> {
        ensure!(
            !to.user.is_empty() && (to.is_pn() || to.is_lid() || to.server == Server::Group),
            "interactive messages require a direct chat or group JID"
        );
        Ok(self.raw().send_message(to, message).await?)
    }
}

fn require_text(text: &str, field: &str) -> Result<()> {
    ensure!(!text.trim().is_empty(), "{field} is required");
    Ok(())
}

fn validate_choice<'a>(id: &'a str, label: &str, ids: &mut HashSet<&'a str>) -> Result<()> {
    require_text(id, "choice ID")?;
    require_text(label, "choice label")?;
    ensure!(ids.insert(id), "choice IDs must be unique within a message");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsrust_engine::waproto::codec::{message_decode, message_to_vec};

    fn round_trip(message: Message) -> Message {
        message_decode(&message_to_vec(&message)).unwrap()
    }

    #[test]
    fn encodes_native_flow_actions() {
        let buttons = [
            InteractiveButton::QuickReply(ReplyButton {
                id: "confirm",
                label: "Confirm",
            }),
            InteractiveButton::Url {
                label: "Help",
                url: "https://example.com/help",
            },
        ];
        let message =
            round_trip(build_interactive("Choose an action", Some("Support"), &buttons).unwrap());
        let interactive = message.interactive_message.as_option().unwrap();
        let Some(interactive_message::InteractiveMessage::NativeFlowMessage(flow)) =
            &interactive.interactive_message
        else {
            panic!("expected native-flow buttons");
        };
        let params = |button: &NativeFlowButton| {
            serde_json::from_str::<serde_json::Value>(button.button_params_json.as_deref().unwrap())
                .unwrap()
        };
        assert_eq!(flow.buttons[0].name.as_deref(), Some("quick_reply"));
        assert_eq!(params(&flow.buttons[0])["id"], "confirm");
        assert_eq!(flow.buttons[1].name.as_deref(), Some("cta_url"));
        assert_eq!(params(&flow.buttons[1])["url"], "https://example.com/help");
    }

    #[test]
    fn encodes_legacy_buttons_and_single_select_rows() {
        let buttons = [ReplyButton {
            id: "help",
            label: "Help",
        }];
        let message = round_trip(build_buttons("Choose an action", None, &buttons).unwrap());
        let payload = message.buttons_message.as_option().unwrap();
        assert_eq!(payload.buttons[0].button_id.as_deref(), Some("help"));
        assert_eq!(payload.buttons[0].r#type, Some(button::Type::Response));

        let rows = [ListRow {
            id: "help",
            title: "Help",
            description: Some("Get support"),
        }];
        let sections = [ListSection {
            title: "Support",
            rows: &rows,
        }];
        let message =
            round_trip(build_list("Menu", "Choose a topic", "Open", None, &sections).unwrap());
        let payload = message.list_message.as_option().unwrap();
        assert_eq!(payload.list_type, Some(ListType::SingleSelect));
        assert_eq!(payload.sections[0].rows[0].row_id.as_deref(), Some("help"));
        assert_eq!(
            payload.sections[0].rows[0].description.as_deref(),
            Some("Get support")
        );
    }

    #[test]
    fn rejects_missing_choices_duplicates_and_invalid_links() {
        let reply = ReplyButton {
            id: "help",
            label: "Help",
        };
        assert!(build_buttons("Choose", None, &[reply, reply]).is_err());
        assert!(build_list("Menu", "Choose", "Open", None, &[]).is_err());
        assert!(
            build_interactive(
                "Choose",
                None,
                &[InteractiveButton::Url {
                    label: "Help",
                    url: "file:///temp/help"
                }],
            )
            .is_err()
        );
    }
}
