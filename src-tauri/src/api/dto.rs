// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Data transfer objects — the exact shapes the React app consumes.
//!
//! Kept separate from the DB rows so the UI contract can stay stable while the
//! schema evolves.

use serde::{Deserialize, Serialize};

use crate::db::repo;
use crate::models::{ChannelType, ReplyContext};

// ---------------------------------------------------------------------------
// Outbound DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ClientDto {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    pub phone_masked: Option<String>,
    pub email: Option<String>,
    pub email_masked: Option<String>,
    pub company: Option<String>,
    pub city: Option<String>,
    pub tags: Vec<String>,
    pub is_merged: bool,
    pub merged_from: Vec<String>,
    pub merged_channels: Vec<String>,
    pub merge_group_id: Option<String>,
    pub priority: String,
    pub status: String,
    pub source: Option<String>,
    pub responsible: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_activity: String,
    pub app_count: i64,
    pub new_count: i64,
    pub unseen_count: i64,
    pub channel_types: Vec<String>,
    /// True when the client only exists in the archive (§5.3).
    pub is_archive_only: bool,
}

impl ClientDto {
    pub fn from_row(row: repo::ClientListRow, masking: bool) -> Self {
        let tags: Vec<String> = serde_json::from_str(&row.tags).unwrap_or_default();
        let merged_from: Vec<String> = serde_json::from_str(&row.merged_from).unwrap_or_default();
        let merged_channels: Vec<String> =
            serde_json::from_str(&row.merged_channels).unwrap_or_default();
        let channel_types: Vec<String> = row
            .channel_types
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();

        let (phone, phone_masked) = match row.phone.clone() {
            Some(p) => {
                let masked = crate::secrets::mask_phone(&p);
                (Some(p), Some(masked))
            }
            None => (None, None),
        };
        let (email, email_masked) = match row.email.clone() {
            Some(e) => {
                let masked = crate::secrets::mask_email(&e);
                (Some(e), Some(masked))
            }
            None => (None, None),
        };

        Self {
            id: row.id,
            name: if row.name.trim().is_empty() {
                "Без имени".to_string()
            } else {
                row.name
            },
            phone: if masking { None } else { phone },
            phone_masked,
            email: if masking { None } else { email },
            email_masked,
            company: row.company,
            city: row.city,
            tags,
            is_merged: row.is_merged == 1,
            merged_from,
            merged_channels,
            merge_group_id: row.merge_group_id,
            priority: row.priority,
            status: row.status,
            source: row.source,
            responsible: row.responsible,
            created_at: row.created_at.to_rfc3339(),
            updated_at: row.updated_at.to_rfc3339(),
            last_activity: row.last_activity.to_rfc3339(),
            app_count: row.app_count,
            new_count: row.new_count,
            unseen_count: row.unseen_count,
            is_archive_only: row.new_count == 0,
            channel_types,
        }
    }

