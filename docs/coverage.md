# Client API coverage

This inventory covers all 136 distinct exported Go Client method names in the reference checkout at `189ca997a8a88e0ae1b8849164a953993a8053ea`. Generated internal helper methods are outside this table. The workspace contains the full set of 60 protobuf schemas from that checkout.

- **Ported (42)** means WhatsRust implements the operation or builder from the Go source.
- **Native (67)** means the local `whatsrust-engine` protocol stack provides the operation.
- **Adapted (23)** means the Rust entry point covers a related workflow with the differences listed below.
- **Open (4)** means the Go behavior still needs a Rust implementation.

The table describes source and interface coverage. Live linked-account behavior needs separate verification. [Local engine](../crates/whatsrust-engine/README.md)

| WhatsMeow method | Status | WhatsRust entry point or remaining behavior |
| --- | --- | --- |
| `AcceptTOSNotice` | Ported | Client::accept_tos_notice |
| `AddEventHandler` | Native | NativeClient::subscribe with a typed EventHandler |
| `AddEventHandlerWithSuccessStatus` | Adapted | NativeClient::subscribe plus InboundDurabilityHook for acknowledgement decisions |
| `BuildEdit` | Ported | Client::build_edit |
| `BuildHistorySyncRequest` | Ported | Client::build_history_sync_request |
| `BuildMessageKey` | Ported | Client::build_message_key |
| `BuildPollCreation` | Ported | features::build_poll_creation |
| `BuildPollVote` | Ported | Client::build_poll_vote |
| `BuildReaction` | Ported | Client::build_reaction |
| `BuildRevoke` | Ported | Client::build_revoke |
| `BuildUnavailableMessageRequest` | Ported | Client::build_unavailable_message_request |
| `Connect` | Native | NativeClient::connect or Session::run_until for supervision |
| `ConnectContext` | Adapted | NativeClient::connect with a Rust cancellation or timeout future, or Session::run_until |
| `CreateGroup` | Native | Client::groups().create_group |
| `CreateNewsletter` | Native | Client::newsletter().create |
| `DangerousInternals` | Adapted | NativeClient exposes selected node, Signal, IQ, and persistence interfaces |
| `DecryptComment` | Ported | Client::decrypt_comment |
| `DecryptPollVote` | Ported | Client::decrypt_poll_vote |
| `DecryptReaction` | Ported | Client::decrypt_reaction |
| `DecryptSecretEncryptedMessage` | Ported | Client::decrypt_secret_encrypted_message |
| `DeleteMedia` | Ported | Client::delete_media accepts a companion nonce for handles that require it |
| `Disconnect` | Native | NativeClient::disconnect or complete the stop future passed to Session::run_until |
| `Download` | Native | Client::download |
| `DownloadAny` | Ported | Client::download_any |
| `DownloadFB` | Open | Messenger media transport |
| `DownloadFBToFile` | Open | Messenger media transport |
| `DownloadHistorySync` | Adapted | Client::download_history_sync decodes the full schema, or use native history events for storage side effects |
| `DownloadMediaWithOnlyPath` | Adapted | Client::download_from_params with the media type and available integrity fields |
| `DownloadMediaWithOnlyPathToFile` | Adapted | Client::download_from_params_to_writer with the media type and available integrity fields |
| `DownloadMediaWithPath` | Native | Client::download_from_params |
| `DownloadMediaWithPathToFile` | Native | Client::download_from_params_to_writer |
| `DownloadThumbnail` | Ported | Client::download_thumbnail |
| `DownloadToFile` | Native | Client::download_to_writer |
| `EncryptComment` | Ported | Client::encrypt_comment |
| `EncryptPollVote` | Ported | Client::encrypt_poll_vote |
| `EncryptReaction` | Ported | Client::encrypt_reaction |
| `FetchAppState` | Adapted | Client::fetch_app_state submits the collection to native sync and reports outcomes through native events |
| `FetchStickerPack` | Native | Client::fetch_sticker_pack with an explicit locale |
| `FollowNewsletter` | Native | Client::newsletter().join |
| `GenerateMessageID` | Native | Client::generate_message_id |
| `GetBlocklist` | Ported | Client::get_blocklist with an optional hash |
| `GetBotListV2` | Ported | Client::get_bot_list_v2 |
| `GetBotProfiles` | Ported | Client::get_bot_profiles |
| `GetBusinessProfile` | Native | Client::get_business_profile |
| `GetContactQRLink` | Ported | Client::get_contact_qr_link |
| `GetGroupInfo` | Native | Client::groups().get_metadata |
| `GetGroupInfoFromInvite` | Ported | Client::get_group_info_from_invite |
| `GetGroupInfoFromLink` | Native | Client::groups().get_invite_info with the invite code |
| `GetGroupInviteLink` | Native | Client::groups().get_invite_link |
| `GetGroupRequestParticipants` | Native | Client::groups().get_membership_requests |
| `GetJoinedGroups` | Native | Client::groups().get_participating |
| `GetLinkedGroupsParticipants` | Native | Client::community().get_linked_groups_participants |
| `GetNewsletterInfo` | Native | Client::newsletter().get_metadata |
| `GetNewsletterInfoWithInvite` | Native | Client::newsletter().get_metadata_by_invite |
| `GetNewsletterMessages` | Ported | Client::get_newsletter_messages preserves views, forwards, and exact protobuf fields |
| `GetNewsletterMessageUpdates` | Ported | Client::get_newsletter_message_updates |
| `GetOrderDetails` | Ported | Client::get_order_details |
| `GetPrivacySettings` | Adapted | Client::fetch_privacy_settings requests current settings from the server |
| `GetProfilePictureInfo` | Native | Client::contacts().get_profile_picture |
| `GetQRChannel` | Adapted | PairingEvent::Qr via Session or BotBuilder::on_qr_code |
| `GetServerPushNotificationConfig` | Ported | Client::get_server_push_notification_config |
| `GetStatusPrivacy` | Ported | Client::get_status_privacy |
| `GetSubGroups` | Native | Client::community().get_subgroups |
| `GetSubscribedNewsletters` | Native | Client::newsletter().list_subscribed |
| `GetUserDevices` | Native | Client::signal().get_user_devices |
| `GetUserDevicesContext` | Native | Client::signal().get_user_devices |
| `GetUserInfo` | Native | Client::contacts().get_user_info |
| `IsConnected` | Native | Client::is_connected |
| `IsLoggedIn` | Native | Client::is_logged_in |
| `IsOnWhatsApp` | Native | Client::contacts().is_on_whatsapp |
| `JoinGroupWithInvite` | Native | Client::groups().join_with_invite_v4 |
| `JoinGroupWithLink` | Native | Client::groups().join_with_invite_code |
| `LeaveGroup` | Native | Client::groups().leave |
| `LinkGroup` | Native | Client::community().link_subgroups |
| `Logout` | Native | NativeClient::logout |
| `MarkNotDirty` | Ported | Client::mark_not_dirty |
| `MarkRead` | Native | Client::mark_as_read |
| `NewsletterMarkViewed` | Ported | Client::newsletter_mark_viewed |
| `NewsletterSendReaction` | Native | Client::newsletter().send_reaction |
| `NewsletterSubscribeLiveUpdates` | Native | Client::newsletter().subscribe_live_updates |
| `NewsletterToggleMute` | Native | Client::newsletter().set_follower_mute |
| `PairPhone` | Native | Client::pair_with_code or Session with a pairing number |
| `ParseWebMessage` | Ported | Client::parse_web_message returns a borrowed history payload |
| `RegisterForPushNotifications` | Ported | Client::register_for_push_notifications |
| `RejectCall` | Ported | Client::reject_call with caller JID and call ID |
| `RemoveEventHandler` | Adapted | Drop the native Subscription returned by NativeClient::subscribe |
| `RemoveEventHandlers` | Adapted | Drop the native Subscription handles kept by the caller |
| `ResetConnection` | Native | NativeClient::reconnect_immediately |
| `ResolveBusinessMessageLink` | Ported | Client::resolve_business_message_link |
| `ResolveContactQRLink` | Ported | Client::resolve_contact_qr_link |
| `RevokeMessage` | Native | Client::revoke_message |
| `SendAppState` | Adapted | Client::send_app_state_action with a registered schema and one mutation |
| `SendChatPresence` | Native | Client::chatstate().send |
| `SendFBMessage` | Open | Messenger and Instagram Armadillo transports |
| `SendHistorySyncServerErrorReceipt` | Native | Client::send_history_sync_server_error_receipt |
| `SendMediaRetryReceipt` | Adapted | Client::media_reupload().request handles retry correlation and media retrieval |
| `SendMessage` | Native | Client::send_message or Client::send_schema_message for compatible reference-schema payloads |
| `SendPasskeyConfirmation` | Native | Client::send_passkey_confirmation |
| `SendPasskeyResponse` | Native | Client::send_passkey_response |
| `SendPeerMessage` | Adapted | NativeClient::fetch_message_history and send_pdo_placeholder_resend_request cover their named requests. Generic peer sending is open. |
| `SendPresence` | Native | Client::presence().set |
| `SendProtocolMessageReceipt` | Ported | Client::send_protocol_message_receipt |
| `SetDefaultDisappearingTimer` | Native | Client::set_default_disappearing_mode |
| `SetDisappearingTimer` | Native | Client::set_chat_disappearing_timer or Client::groups().set_ephemeral |
| `SetForceActiveDeliveryReceipts` | Native | Client::set_force_active_delivery_receipts |
| `SetGroupAnnounce` | Native | Client::groups().set_announce |
| `SetGroupDescription` | Native | Client::groups().set_description |
| `SetGroupJoinApprovalMode` | Native | Client::groups().set_membership_approval |
| `SetGroupLocked` | Native | Client::groups().set_locked |
| `SetGroupMemberAddMode` | Native | Client::groups().set_member_add_mode |
| `SetGroupName` | Native | Client::groups().set_subject |
| `SetGroupPhoto` | Native | Client::groups().set_profile_picture or remove_profile_picture |
| `SetGroupTopic` | Adapted | The native SetGroupDescriptionIq accepts a description and prior revision |
| `SetMaxParallelRetryReceiptHandling` | Open | Equivalent runtime concurrency setting |
| `SetMediaHTTPClient` | Adapted | ClientBuilder::with_http_client before connection |
| `SetPassive` | Native | Client::set_passive |
| `SetPreLoginHTTPClient` | Adapted | ClientBuilder::with_http_client before connection |
| `SetPrivacySetting` | Native | Client::set_privacy_setting |
| `SetProxy` | Adapted | Configure custom HTTP and transport factories on the native builder |
| `SetProxyAddress` | Adapted | Configure custom HTTP and transport factories on the native builder |
| `SetSOCKSProxy` | Adapted | Configure a SOCKS-capable factory before connecting |
| `SetStatusMessage` | Ported | Client::set_status_message |
| `SetWebsocketHTTPClient` | Adapted | ClientBuilder::with_transport_factory before connection |
| `StoreLIDPNMapping` | Ported | Client::store_lid_pn_mapping |
| `SubscribePresence` | Native | Client::presence().subscribe |
| `TryFetchPrivacySettings` | Adapted | Client::fetch_privacy_settings with the native freshness behavior |
| `UnfollowNewsletter` | Native | Client::newsletter().leave |
| `UnlinkGroup` | Native | Client::community().unlink_subgroups |
| `UpdateBlocklist` | Ported | Client::update_blocklist with an optional hash |
| `UpdateGroupParticipants` | Native | Client::groups() exposes add, remove, promote, and demote |
| `UpdateGroupRequestParticipants` | Native | Client::groups() exposes approve and reject membership requests |
| `Upload` | Native | Client::upload |
| `UploadNewsletter` | Ported | Client::upload_newsletter and Client::send_newsletter_media |
| `UploadNewsletterReader` | Ported | Client::upload_newsletter_reader with a seekable reader |
| `UploadReader` | Adapted | Encrypt with protocol::wacore::upload and use Client::upload_stream |
| `WaitForConnection` | Native | Client::wait_for_connected |

## Other packages

| Go area | Rust location and coverage |
| --- | --- |
| Binary nodes, token tables, framing, and Noise | `protocol::wacore_binary`, `protocol::socket`, and the native client handshake |
| Signal sessions and retry handling | Native Signal bindings, session store, send pipeline, and typed receipt events |
| SQLite store, app-state patch storage, and LID mapping | Native SQLite and backend traits. Go database migrations and PostgreSQL storage remain open. |
| Protobuf packages and versioned Armadillo wrappers | `whatsrust::proto` and its version-checked subprotocol codec |
| Messenger and Instagram sessions and events | Protobuf types are available. Live transport, media, and event routing remain open. |
| Argo wire type store and decoder | Open. The engine's JSON MEX path covers the mapped operations. |
| Call event classification and rejection | `features::parse_call_signal` and `Client::reject_call` |
| App-state recovery builders | `features::build_app_state_recovery_request` and `features::build_fatal_app_state_exception_notification` |
| Runtime utilities and event APIs | Native Rust library features and backend types. Generated Go internals and exact Go event payload parity remain open. |
