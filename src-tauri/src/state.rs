// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Shared application state: database, paths, event hub, settings cache.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use crate::agent::dedupe::MatchCandidate;
use crate::agent::{AiSettings, DeepSeekClient};
use crate::db::repo::{self, ClientFilter};
use crate::db::Db;
use crate::error::AppResult;
use crate::events::EventHub;

/// User-tweakable settings that are *not* secrets (§11).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub ai: AiSettings,
    /// «Автосклейка дублей»
    pub auto_merge: bool,
    /// «Автоответ клиентам» — off by default (§3).
    pub auto_reply: bool,
    /// Whitelist of channels allowed to auto-reply (§6.5).
    pub auto_reply_channels: Vec<String>,
    /// «Тихие часы» as HH:MM strings, e.g. ["22:00", "08:00"].
    pub quiet_hours: Option<(String, String)>,
    /// «Глубина архива» default applied to new accounts.
    pub archive_depth_days: i64,
    /// «автопереводить заявку в Отвечено» (on by default, §11).
    pub auto_mark_answered: bool,
    /// Autosave drafts (§11).
    pub autosave_drafts: bool,
    /// Poll interval in seconds.
    pub poll_interval_secs: u64,
    pub theme: String,
    pub density: String,
    pub locale: String,
    pub masking_enabled: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ai: AiSettings::default(),
            auto_merge: true,
            auto_reply: false,
            auto_reply_channels: Vec::new(),
            quiet_hours: None,
            archive_depth_days: crate::sync::novelty::DEFAULT_ARCHIVE_DEPTH_DAYS,
            auto_mark_answered: true,
            autosave_drafts: true,
            poll_interval_secs: 60,
            theme: "dark".into(),
            density: "comfortable".into(),
            locale: "ru".into(),
            masking_enabled: true,
        }
    }
}

/// Row shape used when building dedupe candidates: id, phone, email, channels.
type CandidateRow = (String, Option<String>, Option<String>, Option<String>);

/// Everything handlers need, cheap to clone.
#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    /// Directory next to the executable that holds `accounts/`.
    pub exe_dir: PathBuf,
    /// `accounts/` root.
    pub accounts_dir: PathBuf,
    /// Where the SQLite file lives.
    pub db_path: PathBuf,
    pub events: EventHub,
    settings: Arc<RwLock<AppSettings>>,
    ai: Arc<RwLock<Option<Arc<DeepSeekClient>>>>,
    /// When true the AI client is disabled regardless of the stored key.
    ai_enabled: Arc<RwLock<bool>>,
}

impl AppState {
    pub async fn bootstrap(exe_dir: PathBuf) -> AppResult<Self> {
        let accounts_dir = exe_dir.join("accounts");
        crate::integrations::ensure_accounts_tree(&accounts_dir)?;

        let data_dir = exe_dir.join("data");
        std::fs::create_dir_all(&data_dir)?;
        let db_path = data_dir.join("officemind.sqlite3");

        let db = Db::connect(&db_path).await?;
        let settings: AppSettings = repo::get_setting_json(&db.pool, "app_settings")
            .await
            .unwrap_or_default();

        let state = Self {
            db,
            exe_dir,
            accounts_dir,
            db_path,
            events: EventHub::default(),
            settings: Arc::new(RwLock::new(settings)),
            ai: Arc::new(RwLock::new(None)),
            ai_enabled: Arc::new(RwLock::new(false)),
        };

        state.refresh_ai_client().await?;
        Ok(state)
    }

    pub async fn settings(&self) -> AppSettings {
        self.settings.read().await.clone()
    }

    pub async fn ai_settings(&self) -> AiSettings {
        self.settings.read().await.ai.clone()
    }

    /// Replace and persist settings; rebuilds the AI client when relevant.
    pub async fn update_settings(&self, next: AppSettings) -> AppResult<AppSettings> {
        next.ai.validate()?;
        {
            let mut guard = self.settings.write().await;
            *guard = next.clone();
        }
        repo::set_setting(
            &self.db.pool,
            "app_settings",
            &serde_json::to_string(&next)?,
        )
        .await?;
        self.refresh_ai_client().await?;
        self.events.publish(crate::events::UiEvent::ModeChanged {
            ai_enabled: self.ai_is_enabled().await,
        });
        Ok(next)
    }

