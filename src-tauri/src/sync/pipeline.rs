// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Ingest pipeline: normalize → novelty → classify → extract → dedupe → CRM upsert → notify.
//!
//! The pipeline is shared by the scheduled scanner and the manual "ingest this
//! message" path, so the novelty rules are applied identically everywhere.

use chrono::{DateTime, Utc};
use serde_json::json;

use crate::agent::dedupe::{MatchCandidate, SemanticVerdict};
use crate::agent::{dedupe_hard_keys, fallback, AiSettings, DeepSeekClient};
use crate::db::repo::{self, NewApplication, NewClient};
use crate::error::{AppError, AppResult};
use crate::events::UiEvent;
use crate::models::{ChannelType, Classification, Extraction, RawMessage, SourceKind};
use crate::state::AppState;
use crate::sync::novelty::{self, KnownIndex, SyncState, ThreadCursor};

/// What happened to a single ingested message.
#[derive(Debug, Clone)]
pub struct IngestOutcome {
    pub raw_message_id: String,
    pub application_id: Option<String>,
    pub client_id: Option<String>,
    pub kind: SourceKind,
    pub is_duplicate: bool,
    pub reason: String,
    /// True only for fresh, non-duplicate messages — the toast trigger.
    pub notified: bool,
}

/// Aggregate counters for one sync pass.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct IngestStats {
    pub scanned: i64,
    pub new_count: i64,
    pub archive_count: i64,
    pub duplicates: i64,
    pub skipped_depth: i64,
    pub errors: Vec<String>,
}

pub struct Pipeline<'a> {
    state: &'a AppState,
}

