// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Desk workers: fetch from one channel account, normalize to the shared
//! contract, stamp novelty, hand to the Director.
//!
//! A desk is deliberately dumb about CRM: it only knows how to read its channel
//! and shape data. Every decision lives in the Director.

use chrono::{Duration, Utc};
use serde_json::json;

use crate::db::repo;
use crate::error::{AppError, AppResult};
use crate::integrations::AccountContext;
use crate::models::{ChannelType, RawMessage};
use crate::office::director::{set_desk_working, Director};
use crate::office::repo as office_repo;
use crate::office::{DeskRow, DeskStatus, NormalizedPayload};
use crate::state::AppState;
use crate::sync::novelty::{self, KnownIndex, SyncState, ThreadCursor};
use crate::sync::pipeline::IngestStats;

/// Run one desk: fetch, normalize, hand the batch to the Director.
pub async fn run_desk(state: &AppState, desk: &DeskRow) -> AppResult<IngestStats> {
    let Some(channel_id) = desk.channel_id.as_deref() else {
        return Err(AppError::BadRequest(format!(
            "стол «{}» не привязан к аккаунту канала",
            desk.name
        )));
    };

    let channel = repo::get_channel(&state.db.pool, channel_id).await?;
    if channel.is_active == 0 {
        return Err(AppError::ChannelUnavailable(format!(
            "{}: аккаунт отключён",
            channel.label
        )));
    }
    let channel_type = channel
        .channel_type()
        .ok_or_else(|| AppError::Internal(format!("unknown channel type {}", channel.type_)))?;

    set_desk_working(state, &desk.id).await?;

    // The desk honours the office's archive depth.
    let sync_row = repo::get_sync_state(&state.db.pool, &channel.id).await?;
    let depth_days = sync_row
        .as_ref()
        .map(|r| r.archive_depth_days)
        .unwrap_or(state.settings().await.archive_depth_days);
    let since = if depth_days > 0 {
        Some((Utc::now() - Duration::days(depth_days)).to_rfc3339())
    } else {
        None
    };

    let credentials = crate::secrets::load_channel_credentials(&channel.id).unwrap_or_default();
    let account = AccountContext {
        channel_id: channel.id.clone(),
        account_ref: channel.account_ref.clone(),
        credentials,
    };
    let adapter = crate::integrations::adapter_for(channel_type);

    let batch = match adapter.fetch(&account, since.as_deref(), 200).await {
        Ok(b) => {
            repo::set_channel_status(&state.db.pool, &channel.id, true, None).await?;
            b
        }
        Err(e) => {
            let msg = e.to_string();
            repo::set_channel_status(&state.db.pool, &channel.id, false, Some(&msg)).await?;
            office_repo::mark_desk_run(&state.db.pool, &desk.id, 0, DeskStatus::Error, Some(&msg))
                .await?;
            return Err(e);
        }
    };

    let now = Utc::now();
    let sync_state = match sync_row {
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
            let fresh = SyncState::fresh(channel.id.clone(), channel.account_ref.clone(), now);
            repo::upsert_sync_state(
                &state.db.pool,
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

    // Preload known ids so novelty detection stays a single round-trip.
    let ids: Vec<String> = batch
        .messages
        .iter()
        .map(|m| m.external_message_id.clone())
        .filter(|s| !s.is_empty())
        .collect();
    let mut known = KnownIndex::default();
    for id in repo::known_external_ids(&state.db.pool, &channel.id, &ids).await? {
        known.insert_id(id);
    }

    let mut payloads = Vec::with_capacity(batch.messages.len());
    for msg in &batch.messages {
        let cursor_row =
            repo::get_thread_cursor(&state.db.pool, &channel.id, &msg.external_thread_id).await?;
        let cursor = cursor_row.map(|row| ThreadCursor {
            external_thread_id: row.external_thread_id,
            last_seen_external_id: row.last_seen_external_id,
            last_seen_ts: row.last_seen_ts,
        });
        let verdict = novelty::detect(&sync_state, cursor.as_ref(), msg, &known, now);

        if !verdict.within_archive_depth && !verdict.is_duplicate {
            continue;
        }
        // Duplicates are still recorded so they can never become "new" later.
        if verdict.is_duplicate {
            let _ = repo::insert_raw_message(
                &state.db.pool,
                &channel.id,
                msg,
                novelty::parse_ts(msg.timestamp.as_deref()),
                true,
                false,
                true,
                None,
            )
            .await;
            continue;
        }

        payloads.push(normalize(
            desk,
            channel_type,
            &channel.account_ref,
            msg,
            &verdict,
            now,
        ));
    }

    office_repo::bump_desk_queue(&state.db.pool, &desk.id, payloads.len() as i64).await?;

    // Hand the whole batch to the Director.
    let director = Director::new(state, &desk.office_id);
    let stats = director.receive_batch(desk, payloads).await?;

    // The desk's scan is also the account's sync: advance cursors and mark the
    // first sync as done so later messages register as new (§5.2 rule 5).
    let mut state_sync = sync_state;
    for msg in &batch.messages {
        novelty::advance_account_cursor(&mut state_sync, msg);
        let mut cursor =
            repo::get_thread_cursor(&state.db.pool, &channel.id, &msg.external_thread_id)
                .await?
                .map(|row| ThreadCursor {
                    external_thread_id: row.external_thread_id,
                    last_seen_external_id: row.last_seen_external_id,
                    last_seen_ts: row.last_seen_ts,
                })
                .unwrap_or_else(|| ThreadCursor {
                    external_thread_id: msg.external_thread_id.clone(),
                    ..Default::default()
                });
        novelty::advance_cursor(&mut cursor, msg);
        repo::upsert_thread_cursor(
            &state.db.pool,
            &channel.id,
            &msg.external_thread_id,
            cursor.last_seen_external_id.as_deref(),
            cursor.last_seen_ts,
        )
        .await?;
    }
    repo::upsert_sync_state(
        &state.db.pool,
        &channel.id,
        &channel.account_ref,
        state_sync.baseline_ts,
        true,
        state_sync.last_seen_external_id.as_deref(),
        state_sync.last_seen_ts,
        state_sync.archive_depth_days,
        Some(now),
    )
    .await?;

    state.events.publish(crate::events::UiEvent::SyncFinished {
        channel_id: channel.id.clone(),
        new_count: stats.new_count,
        archive_count: stats.archive_count,
        duplicates: stats.duplicates,
    });

    Ok(stats)
}

/// Turn one raw channel message into the Director's input contract.
fn normalize(
    desk: &DeskRow,
    channel_type: ChannelType,
    account_ref: &str,
    msg: &RawMessage,
    verdict: &novelty::NoveltyVerdict,
    now: chrono::DateTime<Utc>,
) -> NormalizedPayload {
    let extraction =
        crate::agent::heuristic_extract(&msg.body, &msg.sender_name, &msg.sender_handle);
    let _ = now;

    NormalizedPayload {
        desk_id: desk.id.clone(),
        office_id: desk.office_id.clone(),
        channel_type: channel_type.dir().to_string(),
        account_ref: account_ref.to_string(),
        external_message_id: msg.external_message_id.clone(),
        external_thread_id: msg.external_thread_id.clone(),
        sender_name: msg.sender_name.clone(),
        sender_handle: msg.sender_handle.clone(),
        body: msg.body.clone(),
        timestamp: msg.timestamp.clone(),
        reply_context: msg.reply_context.clone(),
        category_hint: desk
            .task
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .map(|_| "request".to_string()),
        extracted: json!({
            "phone": extraction.phone,
            "email": extraction.email,
            "summary": extraction.request_summary,
            "desk_task": desk.task,
            "desk_inputs": desk.inputs().iter().map(|k| k.as_str()).collect::<Vec<_>>(),
        }),
        is_historical: verdict.kind == crate::models::SourceKind::Historical,
        novelty_reason: verdict.reason.as_str().to_string(),
    }
}

/// Run every runnable desk across every active office.
pub async fn run_all_desks(state: &AppState) -> Vec<(String, AppResult<IngestStats>)> {
    let mut out = Vec::new();
    let Ok(desks) = office_repo::runnable_desks(&state.db.pool).await else {
        return out;
    };
    for (desk, _office_status) in desks {
        let label = desk.name.clone();
        let result = run_desk(state, &desk).await;
        out.push((label, result));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ChannelType, ReplyContext};
    use crate::office::{DeskStatus, InputKind};

    fn desk() -> DeskRow {
        DeskRow {
            id: "desk-1".into(),
            office_id: "office-1".into(),
            channel_id: Some("ch-1".into()),
            name: "Стол заявок".into(),
            task: Some("разбирать заявки на сайты".into()),
            input_kinds: r#"["message","chat"]"#.into(),
            output_schema: "{}".into(),
            status: "idle".into(),
            last_error: None,
            last_run_at: None,
            processed_count: 0,
            queue_depth: 0,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn msg() -> RawMessage {
        RawMessage {
            external_message_id: "m1".into(),
            external_thread_id: "t1".into(),
            sender_name: "Анна".into(),
            sender_handle: "@anna".into(),
            body: "Нужен сайт, тел +79991234567".into(),
            timestamp: Some("2025-05-12T14:00:00Z".into()),
            reply_context: ReplyContext::new(
                ChannelType::Telegram,
                "accounts/telegram/a.json",
                "t1",
                "m1",
            ),
            fingerprint: None,
        }
    }

    #[test]
    fn normalize_produces_the_director_contract() {
        let verdict = novelty::NoveltyVerdict {
            kind: crate::models::SourceKind::New,
            is_duplicate: false,
            reason: novelty::NoveltyReason::AfterBaseline,
            within_archive_depth: true,
        };
        let payload = normalize(
            &desk(),
            ChannelType::Telegram,
            "accounts/telegram/a.json",
            &msg(),
            &verdict,
            Utc::now(),
        );
        assert_eq!(payload.desk_id, "desk-1");
        assert_eq!(payload.office_id, "office-1");
        assert_eq!(payload.channel_type, "telegram");
        assert_eq!(payload.category_hint.as_deref(), Some("request"));
        assert!(!payload.is_historical);
        assert_eq!(payload.novelty_reason, "after_baseline");
        assert_eq!(payload.extracted["phone"], "+79991234567");
        assert_eq!(payload.extracted["desk_task"], "разбирать заявки на сайты");
    }

    #[test]
    fn normalize_marks_historical_payloads() {
        let verdict = novelty::NoveltyVerdict {
            kind: crate::models::SourceKind::Historical,
            is_duplicate: false,
            reason: novelty::NoveltyReason::FirstSyncInProgress,
            within_archive_depth: true,
        };
        let payload = normalize(
            &desk(),
            ChannelType::Telegram,
            "acc",
            &msg(),
            &verdict,
            Utc::now(),
        );
        assert!(payload.is_historical);
        assert_eq!(payload.novelty_reason, "first_sync_in_progress");
    }

    #[test]
    fn desk_without_a_task_has_no_category_hint() {
        let mut d = desk();
        d.task = None;
        let verdict = novelty::NoveltyVerdict {
            kind: crate::models::SourceKind::New,
            is_duplicate: false,
            reason: novelty::NoveltyReason::AfterBaseline,
            within_archive_depth: true,
        };
        let payload = normalize(
            &d,
            ChannelType::Telegram,
            "acc",
            &msg(),
            &verdict,
            Utc::now(),
        );
        assert!(payload.category_hint.is_none());
    }

    #[test]
    fn desk_row_parses_its_inputs() {
        let d = desk();
        let kinds = d.inputs();
        assert_eq!(kinds, vec![InputKind::Message, InputKind::Chat]);
    }

    #[test]
    fn desk_status_parsing_is_tolerant() {
        assert_eq!(DeskStatus::parse("nonsense"), DeskStatus::Idle);
        assert_eq!(DeskStatus::parse("working"), DeskStatus::Working);
    }
}