    /// Build from a plain `ClientRow` (single-client endpoint).
    pub fn from_client_row(row: repo::ClientRow, masking: bool) -> Self {
        let list = repo::ClientListRow {
            id: row.id,
            name: row.name,
            phone: row.phone,
            email: row.email,
            company: row.company,
            city: row.city,
            tags: row.tags,
            is_merged: row.is_merged,
            merged_from: row.merged_from,
            merged_channels: row.merged_channels,
            merge_group_id: row.merge_group_id,
            priority: row.priority,
            status: row.status,
            source: row.source,
            responsible: row.responsible,
            created_at: row.created_at,
            updated_at: row.updated_at,
            last_activity: row.updated_at,
            app_count: 0,
            new_count: 0,
            unseen_count: 0,
            channel_types: String::new(),
        };
        Self::from_row(list, masking)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplicationDto {
    pub id: String,
    pub client_id: String,
    pub channel_id: String,
    pub channel_type: String,
    pub channel_label: String,
    pub account_ref: String,
    pub account_label: String,
    pub external_message_id: Option<String>,
    pub external_thread_id: Option<String>,
    pub raw_text: String,
    pub summary: Option<String>,
    pub category: Option<String>,
    pub urgency: Option<String>,
    pub status: String,
    pub ai_confidence: Option<f64>,
    pub is_part_of_merge: bool,
    pub merge_group_id: Option<String>,
    pub is_historical: bool,
    pub is_new: bool,
    pub is_unseen: bool,
    pub source_kind: String,
    pub sender_name: Option<String>,
    pub sender_handle: Option<String>,
    pub recipient: String,
    pub is_manual: bool,
    pub created_at: String,
    pub updated_at: String,
    /// Attached outgoing messages (§6.3 optimistic timeline).
    pub outgoing: Vec<MessageOutDto>,
    pub has_draft: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageOutDto {
    pub id: String,
    pub body: String,
    pub status: String,
    pub error: Option<String>,
    pub channel_type: String,
    pub account_ref: String,
    pub sent_at: Option<String>,
    pub created_at: String,
    pub external_id: Option<String>,
}

impl From<repo::MessageOutRow> for MessageOutDto {
    fn from(row: repo::MessageOutRow) -> Self {
        Self {
            id: row.id,
            body: row.body,
            status: row.status,
            error: row.error,
            channel_type: row.channel_type,
            account_ref: row.account_ref,
            sent_at: row.sent_at.map(|d| d.to_rfc3339()),
            created_at: row.created_at.to_rfc3339(),
            external_id: row.external_id,
        }
    }
}

impl ApplicationDto {
    pub fn build(
        row: repo::ApplicationRow,
        channel: Option<&repo::ChannelRow>,
        outgoing: Vec<repo::MessageOutRow>,
        has_draft: bool,
    ) -> Self {
        let ctx: Option<ReplyContext> = serde_json::from_str(&row.reply_context_json).ok();
        let channel_type = channel
            .and_then(repo::ChannelRow::channel_type)
            .map(ChannelType::dir)
            .unwrap_or("telegram")
            .to_string();
        let channel_label = channel
            .and_then(repo::ChannelRow::channel_type)
            .map(ChannelType::label)
            .unwrap_or("Канал")
            .to_string();
        let recipient = ctx
            .as_ref()
            .map(|c| c.recipient.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| row.sender_handle.clone())
            .unwrap_or_else(|| "получатель".to_string());

        Self {
            id: row.id,
            client_id: row.client_id,
            channel_id: row.channel_id,
            channel_type,
            channel_label,
            account_ref: ctx
                .as_ref()
                .map(|c| c.account_ref.clone())
                .unwrap_or_default(),
            account_label: ctx
                .as_ref()
                .map(|c| c.account_label.clone())
                .unwrap_or_default(),
            external_message_id: row.external_message_id,
            external_thread_id: row.external_thread_id,
            raw_text: row.raw_text,
            summary: row.summary,
            category: row.category,
            urgency: row.urgency,
            status: row.status,
            ai_confidence: row.ai_confidence,
            is_part_of_merge: row.is_part_of_merge == 1,
            merge_group_id: row.merge_group_id,
            is_historical: row.is_historical == 1,
            is_new: row.is_new == 1,
            is_unseen: row.is_unseen == 1,
            source_kind: row.source_kind,
            sender_name: row.sender_name,
            sender_handle: row.sender_handle,
            recipient,
            is_manual: row.is_manual == 1,
            created_at: row.created_at.to_rfc3339(),
            updated_at: row.updated_at.to_rfc3339(),
            outgoing: outgoing.into_iter().map(MessageOutDto::from).collect(),
            has_draft,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ChannelDto {
    pub id: String,
    pub channel_type: String,
    pub label: String,
    pub account_ref: String,
    pub display_name: String,
    pub handle: Option<String>,
    pub icon: String,
    pub is_active: bool,
    pub online: bool,
    pub last_error: Option<String>,
    pub new_count: i64,
    pub archive_count: i64,
    pub unseen_count: i64,
    pub has_credentials: bool,
    pub baseline_ts: Option<String>,
    pub first_sync_done: bool,
    pub archive_depth_days: i64,
    pub last_scan_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncStateDto {
    pub channel_id: String,
    pub channel_type: String,
    pub display_name: String,
    pub baseline_ts: Option<String>,
    pub first_sync_done: bool,
    pub archive_depth_days: i64,
    pub last_scan_at: Option<String>,
    pub last_seen_ts: Option<String>,
    pub new_count: i64,
    pub archive_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct InboxItemDto {
    pub id: String,
    pub channel_id: String,
    pub channel_type: String,
    pub sender_name: Option<String>,
    pub sender_handle: Option<String>,
    pub body: String,
    pub received_at: Option<String>,
    pub is_historical: bool,
    pub is_new: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapDto {
    pub version: String,
    pub api_base: String,
    pub token: String,
    pub accounts_dir: String,
    pub db_path: String,
    pub ai_enabled: bool,
    pub ai_key_masked: Option<String>,
    pub settings: crate::state::AppSettings,
    pub stats: repo::GlobalStats,
    pub channels: Vec<ChannelDto>,
    pub sync_states: Vec<SyncStateDto>,
    pub authors: AuthorsDto,
    /// Offices → Director → Desks (§ v1.3 architecture).
    pub offices: Vec<super::office_routes::OfficeSummaryDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthorsDto {
    pub names: Vec<String>,
    pub tagline: String,
    pub license: String,
    pub commercial_contact: String,
}

impl Default for AuthorsDto {
    fn default() -> Self {
        Self {
            names: vec!["Роман Агафонов".into(), "Колесико".into()],
            tagline: "Сделано с ❤️ для офисной автоматизации".into(),
            license: "AGPLv3/GPLv3 (публичная версия) · коммерческая лицензия по договору".into(),
            commercial_contact: "diecorporationsdie@gmail.com".into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Inbound request bodies
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct ListClientsQuery {
    #[serde(default)]
    pub filter: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClientPatchBody {
    pub name: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub company: Option<String>,
    pub city: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub responsible: Option<String>,
    pub source: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApplicationPatchBody {
    pub status: Option<String>,
    pub urgency: Option<String>,
    pub category: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NoveltyBody {
    /// "new" | "historical"
    pub kind: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateChannelBody {
    pub channel_type: String,
    pub display_name: String,
    #[serde(default)]
    pub handle: Option<String>,
    /// Optional explicit session file name; defaults to a generated one.
    #[serde(default)]
    pub account_file: Option<String>,
    #[serde(default)]
    pub login: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub api_id: Option<String>,
    #[serde(default)]
    pub api_hash: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChannelPatchBody {
    pub display_name: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SendReplyBody {
    pub application_id: String,
    pub body: String,
    #[serde(default)]
    pub attachments: serde_json::Value,
    /// Explicit channel choice for merged clients (§5.6).
    #[serde(default)]
    pub override_channel: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DraftBody {
    pub application_id: String,
    pub channel_type: String,
    pub account_ref: String,
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShiftBaselineBody {
    #[serde(default)]
    pub channel_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MergeBody {
    pub source_client_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImportBody {
    /// File names inside `accounts/<channel>/` to import.
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AiKeyBody {
    pub key: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PromoteBody {
    pub raw_message_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masking_hides_contacts_but_keeps_them_findable() {
        let row = repo::ClientListRow {
            id: "c1".into(),
            name: "Анна К.".into(),
            phone: Some("+79991234567".into()),
            email: Some("anna@example.com".into()),
            company: None,
            city: None,
            tags: "[]".into(),
            is_merged: 0,
            merged_from: "[]".into(),
            merged_channels: "[]".into(),
            merge_group_id: None,
            priority: "normal".into(),
            status: "new".into(),
            source: None,
            responsible: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            last_activity: chrono::Utc::now(),
            app_count: 1,
            new_count: 1,
            unseen_count: 1,
            channel_types: "telegram,mailru".into(),
        };
        let dto = ClientDto::from_row(row, true);
        assert_eq!(
            dto.phone, None,
            "raw phone must not leak when masking is on"
        );
        assert_eq!(dto.phone_masked.as_deref(), Some("+7 *** ** 67"));
        assert_eq!(dto.email_masked.as_deref(), Some("a***@example.com"));
        assert_eq!(dto.channel_types, vec!["telegram", "mailru"]);
        assert!(!dto.is_archive_only);
    }

    #[test]
    fn archive_only_client_is_flagged() {
        let row = repo::ClientListRow {
            id: "c1".into(),
            name: "Архивный".into(),
            phone: None,
            email: None,
            company: None,
            city: None,
            tags: "[]".into(),
            is_merged: 0,
            merged_from: "[]".into(),
            merged_channels: "[]".into(),
            merge_group_id: None,
            priority: "normal".into(),
            status: "archive".into(),
            source: None,
            responsible: None,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            last_activity: chrono::Utc::now(),
            app_count: 3,
            new_count: 0,
            unseen_count: 0,
            channel_types: "telegram".into(),
        };
        let dto = ClientDto::from_row(row, false);
        assert!(dto.is_archive_only);
    }
}
