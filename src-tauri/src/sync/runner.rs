// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Sync orchestration: pull from an adapter, feed the pipeline, persist cursors.

use chrono::{Duration, Utc};

use crate::db::repo;
use crate::error::AppResult;
use crate::integrations::AccountContext;
use crate::state::AppState;
use crate::sync::pipeline::{IngestStats, Pipeline};

/// One full sync pass for a single channel account.
pub async fn sync_channel(state: &AppState, channel: &repo::ChannelRow) -> AppResult<IngestStats> {
    let channel_type = channel.channel_type().ok_or_else(|| {
        crate::error::AppError::Internal(format!("unknown channel type {}", channel.type_))
    })?;

    let sync_row = repo::get_sync_state(&state.db.pool, &channel.id).await?;
    let depth_days = sync_row
        .as_ref()
        .map(|r| r.archive_depth_days)
        .unwrap_or(state.settings().await.archive_depth_days);

    // "since" bounds the fetch window; the novelty detector still decides.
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
    if !adapter.capabilities().can_fetch {
        return Err(crate::error::AppError::ChannelUnavailable(format!(
            "{}: канал не поддерживает загрузку сообщений в этой сборке",
            channel.label
        )));
    }

    let batch = match adapter.fetch(&account, since.as_deref(), 200).await {
        Ok(b) => {
            repo::set_channel_status(&state.db.pool, &channel.id, true, None).await?;
            b
        }
        Err(e) => {
            let msg = e.to_string();
            repo::set_channel_status(&state.db.pool, &channel.id, false, Some(&msg)).await?;
            state.events.publish(crate::events::UiEvent::ChannelStatus {
                channel_id: channel.id.clone(),
                online: false,
                error: Some(msg),
            });
            return Err(e);
        }
    };

    // The first completed sync flips first_sync_done (§5.2 rule 5). Everything
    // ingested *during* that first pass was marked historical by the detector.
    let pipeline = Pipeline::new(state);
    let stats = pipeline.ingest_batch(channel, batch.messages, true).await?;

    tracing::info!(
        channel = channel_type.dir(),
        account = %channel.account_ref,
        scanned = stats.scanned,
        new = stats.new_count,
        archive = stats.archive_count,
        duplicates = stats.duplicates,
        "sync finished"
    );

    Ok(stats)
}

/// Sync every active channel once — used by the background scanner.
pub async fn sync_all(state: &AppState) -> Vec<(String, AppResult<IngestStats>)> {
    let mut out = Vec::new();
    let Ok(channels) = repo::list_channels(&state.db.pool).await else {
        return out;
    };
    for channel in channels {
        if channel.is_active == 0 {
            continue;
        }
        let label = channel.display_name.clone();
        let result = sync_channel(state, &channel).await;
        out.push((label, result));
    }
    out
}

/// Is the current moment inside the quiet-hours window (§3, §11)?
pub fn in_quiet_hours(window: Option<&(String, String)>, now: chrono::DateTime<Utc>) -> bool {
    let Some((from, to)) = window else {
        return false;
    };
    let (Some((fh, fm)), Some((th, tm))) = (parse_hhmm(from), parse_hhmm(to)) else {
        return false;
    };
    let minutes = now.hour() * 60 + now.minute();
    let start = fh * 60 + fm;
    let end = th * 60 + tm;

    if start <= end {
        minutes >= start && minutes < end
    } else {
        // Window wraps midnight, e.g. 22:00 → 08:00.
        minutes >= start || minutes < end
    }
}

fn parse_hhmm(s: &str) -> Option<(u32, u32)> {
    let mut parts = s.split(':');
    let h = parts.next().and_then(|p| p.trim().parse::<u32>().ok());
    let m = parts.next().and_then(|p| p.trim().parse::<u32>().ok());
    match (h, m) {
        (Some(h), Some(m)) if h < 24 && m < 60 => Some((h, m)),
        _ => None,
    }
}

use chrono::Timelike;

/// Start the periodic scanner (§7.1 "periodic + event-driven ingest").
///
/// Uses `tauri::async_runtime::spawn` rather than `tokio::spawn` so the task can be
/// started from Tauri's synchronous `setup` hook, where no Tokio context is entered.
pub fn spawn_scanner(state: AppState) {
    tauri::async_runtime::spawn(async move {
        // Small startup delay so the window can paint first.
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        loop {
            let settings = state.settings().await;
            let interval = settings.poll_interval_secs.max(15);

            if !in_quiet_hours(settings.quiet_hours.as_ref(), Utc::now()) {
                // Offices → Director → Desks: the scanner drives desks, and each
                // desk hands its normalized payloads to its office's Director.
                let results = crate::office::desk::run_all_desks(&state).await;
                for (label, result) in results {
                    match result {
                        Ok(stats) => {
                            if stats.new_count > 0 {
                                tracing::info!("стол {label}: {} новых", stats.new_count);
                            }
                        }
                        Err(e) => tracing::warn!("стол {label}: синхронизация не удалась: {e}"),
                    }
                }
            } else {
                tracing::debug!("quiet hours active — skipping scan");
            }

            tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(h: u32, m: u32) -> chrono::DateTime<Utc> {
        chrono::TimeZone::with_ymd_and_hms(&Utc, 2025, 5, 12, h, m, 0).unwrap()
    }

    #[test]
    fn quiet_hours_inside_a_same_day_window() {
        let w = ("09:00".to_string(), "18:00".to_string());
        assert!(in_quiet_hours(Some(&w), utc(10, 0)));
        assert!(!in_quiet_hours(Some(&w), utc(20, 0)));
    }

    #[test]
    fn quiet_hours_across_midnight() {
        let w = ("22:00".to_string(), "08:00".to_string());
        assert!(in_quiet_hours(Some(&w), utc(23, 30)));
        assert!(in_quiet_hours(Some(&w), utc(3, 0)));
        assert!(!in_quiet_hours(Some(&w), utc(12, 0)));
    }

    #[test]
    fn no_window_means_never_quiet() {
        assert!(!in_quiet_hours(None, utc(3, 0)));
    }

    #[test]
    fn malformed_window_is_ignored() {
        let w = ("nonsense".to_string(), "08:00".to_string());
        assert!(!in_quiet_hours(Some(&w), utc(3, 0)));
    }
}
