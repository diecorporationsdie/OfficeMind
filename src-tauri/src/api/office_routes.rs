// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Office / Director / Desk HTTP handlers.

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::office::repo as office_repo;
use crate::office::{desk, DeskRow, DeskStatus, DirectorRow, InputKind, OfficeRow, OfficeStatus};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize)]
pub struct DeskDto {
    pub id: String,
    pub office_id: String,
    pub channel_id: Option<String>,
    pub channel_type: Option<String>,
    pub channel_label: Option<String>,
    pub account_name: Option<String>,
    pub name: String,
    pub task: Option<String>,
    pub input_kinds: Vec<String>,
    pub input_labels: Vec<String>,
    pub output_schema: Value,
    pub status: String,
    pub last_error: Option<String>,
    pub last_run_at: Option<String>,
    pub processed_count: i64,
    pub queue_depth: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DirectorDto {
    pub id: String,
    pub office_id: String,
    pub name: String,
    pub merge_strategy: String,
    pub dedupe_enabled: bool,
    pub crm_autocreate: bool,
    pub instructions: Option<String>,
    pub last_report_at: Option<String>,
    pub strategy_label: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct OfficeDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub color: String,
    pub status: String,
    pub auto_merge: bool,
    pub created_at: String,
    pub updated_at: String,
    pub stats: office_repo::OfficeStats,
    pub desks: Vec<DeskDto>,
    pub director: Option<DirectorDto>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct OfficeSummaryDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub color: String,
    pub status: String,
    pub stats: office_repo::OfficeStats,
    pub director_name: String,
    pub desk_names: Vec<String>,
}

async fn desk_dto(state: &AppState, row: DeskRow) -> DeskDto {
    let channel = match row.channel_id.as_deref() {
        Some(id) => crate::db::repo::get_channel(&state.db.pool, id).await.ok(),
        None => None,
    };
    let channel_type = channel
        .as_ref()
        .and_then(crate::db::repo::ChannelRow::channel_type);
    let inputs = row.inputs();
    let output = row.output();
    DeskDto {
        id: row.id,
        office_id: row.office_id,
        channel_id: row.channel_id,
        channel_type: channel_type
            .map(crate::models::ChannelType::dir)
            .map(str::to_string),
        channel_label: channel_type
            .map(crate::models::ChannelType::label)
            .map(str::to_string),
        account_name: channel.as_ref().map(|c| c.display_name.clone()),
        name: row.name,
        task: row.task,
        input_kinds: inputs.iter().map(|k| k.as_str().to_string()).collect(),
        input_labels: inputs.iter().map(|k| k.label().to_string()).collect(),
        output_schema: output,
        status: row.status,
        last_error: row.last_error,
        last_run_at: row.last_run_at.map(|d| d.to_rfc3339()),
        processed_count: row.processed_count,
        queue_depth: row.queue_depth,
        created_at: row.created_at.to_rfc3339(),
    }
}

fn director_dto(row: DirectorRow) -> DirectorDto {
    let label = match row.strategy() {
        crate::office::MergeStrategy::HardKeysOnly => "Только жёсткие ключи",
        crate::office::MergeStrategy::HardKeysThenSemantic => "Жёсткие ключи + семантика",
        crate::office::MergeStrategy::Never => "Не склеивать",
    };
    DirectorDto {
        id: row.id,
        office_id: row.office_id,
        name: row.name,
        merge_strategy: row.merge_strategy,
        dedupe_enabled: row.dedupe_enabled == 1,
        crm_autocreate: row.crm_autocreate == 1,
        instructions: row.instructions,
        last_report_at: row.last_report_at.map(|d| d.to_rfc3339()),
        strategy_label: label.to_string(),
    }
}

async fn office_dto(state: &AppState, row: OfficeRow, with_desks: bool) -> AppResult<OfficeDto> {
    let stats = office_repo::office_stats(&state.db.pool, &row.id).await?;
    let director = office_repo::get_director(&state.db.pool, &row.id)
        .await
        .ok();
    let desks = if with_desks {
        let rows = office_repo::list_desks(&state.db.pool, &row.id).await?;
        let mut out = Vec::with_capacity(rows.len());
        for d in rows {
            out.push(desk_dto(state, d).await);
        }
        out
    } else {
        Vec::new()
    };

    Ok(OfficeDto {
        id: row.id,
        name: row.name,
        description: row.description,
        color: row.color,
        status: row.status,
        auto_merge: row.auto_merge == 1,
        created_at: row.created_at.to_rfc3339(),
        updated_at: row.updated_at.to_rfc3339(),
        stats,
        desks,
        director: director.map(director_dto),
    })
}

// ---------------------------------------------------------------------------
// Request bodies
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct CreateOfficeBody {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PatchOfficeBody {
    pub name: Option<String>,
    pub description: Option<String>,
    pub color: Option<String>,
    pub status: Option<String>,
    pub auto_merge: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PatchDirectorBody {
    pub name: Option<String>,
    pub merge_strategy: Option<String>,
    pub dedupe_enabled: Option<bool>,
    pub crm_autocreate: Option<bool>,
    pub instructions: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateDeskBody {
    pub name: String,
    #[serde(default)]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub task: Option<String>,
    #[serde(default)]
    pub input_kinds: Option<Vec<String>>,
    #[serde(default)]
    pub output_schema: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PatchDeskBody {
    pub name: Option<String>,
    pub task: Option<String>,
    pub channel_id: Option<String>,
    pub input_kinds: Option<Vec<String>>,
    pub output_schema: Option<Value>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EventsQuery {
    #[serde(default)]
    pub limit: Option<i64>,
}

// ---------------------------------------------------------------------------
// Handlers: offices
// ---------------------------------------------------------------------------

pub async fn list_offices(State(state): State<AppState>) -> AppResult<Json<Vec<OfficeSummaryDto>>> {
    let offices = office_repo::list_offices(&state.db.pool).await?;
    let all_stats = office_repo::all_office_stats(&state.db.pool).await?;
    let all_desks = office_repo::list_all_desks(&state.db.pool).await?;

    let mut out = Vec::with_capacity(offices.len());
    for office in offices {
        let director = office_repo::get_director(&state.db.pool, &office.id)
            .await
            .ok();
        let desk_names = all_desks
            .iter()
            .filter(|d| d.office_id == office.id)
            .map(|d| d.name.clone())
            .collect();
        out.push(OfficeSummaryDto {
            id: office.id.clone(),
            name: office.name.clone(),
            description: office.description.clone(),
            color: office.color.clone(),
            status: office.status.clone(),
            stats: all_stats.get(&office.id).cloned().unwrap_or_default(),
            director_name: director
                .map(|d| d.name)
                .unwrap_or_else(|| "Директор".into()),
            desk_names,
        });
    }
    Ok(Json(out))
}

pub async fn create_office(
    State(state): State<AppState>,
    Json(body): Json<CreateOfficeBody>,
) -> AppResult<Json<OfficeDto>> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest(
            "название офиса не может быть пустым".into(),
        ));
    }
    let office = office_repo::create_office(
        &state.db.pool,
        office_repo::NewOffice {
            name,
            description: body.description.as_deref(),
            color: body.color.as_deref(),
        },
    )
    .await?;
    Ok(Json(office_dto(&state, office, true).await?))
}

pub async fn get_office(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<OfficeDto>> {
    let office = office_repo::get_office(&state.db.pool, &id).await?;
    Ok(Json(office_dto(&state, office, true).await?))
}

pub async fn patch_office(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<PatchOfficeBody>,
) -> AppResult<Json<OfficeDto>> {
    if let Some(status) = body.status.as_deref() {
        OfficeStatus::parse(status);
    }
    let office = office_repo::patch_office(
        &state.db.pool,
        &id,
        office_repo::OfficePatch {
            name: body.name.as_deref(),
            description: body.description.as_deref(),
            color: body.color.as_deref(),
            status: body.status.as_deref(),
            auto_merge: body.auto_merge,
        },
    )
    .await?;
    Ok(Json(office_dto(&state, office, true).await?))
}

pub async fn delete_office(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    office_repo::delete_office(&state.db.pool, &id).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn office_events(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<EventsQuery>,
) -> AppResult<Json<Value>> {
    let rows =
        office_repo::list_director_events(&state.db.pool, &id, q.limit.unwrap_or(50).clamp(1, 500))
            .await?;
    Ok(Json(json!(rows
        .iter()
        .map(|e| json!({
            "id": e.id,
            "office_id": e.office_id,
            "desk_id": e.desk_id,
            "application_id": e.application_id,
            "client_id": e.client_id,
            "action": e.action,
            "detail": e.detail,
            "created_at": e.created_at.to_rfc3339(),
        }))
        .collect::<Vec<_>>())))
}

/// Run every desk of one office.
pub async fn run_office(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let office = office_repo::get_office(&state.db.pool, &id).await?;
    if office.status() == OfficeStatus::Paused {
        return Err(AppError::BadRequest(
            "офис на паузе — снимите паузу, чтобы запустить".into(),
        ));
    }
    let desks = office_repo::list_desks(&state.db.pool, &id).await?;
    let mut total = crate::sync::pipeline::IngestStats::default();
    let mut errors = Vec::new();
    for d in desks {
        if d.channel_id.is_none() || d.status() == DeskStatus::Paused {
            continue;
        }
        match desk::run_desk(&state, &d).await {
            Ok(s) => {
                total.scanned += s.scanned;
                total.new_count += s.new_count;
                total.archive_count += s.archive_count;
                total.duplicates += s.duplicates;
                errors.extend(s.errors);
            }
            Err(e) => errors.push(format!("{}: {e}", d.name)),
        }
    }
    total.errors = errors;
    Ok(Json(json!(total)))
}

// ---------------------------------------------------------------------------
// Handlers: director
// ---------------------------------------------------------------------------

pub async fn get_director(
    State(state): State<AppState>,
    Path(office_id): Path<String>,
) -> AppResult<Json<DirectorDto>> {
    let row = office_repo::get_director(&state.db.pool, &office_id).await?;
    Ok(Json(director_dto(row)))
}

pub async fn patch_director(
    State(state): State<AppState>,
    Path(office_id): Path<String>,
    Json(body): Json<PatchDirectorBody>,
) -> AppResult<Json<DirectorDto>> {
    let row = office_repo::patch_director(
        &state.db.pool,
        &office_id,
        office_repo::DirectorPatch {
            name: body.name.as_deref(),
            merge_strategy: body.merge_strategy.as_deref(),
            dedupe_enabled: body.dedupe_enabled,
            crm_autocreate: body.crm_autocreate,
            instructions: body.instructions.as_deref(),
        },
    )
    .await?;
    Ok(Json(director_dto(row)))
}

/// The Director's report: what it has done for this office lately.
pub async fn director_report(
    State(state): State<AppState>,
    Path(office_id): Path<String>,
) -> AppResult<Json<Value>> {
    let office = office_repo::get_office(&state.db.pool, &office_id).await?;
    let director = office_repo::get_director(&state.db.pool, &office_id).await?;
    let stats = office_repo::office_stats(&state.db.pool, &office_id).await?;
    let events = office_repo::list_director_events(&state.db.pool, &office_id, 100).await?;

    let mut by_action: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for e in &events {
        *by_action.entry(e.action.clone()).or_insert(0) += 1;
    }

    Ok(Json(json!({
        "office": {
            "id": office.id,
            "name": office.name,
            "status": office.status,
        },
        "director": director_dto(director),
        "stats": stats,
        "actions": by_action,
        "events": events.iter().take(50).map(|e| json!({
            "id": e.id,
            "desk_id": e.desk_id,
            "action": e.action,
            "detail": e.detail,
            "created_at": e.created_at.to_rfc3339(),
        })).collect::<Vec<_>>(),
    })))
}

// ---------------------------------------------------------------------------
// Handlers: desks
// ---------------------------------------------------------------------------

pub async fn list_desks(
    State(state): State<AppState>,
    Path(office_id): Path<String>,
) -> AppResult<Json<Vec<DeskDto>>> {
    let rows = office_repo::list_desks(&state.db.pool, &office_id).await?;
    let mut out = Vec::with_capacity(rows.len());
    for d in rows {
        out.push(desk_dto(&state, d).await);
    }
    Ok(Json(out))
}

pub async fn create_desk(
    State(state): State<AppState>,
    Path(office_id): Path<String>,
    Json(body): Json<CreateDeskBody>,
) -> AppResult<Json<DeskDto>> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest(
            "название стола не может быть пустым".into(),
        ));
    }
    // The office must exist (foreign key would catch it, but this is a nicer error).
    let _ = office_repo::get_office(&state.db.pool, &office_id).await?;

    let kinds: Vec<InputKind> = body
        .input_kinds
        .as_deref()
        .map(|list| list.iter().filter_map(|s| InputKind::parse(s)).collect())
        .unwrap_or_default();

    let row = office_repo::create_desk(
        &state.db.pool,
        office_repo::NewDesk {
            office_id: &office_id,
            channel_id: body.channel_id.as_deref(),
            name,
            task: body.task.as_deref(),
            input_kinds: &kinds,
            output_schema: body.output_schema.as_ref(),
        },
    )
    .await?;
    Ok(Json(desk_dto(&state, row).await))
}

pub async fn get_desk(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<DeskDto>> {
    let row = office_repo::get_desk(&state.db.pool, &id).await?;
    Ok(Json(desk_dto(&state, row).await))
}

pub async fn patch_desk(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<PatchDeskBody>,
) -> AppResult<Json<DeskDto>> {
    let kinds: Option<Vec<InputKind>> = body
        .input_kinds
        .as_deref()
        .map(|list| list.iter().filter_map(|s| InputKind::parse(s)).collect());

    let row = office_repo::patch_desk(
        &state.db.pool,
        &id,
        office_repo::DeskPatch {
            name: body.name.as_deref(),
            task: body.task.as_deref(),
            channel_id: body.channel_id.as_deref(),
            input_kinds: kinds.as_deref(),
            output_schema: body.output_schema.as_ref(),
            status: body.status.as_deref(),
        },
    )
    .await?;
    Ok(Json(desk_dto(&state, row).await))
}

pub async fn delete_desk(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    office_repo::delete_desk(&state.db.pool, &id).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn run_desk(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let row = office_repo::get_desk(&state.db.pool, &id).await?;
    let stats = desk::run_desk(&state, &row).await?;
    Ok(Json(json!(stats)))
}

/// Preview what a desk would hand the Director without writing anything.
pub async fn preview_desk(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let row = office_repo::get_desk(&state.db.pool, &id).await?;
    let office = office_repo::get_office(&state.db.pool, &row.office_id).await?;
    let director = office_repo::get_director(&state.db.pool, &row.office_id).await?;
    Ok(Json(json!({
        "desk": desk_dto(&state, row).await,
        "office": { "id": office.id, "name": office.name, "status": office.status },
        "director": director_dto(director),
        "contract": {
            "desk_id": "string",
            "office_id": "string",
            "channel_type": "string",
            "account_ref": "string",
            "external_message_id": "string",
            "external_thread_id": "string",
            "sender_name": "string",
            "sender_handle": "string",
            "body": "string",
            "timestamp": "RFC3339 | null",
            "reply_context": "ReplyContext",
            "category_hint": "string | null",
            "extracted": "object",
            "is_historical": "bool",
            "novelty_reason": "string"
        }
    })))
}

/// A health view across all offices, used by the hub screen.
pub async fn offices_overview(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let offices = office_repo::list_offices(&state.db.pool).await?;
    let stats = office_repo::all_office_stats(&state.db.pool).await?;
    let desks = office_repo::list_all_desks(&state.db.pool).await?;

    let mut total_desks = 0i64;
    let mut working_desks = 0i64;
    let mut queue = 0i64;
    for d in &desks {
        total_desks += 1;
        if d.status == "working" {
            working_desks += 1;
        }
        queue += d.queue_depth;
    }

    let mut totals = office_repo::OfficeStats::default();
    for s in stats.values() {
        totals.clients += s.clients;
        totals.applications += s.applications;
        totals.new_count += s.new_count;
        totals.archive_count += s.archive_count;
        totals.merged_clients += s.merged_clients;
    }
    totals.desks = total_desks;
    totals.active_desks = working_desks;
    totals.queue_depth = queue;

    Ok(Json(json!({
        "offices": offices.len(),
        "desks": total_desks,
        "working_desks": working_desks,
        "queue_depth": queue,
        "totals": totals,
        "ai_enabled": state.ai_is_enabled().await,
    })))
}
