-- SPDX-License-Identifier: AGPL-3.0-or-later
-- OfficeMind schema v1.2 — clients, channels, sync_state (baseline/cursors), applications
-- with historical/new novelty flags, outbound messages, drafts, merge log.

PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS clients (
    id            TEXT PRIMARY KEY,
    name          TEXT NOT NULL DEFAULT '',
    phone         TEXT,
    email         TEXT,
    company       TEXT,
    city          TEXT,
    tags          TEXT NOT NULL DEFAULT '[]',   -- JSON array
    is_merged     INTEGER NOT NULL DEFAULT 0,
    merged_from   TEXT NOT NULL DEFAULT '[]',   -- JSON array of application ids
    merged_channels TEXT NOT NULL DEFAULT '[]', -- JSON array of channel types
    merge_group_id TEXT,
    priority      TEXT NOT NULL DEFAULT 'normal', -- low | normal | high
    status        TEXT NOT NULL DEFAULT 'new',    -- new | in_progress | answered | archive
    source        TEXT,
    responsible   TEXT,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS channels (
    id           TEXT PRIMARY KEY,
    type         TEXT NOT NULL,                -- telegram | gmailcom | mailru | whatsapp | max
    label        TEXT NOT NULL DEFAULT '',
    account_ref  TEXT NOT NULL,                -- accounts/<type>/<file>
    display_name TEXT NOT NULL DEFAULT '',
    handle       TEXT,                         -- @username / phone / e-mail
    is_active    INTEGER NOT NULL DEFAULT 1,
    online       INTEGER NOT NULL DEFAULT 0,
    last_error   TEXT,
    created_at   TEXT NOT NULL,
    UNIQUE (type, account_ref)
);

CREATE TABLE IF NOT EXISTS sync_state (
    id                     TEXT PRIMARY KEY,
    channel_id             TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    account_ref            TEXT NOT NULL,
    baseline_ts            TEXT,
    baseline_external_id   TEXT,
    first_sync_done        INTEGER NOT NULL DEFAULT 0,
    last_seen_external_id  TEXT,
    last_seen_ts           TEXT,
    archive_depth_days     INTEGER NOT NULL DEFAULT 30,
    last_scan_at           TEXT,
    updated_at             TEXT NOT NULL,
    UNIQUE (channel_id)
);

-- Per-thread cursors: "everything after the cursor is new" (§5.2).
CREATE TABLE IF NOT EXISTS thread_cursors (
    id                    TEXT PRIMARY KEY,
    channel_id            TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    external_thread_id    TEXT NOT NULL,
    last_seen_external_id TEXT,
    last_seen_ts          TEXT,
    updated_at            TEXT NOT NULL,
    UNIQUE (channel_id, external_thread_id)
);

CREATE TABLE IF NOT EXISTS applications (
    id                    TEXT PRIMARY KEY,
    client_id             TEXT NOT NULL REFERENCES clients(id) ON DELETE CASCADE,
    channel_id            TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    external_message_id   TEXT,
    external_thread_id    TEXT,
    raw_text              TEXT NOT NULL DEFAULT '',
    summary               TEXT,
    category              TEXT,               -- request | noise | system | ad
    urgency               TEXT,               -- low | normal | high
    status                TEXT NOT NULL DEFAULT 'new', -- new | in_progress | answered | archive
    ai_confidence         REAL,
    is_part_of_merge      INTEGER NOT NULL DEFAULT 0,
    merge_group_id        TEXT,
    is_historical         INTEGER NOT NULL DEFAULT 0,
    is_new                INTEGER NOT NULL DEFAULT 0,
    is_unseen             INTEGER NOT NULL DEFAULT 1,
    source_kind           TEXT NOT NULL DEFAULT 'new', -- new | historical
    reply_context_json    TEXT NOT NULL,
    sender_name           TEXT,
    sender_handle         TEXT,
    is_manual             INTEGER NOT NULL DEFAULT 0,  -- manually created / manually re-marked
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_applications_client ON applications(client_id);
CREATE INDEX IF NOT EXISTS idx_applications_channel ON applications(channel_id);
CREATE INDEX IF NOT EXISTS idx_applications_new ON applications(is_new, is_unseen);
CREATE UNIQUE INDEX IF NOT EXISTS idx_applications_ext
    ON applications(channel_id, external_message_id)
    WHERE external_message_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS raw_messages (
    id                    TEXT PRIMARY KEY,
    channel_id            TEXT NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    external_message_id   TEXT,
    external_thread_id    TEXT,
    fingerprint           TEXT,
    sender_name           TEXT,
    sender_handle         TEXT,
    body                  TEXT NOT NULL DEFAULT '',
    received_at           TEXT,
    is_historical         INTEGER NOT NULL DEFAULT 0,
    is_new                INTEGER NOT NULL DEFAULT 0,
    is_duplicate          INTEGER NOT NULL DEFAULT 0,
    application_id        TEXT,
    reply_context_json    TEXT NOT NULL,
    ingested_at           TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_raw_messages_channel ON raw_messages(channel_id, received_at);
CREATE UNIQUE INDEX IF NOT EXISTS idx_raw_messages_ext
    ON raw_messages(channel_id, external_message_id)
    WHERE external_message_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_raw_messages_fp ON raw_messages(channel_id, fingerprint);

CREATE TABLE IF NOT EXISTS messages_out (
    id                    TEXT PRIMARY KEY,
    application_id        TEXT REFERENCES applications(id) ON DELETE SET NULL,
    client_id             TEXT REFERENCES clients(id) ON DELETE SET NULL,
    channel_id            TEXT REFERENCES channels(id) ON DELETE SET NULL,
    channel_type          TEXT NOT NULL,
    account_ref           TEXT NOT NULL,
    reply_to_external_id  TEXT,
    thread_id             TEXT,
    body                  TEXT NOT NULL DEFAULT '',
    attachments_json      TEXT NOT NULL DEFAULT '[]',
    status                TEXT NOT NULL DEFAULT 'queued', -- queued | sent | failed
    error                 TEXT,
    external_id           TEXT,
    sent_at               TEXT,
    created_at            TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_messages_out_app ON messages_out(application_id);

CREATE TABLE IF NOT EXISTS drafts (
    id              TEXT PRIMARY KEY,
    application_id  TEXT NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
    channel_type    TEXT NOT NULL,
    account_ref     TEXT NOT NULL,
    body            TEXT NOT NULL DEFAULT '',
    updated_at      TEXT NOT NULL,
    UNIQUE (application_id, channel_type, account_ref)
);

CREATE TABLE IF NOT EXISTS application_sources (
    id                TEXT PRIMARY KEY,
    application_id    TEXT NOT NULL REFERENCES applications(id) ON DELETE CASCADE,
    raw_message_json  TEXT NOT NULL,
    created_at        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS merge_log (
    id               TEXT PRIMARY KEY,
    client_id        TEXT NOT NULL REFERENCES clients(id) ON DELETE CASCADE,
    application_ids_json TEXT NOT NULL,
    method           TEXT NOT NULL,     -- hard_key | semantic | manual
    score            REAL,
    reason           TEXT,
    created_at       TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_log (
    id              TEXT PRIMARY KEY,
    application_id  TEXT,
    stage           TEXT NOT NULL,      -- classify | extract | match | reply
    request_json    TEXT,
    response_json   TEXT,
    ok              INTEGER NOT NULL DEFAULT 1,
    error           TEXT,
    duration_ms     INTEGER,
    created_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key    TEXT PRIMARY KEY,
    value  TEXT NOT NULL
);