impl<'a> Pipeline<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self { state }
    }

    /// Ingest a batch of normalized messages for one channel.
    pub async fn ingest_batch(
        &self,
        channel: &repo::ChannelRow,
        messages: Vec<RawMessage>,
        mark_first_sync_done: bool,
    ) -> AppResult<IngestStats> {
        let channel_type = channel
            .channel_type()
            .ok_or_else(|| AppError::Internal(format!("unknown channel type {}", channel.type_)))?;

        let mut stats = IngestStats::default();
        let now = Utc::now();

        let sync_row = repo::get_sync_state(&self.state.db.pool, &channel.id).await?;
        let mut sync_state = match sync_row {
            Some(row) => SyncState {
                channel_id: row.channel_id,
                account_ref: row.account_ref,
                baseline_ts: row.baseline_ts,
                baseline_external_id: row.baseline_external_id,
                first_sync_done: row.first_sync_done == 1,
                last_seen_external_id: row.last_seen_external_id,
                last_seen_ts: row.last_seen_ts,
                archive_depth_days: row.archive_depth_days,
                last_scan_at: row.last_scan_at,
            },
            None => {
                // First contact with this account: pin the baseline to now (§5.1).
                let fresh = SyncState::fresh(channel.id.clone(), channel.account_ref.clone(), now);
                repo::upsert_sync_state(
                    &self.state.db.pool,
                    &channel.id,
                    &channel.account_ref,
                    fresh.baseline_ts,
                    false,
                    None,
                    None,
                    fresh.archive_depth_days,
                    Some(now),
                )
                .await?;
                fresh
            }
        };

        // Pre-load the known ids/fingerprints in one round-trip per chunk.
        let ids: Vec<String> = messages
            .iter()
            .map(|m| m.external_message_id.clone())
            .filter(|s| !s.is_empty())
            .collect();
        let fps: Vec<String> = messages
            .iter()
            .filter_map(|m| m.fingerprint.clone())
            .collect();
        let mut known = KnownIndex::default();
        for id in repo::known_external_ids(&self.state.db.pool, &channel.id, &ids).await? {
            known.insert_id(id);
        }
        for fp in repo::known_fingerprints(&self.state.db.pool, &channel.id, &fps).await? {
            known.insert_fingerprint(fp);
        }

        for msg in messages {
            stats.scanned += 1;

            let cursor_row =
                repo::get_thread_cursor(&self.state.db.pool, &channel.id, &msg.external_thread_id)
                    .await?;
            let cursor = cursor_row.map(|row| ThreadCursor {
                external_thread_id: row.external_thread_id,
                last_seen_external_id: row.last_seen_external_id,
                last_seen_ts: row.last_seen_ts,
            });

            let verdict = novelty::detect(&sync_state, cursor.as_ref(), &msg, &known, now);

            // Archive depth: do not store messages older than the window, unless
            // they are duplicates (we still want the dedupe signal).
            if !verdict.within_archive_depth && !verdict.is_duplicate {
                stats.skipped_depth += 1;
                continue;
            }

            if verdict.is_duplicate {
                stats.duplicates += 1;
                // Remember the duplicate so it never becomes "new" later.
                let _ = repo::insert_raw_message(
                    &self.state.db.pool,
                    &channel.id,
                    &msg,
                    novelty::parse_ts(msg.timestamp.as_deref()),
                    true,
                    false,
                    true,
                    None,
                )
                .await;
                continue;
            }

            match self
                .ingest_one(channel, channel_type, &msg, &verdict, now)
                .await
            {
                Ok(outcome) => {
                    if verdict.kind == SourceKind::New {
                        stats.new_count += 1;
                    } else {
                        stats.archive_count += 1;
                    }
                    // Advance cursors only for stored messages.
                    let mut next_cursor = cursor.unwrap_or_else(|| ThreadCursor {
                        external_thread_id: msg.external_thread_id.clone(),
                        ..Default::default()
                    });
                    novelty::advance_cursor(&mut next_cursor, &msg);
                    repo::upsert_thread_cursor(
                        &self.state.db.pool,
                        &channel.id,
                        &msg.external_thread_id,
                        next_cursor.last_seen_external_id.as_deref(),
                        next_cursor.last_seen_ts,
                    )
                    .await?;
                    novelty::advance_account_cursor(&mut sync_state, &msg);
                    known.insert_id(msg.external_message_id.clone());
                    if let Some(fp) = msg.fingerprint.clone() {
                        known.insert_fingerprint(fp);
                    }
                    let _ = outcome;
                }
                Err(e) => {
                    stats.errors.push(format!(
                        "{}: {e}",
                        crate::agent::deepseek::truncate(&msg.external_message_id, 40)
                    ));
                }
            }
        }

        // Persist the advanced account cursor and finish the first-sync flag.
        let first_sync_done = if mark_first_sync_done {
            true
        } else {
            sync_state.first_sync_done
        };
        repo::upsert_sync_state(
            &self.state.db.pool,
            &channel.id,
            &channel.account_ref,
            sync_state.baseline_ts,
            first_sync_done,
            sync_state.last_seen_external_id.as_deref(),
            sync_state.last_seen_ts,
            sync_state.archive_depth_days,
            Some(now),
        )
        .await?;

        self.state.events.publish(UiEvent::SyncFinished {
            channel_id: channel.id.clone(),
            new_count: stats.new_count,
            archive_count: stats.archive_count,
            duplicates: stats.duplicates,
        });

        Ok(stats)
    }

    /// Store one message, run AI/heuristics, upsert CRM, emit UI events.
    async fn ingest_one(
        &self,
        channel: &repo::ChannelRow,
        channel_type: ChannelType,
        msg: &RawMessage,
        verdict: &novelty::NoveltyVerdict,
        now: DateTime<Utc>,
    ) -> AppResult<IngestOutcome> {
        let is_historical = verdict.kind == SourceKind::Historical;
        let received_at = novelty::parse_ts(msg.timestamp.as_deref());

        // --- Classify + Extract (AI when available, heuristics otherwise) ---
        let ai = self.state.ai_client().await;
        let (classification, extraction) = match ai.as_ref() {
            Some(client) => self.run_ai(client, msg, is_historical).await,
            None => (
                fallback::heuristic_classify(&msg.body, &msg.sender_handle),
                fallback::heuristic_extract(&msg.body, &msg.sender_name, &msg.sender_handle),
            ),
        };

        // --- Match/Dedupe, stage A: hard keys ---
        let keys = fallback::hard_keys(
            &msg.body,
            &msg.sender_name,
            &msg.sender_handle,
            channel_type,
        );
        let candidates = self.state.match_candidates().await?;
        let hard = dedupe_hard_keys(&keys, &candidates);

        /// How the incoming message found its client — drives the merge log.
        struct Matched {
            client_id: String,
            client_name: String,
            method: &'static str,
            reason: String,
        }

        let matched: Matched = match hard.client_id.clone() {
            Some(id) => {
                let client = repo::get_client(&self.state.db.pool, &id).await?;
                Matched {
                    client_id: client.id,
                    client_name: client.name,
                    method: "hard_key",
                    reason: hard
                        .matched_on
                        .map(|k| format!("совпал {}", k.label()))
                        .unwrap_or_else(|| "жёсткий ключ".to_string()),
                }
            }
            None => {
                // Stage B: semantic matching, only with AI (§7.3).
                let mut semantic = None;
                if let Some(client) = ai.as_ref() {
                    semantic = self
                        .semantic_match(client, msg, &candidates, is_historical)
                        .await;
                }
                match semantic {
                    Some((cid, reason)) => {
                        let client = repo::get_client(&self.state.db.pool, &cid).await?;
                        Matched {
                            client_id: client.id,
                            client_name: client.name,
                            method: "semantic",
                            reason: format!("семантика: {reason}"),
                        }
                    }
                    None => {
                        let name = display_name(msg);
                        let client = repo::insert_client(
                            &self.state.db.pool,
                            NewClient {
                                name: &name,
                                phone: extraction.phone.as_deref(),
                                email: extraction.email.as_deref(),
                                company: extraction.company.as_deref(),
                                city: extraction.city.as_deref(),
                                source: Some(channel_type.label()),
                            },
                        )
                        .await?;
                        Matched {
                            client_id: client.id,
                            client_name: client.name,
                            method: "new",
                            reason: String::new(),
                        }
                    }
                }
            }
        };

        let client_id = matched.client_id.clone();
        let client_name = matched.client_name.clone();
        let matched_existing = matched.method != "new";

        // --- CRM upsert: always create an Application, nothing is overwritten ---
        let source_kind = verdict.kind.as_str();
        let application = repo::insert_application(
            &self.state.db.pool,
            NewApplication {
                client_id: &client_id,
                channel_id: &channel.id,
                external_message_id: Some(&msg.external_message_id),
                external_thread_id: Some(&msg.external_thread_id),
                raw_text: &msg.body,
                summary: extraction.request_summary.as_deref(),
                category: Some(&classification.category),
                urgency: Some(&classification.urgency),
                ai_confidence: Some(f64::from(classification.confidence)),
                is_historical,
                is_new: !is_historical,
                source_kind,
                reply_context: &msg.reply_context,
                sender_name: Some(&msg.sender_name),
                sender_handle: Some(&msg.sender_handle),
                is_manual: false,
                created_at: received_at,
            },
        )
        .await?;

        // Keep the raw payload for "Показать исходники" (§4.2.2).
        repo::insert_application_source(
            &self.state.db.pool,
            &application.id,
            &json!({
                "channel": channel_type.dir(),
                "account_ref": channel.account_ref,
                "external_message_id": msg.external_message_id,
                "external_thread_id": msg.external_thread_id,
                "sender_name": msg.sender_name,
                "sender_handle": msg.sender_handle,
                "body": msg.body,
                "timestamp": msg.timestamp,
                "novelty_reason": verdict.reason.as_str(),
                "is_historical": is_historical,
                "reply_context": msg.reply_context,
            }),
        )
        .await?;

        let raw_id = repo::insert_raw_message(
            &self.state.db.pool,
            &channel.id,
            msg,
            received_at,
            is_historical,
            !is_historical,
            false,
            Some(&application.id),
        )
        .await?;

        // Record the AI verdict for the "История AI" tab.
        if let Some(client) = ai.as_ref() {
            let _ = repo::insert_ai_log(
                &self.state.db.pool,
                Some(&application.id),
                "classify+extract",
                None,
                Some(&json!({
                    "classification": classification,
                    "extraction": extraction,
                    "model": client.settings().model,
                })),
                true,
                None,
                0,
            )
            .await;
        }

        // --- Merged-client bookkeeping (§7.3) ---
        // A client is "merged" when it now holds more than one application, or
        // applications from more than one channel. This runs for hard-key matches
        // too, not just semantic ones: a phone match across Telegram and Mail.ru is
        // exactly the "⚡ Объединено из N каналов" case the spec asks for.
        if matched_existing {
            let apps = repo::list_client_applications(&self.state.db.pool, &client_id).await?;
            if apps.len() > 1 {
                let app_ids: Vec<String> = apps.iter().map(|a| a.id.clone()).collect();
                let mut channels: Vec<String> = Vec::new();
                for app in &apps {
                    if let Ok(ch) = repo::get_channel(&self.state.db.pool, &app.channel_id).await {
                        channels.push(ch.type_);
                    }
                }
                channels.sort();
                channels.dedup();

                let group = uuid::Uuid::new_v4().to_string();
                repo::set_client_merged(
                    &self.state.db.pool,
                    &client_id,
                    channels.len() > 1 || app_ids.len() > 1,
                    &app_ids,
                    &channels,
                    Some(&group),
                )
                .await?;
                for app in &apps {
                    repo::set_application_merge(&self.state.db.pool, &app.id, true, Some(&group))
                        .await?;
                }
                repo::insert_merge_log(
                    &self.state.db.pool,
                    &client_id,
                    &app_ids,
                    matched.method,
                    None,
                    Some(&matched.reason),
                )
                .await?;

                self.state.events.publish(UiEvent::Merged {
                    client_id: client_id.clone(),
                    client_name: client_name.clone(),
                    channels: channels.clone(),
                    count: app_ids.len() as i64,
                });
            }
        }

        repo::touch_client(&self.state.db.pool, &client_id).await?;

        // --- Notify UI: only genuinely new messages (§5.3, §7.1) ---
        let notified = verdict.triggers_notification();
        if notified {
            self.state.events.publish(UiEvent::NewApplication {
                client_id: client_id.clone(),
                client_name: client_name.clone(),
                channel: channel_type.dir().to_string(),
                application_id: application.id.clone(),
                preview: crate::agent::deepseek::truncate(&msg.body, 90),
            });
        } else {
            self.state.events.publish(UiEvent::HistoricalIngested {
                channel: channel_type.dir().to_string(),
                count: 1,
            });
        }

        let _ = now;
        Ok(IngestOutcome {
            raw_message_id: raw_id,
            application_id: Some(application.id),
            client_id: Some(client_id),
            kind: verdict.kind,
            is_duplicate: false,
            reason: verdict.reason.as_str().to_string(),
            notified,
        })
    }

    /// Run DeepSeek classify+extract, falling back to heuristics on any AI error.
    async fn run_ai(
        &self,
        client: &DeepSeekClient,
        msg: &RawMessage,
        is_historical: bool,
    ) -> (Classification, Extraction) {
        let started = std::time::Instant::now();
        let classify = client.classify(&msg.body, is_historical).await;
        let extract = client.extract(&msg.body, is_historical).await;

        let classification = match &classify {
            Ok(v) => parse_classification(v),
            Err(_) => fallback::heuristic_classify(&msg.body, &msg.sender_handle),
        };
        let extraction = match &extract {
            Ok(v) => parse_extraction(v),
            Err(_) => fallback::heuristic_extract(&msg.body, &msg.sender_name, &msg.sender_handle),
        };

        if let Err(e) = &classify {
            let _ = repo::insert_ai_log(
                &self.state.db.pool,
                None,
                "classify",
                None,
                None,
                false,
                Some(&e.to_string()),
                started.elapsed().as_millis() as i64,
            )
            .await;
        }

        (classification, extraction)
    }

    /// Stage B: semantic duplicate matching with the configured thresholds (§7.3).
    async fn semantic_match(
        &self,
        client: &DeepSeekClient,
        msg: &RawMessage,
        candidates: &[MatchCandidate],
        is_historical: bool,
    ) -> Option<(String, String)> {
        if candidates.is_empty() {
            return None;
        }
        let existing = json!(candidates
            .iter()
            .map(|c| json!({
                "application_id": c.client_id,
                "phone": c.phone,
                "email": c.email,
                "usernames": c.usernames,
            }))
            .collect::<Vec<_>>());
        let candidate_text = format!(
            "is_historical: {}\nОт: {} ({})\nТекст: {}",
            i32::from(is_historical),
            msg.sender_name,
            msg.sender_handle,
            msg.body
        );
        let verdict = client
            .match_duplicate(&candidate_text, &existing.to_string())
            .await
            .ok()?;

        let score = verdict
            .get("same_request_likelihood")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0) as f32;
        let person = verdict
            .get("same_person_likelihood")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0) as f32;
        let combined = score.min(person);

        let settings = self.state.ai_settings().await;
        if !matches!(
            crate::agent::dedupe::semantic_verdict(
                combined,
                settings.auto_merge_threshold,
                settings.soft_merge_threshold
            ),
            SemanticVerdict::AutoMerge
        ) {
            return None;
        }

        let reason = verdict
            .get("reason")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("семантическое совпадение")
            .to_string();
        let matched = verdict
            .get("matched_application_id")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)?;
        // `matched_application_id` carries the candidate's client id in our payload.
        Some((matched, reason))
    }
}

/// The human-facing client name for a brand-new contact.
fn display_name(msg: &RawMessage) -> String {
    let name = msg.sender_name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    let handle = msg.sender_handle.trim();
    if !handle.is_empty() {
        return handle.to_string();
    }
    "Без имени".to_string()
}

fn parse_classification(v: &serde_json::Value) -> Classification {
    Classification {
        is_request: v
            .get("is_request")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        confidence: v
            .get("confidence")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.5) as f32,
        category: v
            .get("category")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("noise")
            .to_string(),
        urgency: v
            .get("urgency")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("normal")
            .to_string(),
    }
}

fn parse_extraction(v: &serde_json::Value) -> Extraction {
    let s = |k: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "null")
            .map(str::to_string)
    };
    Extraction {
        name: s("name"),
        phone: s("phone"),
        email: s("email"),
        company: s("company"),
        city: s("city"),
        request_summary: s("request_summary"),
        request_details: s("request_details"),
        budget: s("budget"),
        deadline: s("deadline"),
    }
}

/// Settings helper used by callers that only need the effective AI settings.
pub async fn effective_ai_settings(state: &AppState) -> AiSettings {
    state.ai_settings().await
}
