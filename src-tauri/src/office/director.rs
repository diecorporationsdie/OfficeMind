// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! The Director: the office's single orchestrator.
//!
//! Desks never write the CRM. Each desk normalizes its raw channel data into a
//! [`NormalizedPayload`] and hands it to the Director, who owns the decisions:
//!
//! 1. reject duplicates (§5.2) — the novelty detector already ran in the desk;
//! 2. match against existing clients using the office's merge strategy (§7.3);
//! 3. create or attach the application and its client;
//! 4. record an auditable [`DirectorAction`] for every payload.
//!
//! Keeping all CRM writes behind the Director means an office can be paused,
//! rewired to a different merge strategy, or audited after the fact.

use chrono::Utc;
use serde_json::json;

use crate::agent::{dedupe_hard_keys, fallback};
use crate::db::repo::{self, NewApplication, NewClient};
use crate::error::{AppError, AppResult};
use crate::events::UiEvent;
use crate::models::{ChannelType, SourceKind};
use crate::office::repo as office_repo;
use crate::office::{DeskRow, DirectorAction, MergeStrategy, NormalizedPayload, OfficeStatus};
use crate::state::AppState;
use crate::sync::pipeline::IngestStats;

/// What the Director did with one payload.
#[derive(Debug, Clone)]
pub struct DirectorOutcome {
    pub action: DirectorAction,
    pub application_id: Option<String>,
    pub client_id: Option<String>,
    pub detail: String,
}

/// The Director of one office.
pub struct Director<'a> {
    state: &'a AppState,
    office_id: String,
}

impl<'a> Director<'a> {
    pub fn new(state: &'a AppState, office_id: impl Into<String>) -> Self {
        Self {
            state,
            office_id: office_id.into(),
        }
    }

