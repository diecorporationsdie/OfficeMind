// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! HTTP handlers. Each one is a thin adapter over the repositories and services.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::Json;
use chrono::Utc;
use serde_json::{json, Value};

use super::dto::*;
use crate::db::repo::{self, ClientFilter, ClientPatch, ClientSort};
use crate::error::{AppError, AppResult};
use crate::events::UiEvent;
use crate::models::{ChannelType, ReplyContext};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn masking(state_settings: &crate::state::AppSettings) -> bool {
    state_settings.masking_enabled
}

async fn build_channel_dto(
    _state: &AppState,
    row: repo::ChannelRow,
    counts: &std::collections::HashMap<String, (i64, i64, i64)>,
    sync: Option<&repo::SyncStateRow>,
) -> ChannelDto {
    let channel_type = row.channel_type();
    let (new_count, archive_count, unseen_count) =
        counts.get(&row.id).copied().unwrap_or((0, 0, 0));
    let has_credentials = crate::secrets::load_channel_credentials(&row.id)
        .map(|c| {
            c.login.is_some() || c.token.is_some() || c.password.is_some() || !c.extra.is_empty()
        })
        .unwrap_or(false);

    ChannelDto {
        id: row.id.clone(),
        channel_type: channel_type
            .map(ChannelType::dir)
            .unwrap_or("telegram")
            .to_string(),
        label: channel_type
            .map(ChannelType::label)
            .unwrap_or("Канал")
            .to_string(),
        account_ref: row.account_ref.clone(),
        display_name: row.display_name.clone(),
        handle: row.handle.clone(),
        icon: channel_type
            .map(ChannelType::icon)
            .unwrap_or("💬")
            .to_string(),
        is_active: row.is_active == 1,
        online: row.online == 1,
        last_error: row.last_error.clone(),
        new_count,
        archive_count,
        unseen_count,
        has_credentials,
        baseline_ts: sync.and_then(|s| s.baseline_ts).map(|d| d.to_rfc3339()),
        first_sync_done: sync.map(|s| s.first_sync_done == 1).unwrap_or(false),
        archive_depth_days: sync.map(|s| s.archive_depth_days).unwrap_or(30),
        last_scan_at: sync.and_then(|s| s.last_scan_at).map(|d| d.to_rfc3339()),
    }
}

async fn counts_map(
    state: &AppState,
) -> AppResult<std::collections::HashMap<String, (i64, i64, i64)>> {
    let rows = repo::channel_novelty_counts(&state.db.pool).await?;
    Ok(rows
        .into_iter()
        .map(|(id, new, arch, unseen)| (id, (new, arch, unseen)))
        .collect())
}

async fn sync_map(
    state: &AppState,
) -> AppResult<std::collections::HashMap<String, repo::SyncStateRow>> {
    let rows: Vec<repo::SyncStateRow> = sqlx::query_as(
        "SELECT id, channel_id, account_ref, baseline_ts, baseline_external_id, first_sync_done,
                last_seen_external_id, last_seen_ts, archive_depth_days, last_scan_at, updated_at
         FROM sync_state",
    )
    .fetch_all(&state.db.pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.channel_id.clone(), r))
        .collect())
}

// ---------------------------------------------------------------------------
// meta
// ---------------------------------------------------------------------------

pub async fn bootstrap(State(state): State<AppState>) -> AppResult<Json<BootstrapDto>> {
    let settings = state.settings().await;
    let stats = repo::global_stats(&state.db.pool).await?;
    let channels = repo::list_channels(&state.db.pool).await?;
    let counts = counts_map(&state).await?;
    let syncs = sync_map(&state).await?;

    let mut channel_dtos = Vec::with_capacity(channels.len());
    for row in channels {
        let sync = syncs.get(&row.id);
        channel_dtos.push(build_channel_dto(&state, row, &counts, sync).await);
    }

    let sync_states = syncs
        .values()
        .map(|s| {
            let counts = counts.get(&s.channel_id).copied().unwrap_or((0, 0, 0));
            SyncStateDto {
                channel_id: s.channel_id.clone(),
                channel_type: String::new(),
                display_name: String::new(),
                baseline_ts: s.baseline_ts.map(|d| d.to_rfc3339()),
                first_sync_done: s.first_sync_done == 1,
                archive_depth_days: s.archive_depth_days,
                last_scan_at: s.last_scan_at.map(|d| d.to_rfc3339()),
                last_seen_ts: s.last_seen_ts.map(|d| d.to_rfc3339()),
                new_count: counts.0,
                archive_count: counts.1,
            }
        })
        .collect();

    let ai_key_masked = crate::secrets::load_ai_key()
        .ok()
        .flatten()
        .map(|k| crate::secrets::mask(&k));

    // Offices → Director → Desks (§ v1.3).
    let offices = super::office_routes::list_offices(State(state.clone()))
        .await?
        .0;

    Ok(Json(BootstrapDto {
        version: env!("CARGO_PKG_VERSION").to_string(),
        api_base: String::new(),
        token: String::new(),
        accounts_dir: state.accounts_dir.display().to_string(),
        db_path: state.db_path.display().to_string(),
        ai_enabled: state.ai_is_enabled().await,
        ai_key_masked,
        settings,
        stats,
        channels: channel_dtos,
        sync_states,
        authors: AuthorsDto::default(),
        offices,
    }))
}

