// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Domain model shared by the API, the sync pipeline and the UI.

use serde::{Deserialize, Serialize};

/// The five channels OfficeMind supports (§2.3, §10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChannelType {
    Telegram,
    Gmailcom,
    Mailru,
    Whatsapp,
    Max,
}

impl ChannelType {
    pub const ALL: [ChannelType; 5] = [
        ChannelType::Telegram,
        ChannelType::Gmailcom,
        ChannelType::Mailru,
        ChannelType::Whatsapp,
        ChannelType::Max,
    ];

    /// Directory name under `accounts/`.
    pub fn dir(self) -> &'static str {
        match self {
            ChannelType::Telegram => "telegram",
            ChannelType::Gmailcom => "gmailcom",
            ChannelType::Mailru => "mailru",
            ChannelType::Whatsapp => "whatsapp",
            ChannelType::Max => "max",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ChannelType::Telegram => "Telegram",
            ChannelType::Gmailcom => "Gmail.com",
            ChannelType::Mailru => "Mail.ru",
            ChannelType::Whatsapp => "WhatsApp",
            ChannelType::Max => "MAX",
        }
    }

    /// Emoji used across the UI (accordions, composer header, toasts).
    pub fn icon(self) -> &'static str {
        match self {
            ChannelType::Telegram => "📨",
            ChannelType::Gmailcom => "✉️",
            ChannelType::Mailru => "📬",
            ChannelType::Whatsapp => "💬",
            ChannelType::Max => "🟣",
        }
    }

    /// True for the IMAP/SMTP family — they share the mail adapter.
    pub fn is_mail(self) -> bool {
        matches!(self, ChannelType::Gmailcom | ChannelType::Mailru)
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "telegram" => Some(ChannelType::Telegram),
            "gmailcom" => Some(ChannelType::Gmailcom),
            "mailru" => Some(ChannelType::Mailru),
            "whatsapp" => Some(ChannelType::Whatsapp),
            "max" => Some(ChannelType::Max),
            _ => None,
        }
    }
}

impl std::fmt::Display for ChannelType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.dir())
    }
}

/// Novelty classification of a message (§5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    New,
    Historical,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::New => "new",
            SourceKind::Historical => "historical",
        }
    }

    pub fn is_historical(self) -> bool {
        matches!(self, SourceKind::Historical)
    }
}

/// The routing context every inbound message must carry so that a reply can be
/// sent back into the *same* account and the *same* channel (§6.4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReplyContext {
    pub channel: String,
    pub account_ref: String,
    pub external_thread_id: String,
    pub reply_to_external_id: String,
    /// Human readable "who we are talking to" for the composer header.
    #[serde(default)]
    pub recipient: String,
    /// Human readable "which of our accounts sends it" for the composer header.
    #[serde(default)]
    pub account_label: String,
    /// True when the message being answered is historical (§5.6).
    #[serde(default)]
    pub is_historical: bool,
}

impl ReplyContext {
    pub fn new(
        channel: ChannelType,
        account_ref: impl Into<String>,
        external_thread_id: impl Into<String>,
        reply_to_external_id: impl Into<String>,
    ) -> Self {
        Self {
            channel: channel.dir().to_string(),
            account_ref: account_ref.into(),
            external_thread_id: external_thread_id.into(),
            reply_to_external_id: reply_to_external_id.into(),
            recipient: String::new(),
            account_label: String::new(),
            is_historical: false,
        }
    }

    pub fn channel_type(&self) -> Option<ChannelType> {
        ChannelType::parse(&self.channel)
    }

    /// Hard validation before an outbound send — §6.4 "if reply_context is invalid
    /// the send is blocked with an explicit error".
    pub fn validate(&self) -> Result<(), String> {
        if self.account_ref.trim().is_empty() {
            return Err("reply context has no account_ref".into());
        }
        if self.channel_type().is_none() {
            return Err(format!("unknown channel '{}'", self.channel));
        }
        if self.external_thread_id.trim().is_empty() && self.reply_to_external_id.trim().is_empty()
        {
            return Err("reply context has neither thread id nor reply-to id".into());
        }
        Ok(())
    }
}

/// A normalized inbound message, produced by every integration adapter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawMessage {
    /// Provider-side stable id (message id, RFC822 Message-ID, WA stanza id…).
    pub external_message_id: String,
    /// Conversation/thread id the message belongs to.
    pub external_thread_id: String,
    pub sender_name: String,
    pub sender_handle: String,
    pub body: String,
    /// Server timestamp in RFC3339, when the provider exposes one.
    pub timestamp: Option<String>,
    pub reply_context: ReplyContext,
    /// Fallback dedupe fingerprint for providers without stable ids (§5.2).
    pub fingerprint: Option<String>,
}

/// AI classification result (§7.1 Classify).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Classification {
    pub is_request: bool,
    #[serde(default)]
    pub confidence: f32,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub urgency: String,
}

/// AI extraction result (§7.1 Extract).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Extraction {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub request_summary: Option<String>,
    #[serde(default)]
    pub request_details: Option<String>,
    #[serde(default)]
    pub budget: Option<String>,
    #[serde(default)]
    pub deadline: Option<String>,
}

/// Semantic duplicate decision (§7.3 stage B).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MatchDecision {
    #[serde(default)]
    pub same_person_likelihood: f32,
    #[serde(default)]
    pub same_request_likelihood: f32,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub matched_application_id: Option<String>,
}

/// Hard keys used by dedupe stage A (§7.3).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardKeys {
    pub phone: Option<String>,
    pub email: Option<String>,
    pub username: Option<String>,
    pub tg_id: Option<String>,
    pub wa_id: Option<String>,
    pub max_id: Option<String>,
}

impl HardKeys {
    pub fn is_empty(&self) -> bool {
        self.phone.is_none()
            && self.email.is_none()
            && self.username.is_none()
            && self.tg_id.is_none()
            && self.wa_id.is_none()
            && self.max_id.is_none()
    }
}