    /// Hand one normalized payload to the Director.
    pub async fn receive(&self, payload: NormalizedPayload) -> AppResult<DirectorOutcome> {
        let office = office_repo::get_office(&self.state.db.pool, &self.office_id).await?;
        if office.status() == OfficeStatus::Paused {
            let detail = "офис на паузе — данные не приняты".to_string();
            self.log(&payload, DirectorAction::SkippedPaused, None, None, &detail)
                .await?;
            return Ok(DirectorOutcome {
                action: DirectorAction::SkippedPaused,
                application_id: None,
                client_id: None,
                detail,
            });
        }

        let director = office_repo::get_director(&self.state.db.pool, &self.office_id).await?;
        let strategy = director.strategy();

        // A duplicate is dropped before it can create anything (§5.2 rule 1).
        if self.is_duplicate(&payload).await? {
            let detail = "дубликат external_message_id — пропущено".to_string();
            self.log(
                &payload,
                DirectorAction::SkippedDuplicate,
                None,
                None,
                &detail,
            )
            .await?;
            return Ok(DirectorOutcome {
                action: DirectorAction::SkippedDuplicate,
                application_id: None,
                client_id: None,
                detail,
            });
        }

        let channel_type = ChannelType::parse(&payload.channel_type).ok_or_else(|| {
            AppError::BadRequest(format!("неизвестный канал '{}'", payload.channel_type))
        })?;
        let channel =
            match repo::find_channel(&self.state.db.pool, channel_type, &payload.account_ref)
                .await?
            {
                Some(c) => c,
                None => {
                    let detail = format!("аккаунт {} не подключён", payload.account_ref);
                    self.log(&payload, DirectorAction::Error, None, None, &detail)
                        .await?;
                    return Ok(DirectorOutcome {
                        action: DirectorAction::Error,
                        application_id: None,
                        client_id: None,
                        detail,
                    });
                }
            };

        // --- Stage A: deterministic hard keys ---
        let keys = fallback::hard_keys(
            &payload.body,
            &payload.sender_name,
            &payload.sender_handle,
            channel_type,
        );
        let candidates = self.state.match_candidates().await?;

        let mut action = DirectorAction::CreatedClient;
        let mut merge_reason = String::new();

        let hard = if strategy == MergeStrategy::Never {
            crate::agent::DedupeOutcome::no_match()
        } else {
            dedupe_hard_keys(&keys, &candidates)
        };

        let matched_client = match hard.client_id.clone() {
            Some(id) => {
                action = DirectorAction::MergedHardKey;
                merge_reason = hard
                    .matched_on
                    .map(|k| format!("совпал {}", k.label()))
                    .unwrap_or_else(|| "жёсткий ключ".to_string());
                Some(id)
            }
            None => {
                // --- Stage B: semantic matching, AI only, never in `hard_keys_only` ---
                if strategy == MergeStrategy::HardKeysThenSemantic {
                    match self.semantic_match(&payload, &candidates).await {
                        Some((id, reason)) => {
                            action = DirectorAction::MergedSemantic;
                            merge_reason = format!("семантика: {reason}");
                            Some(id)
                        }
                        None => None,
                    }
                } else {
                    None
                }
            }
        };

        // --- Classify + extract, honouring the desk's task and hints ---
        let extraction = fallback::heuristic_extract(
            &payload.body,
            &payload.sender_name,
            &payload.sender_handle,
        );
        let classification = fallback::heuristic_classify(&payload.body, &payload.sender_handle);

        let (client_id, client_name) = match matched_client {
            Some(id) => {
                let client = repo::get_client(&self.state.db.pool, &id).await?;
                (client.id, client.name)
            }
            None => {
                if director.crm_autocreate == 0 {
                    let detail = "создание клиентов отключено в настройках директора".to_string();
                    self.log(&payload, DirectorAction::Error, None, None, &detail)
                        .await?;
                    return Ok(DirectorOutcome {
                        action: DirectorAction::Error,
                        application_id: None,
                        client_id: None,
                        detail,
                    });
                }
                let name = display_name(&payload);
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
                (client.id, client.name)
            }
        };

        let is_historical = payload.is_historical;
        let source_kind = if is_historical { "historical" } else { "new" };
        let received_at = crate::sync::novelty::parse_ts(payload.timestamp.as_deref());

        let application = repo::insert_application(
            &self.state.db.pool,
            NewApplication {
                client_id: &client_id,
                channel_id: &channel.id,
                external_message_id: Some(&payload.external_message_id),
                external_thread_id: Some(&payload.external_thread_id),
                raw_text: &payload.body,
                summary: extraction.request_summary.as_deref(),
                category: Some(
                    payload
                        .category_hint
                        .as_deref()
                        .unwrap_or(&classification.category),
                ),
                urgency: Some(&classification.urgency),
                ai_confidence: Some(f64::from(classification.confidence)),
                is_historical,
                is_new: !is_historical,
                source_kind,
                reply_context: &payload.reply_context,
                sender_name: Some(&payload.sender_name),
                sender_handle: Some(&payload.sender_handle),
                is_manual: false,
                created_at: received_at,
            },
        )
        .await?;

        // Attribute the application to its office and desk.
        sqlx::query("UPDATE applications SET office_id = ?, desk_id = ? WHERE id = ?")
            .bind(&self.office_id)
            .bind(&payload.desk_id)
            .bind(&application.id)
            .execute(&self.state.db.pool)
            .await?;

        // Preserve the original payload for "Показать исходники".
        repo::insert_application_source(
            &self.state.db.pool,
            &application.id,
            &json!({
                "channel": payload.channel_type,
                "account_ref": payload.account_ref,
                "external_message_id": payload.external_message_id,
                "external_thread_id": payload.external_thread_id,
                "sender_name": payload.sender_name,
                "sender_handle": payload.sender_handle,
                "body": payload.body,
                "timestamp": payload.timestamp,
                "novelty_reason": payload.novelty_reason,
                "is_historical": is_historical,
                "reply_context": payload.reply_context,
                "office_id": self.office_id,
                "desk_id": payload.desk_id,
                "desk_extracted": payload.extracted,
            }),
        )
        .await?;

        // --- Merge bookkeeping (§7.3) ---
        if action != DirectorAction::CreatedClient {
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
                    true,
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
                    if action == DirectorAction::MergedSemantic {
                        "semantic"
                    } else {
                        "hard_key"
                    },
                    None,
                    Some(&merge_reason),
                )
                .await?;

                self.state.events.publish(UiEvent::Merged {
                    client_id: client_id.clone(),
                    client_name: client_name.clone(),
                    channels,
                    count: app_ids.len() as i64,
                });
            }
        }

        repo::touch_client(&self.state.db.pool, &client_id).await?;

        let detail = if merge_reason.is_empty() {
            "создан новый клиент".to_string()
        } else {
            format!("присоединено к клиенту «{client_name}»: {merge_reason}")
        };

        self.log(
            &payload,
            action,
            Some(&application.id),
            Some(&client_id),
            &detail,
        )
        .await?;

        // Only genuinely new payloads notify the UI (§5.3).
        if !is_historical {
            self.state.events.publish(UiEvent::NewApplication {
                client_id: client_id.clone(),
                client_name: client_name.clone(),
                channel: channel_type.dir().to_string(),
                application_id: application.id.clone(),
                preview: crate::agent::deepseek::truncate(&payload.body, 90),
            });
        }

        Ok(DirectorOutcome {
            action,
            application_id: Some(application.id),
            client_id: Some(client_id),
            detail,
        })
    }

    /// Hand a whole batch over; returns the same shape the pipeline reports.
    pub async fn receive_batch(
        &self,
        desk: &DeskRow,
        payloads: Vec<NormalizedPayload>,
    ) -> AppResult<IngestStats> {
        let mut stats = IngestStats::default();
        for payload in payloads {
            stats.scanned += 1;
            match self.receive(payload).await {
                Ok(outcome) => match outcome.action {
                    DirectorAction::SkippedDuplicate => stats.duplicates += 1,
                    DirectorAction::Error => stats.errors.push(outcome.detail),
                    DirectorAction::SkippedPaused => {}
                    _ => {
                        // A payload is new or archive based on what the desk stamped.
                        stats.new_count += 1;
                    }
                },
                Err(e) => stats.errors.push(e.to_string()),
            }
        }

        let status = if stats.errors.is_empty() {
            crate::office::DeskStatus::Idle
        } else {
            crate::office::DeskStatus::Error
        };
        office_repo::mark_desk_run(
            &self.state.db.pool,
            &desk.id,
            stats.scanned,
            status,
            stats.errors.first().map(String::as_str),
        )
        .await?;
        office_repo::touch_director_report(&self.state.db.pool, &self.office_id).await?;

        Ok(stats)
    }

    async fn is_duplicate(&self, payload: &NormalizedPayload) -> AppResult<bool> {
        let Some(channel_type) = ChannelType::parse(&payload.channel_type) else {
            return Ok(false);
        };
        let Some(channel) =
            repo::find_channel(&self.state.db.pool, channel_type, &payload.account_ref).await?
        else {
            return Ok(false);
        };
        let existing = repo::find_application_by_external(
            &self.state.db.pool,
            &channel.id,
            &payload.external_message_id,
        )
        .await?;
        Ok(existing.is_some())
    }

    async fn semantic_match(
        &self,
        payload: &NormalizedPayload,
        candidates: &[crate::agent::dedupe::MatchCandidate],
    ) -> Option<(String, String)> {
        let client = self.state.ai_client().await?;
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
        let text = format!(
            "is_historical: {}\nОт: {} ({})\nТекст: {}",
            i32::from(payload.is_historical),
            payload.sender_name,
            payload.sender_handle,
            payload.body
        );
        let verdict = client
            .match_duplicate(&text, &existing.to_string())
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
            crate::agent::dedupe::SemanticVerdict::AutoMerge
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
        Some((matched, reason))
    }

    async fn log(
        &self,
        payload: &NormalizedPayload,
        action: DirectorAction,
        application_id: Option<&str>,
        client_id: Option<&str>,
        detail: &str,
    ) -> AppResult<()> {
        office_repo::log_director_event(
            &self.state.db.pool,
            &self.office_id,
            Some(&payload.desk_id),
            application_id,
            client_id,
            action.as_str(),
            Some(detail),
        )
        .await
    }
}

fn display_name(payload: &NormalizedPayload) -> String {
    let name = payload.sender_name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    let handle = payload.sender_handle.trim();
    if !handle.is_empty() {
        return handle.to_string();
    }
    "Без имени".to_string()
}

/// Mark a desk as working for the duration of a scan.
pub async fn set_desk_working(state: &AppState, desk_id: &str) -> AppResult<()> {
    sqlx::query("UPDATE desks SET status = 'working', updated_at = ? WHERE id = ?")
        .bind(Utc::now())
        .bind(desk_id)
        .execute(&state.db.pool)
        .await?;
    Ok(())
}

/// Convert an `is_historical` flag into the pipeline's `SourceKind` for logging.
pub fn source_kind(is_historical: bool) -> SourceKind {
    if is_historical {
        SourceKind::Historical
    } else {
        SourceKind::New
    }
}