pub async fn stats(State(state): State<AppState>) -> AppResult<Json<repo::GlobalStats>> {
    Ok(Json(repo::global_stats(&state.db.pool).await?))
}

// ---------------------------------------------------------------------------
// settings
// ---------------------------------------------------------------------------

pub async fn get_settings(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let settings = state.settings().await;
    Ok(Json(json!({
        "settings": settings,
        "ai_enabled": state.ai_is_enabled().await,
        "ai_key_masked": crate::secrets::load_ai_key().ok().flatten().map(|k| crate::secrets::mask(&k)),
    })))
}

pub async fn put_settings(
    State(state): State<AppState>,
    Json(body): Json<crate::state::AppSettings>,
) -> AppResult<Json<Value>> {
    let saved = state.update_settings(body).await?;
    Ok(Json(json!({ "ok": true, "settings": saved })))
}

pub async fn put_ai_key(
    State(state): State<AppState>,
    Json(body): Json<AiKeyBody>,
) -> AppResult<Json<Value>> {
    let key = body.key.trim();
    if key.is_empty() {
        return Err(AppError::BadRequest("API key не может быть пустым".into()));
    }
    crate::secrets::store_ai_key(key)?;
    state.refresh_ai_client().await?;
    let enabled = state.ai_is_enabled().await;
    state.events.publish(UiEvent::ModeChanged {
        ai_enabled: enabled,
    });
    Ok(Json(json!({
        "ok": true,
        "ai_enabled": enabled,
        "masked": crate::secrets::mask(key),
    })))
}

pub async fn delete_ai_key(State(state): State<AppState>) -> AppResult<Json<Value>> {
    crate::secrets::store_ai_key("")?;
    state.refresh_ai_client().await?;
    state
        .events
        .publish(UiEvent::ModeChanged { ai_enabled: false });
    Ok(Json(json!({ "ok": true, "ai_enabled": false })))
}

pub async fn masked_ai_key(State(_state): State<AppState>) -> AppResult<Json<Value>> {
    let masked = crate::secrets::load_ai_key()
        .ok()
        .flatten()
        .map(|k| crate::secrets::mask(&k));
    Ok(Json(json!({ "masked": masked })))
}

/// «Проверить ключ» — ping chat/completions (§3).
pub async fn test_ai_key(
    State(state): State<AppState>,
    body: Option<Json<AiKeyBody>>,
) -> AppResult<Json<Value>> {
    let settings = state.ai_settings().await;

    // Test the key from the request if given, otherwise the stored one.
    let client = match body.and_then(|Json(b)| {
        let k = b.key.trim().to_string();
        (!k.is_empty()).then_some(k)
    }) {
        Some(key) => crate::agent::DeepSeekClient::new(key, settings)?,
        None => match state.ai_client().await {
            Some(c) => (*c).clone(),
            None => {
                return Err(AppError::BadRequest(
                    "DeepSeek не подключён — сохраните API key в настройках".into(),
                ))
            }
        },
    };

    match client.ping().await {
        Ok(reply) => Ok(Json(json!({
            "ok": true,
            "model": client.settings().model,
            "reply": crate::agent::deepseek::truncate(&reply, 80),
        }))),
        Err(e) => Ok(Json(json!({ "ok": false, "error": e.to_string() }))),
    }
}

pub async fn storage_info(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let db_size = crate::db::Db::file_size(&state.db_path).await;
    let mut accounts_size = 0u64;
    if let Ok(entries) = walk_size(&state.accounts_dir) {
        accounts_size = entries;
    }
    Ok(Json(json!({
        "accounts_dir": state.accounts_dir.display().to_string(),
        "db_path": state.db_path.display().to_string(),
        "db_size": db_size,
        "accounts_size": accounts_size,
    })))
}

fn walk_size(dir: &std::path::Path) -> std::io::Result<u64> {
    let mut total = 0u64;
    if !dir.exists() {
        return Ok(0);
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_dir() {
            total += walk_size(&entry.path())?;
        } else {
            total += meta.len();
        }
    }
    Ok(total)
}

pub async fn clear_cache(State(state): State<AppState>) -> AppResult<Json<Value>> {
    repo::clear_cache(&state.db.pool).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn erase_all_data(State(state): State<AppState>) -> AppResult<Json<Value>> {
    repo::erase_all(&state.db.pool).await?;
    let _ = crate::secrets::store_ai_key("");
    // Remove session files but keep the five directories.
    if let Ok(entries) = std::fs::read_dir(&state.accounts_dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                if let Ok(inner) = std::fs::read_dir(entry.path()) {
                    for f in inner.flatten() {
                        let _ = std::fs::remove_file(f.path());
                    }
                }
            }
        }
    }
    state.refresh_ai_client().await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn export_crm(
    State(state): State<AppState>,
    Query(q): Query<ListClientsQuery>,
) -> AppResult<impl IntoResponse> {
    let filter = ClientFilter::parse(q.filter.as_deref().unwrap_or("all"));
    let rows = repo::list_clients(
        &state.db.pool,
        filter,
        q.q.as_deref(),
        ClientSort::Alpha,
        10_000,
        0,
    )
    .await?;
    let clients: Vec<ClientDto> = rows
        .into_iter()
        .map(|r| ClientDto::from_row(r, false))
        .collect();

    let csv = if q.sort.as_deref() == Some("csv") {
        let mut out = String::from("id,name,phone,email,company,city,status,priority,apps\n");
        for c in &clients {
            out.push_str(&format!(
                "{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{},{},{}\n",
                c.id,
                c.name.replace('"', "\"\""),
                c.phone.clone().unwrap_or_default(),
                c.email.clone().unwrap_or_default(),
                c.company.clone().unwrap_or_default(),
                c.city.clone().unwrap_or_default(),
                c.status,
                c.priority,
                c.app_count
            ));
        }
        out
    } else {
        serde_json::to_string_pretty(&clients)?
    };

    Ok((
        [(
            axum::http::header::CONTENT_TYPE,
            "application/json; charset=utf-8",
        )],
        csv,
    ))
}

