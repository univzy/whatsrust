use whatsrust_engine::Jid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("recipient must be an international phone number or a user, LID, or group JID")]
pub struct InvalidRecipient;

/// Parses a chat address. A bare phone number is normalized to `s.whatsapp.net`.
pub fn parse_recipient(value: &str) -> Result<Jid, InvalidRecipient> {
    let value = value.trim();
    let Some((user, server)) = value.split_once('@') else {
        return phone_digits(value).map(Jid::pn).ok_or(InvalidRecipient);
    };

    let valid = match server {
        "s.whatsapp.net" => phone_digits(user) == Some(user),
        "lid" => numeric_id(user),
        "g.us" => match user.split_once('-') {
            Some((owner, id)) => numeric_id(owner) && numeric_id(id),
            None => numeric_id(user),
        },
        _ => false,
    };
    if !valid {
        return Err(InvalidRecipient);
    }
    value.parse().map_err(|_| InvalidRecipient)
}

pub(crate) fn phone_digits(value: &str) -> Option<&str> {
    let digits = value.strip_prefix('+').unwrap_or(value);
    ((2..=15).contains(&digits.len()) && !digits.starts_with('0') && numeric_id(digits))
        .then_some(digits)
}

fn numeric_id(value: &str) -> bool {
    (1..=20).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_phone_and_preserves_chat_jids() {
        for (input, expected) in [
            (" +628123456789 ", "628123456789@s.whatsapp.net"),
            ("628123456789@s.whatsapp.net", "628123456789@s.whatsapp.net"),
            ("120363123456789012@g.us", "120363123456789012@g.us"),
            (
                "628123456789-1234567890@g.us",
                "628123456789-1234567890@g.us",
            ),
            ("123456789012345@lid", "123456789012345@lid"),
        ] {
            assert_eq!(parse_recipient(input).unwrap().to_string(), expected);
        }
    }

    #[test]
    fn rejects_non_chat_addresses_and_malformed_numbers() {
        for input in [
            "",
            "08123456789",
            "62 8123456789",
            "６２８１",
            "1234567890123456",
            "s.whatsapp.net",
            "+628123456789@s.whatsapp.net",
            "628123456789:1@s.whatsapp.net",
            "628123456789@s.whatsapp.net@lid",
            "628123-@g.us",
            "status@broadcast",
        ] {
            assert_eq!(parse_recipient(input), Err(InvalidRecipient), "{input}");
        }
    }
}
