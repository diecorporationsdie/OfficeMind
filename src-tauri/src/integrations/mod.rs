// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Channel integrations (§10).
//!
//! Every adapter implements [`ChannelAdapter`]. The trait is intentionally small:
//! authenticate, fetch history since a cursor, send a reply into the *same*
//! thread/account, and report liveness. All provider-specific detail stays
//! inside the adapter so `outbound::send` can stay generic.

pub mod mail;
pub mod max;
pub mod telegram;
pub mod whatsapp;

use async_trait::async_trait;

use crate::error::AppResult;
use crate::models::{ChannelType, RawMessage, ReplyContext};

/// Result of one fetch window.
#[derive(Debug, Clone, Default)]
pub struct FetchBatch {
    pub messages: Vec<RawMessage>,
    /// True when the adapter reached the end of available history.
    pub exhausted: bool,
}

/// Result of a successful send.
#[derive(Debug, Clone)]
pub struct SendReceipt {
    pub external_id: String,
    pub thread_id: String,
}

/// An authorized account of one channel type.
#[derive(Debug, Clone)]
pub struct AccountContext {
    /// `channels.id`
    pub channel_id: String,
    /// Path to the session/metadata file under `accounts/<type>/`.
    pub account_ref: String,
    /// Provider credentials resolved from the Windows Credential Manager.
    pub credentials: AccountCredentials,
}

/// Credentials live in keyring; only the non-secret bits are ever persisted
/// next to the executable (§10 "all secrets in Windows Credential Manager").
#[derive(Debug, Clone, Default)]
pub struct AccountCredentials {
    pub login: Option<String>,
    pub password: Option<String>,
    pub token: Option<String>,
    pub api_id: Option<String>,
    pub api_hash: Option<String>,
    pub phone: Option<String>,
    pub session_password: Option<String>,
    pub extra: std::collections::BTreeMap<String, String>,
}

impl AccountCredentials {
    pub fn get(&self, key: &str) -> Option<&str> {
        match key {
            "login" => self.login.as_deref(),
            "password" => self.password.as_deref(),
            "token" => self.token.as_deref(),
            "api_id" => self.api_id.as_deref(),
            "api_hash" => self.api_hash.as_deref(),
            "phone" => self.phone.as_deref(),
            "session_password" => self.session_password.as_deref(),
            other => self.extra.get(other).map(String::as_str),
        }
    }
}

/// Which capabilities an adapter really has, so the UI can be honest about it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Capabilities {
    pub can_send: bool,
    pub can_fetch: bool,
    pub stable_ids: bool,
}

#[async_trait]
pub trait ChannelAdapter: Send + Sync {
    fn channel_type(&self) -> ChannelType;
    fn capabilities(&self) -> Capabilities;

    /// Verify the stored credentials still work. Used by "Переподключить".
    async fn check(&self, account: &AccountContext) -> AppResult<()>;

    /// Fetch messages for the account. `since` is an RFC3339 lower bound derived
    /// from the archive depth; adapters must not filter by novelty themselves —
    /// that is `sync::novelty`'s job.
    async fn fetch(
        &self,
        account: &AccountContext,
        since: Option<&str>,
        limit: usize,
    ) -> AppResult<FetchBatch>;

    /// Send `body` back into the exact thread/account described by `ctx` (§6.4).
    async fn send(
        &self,
        account: &AccountContext,
        ctx: &ReplyContext,
        body: &str,
    ) -> AppResult<SendReceipt>;
}

/// Adapter registry — one stateless instance per channel type.
pub fn adapter_for(channel: ChannelType) -> Box<dyn ChannelAdapter> {
    match channel {
        ChannelType::Telegram => Box::new(telegram::TelegramAdapter::new()),
        ChannelType::Gmailcom => Box::new(mail::MailAdapter::new(ChannelType::Gmailcom)),
        ChannelType::Mailru => Box::new(mail::MailAdapter::new(ChannelType::Mailru)),
        ChannelType::Whatsapp => Box::new(whatsapp::WhatsAppAdapter::new()),
        ChannelType::Max => Box::new(max::MaxAdapter::new()),
    }
}

/// Metadata written next to the executable under `accounts/<type>/`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AccountFile {
    pub channel: String,
    pub account_ref: String,
    pub display_name: String,
    pub handle: Option<String>,
    /// Name of the keyring entry holding the secret. Never the secret itself.
    pub key_ref: String,
    pub created_at: String,
    #[serde(default)]
    pub note: Option<String>,
}

pub fn accounts_root(exe_dir: &std::path::Path) -> std::path::PathBuf {
    exe_dir.join("accounts")
}

/// Create the five `accounts/` subdirectories next to the executable (§2.3).
pub fn ensure_accounts_tree(root: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    for ch in ChannelType::ALL {
        std::fs::create_dir_all(root.join(ch.dir()))?;
    }
    Ok(())
}