// ---------------------------------------------------------------------------
// channels
// ---------------------------------------------------------------------------

pub async fn list_channels(State(state): State<AppState>) -> AppResult<Json<Vec<ChannelDto>>> {
    let channels = repo::list_channels(&state.db.pool).await?;
    let counts = counts_map(&state).await?;
    let syncs = sync_map(&state).await?;
    let mut out = Vec::with_capacity(channels.len());
    for row in channels {
        let sync = syncs.get(&row.id);
        out.push(build_channel_dto(&state, row, &counts, sync).await);
    }
    Ok(Json(out))
}

pub async fn create_channel(
    State(state): State<AppState>,
    Json(body): Json<CreateChannelBody>,
) -> AppResult<Json<ChannelDto>> {
    let channel_type = ChannelType::parse(&body.channel_type).ok_or_else(|| {
        AppError::BadRequest(format!("неизвестный канал '{}'", body.channel_type))
    })?;

    let account_file = match body.account_file {
        Some(f) if !f.trim().is_empty() => f,
        _ => format!(
            "{}-{}.json",
            channel_type.dir(),
            Utc::now().format("%Y%m%d-%H%M%S")
        ),
    };

    let dir = state.accounts_dir.join(channel_type.dir());
    std::fs::create_dir_all(&dir)?;
    let account_ref = dir.join(&account_file).display().to_string();

    let row = repo::insert_channel(
        &state.db.pool,
        channel_type,
        &account_ref,
        &body.display_name,
        body.handle.as_deref(),
    )
    .await?;

    // Metadata file next to the executable — never the secret itself (§10).
    let key_ref = crate::secrets::channel_key_ref(&row.id);
    let meta = crate::integrations::AccountFile {
        channel: channel_type.dir().to_string(),
        account_ref: account_ref.clone(),
        display_name: body.display_name.clone(),
        handle: body.handle.clone(),
        key_ref: key_ref.clone(),
        created_at: Utc::now().to_rfc3339(),
        note: None,
    };
    if let Ok(text) = serde_json::to_string_pretty(&meta) {
        let _ = std::fs::write(&account_ref, text);
    }

    let creds = crate::integrations::AccountCredentials {
        login: body.login,
        password: body.password,
        token: body.token,
        api_id: body.api_id,
        api_hash: body.api_hash,
        phone: body.phone,
        ..Default::default()
    };
    crate::secrets::store_channel_credentials(&row.id, &creds)?;

    // Pin the baseline at connect time (§5.1).
    let settings = state.settings().await;
    repo::upsert_sync_state(
        &state.db.pool,
        &row.id,
        &account_ref,
        Some(Utc::now()),
        false,
        None,
        None,
        settings.archive_depth_days,
        None,
    )
    .await?;

    let counts = counts_map(&state).await?;
    let syncs = sync_map(&state).await?;
    let dto = build_channel_dto(
        &state,
        row,
        &counts,
        syncs.get(&syncs.keys().next().cloned().unwrap_or_default()),
    )
    .await;
    Ok(Json(dto))
}

pub async fn patch_channel(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ChannelPatchBody>,
) -> AppResult<Json<ChannelDto>> {
    let row = repo::get_channel(&state.db.pool, &id).await?;
    if let Some(active) = body.is_active {
        repo::set_channel_active(&state.db.pool, &id, active).await?;
    }
    if let Some(name) = body.display_name.as_deref() {
        sqlx::query("UPDATE channels SET display_name = ? WHERE id = ?")
            .bind(name)
            .bind(&id)
            .execute(&state.db.pool)
            .await?;
    }
    let updated = repo::get_channel(&state.db.pool, &row.id).await?;
    let counts = counts_map(&state).await?;
    let syncs = sync_map(&state).await?;
    Ok(Json(
        build_channel_dto(&state, updated, &counts, syncs.get(&row.id)).await,
    ))
}

pub async fn delete_channel(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let row = repo::get_channel(&state.db.pool, &id).await?;
    repo::delete_channel(&state.db.pool, &id).await?;
    let _ = crate::secrets::delete(&crate::secrets::channel_key_ref(&id));
    // Remove the session metadata file, but never the directory itself.
    let path = std::path::PathBuf::from(&row.account_ref);
    if path.is_file() {
        let _ = std::fs::remove_file(path);
    }
    Ok(Json(json!({ "ok": true })))
}

