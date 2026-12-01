use crate::{DecodeError, Message, WACommon::SubProtocol};

#[derive(Debug, thiserror::Error)]
pub enum SubprotocolError {
    #[error("unsupported subprotocol version {received}; expected {expected}")]
    UnsupportedVersion { received: i32, expected: i32 },
    #[error(transparent)]
    Decode(#[from] DecodeError),
}

pub fn encode_subprotocol(message: &impl Message, version: i32) -> SubProtocol {
    SubProtocol {
        payload: Some(message.encode_to_vec()),
        version: Some(version),
        ..Default::default()
    }
}

pub fn decode_subprotocol<T: Message>(
    message: &SubProtocol,
    expected: i32,
) -> Result<T, SubprotocolError> {
    let received = message.version.unwrap_or_default();
    if received != expected {
        return Err(SubprotocolError::UnsupportedVersion { received, expected });
    }
    Ok(T::decode_from_slice(
        message.payload.as_deref().unwrap_or_default(),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WACommon::MessageKey;

    #[test]
    fn validates_version_before_decoding_payload() {
        let key = MessageKey {
            id: Some("original".into()),
            ..Default::default()
        };
        let envelope = encode_subprotocol(&key, 2);
        assert_eq!(decode_subprotocol::<MessageKey>(&envelope, 2).unwrap(), key);
        assert!(matches!(
            decode_subprotocol::<MessageKey>(&envelope, 1),
            Err(SubprotocolError::UnsupportedVersion {
                received: 2,
                expected: 1
            })
        ));
    }
}
