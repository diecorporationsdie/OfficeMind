// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! The Office domain: Offices → Director (orchestrator) → Desks (workers).
//!
//! * An **Office** is an isolated workspace with its own CRM scope.
//! * The **Director** is the office's single orchestrator. Desks hand it
//!   normalized payloads; it dedupes, merges and upserts the CRM.
//! * A **Desk** is a worker bound to one channel account. It has a task and a set
//!   of accepted input kinds, and it normalizes everything it receives into the
//!   shared [`NormalizedPayload`] contract before handing it to the Director.

pub mod desk;
pub mod director;
pub mod repo;

pub use repo::{DeskRow, DirectorEventRow, DirectorRow, OfficeRow, OfficeStats};

use serde::{Deserialize, Serialize};

use crate::models::ReplyContext;

/// Office lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OfficeStatus {
    Idle,
    Working,
    Paused,
}

impl OfficeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            OfficeStatus::Idle => "idle",
            OfficeStatus::Working => "working",
            OfficeStatus::Paused => "paused",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "working" => OfficeStatus::Working,
            "paused" => OfficeStatus::Paused,
            _ => OfficeStatus::Idle,
        }
    }
}

/// Desk lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeskStatus {
    Idle,
    Working,
    Paused,
    Error,
}

impl DeskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            DeskStatus::Idle => "idle",
            DeskStatus::Working => "working",
            DeskStatus::Paused => "paused",
            DeskStatus::Error => "error",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "working" => DeskStatus::Working,
            "paused" => DeskStatus::Paused,
            "error" => DeskStatus::Error,
            _ => DeskStatus::Idle,
        }
    }
}

/// A kind of input a desk accepts. This is the "входные данные" of the task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputKind {
    Message,
    Email,
    Chat,
    Call,
    Form,
    Document,
}

impl InputKind {
    pub const ALL: [InputKind; 6] = [
        InputKind::Message,
        InputKind::Email,
        InputKind::Chat,
        InputKind::Call,
        InputKind::Form,
        InputKind::Document,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            InputKind::Message => "message",
            InputKind::Email => "email",
            InputKind::Chat => "chat",
            InputKind::Call => "call",
            InputKind::Form => "form",
            InputKind::Document => "document",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "message" => InputKind::Message,
            "email" => InputKind::Email,
            "chat" => InputKind::Chat,
            "call" => InputKind::Call,
            "form" => InputKind::Form,
            "document" => InputKind::Document,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            InputKind::Message => "Сообщения",
            InputKind::Email => "Почта",
            InputKind::Chat => "Чаты",
            InputKind::Call => "Звонки",
            InputKind::Form => "Формы",
            InputKind::Document => "Документы",
        }
    }

    /// Which kinds a channel account naturally produces.
    pub fn for_channel(channel: crate::models::ChannelType) -> &'static [InputKind] {
        use crate::models::ChannelType;
        match channel {
            ChannelType::Telegram => &[InputKind::Message, InputKind::Chat],
            ChannelType::Gmailcom | ChannelType::Mailru => &[InputKind::Email],
            ChannelType::Whatsapp => &[InputKind::Message, InputKind::Chat],
            ChannelType::Max => &[InputKind::Message, InputKind::Chat],
        }
    }
}

/// The Director's merge strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeStrategy {
    /// Deterministic keys only — the manual-mode default (§7.3 stage A).
    HardKeysOnly,
    /// Hard keys, then semantic matching when DeepSeek is available.
    HardKeysThenSemantic,
    /// Never merge; every payload becomes its own client.
    Never,
}

impl MergeStrategy {
    pub fn as_str(self) -> &'static str {
        match self {
            MergeStrategy::HardKeysOnly => "hard_keys_only",
            MergeStrategy::HardKeysThenSemantic => "hard_keys_then_semantic",
            MergeStrategy::Never => "never",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "hard_keys_only" => MergeStrategy::HardKeysOnly,
            "never" => MergeStrategy::Never,
            _ => MergeStrategy::HardKeysThenSemantic,
        }
    }
}

