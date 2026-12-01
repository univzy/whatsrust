// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use std::{
    io::{Cursor, Read, Seek, SeekFrom},
    sync::LazyLock,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use base64::{
    Engine as _,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use whatsrust_engine::{
    download::{Downloadable, MediaType},
    http::{HttpClient, HttpRequest, HttpStatusError},
    waproto::whatsapp::{Message, message::ExtendedTextMessage},
};

use crate::Client;

#[derive(Debug, Deserialize)]
pub struct NewsletterUpload {
    pub url: Option<String>,
    pub direct_path: Option<String>,
    pub handle: String,
    pub object_id: Option<String>,
    #[serde(skip)]
    pub file_sha256: [u8; 32],
    #[serde(skip)]
    pub file_length: u64,
}

impl Client {
    /// Deletes an attachment on the WhatsApp CDN. Supply a companion nonce when a handle requires it.
    pub async fn delete_media(
        &self,
        media_type: MediaType,
        direct_path: &str,
        encrypted_hash: &[u8; 32],
        handle: Option<&str>,
        companion_nonce: Option<&str>,
    ) -> Result<()> {
        if direct_path.is_empty() {
            return Ok(());
        }
        let route = self.refresh_media_conn(false).await?;
        let host = &route
            .hosts
            .first()
            .context("media service returned no deletion hosts")?
            .hostname;
        let url = media_delete_url(
            host,
            &route.auth,
            media_type,
            direct_path,
            encrypted_hash,
            handle,
        )?;
        let nonce = handle
            .filter(|handle| !handle.is_empty())
            .and(companion_nonce)
            .filter(|nonce| !nonce.is_empty())
            .map(str::to_owned);
        let status = tokio::task::spawn_blocking(move || media_delete_http(&url, nonce.as_deref()))
            .await??;
        if !(200..300).contains(&status) {
            return Err(HttpStatusError { status }.into());
        }
        Ok(())
    }

    /// Downloads the first image, video, audio, document, or sticker in a message.
    pub async fn download_any(&self, message: &Message) -> Result<Vec<u8>> {
        self.download(first_attachment(message).context("message has no downloadable attachment")?)
            .await
    }

    pub async fn download_thumbnail(&self, message: &ExtendedTextMessage) -> Result<Vec<u8>> {
        let thumbnail = LinkThumbnail(message);
        thumbnail
            .direct_path()
            .context("message has no thumbnail path")?;
        self.download(&thumbnail).await
    }

    /// Uploads plaintext attachment data for a channel and returns the media handle.
    pub async fn upload_newsletter(
        &self,
        data: Vec<u8>,
        media_type: MediaType,
    ) -> Result<NewsletterUpload> {
        self.upload_newsletter_reader(Cursor::new(data), media_type)
            .await
    }

    /// Hashes and streams an attachment from the reader's current position.
    pub async fn upload_newsletter_reader<R: Read + Seek + Send + 'static>(
        &self,
        reader: R,
        media_type: MediaType,
    ) -> Result<NewsletterUpload> {
        let (reader, hash, length) =
            tokio::task::spawn_blocking(move || hash_upload(reader)).await??;
        let route = self.refresh_media_conn(false).await?;
        let host = &route
            .hosts
            .first()
            .context("media service returned no upload hosts")?
            .hostname;
        let request = newsletter_upload_request(host, &route.auth, media_type, &hash)?;
        let http = self.inner.http.clone();
        let response = tokio::task::spawn_blocking(move || {
            http.execute_upload(request, Box::new(reader), length)
        })
        .await?
        .context("upload newsletter attachment")?;
        if response.status_code != 200 {
            return Err(HttpStatusError {
                status: response.status_code,
            }
            .into());
        }
        let mut upload: NewsletterUpload =
            serde_json::from_slice(&response.body).context("decode newsletter upload response")?;
        ensure!(
            !upload.handle.is_empty(),
            "newsletter upload response has no media handle"
        );
        upload.file_sha256 = hash;
        upload.file_length = length;
        Ok(upload)
    }
}

fn hash_upload<R: Read + Seek>(mut reader: R) -> std::io::Result<(R, [u8; 32], u64)> {
    let start = reader.stream_position()?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 32 * 1024];
    let mut length = 0u64;
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
        length += count as u64;
    }
    reader.seek(SeekFrom::Start(start))?;
    Ok((reader, digest.finalize().into(), length))
}

fn newsletter_upload_request(
    host: &str,
    auth: &str,
    kind: MediaType,
    hash: &[u8; 32],
) -> Result<HttpRequest> {
    validate_media_host(host)?;
    let token = URL_SAFE.encode(hash);
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("auth", auth)
        .append_pair("token", &token)
        .finish();
    let media_type = kind.mms_type();
    let url = format!("https://{host}/newsletter/newsletter-{media_type}/{token}?{query}");
    Ok(HttpRequest::post(url)
        .with_header("Origin", "https://web.whatsapp.com")
        .with_header("Referer", "https://web.whatsapp.com/"))
}

fn validate_media_host(host: &str) -> Result<()> {
    ensure!(
        host.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
            && (host.ends_with(".whatsapp.net") || host.ends_with(".whatsapp.com")),
        "invalid WhatsApp media host"
    );
    Ok(())
}

