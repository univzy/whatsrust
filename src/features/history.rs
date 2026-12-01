// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Context, Result, ensure};
use whatsrust_engine::{
    download::{DownloadParams, MediaType},
    wacore_binary::zlib_pool::decompress_zlib_pooled,
};

use crate::{
    Client,
    proto::{
        Message as _, WAWebProtobufsE2E::HistorySyncNotification,
        WAWebProtobufsHistorySync::HistorySync,
    },
};

impl Client {
    /// Decodes an inline or CDN history payload using the full reference schema.
    /// Use the protocol client's history events when its background storage updates are needed.
    pub async fn download_history_sync(
        &self,
        notification: HistorySyncNotification,
    ) -> Result<HistorySync> {
        let compressed = match notification.initial_hist_bootstrap_inline_payload {
            Some(payload) => payload,
            None => {
                let direct_path = notification
                    .direct_path
                    .context("history sync has no CDN path")?;
                let length = notification
                    .file_length
                    .context("history sync has no file length")?;
                ensure!(
                    length <= MAX_HISTORY_BYTES,
                    "history sync exceeds the download limit"
                );
                let key = notification
                    .media_key
                    .context("history sync has no media key")?;
                let hash = notification
                    .file_sha256
                    .context("history sync has no plaintext checksum")?;
                let encrypted_hash = notification
                    .file_enc_sha256
                    .context("history sync has no encrypted checksum")?;
                let params = DownloadParams::encrypted(
                    direct_path,
                    &key,
                    &hash,
                    &encrypted_hash,
                    length,
                    MediaType::History,
                );
                self.download_from_params(&params)
                    .await
                    .context("download history sync")?
            }
        };
        tokio::task::spawn_blocking(move || {
            let bytes = decompress_zlib_pooled(&compressed, MAX_HISTORY_BYTES)
                .context("inflate history sync")?;
            HistorySync::decode_from_slice(&bytes).context("decode history sync")
        })
        .await
        .context("history sync worker stopped")?
    }
}

const MAX_HISTORY_BYTES: u64 = 256 * 1024 * 1024;