pub async fn check_channel(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let row = repo::get_channel(&state.db.pool, &id).await?;
    let channel_type = row
        .channel_type()
        .ok_or_else(|| AppError::Internal("unknown channel type".into()))?;
    let credentials = crate::secrets::load_channel_credentials(&row.id)?;
    let account = crate::integrations::AccountContext {
        channel_id: row.id.clone(),
        account_ref: row.account_ref.clone(),
        credentials,
    };
    let adapter = crate::integrations::adapter_for(channel_type);
    match adapter.check(&account).await {
        Ok(()) => {
            repo::set_channel_status(&state.db.pool, &row.id, true, None).await?;
            state.events.publish(UiEvent::ChannelStatus {
                channel_id: row.id.clone(),
                online: true,
                error: None,
            });
            Ok(Json(json!({ "ok": true, "online": true })))
        }
        Err(e) => {
            let msg = e.to_string();
            repo::set_channel_status(&state.db.pool, &row.id, false, Some(&msg)).await?;
            state.events.publish(UiEvent::ChannelStatus {
                channel_id: row.id.clone(),
                online: false,
                error: Some(msg.clone()),
            });
            Ok(Json(json!({ "ok": false, "online": false, "error": msg })))
        }
    }
}

pub async fn sync_channel(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let row = repo::get_channel(&state.db.pool, &id).await?;
    let stats = crate::sync::runner::sync_channel(&state, &row).await?;
    Ok(Json(json!(stats)))
}

pub async fn scan_all(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let channels = repo::list_channels(&state.db.pool).await?;
    let mut total = crate::sync::pipeline::IngestStats::default();
    let mut errors = Vec::new();
    for channel in channels {
        if channel.is_active == 0 {
            continue;
        }
        match crate::sync::runner::sync_channel(&state, &channel).await {
            Ok(s) => {
                total.scanned += s.scanned;
                total.new_count += s.new_count;
                total.archive_count += s.archive_count;
                total.duplicates += s.duplicates;
                total.skipped_depth += s.skipped_depth;
                errors.extend(s.errors);
            }
            Err(e) => errors.push(format!("{}: {e}", channel.display_name)),
        }
    }
    total.errors = errors;
    Ok(Json(json!(total)))
}

pub async fn import_channel_files(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ImportBody>,
) -> AppResult<Json<Value>> {
    let row = repo::get_channel(&state.db.pool, &id).await?;
    let channel_type = row
        .channel_type()
        .ok_or_else(|| AppError::Internal("unknown channel type".into()))?;
    let dir = state.accounts_dir.join(channel_type.dir());
    std::fs::create_dir_all(&dir)?;

    let mut imported = Vec::new();
    for file in body.files {
        // Never allow path traversal out of accounts/<channel>/.
        let name = std::path::Path::new(&file)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| AppError::BadRequest(format!("некорректное имя файла '{file}'")))?;
        let source = dir.join(name);
        if !source.exists() {
            imported.push(json!({ "file": name, "ok": false, "error": "файл не найден" }));
            continue;
        }
        let bytes = std::fs::read(&source)?;
        imported.push(json!({
            "file": name,
            "ok": true,
            "bytes": bytes.len(),
            "channel": channel_type.dir(),
        }));
    }

    // Importing sessions re-pins the baseline for the account (§5.1).
    repo::upsert_sync_state(
        &state.db.pool,
        &row.id,
        &row.account_ref,
        Some(Utc::now()),
        false,
        None,
        None,
        state.settings().await.archive_depth_days,
        None,
    )
    .await?;

    Ok(Json(json!({ "ok": true, "imported": imported })))
}

pub async fn open_channel_folder(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let row = repo::get_channel(&state.db.pool, &id).await?;
    let channel_type = row
        .channel_type()
        .ok_or_else(|| AppError::Internal("unknown channel type".into()))?;
    let dir = state.accounts_dir.join(channel_type.dir());
    Ok(Json(
        json!({ "path": dir.display().to_string(), "exists": dir.exists() }),
    ))
}

// ---------------------------------------------------------------------------
// sync
// ---------------------------------------------------------------------------

pub async fn sync_states(State(state): State<AppState>) -> AppResult<Json<Vec<SyncStateDto>>> {
    let channels = repo::list_channels(&state.db.pool).await?;
    let counts = counts_map(&state).await?;
    let syncs = sync_map(&state).await?;
    let mut out = Vec::new();
    for ch in channels {
        let sync = syncs.get(&ch.id);
        let (new_count, archive_count, _) = counts.get(&ch.id).copied().unwrap_or((0, 0, 0));
        out.push(SyncStateDto {
            channel_id: ch.id.clone(),
            channel_type: ch.type_.clone(),
            display_name: ch.display_name.clone(),
            baseline_ts: sync.and_then(|s| s.baseline_ts).map(|d| d.to_rfc3339()),
            first_sync_done: sync.map(|s| s.first_sync_done == 1).unwrap_or(false),
            archive_depth_days: sync.map(|s| s.archive_depth_days).unwrap_or(30),
            last_scan_at: sync.and_then(|s| s.last_scan_at).map(|d| d.to_rfc3339()),
            last_seen_ts: sync.and_then(|s| s.last_seen_ts).map(|d| d.to_rfc3339()),
            new_count,
            archive_count,
        });
    }
    Ok(Json(out))
}

