// Copyright (c) 2021 Tulir Asokan
// SPDX-License-Identifier: MPL-2.0

use anyhow::{Result, ensure};
use whatsrust_engine::{Jid, NodeBuilder, chrono::Utc, sync_task::MajorSyncTask};

use super::iq;
use super::messages::{peer_request, protocol};
use crate::{
    Client,
    proto::{
        MessageField,
        WAWebProtobufsE2E::{
            AppStateFatalExceptionNotification, Message, PeerDataOperationRequestMessage,
            PeerDataOperationRequestType, ProtocolMessage, peer_data_operation_request_message,
            protocol_message,
        },
    },
};

pub use whatsrust_engine::wacore::appstate::patch_decode::WAPatchName;

impl Client {
    /// Acknowledges a dirty notification using its original type and timestamp.
    pub async fn mark_not_dirty(&self, kind: &str, timestamp: i64) -> Result<()> {
        ensure!(!kind.is_empty(), "dirty notification type is required");
        let clean = NodeBuilder::new("clean")
            .attr("type", kind)
            .attr("timestamp", timestamp.to_string())
            .build();
        let request = iq("urn:xmpp:whatsapp:dirty", "set", Some(Jid::pn("")), clean);
        self.send_iq_node(request.build(), None).await?;
        Ok(())
    }

    /// Requests app-state sync through the session's collection scheduler.
    /// The protocol client reports collection outcomes through its typed events.
    pub async fn fetch_app_state(
        &self,
        name: WAPatchName,
        full_sync: bool,
        only_if_not_synced: bool,
    ) -> Result<()> {
        ensure!(
            name != WAPatchName::Unknown,
            "app-state collection must be known"
        );
        if only_if_not_synced
            && self
                .persistence_manager()
                .backend()
                .get_version(name.as_str())
                .await?
                .version
                != 0
        {
            return Ok(());
        }
        self.process_sync_task(MajorSyncTask::AppStateSync { name, full_sync })
            .await;
        Ok(())
    }
}

/// Builds a request for a fresh copy of one app-state collection from the primary device.
pub fn build_app_state_recovery_request(collection: WAPatchName) -> Message {
    peer_request(PeerDataOperationRequestMessage {
        peer_data_operation_request_type: Some(
            PeerDataOperationRequestType::COMPANION_SYNCD_SNAPSHOT_FATAL_RECOVERY,
        ),
        syncd_collection_fatal_recovery_request: MessageField::some(
            peer_data_operation_request_message::SyncDCollectionFatalRecoveryRequest {
                collection_name: Some(collection.as_str().into()),
                timestamp: Some(Utc::now().timestamp()),
                ..Default::default()
            },
        ),
        ..Default::default()
    })
}

/// Builds a fatal app-state notification. Delivery to the primary device can sign out all linked devices.
pub fn build_fatal_app_state_exception_notification(collections: &[WAPatchName]) -> Message {
    protocol(ProtocolMessage {
        r#type: Some(protocol_message::Type::APP_STATE_FATAL_EXCEPTION_NOTIFICATION),
        app_state_fatal_exception_notification: MessageField::some(
            AppStateFatalExceptionNotification {
                collection_names: collections
                    .iter()
                    .map(|name| name.as_str().to_owned())
                    .collect(),
                timestamp: Some(Utc::now().timestamp_millis()),
                ..Default::default()
            },
        ),
        ..Default::default()
    })
}
