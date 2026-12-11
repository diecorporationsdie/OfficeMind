// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Persistence for offices, directors, desks and director events.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, SqlitePool};

use crate::error::{AppError, AppResult};
use crate::office::{DeskStatus, InputKind, MergeStrategy, OfficeStatus};

// ---------------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, FromRow)]
pub struct OfficeRow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub color: String,
    pub status: String,
    pub auto_merge: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl OfficeRow {
    pub fn status(&self) -> OfficeStatus {
        OfficeStatus::parse(&self.status)
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct DirectorRow {
    pub id: String,
    pub office_id: String,
    pub name: String,
    pub merge_strategy: String,
    pub dedupe_enabled: i64,
    pub crm_autocreate: i64,
    pub instructions: Option<String>,
    pub last_report_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl DirectorRow {
    pub fn strategy(&self) -> MergeStrategy {
        MergeStrategy::parse(&self.merge_strategy)
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct DeskRow {
    pub id: String,
    pub office_id: String,
    pub channel_id: Option<String>,
    pub name: String,
    pub task: Option<String>,
    pub input_kinds: String,
    pub output_schema: String,
    pub status: String,
    pub last_error: Option<String>,
    pub last_run_at: Option<DateTime<Utc>>,
    pub processed_count: i64,
    pub queue_depth: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl DeskRow {
    pub fn status(&self) -> DeskStatus {
        DeskStatus::parse(&self.status)
    }

    pub fn inputs(&self) -> Vec<InputKind> {
        serde_json::from_str::<Vec<String>>(&self.input_kinds)
            .unwrap_or_default()
            .iter()
            .filter_map(|s| InputKind::parse(s))
            .collect()
    }

    pub fn output(&self) -> Value {
        serde_json::from_str(&self.output_schema).unwrap_or_else(|_| serde_json::json!({}))
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct DirectorEventRow {
    pub id: String,
    pub office_id: String,
    pub desk_id: Option<String>,
    pub application_id: Option<String>,
    pub client_id: Option<String>,
    pub action: String,
    pub detail: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Aggregate counters for the office list (§ "стата").
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct OfficeStats {
    pub desks: i64,
    pub active_desks: i64,
    pub clients: i64,
    pub applications: i64,
    pub new_count: i64,
    pub archive_count: i64,
    pub merged_clients: i64,
    pub queue_depth: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct OfficeStatsRow {
    pub office_id: String,
    pub desks: i64,
    pub active_desks: i64,
    pub clients: i64,
    pub applications: i64,
    pub new_count: i64,
    pub archive_count: i64,
    pub merged_clients: i64,
    pub queue_depth: i64,
}

// ---------------------------------------------------------------------------
// Offices
// ---------------------------------------------------------------------------

pub async fn list_offices(pool: &SqlitePool) -> AppResult<Vec<OfficeRow>> {
    Ok(sqlx::query_as::<_, OfficeRow>(
        "SELECT id, name, description, color, status, auto_merge, created_at, updated_at
         FROM offices ORDER BY created_at ASC",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn get_office(pool: &SqlitePool, id: &str) -> AppResult<OfficeRow> {
    sqlx::query_as::<_, OfficeRow>(
        "SELECT id, name, description, color, status, auto_merge, created_at, updated_at
         FROM offices WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("office {id}")))
}

pub struct NewOffice<'a> {
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub color: Option<&'a str>,
}

/// Create an office together with its Director (§ one Director per office).
pub async fn create_office(pool: &SqlitePool, new: NewOffice<'_>) -> AppResult<OfficeRow> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now();
    let color = new.color.unwrap_or("amber");

    sqlx::query(
        "INSERT INTO offices (id, name, description, color, status, auto_merge, created_at, updated_at)
         VALUES (?, ?, ?, ?, 'idle', 1, ?, ?)",
    )
    .bind(&id)
    .bind(new.name)
    .bind(new.description)
    .bind(color)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO directors (id, office_id, name, merge_strategy, dedupe_enabled,
                crm_autocreate, created_at, updated_at)
         VALUES (?, ?, 'Директор', 'hard_keys_then_semantic', 1, 1, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(&id)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;

    get_office(pool, &id).await
}

pub struct OfficePatch<'a> {
    pub name: Option<&'a str>,
    pub description: Option<&'a str>,
    pub color: Option<&'a str>,
    pub status: Option<&'a str>,
    pub auto_merge: Option<bool>,
}

pub async fn patch_office(
    pool: &SqlitePool,
    id: &str,
    patch: OfficePatch<'_>,
) -> AppResult<OfficeRow> {
    let mut sets: Vec<&str> = Vec::new();
    if patch.name.is_some() {
        sets.push("name = ?");
    }
    if patch.description.is_some() {
        sets.push("description = ?");
    }
    if patch.color.is_some() {
        sets.push("color = ?");
    }
    if patch.status.is_some() {
        sets.push("status = ?");
    }
    if patch.auto_merge.is_some() {
        sets.push("auto_merge = ?");
    }
    if sets.is_empty() {
        return get_office(pool, id).await;
    }
    sets.push("updated_at = ?");
    let sql = format!("UPDATE offices SET {} WHERE id = ?", sets.join(", "));
    let mut q = sqlx::query(&sql);
    if let Some(v) = patch.name {
        q = q.bind(v);
    }
    if let Some(v) = patch.description {
        q = q.bind(v);
    }
    if let Some(v) = patch.color {
        q = q.bind(v);
    }
    if let Some(v) = patch.status {
        q = q.bind(v);
    }
    if let Some(v) = patch.auto_merge {
        q = q.bind(i64::from(v));
    }
    q = q.bind(Utc::now()).bind(id);
    q.execute(pool).await?;
    get_office(pool, id).await
}

/// Delete an office and everything it owns. Applications are detached (kept in the
/// CRM but no longer attributed to an office) rather than destroyed.
pub async fn delete_office(pool: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE applications SET office_id = NULL, desk_id = NULL WHERE office_id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM director_events WHERE office_id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM desks WHERE office_id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM directors WHERE office_id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM offices WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Directors
// ---------------------------------------------------------------------------

pub async fn get_director(pool: &SqlitePool, office_id: &str) -> AppResult<DirectorRow> {
    sqlx::query_as::<_, DirectorRow>(
        "SELECT id, office_id, name, merge_strategy, dedupe_enabled, crm_autocreate,
                instructions, last_report_at, created_at, updated_at
         FROM directors WHERE office_id = ?",
    )
    .bind(office_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("director for office {office_id}")))
}

pub struct DirectorPatch<'a> {
    pub name: Option<&'a str>,
    pub merge_strategy: Option<&'a str>,
    pub dedupe_enabled: Option<bool>,
    pub crm_autocreate: Option<bool>,
    pub instructions: Option<&'a str>,
}

pub async fn patch_director(
    pool: &SqlitePool,
    office_id: &str,
    patch: DirectorPatch<'_>,
) -> AppResult<DirectorRow> {
    let mut sets: Vec<&str> = Vec::new();
    if patch.name.is_some() {
        sets.push("name = ?");
    }
    if patch.merge_strategy.is_some() {
        sets.push("merge_strategy = ?");
    }
    if patch.dedupe_enabled.is_some() {
        sets.push("dedupe_enabled = ?");
    }
    if patch.crm_autocreate.is_some() {
        sets.push("crm_autocreate = ?");
    }
    if patch.instructions.is_some() {
        sets.push("instructions = ?");
    }
    if sets.is_empty() {
        return get_director(pool, office_id).await;
    }
    sets.push("updated_at = ?");
    let sql = format!(
        "UPDATE directors SET {} WHERE office_id = ?",
        sets.join(", ")
    );
    let mut q = sqlx::query(&sql);
    if let Some(v) = patch.name {
        q = q.bind(v);
    }
    if let Some(v) = patch.merge_strategy {
        q = q.bind(v);
    }
    if let Some(v) = patch.dedupe_enabled {
        q = q.bind(i64::from(v));
    }
    if let Some(v) = patch.crm_autocreate {
        q = q.bind(i64::from(v));
    }
    if let Some(v) = patch.instructions {
        q = q.bind(v);
    }
    q = q.bind(Utc::now()).bind(office_id);
    q.execute(pool).await?;
    get_director(pool, office_id).await
}

pub async fn touch_director_report(pool: &SqlitePool, office_id: &str) -> AppResult<()> {
    sqlx::query("UPDATE directors SET last_report_at = ?, updated_at = ? WHERE office_id = ?")
        .bind(Utc::now())
        .bind(Utc::now())
        .bind(office_id)
        .execute(pool)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Desks
// ---------------------------------------------------------------------------

pub async fn list_desks(pool: &SqlitePool, office_id: &str) -> AppResult<Vec<DeskRow>> {
    Ok(sqlx::query_as::<_, DeskRow>(
        "SELECT id, office_id, channel_id, name, task, input_kinds, output_schema, status,
                last_error, last_run_at, processed_count, queue_depth, created_at, updated_at
         FROM desks WHERE office_id = ? ORDER BY created_at ASC",
    )
    .bind(office_id)
    .fetch_all(pool)
    .await?)
}

pub async fn list_all_desks(pool: &SqlitePool) -> AppResult<Vec<DeskRow>> {
    Ok(sqlx::query_as::<_, DeskRow>(
        "SELECT id, office_id, channel_id, name, task, input_kinds, output_schema, status,
                last_error, last_run_at, processed_count, queue_depth, created_at, updated_at
         FROM desks ORDER BY created_at ASC",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn get_desk(pool: &SqlitePool, id: &str) -> AppResult<DeskRow> {
    sqlx::query_as::<_, DeskRow>(
        "SELECT id, office_id, channel_id, name, task, input_kinds, output_schema, status,
                last_error, last_run_at, processed_count, queue_depth, created_at, updated_at
         FROM desks WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("desk {id}")))
}

pub struct NewDesk<'a> {
    pub office_id: &'a str,
    pub channel_id: Option<&'a str>,
    pub name: &'a str,
    pub task: Option<&'a str>,
    pub input_kinds: &'a [InputKind],
    pub output_schema: Option<&'a Value>,
}

pub async fn create_desk(pool: &SqlitePool, new: NewDesk<'_>) -> AppResult<DeskRow> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now();
    let kinds: Vec<&str> = new.input_kinds.iter().map(|k| k.as_str()).collect();
    let kinds_json = serde_json::to_string(&kinds)?;
    let schema = new
        .output_schema
        .map(serde_json::to_string)
        .transpose()?
        .unwrap_or_else(|| "{}".to_string());

    sqlx::query(
        "INSERT INTO desks (id, office_id, channel_id, name, task, input_kinds, output_schema,
                status, processed_count, queue_depth, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, 'idle', 0, 0, ?, ?)",
    )
    .bind(&id)
    .bind(new.office_id)
    .bind(new.channel_id)
    .bind(new.name)
    .bind(new.task)
    .bind(kinds_json)
    .bind(schema)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;

    get_desk(pool, &id).await
}

pub struct DeskPatch<'a> {
    pub name: Option<&'a str>,
    pub task: Option<&'a str>,
    pub channel_id: Option<&'a str>,
    pub input_kinds: Option<&'a [InputKind]>,
    pub output_schema: Option<&'a Value>,
    pub status: Option<&'a str>,
}

pub async fn patch_desk(pool: &SqlitePool, id: &str, patch: DeskPatch<'_>) -> AppResult<DeskRow> {
    let mut sets: Vec<&str> = Vec::new();
    if patch.name.is_some() {
        sets.push("name = ?");
    }
    if patch.task.is_some() {
        sets.push("task = ?");
    }
    if patch.channel_id.is_some() {
        sets.push("channel_id = ?");
    }
    if patch.input_kinds.is_some() {
        sets.push("input_kinds = ?");
    }
    if patch.output_schema.is_some() {
        sets.push("output_schema = ?");
    }
    if patch.status.is_some() {
        sets.push("status = ?");
    }
    if sets.is_empty() {
        return get_desk(pool, id).await;
    }
    sets.push("updated_at = ?");

    let kinds_json = patch
        .input_kinds
        .map(|k| serde_json::to_string(&k.iter().map(|x| x.as_str()).collect::<Vec<_>>()))
        .transpose()?;
    let schema_json = patch.output_schema.map(serde_json::to_string).transpose()?;

    let sql = format!("UPDATE desks SET {} WHERE id = ?", sets.join(", "));
    let mut q = sqlx::query(&sql);
    if let Some(v) = patch.name {
        q = q.bind(v);
    }
    if let Some(v) = patch.task {
        q = q.bind(v);
    }
    if let Some(v) = patch.channel_id {
        q = q.bind(v);
    }
    if let Some(v) = kinds_json {
        q = q.bind(v);
    }
    if let Some(v) = schema_json {
        q = q.bind(v);
    }
    if let Some(v) = patch.status {
        q = q.bind(v);
    }
    q = q.bind(Utc::now()).bind(id);
    q.execute(pool).await?;
    get_desk(pool, id).await
}

pub async fn delete_desk(pool: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE applications SET desk_id = NULL WHERE desk_id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM desks WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Record a completed desk run.
pub async fn mark_desk_run(
    pool: &SqlitePool,
    id: &str,
    processed: i64,
    status: DeskStatus,
    error: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE desks SET status = ?, last_error = ?, last_run_at = ?,
                processed_count = processed_count + ?, queue_depth = 0, updated_at = ?
         WHERE id = ?",
    )
    .bind(status.as_str())
    .bind(error)
    .bind(Utc::now())
    .bind(processed)
    .bind(Utc::now())
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Increment the desk queue while payloads wait for the Director.
pub async fn bump_desk_queue(pool: &SqlitePool, id: &str, delta: i64) -> AppResult<()> {
    sqlx::query("UPDATE desks SET queue_depth = MAX(0, queue_depth + ?) WHERE id = ?")
        .bind(delta)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Director events
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub async fn log_director_event(
    pool: &SqlitePool,
    office_id: &str,
    desk_id: Option<&str>,
    application_id: Option<&str>,
    client_id: Option<&str>,
    action: &str,
    detail: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO director_events (id, office_id, desk_id, application_id, client_id,
                action, detail, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(office_id)
    .bind(desk_id)
    .bind(application_id)
    .bind(client_id)
    .bind(action)
    .bind(detail)
    .bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_director_events(
    pool: &SqlitePool,
    office_id: &str,
    limit: i64,
) -> AppResult<Vec<DirectorEventRow>> {
    Ok(sqlx::query_as::<_, DirectorEventRow>(
        "SELECT id, office_id, desk_id, application_id, client_id, action, detail, created_at
         FROM director_events WHERE office_id = ? ORDER BY created_at DESC LIMIT ?",
    )
    .bind(office_id)
    .bind(limit)
    .fetch_all(pool)
    .await?)
}

// ---------------------------------------------------------------------------
// Stats
// ---------------------------------------------------------------------------

pub async fn office_stats(pool: &SqlitePool, office_id: &str) -> AppResult<OfficeStats> {
    let row = sqlx::query_as::<_, OfficeStatsRow>(
        "SELECT o.id AS office_id,
            (SELECT COUNT(*) FROM desks d WHERE d.office_id = o.id) AS desks,
            (SELECT COUNT(*) FROM desks d WHERE d.office_id = o.id AND d.status = 'working') AS active_desks,
            (SELECT COUNT(DISTINCT c.id) FROM clients c
                JOIN applications a ON a.client_id = c.id WHERE a.office_id = o.id) AS clients,
            (SELECT COUNT(*) FROM applications a WHERE a.office_id = o.id) AS applications,
            (SELECT COUNT(*) FROM applications a WHERE a.office_id = o.id AND a.is_new = 1) AS new_count,
            (SELECT COUNT(*) FROM applications a WHERE a.office_id = o.id AND a.is_historical = 1) AS archive_count,
            (SELECT COUNT(DISTINCT c.id) FROM clients c
                JOIN applications a ON a.client_id = c.id
                WHERE a.office_id = o.id AND c.is_merged = 1) AS merged_clients,
            (SELECT COALESCE(SUM(d.queue_depth), 0) FROM desks d WHERE d.office_id = o.id) AS queue_depth
         FROM offices o WHERE o.id = ?",
    )
    .bind(office_id)
    .fetch_optional(pool)
    .await?;

    Ok(match row {
        Some(r) => OfficeStats {
            desks: r.desks,
            active_desks: r.active_desks,
            clients: r.clients,
            applications: r.applications,
            new_count: r.new_count,
            archive_count: r.archive_count,
            merged_clients: r.merged_clients,
            queue_depth: r.queue_depth,
        },
        None => OfficeStats::default(),
    })
}

pub async fn all_office_stats(
    pool: &SqlitePool,
) -> AppResult<std::collections::HashMap<String, OfficeStats>> {
    let rows = sqlx::query_as::<_, OfficeStatsRow>(
        "SELECT o.id AS office_id,
            (SELECT COUNT(*) FROM desks d WHERE d.office_id = o.id) AS desks,
            (SELECT COUNT(*) FROM desks d WHERE d.office_id = o.id AND d.status = 'working') AS active_desks,
            (SELECT COUNT(DISTINCT c.id) FROM clients c
                JOIN applications a ON a.client_id = c.id WHERE a.office_id = o.id) AS clients,
            (SELECT COUNT(*) FROM applications a WHERE a.office_id = o.id) AS applications,
            (SELECT COUNT(*) FROM applications a WHERE a.office_id = o.id AND a.is_new = 1) AS new_count,
            (SELECT COUNT(*) FROM applications a WHERE a.office_id = o.id AND a.is_historical = 1) AS archive_count,
            (SELECT COUNT(DISTINCT c.id) FROM clients c
                JOIN applications a ON a.client_id = c.id
                WHERE a.office_id = o.id AND c.is_merged = 1) AS merged_clients,
            (SELECT COALESCE(SUM(d.queue_depth), 0) FROM desks d WHERE d.office_id = o.id) AS queue_depth
         FROM offices o",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.office_id.clone(),
                OfficeStats {
                    desks: r.desks,
                    active_desks: r.active_desks,
                    clients: r.clients,
                    applications: r.applications,
                    new_count: r.new_count,
                    archive_count: r.archive_count,
                    merged_clients: r.merged_clients,
                    queue_depth: r.queue_depth,
                },
            )
        })
        .collect())
}

/// Desks that should be scanned: office and desk are both active, and the desk has
/// a channel bound to it.
pub async fn runnable_desks(pool: &SqlitePool) -> AppResult<Vec<(DeskRow, String)>> {
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            Option<String>,
            String,
            Option<String>,
            String,
            String,
            String,
            Option<String>,
            Option<DateTime<Utc>>,
            i64,
            i64,
            DateTime<Utc>,
            DateTime<Utc>,
            String,
            String,
        ),
    >(
        "SELECT d.id, d.office_id, d.channel_id, d.name, d.task, d.input_kinds, d.output_schema,
                d.status, d.last_error, d.last_run_at, d.processed_count, d.queue_depth,
                d.created_at, d.updated_at, o.status AS office_status, o.name AS office_name
         FROM desks d
         JOIN offices o ON o.id = d.office_id
         WHERE d.channel_id IS NOT NULL
           AND d.status IN ('idle', 'working')
           AND o.status IN ('idle', 'working')
         ORDER BY d.created_at ASC",
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            (
                DeskRow {
                    id: r.0,
                    office_id: r.1,
                    channel_id: r.2,
                    name: r.3,
                    task: r.4,
                    input_kinds: r.5,
                    output_schema: r.6,
                    status: r.7,
                    last_error: r.8,
                    last_run_at: r.9,
                    processed_count: r.10,
                    queue_depth: r.11,
                    created_at: r.12,
                    updated_at: r.13,
                },
                r.14,
            )
        })
        .collect())
}