/// «Сдвинуть точку старта в сейчас» (§5.7).
pub async fn shift_baseline(
    State(state): State<AppState>,
    Json(body): Json<ShiftBaselineBody>,
) -> AppResult<Json<Value>> {
    let channels = repo::list_channels(&state.db.pool).await?;
    let mut shifted = 0usize;
    for ch in channels {
        if let Some(target) = body.channel_id.as_deref() {
            if ch.id != target {
                continue;
            }
        }
        repo::shift_baseline_now(&state.db.pool, &ch.id).await?;
        // Everything currently marked "new" becomes archive.
        sqlx::query(
            "UPDATE applications SET is_historical = 1, is_new = 0, is_unseen = 0,
                    source_kind = 'historical', status = 'archive', updated_at = ?
             WHERE channel_id = ?",
        )
        .bind(Utc::now())
        .bind(&ch.id)
        .execute(&state.db.pool)
        .await?;
        shifted += 1;
    }
    Ok(Json(json!({ "ok": true, "shifted": shifted })))
}

/// «Пересобрать с AI» (§5.7): re-run classification over stored messages.
pub async fn reprocess_with_ai(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let Some(client) = state.ai_client().await else {
        return Err(AppError::BadRequest(
            "DeepSeek не подключён — пересборка недоступна в ручном режиме".into(),
        ));
    };

    let apps: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT id, raw_text, is_historical FROM applications WHERE is_manual = 0 LIMIT 2000",
    )
    .fetch_all(&state.db.pool)
    .await?;

    let mut updated = 0usize;
    let mut failed = 0usize;
    for (id, text, historical) in apps {
        let started = std::time::Instant::now();
        match client.classify(&text, historical == 1).await {
            Ok(v) => {
                let category = v.get("category").and_then(Value::as_str);
                let urgency = v.get("urgency").and_then(Value::as_str);
                let confidence = v.get("confidence").and_then(Value::as_f64);
                repo::set_application_ai(&state.db.pool, &id, category, urgency, None, confidence)
                    .await?;
                let _ = repo::insert_ai_log(
                    &state.db.pool,
                    Some(&id),
                    "reprocess",
                    None,
                    Some(&v),
                    true,
                    None,
                    started.elapsed().as_millis() as i64,
                )
                .await;
                updated += 1;
            }
            Err(e) => {
                failed += 1;
                let _ = repo::insert_ai_log(
                    &state.db.pool,
                    Some(&id),
                    "reprocess",
                    None,
                    None,
                    false,
                    Some(&e.to_string()),
                    started.elapsed().as_millis() as i64,
                )
                .await;
            }
        }
    }
    Ok(Json(
        json!({ "ok": true, "updated": updated, "failed": failed }),
    ))
}

// ---------------------------------------------------------------------------
// CRM
// ---------------------------------------------------------------------------

pub async fn list_clients(
    State(state): State<AppState>,
    Query(q): Query<ListClientsQuery>,
) -> AppResult<Json<Value>> {
    let filter = ClientFilter::parse(q.filter.as_deref().unwrap_or("all_new"));
    let sort = ClientSort::parse(q.sort.as_deref().unwrap_or("activity"));
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);
    let masking = masking(&state.settings().await);

    let rows =
        repo::list_clients(&state.db.pool, filter, q.q.as_deref(), sort, limit, offset).await?;
    let total = repo::count_clients(&state.db.pool, filter).await?;
    let clients: Vec<ClientDto> = rows
        .into_iter()
        .map(|r| ClientDto::from_row(r, masking))
        .collect();

    Ok(Json(json!({
        "clients": clients,
        "total": total,
        "limit": limit,
        "offset": offset,
    })))
}

pub async fn get_client(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let masking = masking(&state.settings().await);
    let row = repo::get_client(&state.db.pool, &id).await?;
    let client = ClientDto::from_client_row(row, masking);

    let apps = repo::list_client_applications(&state.db.pool, &id).await?;
    let mut app_dtos = Vec::with_capacity(apps.len());
    for app in apps {
        let channel = repo::get_channel(&state.db.pool, &app.channel_id)
            .await
            .ok();
        let outgoing = repo::list_application_messages(&state.db.pool, &app.id).await?;
        let ctx: Option<ReplyContext> = serde_json::from_str(&app.reply_context_json).ok();
        let has_draft = match &ctx {
            Some(c) => repo::get_draft(&state.db.pool, &app.id, &c.channel, &c.account_ref)
                .await?
                .is_some(),
            None => false,
        };
        app_dtos.push(ApplicationDto::build(
            app,
            channel.as_ref(),
            outgoing,
            has_draft,
        ));
    }

    let merge_log = repo::list_merge_log(&state.db.pool, &id).await?;
    let drafts = repo::list_drafts_for_client(&state.db.pool, &id).await?;

    Ok(Json(json!({
        "client": client,
        "applications": app_dtos,
        "merge_log": merge_log.iter().map(|m| json!({
            "id": m.id,
            "method": m.method,
            "score": m.score,
            "reason": m.reason,
            "created_at": m.created_at.to_rfc3339(),
            "application_ids": serde_json::from_str::<Value>(&m.application_ids_json).unwrap_or(json!([])),
        })).collect::<Vec<_>>(),
        "drafts": drafts.iter().map(|d| json!({
            "id": d.id,
            "application_id": d.application_id,
            "channel_type": d.channel_type,
            "account_ref": d.account_ref,
            "body": d.body,
            "updated_at": d.updated_at.to_rfc3339(),
        })).collect::<Vec<_>>(),
    })))
}

