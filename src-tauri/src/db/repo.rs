// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Repositories: every SQL statement the backend needs, in one place.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, SqlitePool};

use crate::error::{AppError, AppResult};
use crate::models::{ChannelType, ReplyContext};

// ---------------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, FromRow)]
pub struct ClientRow {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub company: Option<String>,
    pub city: Option<String>,
    pub tags: String,
    pub is_merged: i64,
    pub merged_from: String,
    pub merged_channels: String,
    pub merge_group_id: Option<String>,
    pub priority: String,
    pub status: String,
    pub source: Option<String>,
    pub responsible: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Client row plus the aggregates the CRM list needs (§4.2.1).
#[derive(Debug, Clone, FromRow)]
pub struct ClientListRow {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub company: Option<String>,
    pub city: Option<String>,
    pub tags: String,
    pub is_merged: i64,
    pub merged_from: String,
    pub merged_channels: String,
    pub merge_group_id: Option<String>,
    pub priority: String,
    pub status: String,
    pub source: Option<String>,
    pub responsible: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub last_activity: DateTime<Utc>,
    pub app_count: i64,
    pub new_count: i64,
    pub unseen_count: i64,
    pub channel_types: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct ChannelRow {
    pub id: String,
    #[sqlx(rename = "type")]
    pub type_: String,
    pub label: String,
    pub account_ref: String,
    pub display_name: String,
    pub handle: Option<String>,
    pub is_active: i64,
    pub online: i64,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl ChannelRow {
    pub fn channel_type(&self) -> Option<ChannelType> {
        ChannelType::parse(&self.type_)
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct SyncStateRow {
    pub id: String,
    pub channel_id: String,
    pub account_ref: String,
    pub baseline_ts: Option<DateTime<Utc>>,
    pub baseline_external_id: Option<String>,
    pub first_sync_done: i64,
    pub last_seen_external_id: Option<String>,
    pub last_seen_ts: Option<DateTime<Utc>>,
    pub archive_depth_days: i64,
    pub last_scan_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ThreadCursorRow {
    pub id: String,
    pub channel_id: String,
    pub external_thread_id: String,
    pub last_seen_external_id: Option<String>,
    pub last_seen_ts: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ApplicationRow {
    pub id: String,
    pub client_id: String,
    pub channel_id: String,
    pub external_message_id: Option<String>,
    pub external_thread_id: Option<String>,
    pub raw_text: String,
    pub summary: Option<String>,
    pub category: Option<String>,
    pub urgency: Option<String>,
    pub status: String,
    pub ai_confidence: Option<f64>,
    pub is_part_of_merge: i64,
    pub merge_group_id: Option<String>,
    pub is_historical: i64,
    pub is_new: i64,
    pub is_unseen: i64,
    pub source_kind: String,
    pub reply_context_json: String,
    pub sender_name: Option<String>,
    pub sender_handle: Option<String>,
    pub is_manual: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ApplicationRow {
    pub fn reply_context(&self) -> AppResult<ReplyContext> {
        serde_json::from_str(&self.reply_context_json).map_err(|e| {
            AppError::Internal(format!(
                "application {} has a broken reply context: {e}",
                self.id
            ))
        })
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct RawMessageRow {
    pub id: String,
    pub channel_id: String,
    pub external_message_id: Option<String>,
    pub external_thread_id: Option<String>,
    pub fingerprint: Option<String>,
    pub sender_name: Option<String>,
    pub sender_handle: Option<String>,
    pub body: String,
    pub received_at: Option<DateTime<Utc>>,
    pub is_historical: i64,
    pub is_new: i64,
    pub is_duplicate: i64,
    pub application_id: Option<String>,
    pub reply_context_json: String,
    pub ingested_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct MessageOutRow {
    pub id: String,
    pub application_id: Option<String>,
    pub client_id: Option<String>,
    pub channel_id: Option<String>,
    pub channel_type: String,
    pub account_ref: String,
    pub reply_to_external_id: Option<String>,
    pub thread_id: Option<String>,
    pub body: String,
    pub attachments_json: String,
    pub status: String,
    pub error: Option<String>,
    pub external_id: Option<String>,
    pub sent_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct DraftRow {
    pub id: String,
    pub application_id: String,
    pub channel_type: String,
    pub account_ref: String,
    pub body: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct MergeLogRow {
    pub id: String,
    pub client_id: String,
    pub application_ids_json: String,
    pub method: String,
    pub score: Option<f64>,
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Filters
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientFilter {
    /// Default «Все новые»: hides archive-only clients (§5.3).
    AllNew,
    /// «Все (включая архив)».
    All,
    New,
    InProgress,
    Merged,
    Hot,
    Archive,
}

impl ClientFilter {
    pub fn parse(s: &str) -> Self {
        match s {
            "all" => ClientFilter::All,
            "new" => ClientFilter::New,
            "in_progress" | "inprogress" => ClientFilter::InProgress,
            "merged" => ClientFilter::Merged,
            "hot" => ClientFilter::Hot,
            "archive" => ClientFilter::Archive,
            _ => ClientFilter::AllNew,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientSort {
    Activity,
    Count,
    Alpha,
}

impl ClientSort {
    pub fn parse(s: &str) -> Self {
        match s {
            "count" => ClientSort::Count,
            "alpha" => ClientSort::Alpha,
            _ => ClientSort::Activity,
        }
    }
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

pub async fn get_setting(pool: &SqlitePool, key: &str) -> AppResult<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.0))
}

pub async fn set_setting(pool: &SqlitePool, key: &str, value: &str) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn all_settings(pool: &SqlitePool) -> AppResult<Vec<(String, String)>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT key, value FROM settings ORDER BY key")
            .fetch_all(pool)
            .await?;
    Ok(rows)
}

pub async fn get_setting_json<T: serde::de::DeserializeOwned + Default>(
    pool: &SqlitePool,
    key: &str,
) -> AppResult<T> {
    match get_setting(pool, key).await? {
        Some(raw) => Ok(serde_json::from_str(&raw).unwrap_or_default()),
        None => Ok(T::default()),
    }
}

// ---------------------------------------------------------------------------
// Channels
// ---------------------------------------------------------------------------

pub async fn list_channels(pool: &SqlitePool) -> AppResult<Vec<ChannelRow>> {
    let rows = sqlx::query_as::<_, ChannelRow>(
        "SELECT id, type, label, account_ref, display_name, handle, is_active, online,
                last_error, created_at
         FROM channels ORDER BY type, display_name",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_channel(pool: &SqlitePool, id: &str) -> AppResult<ChannelRow> {
    sqlx::query_as::<_, ChannelRow>(
        "SELECT id, type, label, account_ref, display_name, handle, is_active, online,
                last_error, created_at
         FROM channels WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("channel {id}")))
}

pub async fn find_channel(
    pool: &SqlitePool,
    channel: ChannelType,
    account_ref: &str,
) -> AppResult<Option<ChannelRow>> {
    let row = sqlx::query_as::<_, ChannelRow>(
        "SELECT id, type, label, account_ref, display_name, handle, is_active, online,
                last_error, created_at
         FROM channels WHERE type = ? AND account_ref = ?",
    )
    .bind(channel.dir())
    .bind(account_ref)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn insert_channel(
    pool: &SqlitePool,
    channel: ChannelType,
    account_ref: &str,
    display_name: &str,
    handle: Option<&str>,
) -> AppResult<ChannelRow> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO channels (id, type, label, account_ref, display_name, handle, is_active,
                               online, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 1, 0, ?)",
    )
    .bind(&id)
    .bind(channel.dir())
    .bind(channel.label())
    .bind(account_ref)
    .bind(display_name)
    .bind(handle)
    .bind(now)
    .execute(pool)
    .await?;
    get_channel(pool, &id).await
}

pub async fn delete_channel(pool: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM channels WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_channel_active(pool: &SqlitePool, id: &str, active: bool) -> AppResult<()> {
    sqlx::query("UPDATE channels SET is_active = ? WHERE id = ?")
        .bind(i64::from(active))
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_channel_status(
    pool: &SqlitePool,
    id: &str,
    online: bool,
    last_error: Option<&str>,
) -> AppResult<()> {
    sqlx::query("UPDATE channels SET online = ?, last_error = ? WHERE id = ?")
        .bind(i64::from(online))
        .bind(last_error)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// New/archive counters per channel (§5.5 «12 новых · 340 в архиве»).
pub async fn channel_novelty_counts(pool: &SqlitePool) -> AppResult<Vec<(String, i64, i64, i64)>> {
    let rows: Vec<(String, i64, i64, i64)> = sqlx::query_as(
        "SELECT ch.id,
                COALESCE(SUM(CASE WHEN a.is_new = 1 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN a.is_historical = 1 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN a.is_new = 1 AND a.is_unseen = 1 THEN 1 ELSE 0 END), 0)
         FROM channels ch
         LEFT JOIN applications a ON a.channel_id = ch.id
         GROUP BY ch.id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Sync state & cursors
// ---------------------------------------------------------------------------

pub async fn get_sync_state(
    pool: &SqlitePool,
    channel_id: &str,
) -> AppResult<Option<SyncStateRow>> {
    let row = sqlx::query_as::<_, SyncStateRow>(
        "SELECT id, channel_id, account_ref, baseline_ts, baseline_external_id, first_sync_done,
                last_seen_external_id, last_seen_ts, archive_depth_days, last_scan_at, updated_at
         FROM sync_state WHERE channel_id = ?",
    )
    .bind(channel_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_sync_state(
    pool: &SqlitePool,
    channel_id: &str,
    account_ref: &str,
    baseline_ts: Option<DateTime<Utc>>,
    first_sync_done: bool,
    last_seen_external_id: Option<&str>,
    last_seen_ts: Option<DateTime<Utc>>,
    archive_depth_days: i64,
    last_scan_at: Option<DateTime<Utc>>,
) -> AppResult<()> {
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO sync_state (id, channel_id, account_ref, baseline_ts, baseline_external_id,
                                 first_sync_done, last_seen_external_id, last_seen_ts,
                                 archive_depth_days, last_scan_at, updated_at)
         VALUES (?, ?, ?, ?, NULL, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(channel_id) DO UPDATE SET
             account_ref = excluded.account_ref,
             baseline_ts = excluded.baseline_ts,
             first_sync_done = excluded.first_sync_done,
             last_seen_external_id = excluded.last_seen_external_id,
             last_seen_ts = excluded.last_seen_ts,
             archive_depth_days = excluded.archive_depth_days,
             last_scan_at = excluded.last_scan_at,
             updated_at = excluded.updated_at",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(channel_id)
    .bind(account_ref)
    .bind(baseline_ts)
    .bind(i64::from(first_sync_done))
    .bind(last_seen_external_id)
    .bind(last_seen_ts)
    .bind(archive_depth_days)
    .bind(last_scan_at)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_first_sync_done(pool: &SqlitePool, channel_id: &str, done: bool) -> AppResult<()> {
    sqlx::query("UPDATE sync_state SET first_sync_done = ?, updated_at = ? WHERE channel_id = ?")
        .bind(i64::from(done))
        .bind(Utc::now())
        .bind(channel_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn shift_baseline_now(pool: &SqlitePool, channel_id: &str) -> AppResult<()> {
    let now = Utc::now();
    sqlx::query(
        "UPDATE sync_state SET baseline_ts = ?, last_seen_ts = ?, updated_at = ? WHERE channel_id = ?",
    )
    .bind(now)
    .bind(now)
    .bind(now)
    .bind(channel_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_thread_cursor(
    pool: &SqlitePool,
    channel_id: &str,
    thread_id: &str,
) -> AppResult<Option<ThreadCursorRow>> {
    let row = sqlx::query_as::<_, ThreadCursorRow>(
        "SELECT id, channel_id, external_thread_id, last_seen_external_id, last_seen_ts, updated_at
         FROM thread_cursors WHERE channel_id = ? AND external_thread_id = ?",
    )
    .bind(channel_id)
    .bind(thread_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn upsert_thread_cursor(
    pool: &SqlitePool,
    channel_id: &str,
    thread_id: &str,
    last_seen_external_id: Option<&str>,
    last_seen_ts: Option<DateTime<Utc>>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO thread_cursors (id, channel_id, external_thread_id, last_seen_external_id,
                                     last_seen_ts, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT(channel_id, external_thread_id) DO UPDATE SET
             last_seen_external_id = excluded.last_seen_external_id,
             last_seen_ts = excluded.last_seen_ts,
             updated_at = excluded.updated_at",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(channel_id)
    .bind(thread_id)
    .bind(last_seen_external_id)
    .bind(last_seen_ts)
    .bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Raw messages
// ---------------------------------------------------------------------------

/// Which of the candidate external ids are already stored (§5.2 rule 1).
pub async fn known_external_ids(
    pool: &SqlitePool,
    channel_id: &str,
    ids: &[String],
) -> AppResult<Vec<String>> {
    let mut out = Vec::new();
    for chunk in ids.chunks(200) {
        let placeholders = std::iter::repeat_n("?", chunk.len())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT external_message_id FROM raw_messages
             WHERE channel_id = ? AND external_message_id IN ({placeholders})"
        );
        let mut q = sqlx::query_as::<_, (String,)>(&sql).bind(channel_id);
        for id in chunk {
            q = q.bind(id);
        }
        for (id,) in q.fetch_all(pool).await? {
            out.push(id);
        }
    }
    Ok(out)
}

pub async fn known_fingerprints(
    pool: &SqlitePool,
    channel_id: &str,
    fps: &[String],
) -> AppResult<Vec<String>> {
    let mut out = Vec::new();
    for chunk in fps.chunks(200) {
        let placeholders = std::iter::repeat_n("?", chunk.len())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT fingerprint FROM raw_messages
             WHERE channel_id = ? AND fingerprint IN ({placeholders})"
        );
        let mut q = sqlx::query_as::<_, (String,)>(&sql).bind(channel_id);
        for fp in chunk {
            q = q.bind(fp);
        }
        for (fp,) in q.fetch_all(pool).await? {
            out.push(fp);
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_raw_message(
    pool: &SqlitePool,
    channel_id: &str,
    msg: &crate::models::RawMessage,
    received_at: Option<DateTime<Utc>>,
    is_historical: bool,
    is_new: bool,
    is_duplicate: bool,
    application_id: Option<&str>,
) -> AppResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let reply_ctx = serde_json::to_string(&msg.reply_context)?;
    sqlx::query(
        "INSERT OR IGNORE INTO raw_messages (id, channel_id, external_message_id, external_thread_id,
                fingerprint, sender_name, sender_handle, body, received_at, is_historical, is_new,
                is_duplicate, application_id, reply_context_json, ingested_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(channel_id)
    .bind(&msg.external_message_id)
    .bind(&msg.external_thread_id)
    .bind(&msg.fingerprint)
    .bind(&msg.sender_name)
    .bind(&msg.sender_handle)
    .bind(&msg.body)
    .bind(received_at)
    .bind(i64::from(is_historical))
    .bind(i64::from(is_new))
    .bind(i64::from(is_duplicate))
    .bind(application_id)
    .bind(reply_ctx)
    .bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn get_raw_message(pool: &SqlitePool, id: &str) -> AppResult<RawMessageRow> {
    sqlx::query_as::<_, RawMessageRow>(
        "SELECT id, channel_id, external_message_id, external_thread_id, fingerprint, sender_name,
                sender_handle, body, received_at, is_historical, is_new, is_duplicate,
                application_id, reply_context_json, ingested_at
         FROM raw_messages WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("raw message {id}")))
}

pub async fn link_raw_message(
    pool: &SqlitePool,
    raw_id: &str,
    application_id: &str,
) -> AppResult<()> {
    sqlx::query("UPDATE raw_messages SET application_id = ? WHERE id = ?")
        .bind(application_id)
        .bind(raw_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Inbox for manual mode: messages that never became a CRM record (§7.2).
pub async fn list_unlinked_messages(
    pool: &SqlitePool,
    limit: i64,
) -> AppResult<Vec<RawMessageRow>> {
    let rows = sqlx::query_as::<_, RawMessageRow>(
        "SELECT id, channel_id, external_message_id, external_thread_id, fingerprint, sender_name,
                sender_handle, body, received_at, is_historical, is_new, is_duplicate,
                application_id, reply_context_json, ingested_at
         FROM raw_messages
         WHERE application_id IS NULL AND is_duplicate = 0
         ORDER BY COALESCE(received_at, ingested_at) DESC
         LIMIT ?",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Clients
// ---------------------------------------------------------------------------

const CLIENT_COLUMNS: &str = "c.id, c.name, c.phone, c.email, c.company, c.city, c.tags, \
     c.is_merged, c.merged_from, c.merged_channels, c.merge_group_id, c.priority, c.status, \
     c.source, c.responsible, c.created_at, c.updated_at";

pub async fn get_client(pool: &SqlitePool, id: &str) -> AppResult<ClientRow> {
    let sql = format!("SELECT {CLIENT_COLUMNS} FROM clients c WHERE c.id = ?");
    sqlx::query_as::<_, ClientRow>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("client {id}")))
}

pub async fn find_client_by_hard_key(
    pool: &SqlitePool,
    phone: Option<&str>,
    email: Option<&str>,
) -> AppResult<Option<ClientRow>> {
    if phone.is_none() && email.is_none() {
        return Ok(None);
    }
    let sql = format!(
        "SELECT {CLIENT_COLUMNS} FROM clients c
         WHERE (?1 IS NOT NULL AND c.phone = ?1)
            OR (?2 IS NOT NULL AND lower(c.email) = lower(?2))
         LIMIT 1"
    );
    let row = sqlx::query_as::<_, ClientRow>(&sql)
        .bind(phone)
        .bind(email)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

pub struct NewClient<'a> {
    pub name: &'a str,
    pub phone: Option<&'a str>,
    pub email: Option<&'a str>,
    pub company: Option<&'a str>,
    pub city: Option<&'a str>,
    pub source: Option<&'a str>,
}

pub async fn insert_client(pool: &SqlitePool, new: NewClient<'_>) -> AppResult<ClientRow> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO clients (id, name, phone, email, company, city, tags, is_merged, merged_from,
                merged_channels, priority, status, source, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, '[]', 0, '[]', '[]', 'normal', 'new', ?, ?, ?)",
    )
    .bind(&id)
    .bind(new.name)
    .bind(new.phone)
    .bind(new.email)
    .bind(new.company)
    .bind(new.city)
    .bind(new.source)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    get_client(pool, &id).await
}

pub async fn touch_client(pool: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE clients SET updated_at = ? WHERE id = ?")
        .bind(Utc::now())
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub struct ClientPatch<'a> {
    pub name: Option<&'a str>,
    pub phone: Option<&'a str>,
    pub email: Option<&'a str>,
    pub company: Option<&'a str>,
    pub city: Option<&'a str>,
    pub status: Option<&'a str>,
    pub priority: Option<&'a str>,
    pub responsible: Option<&'a str>,
    pub source: Option<&'a str>,
    pub tags: Option<&'a str>,
}

pub async fn patch_client(
    pool: &SqlitePool,
    id: &str,
    patch: ClientPatch<'_>,
) -> AppResult<ClientRow> {
    let mut sets: Vec<&str> = Vec::new();
    if patch.name.is_some() {
        sets.push("name = ?");
    }
    if patch.phone.is_some() {
        sets.push("phone = ?");
    }
    if patch.email.is_some() {
        sets.push("email = ?");
    }
    if patch.company.is_some() {
        sets.push("company = ?");
    }
    if patch.city.is_some() {
        sets.push("city = ?");
    }
    if patch.status.is_some() {
        sets.push("status = ?");
    }
    if patch.priority.is_some() {
        sets.push("priority = ?");
    }
    if patch.responsible.is_some() {
        sets.push("responsible = ?");
    }
    if patch.source.is_some() {
        sets.push("source = ?");
    }
    if patch.tags.is_some() {
        sets.push("tags = ?");
    }
    if sets.is_empty() {
        return get_client(pool, id).await;
    }
    sets.push("updated_at = ?");
    let sql = format!("UPDATE clients SET {} WHERE id = ?", sets.join(", "));
    let mut q = sqlx::query(&sql);
    if let Some(v) = patch.name {
        q = q.bind(v);
    }
    if let Some(v) = patch.phone {
        q = q.bind(v);
    }
    if let Some(v) = patch.email {
        q = q.bind(v);
    }
    if let Some(v) = patch.company {
        q = q.bind(v);
    }
    if let Some(v) = patch.city {
        q = q.bind(v);
    }
    if let Some(v) = patch.status {
        q = q.bind(v);
    }
    if let Some(v) = patch.priority {
        q = q.bind(v);
    }
    if let Some(v) = patch.responsible {
        q = q.bind(v);
    }
    if let Some(v) = patch.source {
        q = q.bind(v);
    }
    if let Some(v) = patch.tags {
        q = q.bind(v);
    }
    q = q.bind(Utc::now()).bind(id);
    q.execute(pool).await?;
    get_client(pool, id).await
}

pub async fn set_client_merged(
    pool: &SqlitePool,
    id: &str,
    is_merged: bool,
    merged_from: &[String],
    merged_channels: &[String],
    merge_group_id: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE clients SET is_merged = ?, merged_from = ?, merged_channels = ?,
                merge_group_id = ?, updated_at = ? WHERE id = ?",
    )
    .bind(i64::from(is_merged))
    .bind(serde_json::to_string(merged_from)?)
    .bind(serde_json::to_string(merged_channels)?)
    .bind(merge_group_id)
    .bind(Utc::now())
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_clients(
    pool: &SqlitePool,
    filter: ClientFilter,
    query: Option<&str>,
    sort: ClientSort,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<ClientListRow>> {
    let mut where_parts: Vec<String> = Vec::new();

    match filter {
        ClientFilter::AllNew => where_parts.push(
            "EXISTS (SELECT 1 FROM applications a3 WHERE a3.client_id = c.id AND a3.is_new = 1)"
                .into(),
        ),
        ClientFilter::New => where_parts.push(
            "EXISTS (SELECT 1 FROM applications a3 WHERE a3.client_id = c.id AND a3.is_new = 1)"
                .into(),
        ),
        ClientFilter::InProgress => where_parts.push("c.status = 'in_progress'".into()),
        ClientFilter::Merged => where_parts.push("c.is_merged = 1".into()),
        ClientFilter::Hot => {
            where_parts.push("(c.priority = 'high' OR EXISTS (SELECT 1 FROM applications a3 WHERE a3.client_id = c.id AND a3.urgency = 'high'))".into())
        }
        ClientFilter::Archive => where_parts.push(
            "NOT EXISTS (SELECT 1 FROM applications a3 WHERE a3.client_id = c.id AND a3.is_new = 1)"
                .into(),
        ),
        ClientFilter::All => {}
    }

    if let Some(q) = query {
        let q = q.trim();
        if !q.is_empty() {
            where_parts.push(
                "(lower(c.name) LIKE ?1 OR lower(COALESCE(c.phone,'')) LIKE ?1
                  OR lower(COALESCE(c.email,'')) LIKE ?1 OR lower(COALESCE(c.company,'')) LIKE ?1
                  OR EXISTS (SELECT 1 FROM applications a4 WHERE a4.client_id = c.id
                             AND (lower(a4.raw_text) LIKE ?1 OR lower(COALESCE(a4.summary,'')) LIKE ?1)))"
                    .into(),
            );
        }
    }

    let order = match sort {
        ClientSort::Activity => "last_activity DESC",
        ClientSort::Count => "app_count DESC, last_activity DESC",
        ClientSort::Alpha => "lower(c.name) ASC",
    };

    let where_sql = if where_parts.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_parts.join(" AND "))
    };

    let sql = format!(
        "SELECT {CLIENT_COLUMNS},
                COALESCE(MAX(a.created_at), c.updated_at) AS last_activity,
                COUNT(DISTINCT a.id) AS app_count,
                COALESCE(SUM(CASE WHEN a.is_new = 1 THEN 1 ELSE 0 END), 0) AS new_count,
                COALESCE(SUM(CASE WHEN a.is_new = 1 AND a.is_unseen = 1 THEN 1 ELSE 0 END), 0) AS unseen_count,
                COALESCE(GROUP_CONCAT(DISTINCT ch.type), '') AS channel_types
         FROM clients c
         LEFT JOIN applications a ON a.client_id = c.id
         LEFT JOIN channels ch ON ch.id = a.channel_id
         {where_sql}
         GROUP BY c.id
         ORDER BY {order}
         LIMIT ?2 OFFSET ?3"
    );

    let mut q = sqlx::query_as::<_, ClientListRow>(&sql);
    if let Some(qq) = query {
        let like = format!("%{}%", qq.trim().to_lowercase());
        q = q.bind(like);
    } else {
        q = q.bind("");
    }
    q = q.bind(limit).bind(offset);
    Ok(q.fetch_all(pool).await?)
}

pub async fn count_clients(pool: &SqlitePool, filter: ClientFilter) -> AppResult<i64> {
    let clause = match filter {
        ClientFilter::All => "1=1",
        ClientFilter::AllNew | ClientFilter::New => {
            "EXISTS (SELECT 1 FROM applications a3 WHERE a3.client_id = c.id AND a3.is_new = 1)"
        }
        ClientFilter::InProgress => "c.status = 'in_progress'",
        ClientFilter::Merged => "c.is_merged = 1",
        ClientFilter::Hot => "(c.priority = 'high' OR EXISTS (SELECT 1 FROM applications a3 WHERE a3.client_id = c.id AND a3.urgency = 'high'))",
        ClientFilter::Archive => {
            "NOT EXISTS (SELECT 1 FROM applications a3 WHERE a3.client_id = c.id AND a3.is_new = 1)"
        }
    };
    let sql = format!("SELECT COUNT(*) FROM clients c WHERE {clause}");
    let (n,): (i64,) = sqlx::query_as(&sql).fetch_one(pool).await?;
    Ok(n)
}

// ---------------------------------------------------------------------------
// Applications
// ---------------------------------------------------------------------------

pub const APPLICATION_COLUMNS: &str = "id, client_id, channel_id, external_message_id, \
     external_thread_id, raw_text, summary, category, urgency, status, ai_confidence, \
     is_part_of_merge, merge_group_id, is_historical, is_new, is_unseen, source_kind, \
     reply_context_json, sender_name, sender_handle, is_manual, created_at, updated_at";

pub async fn get_application(pool: &SqlitePool, id: &str) -> AppResult<ApplicationRow> {
    let sql = format!("SELECT {APPLICATION_COLUMNS} FROM applications WHERE id = ?");
    sqlx::query_as::<_, ApplicationRow>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("application {id}")))
}

pub async fn find_application_by_external(
    pool: &SqlitePool,
    channel_id: &str,
    external_id: &str,
) -> AppResult<Option<ApplicationRow>> {
    let sql = format!(
        "SELECT {APPLICATION_COLUMNS} FROM applications
         WHERE channel_id = ? AND external_message_id = ?"
    );
    let row = sqlx::query_as::<_, ApplicationRow>(&sql)
        .bind(channel_id)
        .bind(external_id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

pub async fn list_client_applications(
    pool: &SqlitePool,
    client_id: &str,
) -> AppResult<Vec<ApplicationRow>> {
    let sql = format!(
        "SELECT {APPLICATION_COLUMNS} FROM applications WHERE client_id = ?
         ORDER BY created_at DESC"
    );
    let rows = sqlx::query_as::<_, ApplicationRow>(&sql)
        .bind(client_id)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

pub struct NewApplication<'a> {
    pub client_id: &'a str,
    pub channel_id: &'a str,
    pub external_message_id: Option<&'a str>,
    pub external_thread_id: Option<&'a str>,
    pub raw_text: &'a str,
    pub summary: Option<&'a str>,
    pub category: Option<&'a str>,
    pub urgency: Option<&'a str>,
    pub ai_confidence: Option<f64>,
    pub is_historical: bool,
    pub is_new: bool,
    pub source_kind: &'a str,
    pub reply_context: &'a ReplyContext,
    pub sender_name: Option<&'a str>,
    pub sender_handle: Option<&'a str>,
    pub is_manual: bool,
    pub created_at: Option<DateTime<Utc>>,
}

pub async fn insert_application(
    pool: &SqlitePool,
    new: NewApplication<'_>,
) -> AppResult<ApplicationRow> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now();
    let created = new.created_at.unwrap_or(now);
    let status = if new.is_historical { "archive" } else { "new" };
    sqlx::query(
        "INSERT INTO applications (id, client_id, channel_id, external_message_id,
                external_thread_id, raw_text, summary, category, urgency, status, ai_confidence,
                is_part_of_merge, is_historical, is_new, is_unseen, source_kind, reply_context_json,
                sender_name, sender_handle, is_manual, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(new.client_id)
    .bind(new.channel_id)
    .bind(new.external_message_id)
    .bind(new.external_thread_id)
    .bind(new.raw_text)
    .bind(new.summary)
    .bind(new.category)
    .bind(new.urgency)
    .bind(status)
    .bind(new.ai_confidence)
    .bind(i64::from(new.is_historical))
    .bind(i64::from(new.is_new))
    .bind(i64::from(new.is_new))
    .bind(new.source_kind)
    .bind(serde_json::to_string(new.reply_context)?)
    .bind(new.sender_name)
    .bind(new.sender_handle)
    .bind(i64::from(new.is_manual))
    .bind(created)
    .bind(now)
    .execute(pool)
    .await?;
    get_application(pool, &id).await
}

pub async fn set_application_novelty(
    pool: &SqlitePool,
    id: &str,
    is_historical: bool,
    is_new: bool,
    source_kind: &str,
    manual: bool,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE applications SET is_historical = ?, is_new = ?, source_kind = ?,
                is_manual = CASE WHEN ? = 1 THEN 1 ELSE is_manual END,
                status = CASE WHEN ? = 1 THEN 'archive' ELSE status END,
                updated_at = ? WHERE id = ?",
    )
    .bind(i64::from(is_historical))
    .bind(i64::from(is_new))
    .bind(source_kind)
    .bind(i64::from(manual))
    .bind(i64::from(is_historical))
    .bind(Utc::now())
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn mark_application_seen(pool: &SqlitePool, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE applications SET is_unseen = 0 WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn mark_client_seen(pool: &SqlitePool, client_id: &str) -> AppResult<()> {
    sqlx::query("UPDATE applications SET is_unseen = 0 WHERE client_id = ?")
        .bind(client_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_application_status(pool: &SqlitePool, id: &str, status: &str) -> AppResult<()> {
    sqlx::query("UPDATE applications SET status = ?, updated_at = ? WHERE id = ?")
        .bind(status)
        .bind(Utc::now())
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_application_ai(
    pool: &SqlitePool,
    id: &str,
    category: Option<&str>,
    urgency: Option<&str>,
    summary: Option<&str>,
    confidence: Option<f64>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE applications SET category = COALESCE(?, category),
                urgency = COALESCE(?, urgency), summary = COALESCE(?, summary),
                ai_confidence = COALESCE(?, ai_confidence), updated_at = ? WHERE id = ?",
    )
    .bind(category)
    .bind(urgency)
    .bind(summary)
    .bind(confidence)
    .bind(Utc::now())
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_application_merge(
    pool: &SqlitePool,
    id: &str,
    is_part_of_merge: bool,
    merge_group_id: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE applications SET is_part_of_merge = ?, merge_group_id = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(i64::from(is_part_of_merge))
    .bind(merge_group_id)
    .bind(Utc::now())
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn move_application_to_client(
    pool: &SqlitePool,
    application_id: &str,
    client_id: &str,
) -> AppResult<()> {
    sqlx::query("UPDATE applications SET client_id = ?, updated_at = ? WHERE id = ?")
        .bind(client_id)
        .bind(Utc::now())
        .bind(application_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn insert_application_source(
    pool: &SqlitePool,
    application_id: &str,
    raw: &Value,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO application_sources (id, application_id, raw_message_json, created_at)
         VALUES (?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(application_id)
    .bind(serde_json::to_string(raw)?)
    .bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_application_sources(
    pool: &SqlitePool,
    application_id: &str,
) -> AppResult<Vec<Value>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT raw_message_json FROM application_sources WHERE application_id = ?
         ORDER BY created_at ASC",
    )
    .bind(application_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(raw,)| serde_json::from_str(&raw).ok())
        .collect())
}

// ---------------------------------------------------------------------------
// Outbound messages
// ---------------------------------------------------------------------------

pub const MESSAGE_OUT_COLUMNS: &str = "id, application_id, client_id, channel_id, channel_type, \
     account_ref, reply_to_external_id, thread_id, body, attachments_json, status, error, \
     external_id, sent_at, created_at";

pub async fn insert_message_out(
    pool: &SqlitePool,
    application_id: Option<&str>,
    client_id: Option<&str>,
    channel_id: Option<&str>,
    ctx: &ReplyContext,
    body: &str,
    attachments: &Value,
) -> AppResult<MessageOutRow> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO messages_out (id, application_id, client_id, channel_id, channel_type,
                account_ref, reply_to_external_id, thread_id, body, attachments_json, status,
                created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'queued', ?)",
    )
    .bind(&id)
    .bind(application_id)
    .bind(client_id)
    .bind(channel_id)
    .bind(&ctx.channel)
    .bind(&ctx.account_ref)
    .bind(&ctx.reply_to_external_id)
    .bind(&ctx.external_thread_id)
    .bind(body)
    .bind(serde_json::to_string(attachments)?)
    .bind(now)
    .execute(pool)
    .await?;
    get_message_out(pool, &id).await
}

pub async fn get_message_out(pool: &SqlitePool, id: &str) -> AppResult<MessageOutRow> {
    let sql = format!("SELECT {MESSAGE_OUT_COLUMNS} FROM messages_out WHERE id = ?");
    sqlx::query_as::<_, MessageOutRow>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("message_out {id}")))
}

pub async fn finish_message_out(
    pool: &SqlitePool,
    id: &str,
    status: &str,
    error: Option<&str>,
    external_id: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE messages_out SET status = ?, error = ?, external_id = ?, sent_at = ?
         WHERE id = ?",
    )
    .bind(status)
    .bind(error)
    .bind(external_id)
    .bind(if status == "sent" {
        Some(Utc::now())
    } else {
        None
    })
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_application_messages(
    pool: &SqlitePool,
    application_id: &str,
) -> AppResult<Vec<MessageOutRow>> {
    let sql = format!(
        "SELECT {MESSAGE_OUT_COLUMNS} FROM messages_out WHERE application_id = ?
         ORDER BY created_at ASC"
    );
    let rows = sqlx::query_as::<_, MessageOutRow>(&sql)
        .bind(application_id)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Drafts
// ---------------------------------------------------------------------------

pub async fn get_draft(
    pool: &SqlitePool,
    application_id: &str,
    channel_type: &str,
    account_ref: &str,
) -> AppResult<Option<DraftRow>> {
    let row = sqlx::query_as::<_, DraftRow>(
        "SELECT id, application_id, channel_type, account_ref, body, updated_at
         FROM drafts WHERE application_id = ? AND channel_type = ? AND account_ref = ?",
    )
    .bind(application_id)
    .bind(channel_type)
    .bind(account_ref)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn upsert_draft(
    pool: &SqlitePool,
    application_id: &str,
    channel_type: &str,
    account_ref: &str,
    body: &str,
) -> AppResult<DraftRow> {
    let now = Utc::now();
    if body.trim().is_empty() {
        sqlx::query(
            "DELETE FROM drafts WHERE application_id = ? AND channel_type = ? AND account_ref = ?",
        )
        .bind(application_id)
        .bind(channel_type)
        .bind(account_ref)
        .execute(pool)
        .await?;
        return Ok(DraftRow {
            id: String::new(),
            application_id: application_id.to_string(),
            channel_type: channel_type.to_string(),
            account_ref: account_ref.to_string(),
            body: String::new(),
            updated_at: now,
        });
    }
    sqlx::query(
        "INSERT INTO drafts (id, application_id, channel_type, account_ref, body, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT(application_id, channel_type, account_ref) DO UPDATE SET
             body = excluded.body, updated_at = excluded.updated_at",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(application_id)
    .bind(channel_type)
    .bind(account_ref)
    .bind(body)
    .bind(now)
    .execute(pool)
    .await?;
    get_draft(pool, application_id, channel_type, account_ref)
        .await?
        .ok_or_else(|| AppError::Internal("draft vanished after upsert".into()))
}

pub async fn list_drafts_for_client(
    pool: &SqlitePool,
    client_id: &str,
) -> AppResult<Vec<DraftRow>> {
    let rows = sqlx::query_as::<_, DraftRow>(
        "SELECT d.id, d.application_id, d.channel_type, d.account_ref, d.body, d.updated_at
         FROM drafts d JOIN applications a ON a.id = d.application_id
         WHERE a.client_id = ? ORDER BY d.updated_at DESC",
    )
    .bind(client_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Merge log
// ---------------------------------------------------------------------------

pub async fn insert_merge_log(
    pool: &SqlitePool,
    client_id: &str,
    application_ids: &[String],
    method: &str,
    score: Option<f64>,
    reason: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO merge_log (id, client_id, application_ids_json, method, score, reason, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(client_id)
    .bind(serde_json::to_string(application_ids)?)
    .bind(method)
    .bind(score)
    .bind(reason)
    .bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_merge_log(pool: &SqlitePool, client_id: &str) -> AppResult<Vec<MergeLogRow>> {
    let rows = sqlx::query_as::<_, MergeLogRow>(
        "SELECT id, client_id, application_ids_json, method, score, reason, created_at
         FROM merge_log WHERE client_id = ? ORDER BY created_at DESC",
    )
    .bind(client_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// AI log
// ---------------------------------------------------------------------------

/// Insert an AI trace row. The argument list mirrors the table on purpose, so it
/// stays obvious which column each value lands in.
#[allow(clippy::too_many_arguments)]
pub async fn insert_ai_log(
    pool: &SqlitePool,
    application_id: Option<&str>,
    stage: &str,
    request: Option<&Value>,
    response: Option<&Value>,
    ok: bool,
    error: Option<&str>,
    duration_ms: i64,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO ai_log (id, application_id, stage, request_json, response_json, ok, error,
                duration_ms, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(application_id)
    .bind(stage)
    .bind(request.map(|v| v.to_string()))
    .bind(response.map(|v| v.to_string()))
    .bind(i64::from(ok))
    .bind(error)
    .bind(duration_ms)
    .bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(())
}

/// Row shape returned by [`list_ai_log`].
type AiLogRow = (
    String,
    String,
    String,
    Option<String>,
    i64,
    Option<String>,
    Option<String>,
);

pub async fn list_ai_log(pool: &SqlitePool, application_id: &str) -> AppResult<Vec<Value>> {
    let rows: Vec<AiLogRow> = sqlx::query_as(
        "SELECT id, stage, created_at, response_json, ok, error, request_json
             FROM ai_log WHERE application_id = ? ORDER BY created_at DESC LIMIT 50",
    )
    .bind(application_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, stage, created_at, response, ok, error, request)| {
            serde_json::json!({
                "id": id,
                "stage": stage,
                "created_at": created_at,
                "response": response.and_then(|r| serde_json::from_str::<Value>(&r).ok()),
                "request": request.and_then(|r| serde_json::from_str::<Value>(&r).ok()),
                "ok": ok == 1,
                "error": error,
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Global stats
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize, Default)]
pub struct GlobalStats {
    pub clients: i64,
    pub applications: i64,
    pub new_count: i64,
    pub archive_count: i64,
    pub unseen_count: i64,
    pub merged_clients: i64,
    pub drafts: i64,
    pub channels: i64,
}

pub async fn global_stats(pool: &SqlitePool) -> AppResult<GlobalStats> {
    let (clients,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM clients")
        .fetch_one(pool)
        .await?;
    let (applications,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM applications")
        .fetch_one(pool)
        .await?;
    let (new_count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM applications WHERE is_new = 1")
        .fetch_one(pool)
        .await?;
    let (archive_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM applications WHERE is_historical = 1")
            .fetch_one(pool)
            .await?;
    let (unseen_count,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM applications WHERE is_new = 1 AND is_unseen = 1")
            .fetch_one(pool)
            .await?;
    let (merged_clients,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM clients WHERE is_merged = 1")
            .fetch_one(pool)
            .await?;
    let (drafts,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM drafts")
        .fetch_one(pool)
        .await?;
    let (channels,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM channels")
        .fetch_one(pool)
        .await?;
    Ok(GlobalStats {
        clients,
        applications,
        new_count,
        archive_count,
        unseen_count,
        merged_clients,
        drafts,
        channels,
    })
}

/// Wipe cached content but keep channels/sync baselines (§11 «Очистить кэш»).
pub async fn clear_cache(pool: &SqlitePool) -> AppResult<()> {
    for stmt in [
        "DELETE FROM messages_out",
        "DELETE FROM drafts",
        "DELETE FROM application_sources",
        "DELETE FROM ai_log",
    ] {
        sqlx::query(stmt).execute(pool).await?;
    }
    Ok(())
}

/// "Стереть все данные" (§11): everything except the schema.
pub async fn erase_all(pool: &SqlitePool) -> AppResult<()> {
    for stmt in [
        "DELETE FROM messages_out",
        "DELETE FROM drafts",
        "DELETE FROM application_sources",
        "DELETE FROM merge_log",
        "DELETE FROM ai_log",
        "DELETE FROM raw_messages",
        "DELETE FROM applications",
        "DELETE FROM clients",
        "DELETE FROM thread_cursors",
        "DELETE FROM sync_state",
        "DELETE FROM channels",
        "DELETE FROM settings",
    ] {
        sqlx::query(stmt).execute(pool).await?;
    }
    Ok(())
}