/// What a desk hands to the Director — the single normalized contract.
///
/// Every channel is normalized into this shape, so the Director never needs to
/// know which messenger the data came from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedPayload {
    pub desk_id: String,
    pub office_id: String,
    pub channel_type: String,
    pub account_ref: String,
    pub external_message_id: String,
    pub external_thread_id: String,
    pub sender_name: String,
    pub sender_handle: String,
    pub body: String,
    pub timestamp: Option<String>,
    pub reply_context: ReplyContext,
    /// Desk-level classification hint, when the desk's task implies one.
    #[serde(default)]
    pub category_hint: Option<String>,
    /// Desk-level extraction hints (field name → value found by the desk).
    #[serde(default)]
    pub extracted: serde_json::Value,
    /// Set by the novelty detector before the payload reaches the Director.
    #[serde(default)]
    pub is_historical: bool,
    #[serde(default)]
    pub novelty_reason: String,
}

impl NormalizedPayload {
    /// Convert back to the pipeline's `RawMessage` so the existing ingest path —
    /// and therefore all of the §5 novelty guarantees — stay in force.
    pub fn to_raw_message(&self) -> crate::models::RawMessage {
        crate::models::RawMessage {
            external_message_id: self.external_message_id.clone(),
            external_thread_id: self.external_thread_id.clone(),
            sender_name: self.sender_name.clone(),
            sender_handle: self.sender_handle.clone(),
            body: self.body.clone(),
            timestamp: self.timestamp.clone(),
            reply_context: self.reply_context.clone(),
            fingerprint: None,
        }
    }
}

/// The Director's verdict for one payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectorAction {
    /// A brand-new client was created.
    CreatedClient,
    /// The payload was attached to an existing client via a hard key.
    MergedHardKey,
    /// The payload was attached via semantic matching.
    MergedSemantic,
    /// A duplicate of an already-known message — dropped.
    SkippedDuplicate,
    /// The office or desk is paused — nothing happened.
    SkippedPaused,
    /// Something went wrong; see the event detail.
    Error,
}

impl DirectorAction {
    pub fn as_str(self) -> &'static str {
        match self {
            DirectorAction::CreatedClient => "created_client",
            DirectorAction::MergedHardKey => "merged_hard_key",
            DirectorAction::MergedSemantic => "merged_semantic",
            DirectorAction::SkippedDuplicate => "skipped_duplicate",
            DirectorAction::SkippedPaused => "skipped_paused",
            DirectorAction::Error => "error",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_round_trips() {
        for s in [
            OfficeStatus::Idle,
            OfficeStatus::Working,
            OfficeStatus::Paused,
        ] {
            assert_eq!(OfficeStatus::parse(s.as_str()), s);
        }
        for s in [
            DeskStatus::Idle,
            DeskStatus::Working,
            DeskStatus::Paused,
            DeskStatus::Error,
        ] {
            assert_eq!(DeskStatus::parse(s.as_str()), s);
        }
    }

    #[test]
    fn merge_strategy_round_trips() {
        for s in [
            MergeStrategy::HardKeysOnly,
            MergeStrategy::HardKeysThenSemantic,
            MergeStrategy::Never,
        ] {
            assert_eq!(MergeStrategy::parse(s.as_str()), s);
        }
    }

    #[test]
    fn input_kinds_round_trip() {
        for k in InputKind::ALL {
            assert_eq!(InputKind::parse(k.as_str()), Some(k));
        }
        assert_eq!(InputKind::parse("nonsense"), None);
    }

    #[test]
    fn channels_map_to_natural_input_kinds() {
        use crate::models::ChannelType;
        assert!(InputKind::for_channel(ChannelType::Gmailcom).contains(&InputKind::Email));
        assert!(InputKind::for_channel(ChannelType::Telegram).contains(&InputKind::Message));
    }

    #[test]
    fn normalized_payload_converts_to_raw_message() {
        let payload = NormalizedPayload {
            desk_id: "d1".into(),
            office_id: "o1".into(),
            channel_type: "telegram".into(),
            account_ref: "accounts/telegram/a.json".into(),
            external_message_id: "m1".into(),
            external_thread_id: "t1".into(),
            sender_name: "Анна".into(),
            sender_handle: "@anna".into(),
            body: "нужен сайт".into(),
            timestamp: Some("2025-05-12T14:00:00Z".into()),
            reply_context: ReplyContext::new(
                crate::models::ChannelType::Telegram,
                "accounts/telegram/a.json",
                "t1",
                "m1",
            ),
            category_hint: None,
            extracted: serde_json::json!({}),
            is_historical: false,
            novelty_reason: "after_baseline".into(),
        };
        let raw = payload.to_raw_message();
        assert_eq!(raw.external_message_id, "m1");
        assert_eq!(raw.body, "нужен сайт");
        assert_eq!(raw.reply_context.reply_to_external_id, "m1");
    }
}