pub async fn patch_client(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ClientPatchBody>,
) -> AppResult<Json<Value>> {
    let tags_json = match body.tags {
        Some(t) => Some(serde_json::to_string(&t)?),
        None => None,
    };
    let row = repo::patch_client(
        &state.db.pool,
        &id,
        ClientPatch {
            name: body.name.as_deref(),
            phone: body.phone.as_deref(),
            email: body.email.as_deref(),
            company: body.company.as_deref(),
            city: body.city.as_deref(),
            status: body.status.as_deref(),
            priority: body.priority.as_deref(),
            responsible: body.responsible.as_deref(),
            source: body.source.as_deref(),
            tags: tags_json.as_deref(),
        },
    )
    .await?;
    let masking = masking(&state.settings().await);
    Ok(Json(json!(ClientDto::from_client_row(row, masking))))
}

pub async fn mark_client_seen(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    repo::mark_client_seen(&state.db.pool, &id).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn client_merge_log(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let rows = repo::list_merge_log(&state.db.pool, &id).await?;
    Ok(Json(json!(rows
        .iter()
        .map(|m| json!({
            "id": m.id,
            "method": m.method,
            "score": m.score,
            "reason": m.reason,
            "created_at": m.created_at.to_rfc3339(),
        }))
        .collect::<Vec<_>>())))
}

/// Manual merge of two clients (§7.3 «Объединить?»).
pub async fn merge_clients(
    State(state): State<AppState>,
    Path(target_id): Path<String>,
    Json(body): Json<MergeBody>,
) -> AppResult<Json<Value>> {
    if target_id == body.source_client_id {
        return Err(AppError::BadRequest(
            "нельзя склеить клиента с самим собой".into(),
        ));
    }
    let target = repo::get_client(&state.db.pool, &target_id).await?;
    let source = repo::get_client(&state.db.pool, &body.source_client_id).await?;

    let source_apps = repo::list_client_applications(&state.db.pool, &source.id).await?;
    let mut moved_ids = Vec::new();
    for app in &source_apps {
        repo::move_application_to_client(&state.db.pool, &app.id, &target.id).await?;
        moved_ids.push(app.id.clone());
    }

    let all_apps = repo::list_client_applications(&state.db.pool, &target.id).await?;
    let all_ids: Vec<String> = all_apps.iter().map(|a| a.id.clone()).collect();

    let mut channels: Vec<String> = Vec::new();
    for app in &all_apps {
        if let Ok(ch) = repo::get_channel(&state.db.pool, &app.channel_id).await {
            channels.push(ch.type_);
        }
    }
    channels.sort();
    channels.dedup();

    let group = uuid::Uuid::new_v4().to_string();
    repo::set_client_merged(
        &state.db.pool,
        &target.id,
        all_ids.len() > 1 || channels.len() > 1,
        &all_ids,
        &channels,
        Some(&group),
    )
    .await?;
    for app in &all_apps {
        repo::set_application_merge(&state.db.pool, &app.id, true, Some(&group)).await?;
    }
    repo::insert_merge_log(
        &state.db.pool,
        &target.id,
        &all_ids,
        "manual",
        None,
        Some(&format!("объединено вручную с «{}»", source.name)),
    )
    .await?;

    // The source client is emptied of applications; keep the row for the audit trail.
    repo::set_client_merged(&state.db.pool, &source.id, false, &[], &[], None).await?;

    state.events.publish(UiEvent::Merged {
        client_id: target.id.clone(),
        client_name: target.name.clone(),
        channels: channels.clone(),
        count: all_ids.len() as i64,
    });

    Ok(Json(json!({
        "ok": true,
        "client_id": target.id,
        "moved": moved_ids,
        "channels": channels,
    })))
}

// ---------------------------------------------------------------------------
// applications
// ---------------------------------------------------------------------------

pub async fn get_application(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let app = repo::get_application(&state.db.pool, &id).await?;
    let channel = repo::get_channel(&state.db.pool, &app.channel_id)
        .await
        .ok();
    let outgoing = repo::list_application_messages(&state.db.pool, &id).await?;
    let ctx: Option<ReplyContext> = serde_json::from_str(&app.reply_context_json).ok();
    let has_draft = match &ctx {
        Some(c) => repo::get_draft(&state.db.pool, &app.id, &c.channel, &c.account_ref)
            .await?
            .is_some(),
        None => false,
    };
    let dto = ApplicationDto::build(app, channel.as_ref(), outgoing, has_draft);
    Ok(Json(json!(dto)))
}

pub async fn patch_application(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ApplicationPatchBody>,
) -> AppResult<Json<Value>> {
    if let Some(status) = body.status.as_deref() {
        repo::set_application_status(&state.db.pool, &id, status).await?;
    }
    if body.urgency.is_some() || body.category.is_some() {
        repo::set_application_ai(
            &state.db.pool,
            &id,
            body.category.as_deref(),
            body.urgency.as_deref(),
            None,
            None,
        )
        .await?;
    }
    let app = repo::get_application(&state.db.pool, &id).await?;
    let channel = repo::get_channel(&state.db.pool, &app.channel_id)
        .await
        .ok();
    let outgoing = repo::list_application_messages(&state.db.pool, &id).await?;
    Ok(Json(json!(ApplicationDto::build(
        app,
        channel.as_ref(),
        outgoing,
        false
    ))))
}

/// «Пометить как новое / архивное» (§5.7).
pub async fn set_application_novelty(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<NoveltyBody>,
) -> AppResult<Json<Value>> {
    let historical = match body.kind.as_str() {
        "historical" | "archive" => true,
        "new" => false,
        other => {
            return Err(AppError::BadRequest(format!(
                "неизвестный тип '{other}': ожидается new или historical"
            )))
        }
    };
    repo::set_application_novelty(
        &state.db.pool,
        &id,
        historical,
        !historical,
        if historical { "historical" } else { "new" },
        true,
    )
    .await?;
    let app = repo::get_application(&state.db.pool, &id).await?;
    let channel = repo::get_channel(&state.db.pool, &app.channel_id)
        .await
        .ok();
    let outgoing = repo::list_application_messages(&state.db.pool, &id).await?;
    Ok(Json(json!(ApplicationDto::build(
        app,
        channel.as_ref(),
        outgoing,
        false
    ))))
}

pub async fn application_sources(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let sources = repo::list_application_sources(&state.db.pool, &id).await?;
    Ok(Json(json!(sources)))
}

pub async fn application_ai_log(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    Ok(Json(json!(repo::list_ai_log(&state.db.pool, &id).await?)))
}

pub async fn application_messages(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let rows = repo::list_application_messages(&state.db.pool, &id).await?;
    let dtos: Vec<MessageOutDto> = rows.into_iter().map(MessageOutDto::from).collect();
    Ok(Json(json!(dtos)))
}

/// The composer header data (§6.2): where the reply will go, and through which account.
pub async fn reply_context(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let app = repo::get_application(&state.db.pool, &id).await?;
    let (channel, ctx, _) = crate::outbound::resolve_context(&state, &id, None).await?;
    let channel_type = channel.channel_type();

    // Channels available for an explicit switch when the client is merged (§5.6).
    let mut options = Vec::new();
    let apps = repo::list_client_applications(&state.db.pool, &app.client_id).await?;
    for other in apps {
        let ch = repo::get_channel(&state.db.pool, &other.channel_id).await?;
        let ctx = other.reply_context()?;
        options.push(json!({
            "application_id": other.id,
            "channel_type": ch.type_,
            "channel_label": ch.channel_type().map(ChannelType::label).unwrap_or("Канал"),
            "account_ref": ch.account_ref,
            "account_label": ctx.account_label,
            "recipient": ctx.recipient,
            "is_historical": other.is_historical == 1,
        }));
    }

    Ok(Json(json!({
        "application_id": app.id,
        "channel_type": channel_type.map(ChannelType::dir).unwrap_or("telegram"),
        "channel_label": channel_type.map(ChannelType::label).unwrap_or("Канал"),
        "channel_icon": channel_type.map(ChannelType::icon).unwrap_or("💬"),
        "account_ref": ctx.account_ref,
        "account_label": ctx.account_label,
        "recipient": ctx.recipient,
        "external_thread_id": ctx.external_thread_id,
        "reply_to_external_id": ctx.reply_to_external_id,
        "is_historical": app.is_historical == 1,
        "channel_online": channel.online == 1,
        "channel_active": channel.is_active == 1,
        "options": options,
    })))
}

/// «✨ Предложить ответ» (§6.5) — AI drafts, the user sends.
pub async fn suggest_reply(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let Some(client) = state.ai_client().await else {
        return Err(AppError::BadRequest(
            "DeepSeek не подключён — кнопка «Предложить ответ» доступна только в режиме AI".into(),
        ));
    };
    let app = repo::get_application(&state.db.pool, &id).await?;
    let client_name = repo::get_client(&state.db.pool, &app.client_id).await?.name;

    let context = format!(
        "Клиент: {client_name}\nКанал: {}\nОбращение: {}",
        app.sender_handle.clone().unwrap_or_default(),
        app.raw_text
    );
    let draft = client.suggest_reply(&context).await?;
    Ok(Json(json!({ "ok": true, "draft": draft })))
}

// ---------------------------------------------------------------------------
// drafts
// ---------------------------------------------------------------------------

pub async fn save_draft(
    State(state): State<AppState>,
    Json(body): Json<DraftBody>,
) -> AppResult<Json<Value>> {
    let row = repo::upsert_draft(
        &state.db.pool,
        &body.application_id,
        &body.channel_type,
        &body.account_ref,
        &body.body,
    )
    .await?;
    Ok(Json(json!({
        "ok": true,
        "id": row.id,
        "updated_at": row.updated_at.to_rfc3339(),
    })))
}

pub async fn delete_draft(
    State(state): State<AppState>,
    Json(body): Json<DraftBody>,
) -> AppResult<Json<Value>> {
    repo::upsert_draft(
        &state.db.pool,
        &body.application_id,
        &body.channel_type,
        &body.account_ref,
        "",
    )
    .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn client_drafts(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let rows = repo::list_drafts_for_client(&state.db.pool, &id).await?;
    Ok(Json(json!(rows
        .iter()
        .map(|d| json!({
            "id": d.id,
            "application_id": d.application_id,
            "channel_type": d.channel_type,
            "account_ref": d.account_ref,
            "body": d.body,
            "updated_at": d.updated_at.to_rfc3339(),
        }))
        .collect::<Vec<_>>())))
}

// ---------------------------------------------------------------------------
// outbound
// ---------------------------------------------------------------------------

pub async fn send_reply(
    State(state): State<AppState>,
    Json(body): Json<SendReplyBody>,
) -> AppResult<Json<Value>> {
    let outcome = crate::outbound::send(
        &state,
        &body.application_id,
        &body.body,
        &body.attachments,
        body.override_channel.as_deref(),
    )
    .await?;
    Ok(Json(json!(outcome)))
}

pub async fn retry_reply(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let outcome = crate::outbound::retry(&state, &id).await?;
    Ok(Json(json!(outcome)))
}

// ---------------------------------------------------------------------------
// inbox (manual mode)
// ---------------------------------------------------------------------------

pub async fn list_inbox(State(state): State<AppState>) -> AppResult<Json<Vec<InboxItemDto>>> {
    let rows = repo::list_unlinked_messages(&state.db.pool, 100).await?;
    let mut out = Vec::new();
    for row in rows {
        let channel = repo::get_channel(&state.db.pool, &row.channel_id)
            .await
            .ok();
        out.push(InboxItemDto {
            id: row.id,
            channel_id: row.channel_id,
            channel_type: channel
                .as_ref()
                .and_then(repo::ChannelRow::channel_type)
                .map(ChannelType::dir)
                .unwrap_or("telegram")
                .to_string(),
            sender_name: row.sender_name,
            sender_handle: row.sender_handle,
            body: row.body,
            received_at: row.received_at.map(|d| d.to_rfc3339()),
            is_historical: row.is_historical == 1,
            is_new: row.is_new == 1,
        });
    }
    Ok(Json(out))
}

/// «➕ Создать заявку из сообщения» (§7.2).
pub async fn promote_inbox(
    State(state): State<AppState>,
    Json(body): Json<PromoteBody>,
) -> AppResult<Json<Value>> {
    let raw = repo::get_raw_message(&state.db.pool, &body.raw_message_id).await?;
    let ctx: ReplyContext = serde_json::from_str(&raw.reply_context_json)
        .map_err(|e| AppError::Internal(format!("broken reply context: {e}")))?;
    let channel = repo::get_channel(&state.db.pool, &raw.channel_id).await?;

    let name = raw
        .sender_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| raw.sender_handle.clone())
        .unwrap_or_else(|| "Без имени".to_string());

    let extraction = crate::agent::heuristic_extract(
        &raw.body,
        raw.sender_name.as_deref().unwrap_or(""),
        raw.sender_handle.as_deref().unwrap_or(""),
    );

    let client = repo::insert_client(
        &state.db.pool,
        repo::NewClient {
            name: &name,
            phone: extraction.phone.as_deref(),
            email: extraction.email.as_deref(),
            company: None,
            city: None,
            source: channel.channel_type().map(ChannelType::label),
        },
    )
    .await?;

    let classification =
        crate::agent::heuristic_classify(&raw.body, raw.sender_handle.as_deref().unwrap_or(""));
    let is_historical = raw.is_historical == 1;

    let app = repo::insert_application(
        &state.db.pool,
        repo::NewApplication {
            client_id: &client.id,
            channel_id: &raw.channel_id,
            external_message_id: raw.external_message_id.as_deref(),
            external_thread_id: raw.external_thread_id.as_deref(),
            raw_text: &raw.body,
            summary: extraction.request_summary.as_deref(),
            category: Some("request"),
            urgency: Some(&classification.urgency),
            ai_confidence: Some(f64::from(classification.confidence)),
            is_historical,
            is_new: !is_historical,
            source_kind: if is_historical { "historical" } else { "new" },
            reply_context: &ctx,
            sender_name: raw.sender_name.as_deref(),
            sender_handle: raw.sender_handle.as_deref(),
            is_manual: true,
            created_at: raw.received_at,
        },
    )
    .await?;

    repo::link_raw_message(&state.db.pool, &raw.id, &app.id).await?;

    Ok(Json(json!({
        "ok": true,
        "application_id": app.id,
        "client_id": client.id,
    })))
}

// ---------------------------------------------------------------------------
// realtime
// ---------------------------------------------------------------------------

pub async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| ws_loop(socket, state))
}

async fn ws_loop(mut socket: WebSocket, state: AppState) {
    let mut rx = state.events.subscribe();

    // Send a hello frame so the UI knows the socket is live.
    let hello = json!({
        "type": "hello",
        "ai_enabled": state.ai_is_enabled().await,
        "version": env!("CARGO_PKG_VERSION"),
    });
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }

    loop {
        tokio::select! {
            event = rx.recv() => {
                match event {
                    Ok(ev) => {
                        let text = match serde_json::to_string(&ev) {
                            Ok(t) => t,
                            Err(_) => continue,
                        };
                        if socket.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        tracing::warn!("ws client lagged {n} events");
                    }
                    Err(_) => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Ping(p))) => {
                        if socket.send(Message::Pong(p)).await.is_err() { break; }
                    }
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
}