fn media_delete_url(
    host: &str,
    auth: &str,
    kind: MediaType,
    path: &str,
    hash: &[u8; 32],
    handle: Option<&str>,
) -> Result<String> {
    validate_media_host(host)?;
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    ensure!(
        path.starts_with('/') && !path.starts_with("//"),
        "invalid media direct path"
    );
    let token = URL_SAFE.encode(hash);
    let mut query = form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("auth", auth)
        .append_pair("token", &token)
        .append_pair("d_md", &URL_SAFE_NO_PAD.encode(path));
    if let Some(handle) = handle.filter(|handle| !handle.is_empty()) {
        query.append_pair("e_handle", handle);
    }
    Ok(format!(
        "https://{host}/mms/{}/{token}?{}",
        kind.mms_type(),
        query.finish()
    ))
}

fn media_delete_http(url: &str, nonce: Option<&str>) -> Result<u16> {
    static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into()
    });
    let mut request = HTTP
        .delete(url)
        .header("Origin", "https://web.whatsapp.com")
        .header("Referer", "https://web.whatsapp.com/");
    if let Some(nonce) = nonce {
        request = request.header("Companion_User_Secret", nonce);
    }
    request
        .call()
        .map(|response| response.status().as_u16())
        .map_err(|_| anyhow::anyhow!("media deletion request failed"))
}

fn first_attachment(message: &Message) -> Option<&dyn Downloadable> {
    [
        message
            .image_message
            .as_option()
            .map(|item| item as &dyn Downloadable),
        message
            .video_message
            .as_option()
            .map(|item| item as &dyn Downloadable),
        message
            .audio_message
            .as_option()
            .map(|item| item as &dyn Downloadable),
        message
            .document_message
            .as_option()
            .map(|item| item as &dyn Downloadable),
        message
            .sticker_message
            .as_option()
            .map(|item| item as &dyn Downloadable),
    ]
    .into_iter()
    .flatten()
    .next()
}

struct LinkThumbnail<'a>(&'a ExtendedTextMessage);

impl Downloadable for LinkThumbnail<'_> {
    fn direct_path(&self) -> Option<&str> {
        self.0
            .thumbnail_direct_path
            .as_deref()
            .filter(|path| !path.is_empty())
    }

    fn media_key(&self) -> Option<&[u8]> {
        self.0.media_key.as_deref()
    }

    fn file_enc_sha256(&self) -> Option<&[u8]> {
        self.0.thumbnail_enc_sha256.as_deref()
    }

    fn file_sha256(&self) -> Option<&[u8]> {
        self.0.thumbnail_sha256.as_deref()
    }

    fn app_info(&self) -> MediaType {
        MediaType::LinkThumbnail
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_media_in_order_and_distinguishes_plaintext_thumbnails() {
        let message = Message {
            image_message: Some(
                whatsrust_engine::waproto::whatsapp::message::ImageMessage::default(),
            )
            .into(),
            document_message: Some(
                whatsrust_engine::waproto::whatsapp::message::DocumentMessage::default(),
            )
            .into(),
            ..Default::default()
        };
        assert_eq!(
            first_attachment(&message).unwrap().app_info(),
            MediaType::Image
        );
        let mut thumbnail = ExtendedTextMessage {
            media_key: Some(vec![0; 32]),
            thumbnail_sha256: Some(vec![1; 32]),
            ..Default::default()
        };
        assert!(!LinkThumbnail(&thumbnail).is_encrypted());
        thumbnail.thumbnail_enc_sha256 = thumbnail.thumbnail_sha256.clone();
        assert!(!LinkThumbnail(&thumbnail).is_encrypted());
        thumbnail.thumbnail_enc_sha256 = Some(vec![2; 32]);
        assert!(LinkThumbnail(&thumbnail).is_encrypted());
    }

    #[test]
    fn hashes_from_the_read_position_and_encodes_the_upload_route() {
        let mut reader = Cursor::new(b"skip data");
        reader.set_position(5);
        let (reader, hash, length) = hash_upload(reader).unwrap();
        assert_eq!(reader.position(), 5);
        assert_eq!(length, 4);
        let expected: [u8; 32] = Sha256::digest(b"data").into();
        assert_eq!(hash, expected);
        let request =
            newsletter_upload_request("mmg.whatsapp.net", "a&b", MediaType::Image, &hash).unwrap();
        assert!(
            request
                .url
                .starts_with("https://mmg.whatsapp.net/newsletter/newsletter-image/")
        );
        assert!(request.url.contains("auth=a%26b"));
    }

    #[test]
    fn drops_original_query_when_building_media_delete_request() {
        let url = media_delete_url(
            "mmg.whatsapp.net",
            "auth",
            MediaType::History,
            "/v1/blob?old=1",
            &[0; 32],
            Some("a&b"),
        )
        .unwrap();
        assert!(url.starts_with("https://mmg.whatsapp.net/mms/md-msg-hist/"));
        assert!(url.contains("d_md=L3YxL2Jsb2I"));
        assert!(url.contains("e_handle=a%26b"));
        assert!(!url.contains("old=1"));
        assert!(
            media_delete_url(
                "mmg.whatsapp.net.invalid",
                "auth",
                MediaType::History,
                "/v1/blob",
                &[0; 32],
                None
            )
            .is_err()
        );
    }
}