    /// Rebuild the DeepSeek client from the keyring + settings.
    pub async fn refresh_ai_client(&self) -> AppResult<()> {
        let settings = self.ai_settings().await;
        let key = match crate::secrets::load_ai_key() {
            Ok(k) => k,
            Err(e) => {
                tracing::warn!("cannot read DeepSeek key from keyring: {e}");
                None
            }
        };
        let client = match key {
            Some(key) if !key.trim().is_empty() => match DeepSeekClient::new(key, settings) {
                Ok(c) => Some(Arc::new(c)),
                Err(e) => {
                    tracing::warn!("DeepSeek client rejected: {e}");
                    None
                }
            },
            _ => None,
        };
        let enabled = client.is_some();
        *self.ai.write().await = client;
        *self.ai_enabled.write().await = enabled;
        Ok(())
    }

    /// The active DeepSeek client, if a key is configured.
    pub async fn ai_client(&self) -> Option<Arc<DeepSeekClient>> {
        if !*self.ai_enabled.read().await {
            return None;
        }
        self.ai.read().await.clone()
    }

    pub async fn ai_is_enabled(&self) -> bool {
        *self.ai_enabled.read().await
    }

    pub fn accounts_dir(&self) -> &Path {
        &self.accounts_dir
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Hard-key candidates for stage-A dedupe (§7.3).
    pub async fn match_candidates(&self) -> AppResult<Vec<MatchCandidate>> {
        let rows: Vec<CandidateRow> = sqlx::query_as(
            "SELECT c.id, c.phone, c.email, c.merged_channels
                 FROM clients c ORDER BY c.updated_at DESC LIMIT 500",
        )
        .fetch_all(&self.db.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for (id, phone, email, _channels) in rows {
            let handles: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
                "SELECT a.sender_handle, a.external_thread_id FROM applications a
                 WHERE a.client_id = ? LIMIT 50",
            )
            .bind(&id)
            .fetch_all(&self.db.pool)
            .await?;

            let mut usernames = Vec::new();
            let mut channel_ids = Vec::new();
            for (handle, thread) in handles {
                if let Some(h) = handle {
                    let h = h.trim().to_string();
                    if h.starts_with('@') {
                        usernames.push(h.trim_start_matches('@').to_lowercase());
                    } else if h.contains('@') {
                        // e-mail handle: still a usable username signal
                        usernames.push(h.to_lowercase());
                    } else if !h.is_empty() {
                        channel_ids.push(h);
                    }
                }
                if let Some(t) = thread {
                    channel_ids.push(t);
                }
            }
            out.push(MatchCandidate {
                client_id: id,
                phone,
                email,
                usernames,
                channel_ids,
            });
        }
        Ok(out)
    }

    /// Counters for the default "all new" list (§5.5).
    pub async fn count_new_clients(&self) -> AppResult<i64> {
        repo::count_clients(&self.db.pool, ClientFilter::AllNew).await
    }

    /// A stable timestamp for "now" — centralised so tests can reason about it.
    pub fn now() -> chrono::DateTime<Utc> {
        Utc::now()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bootstrap_creates_accounts_tree_and_db() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::bootstrap(dir.path().to_path_buf())
            .await
            .expect("bootstrap");
        for ch in crate::models::ChannelType::ALL {
            assert!(
                state.accounts_dir().join(ch.dir()).is_dir(),
                "{} missing",
                ch.dir()
            );
        }
        assert!(state.db_path().exists());
        assert!(!state.ai_is_enabled().await);
    }

    #[tokio::test]
    async fn settings_round_trip_through_the_database() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::bootstrap(dir.path().to_path_buf())
            .await
            .expect("bootstrap");
        let mut s = state.settings().await;
        s.poll_interval_secs = 120;
        s.archive_depth_days = 90;
        state.update_settings(s).await.expect("save");
        let reloaded = state.settings().await;
        assert_eq!(reloaded.poll_interval_secs, 120);
        assert_eq!(reloaded.archive_depth_days, 90);
    }

    #[test]
    fn default_settings_match_the_spec() {
        let s = AppSettings::default();
        assert!(!s.auto_reply, "auto-reply must be off by default");
        assert!(s.auto_merge);
        assert!(s.auto_mark_answered);
        assert_eq!(s.archive_depth_days, 30);
        assert_eq!(s.ai.model, "deepseek-chat");
        assert_eq!(s.ai.auto_merge_threshold, 0.80);
    }
}
