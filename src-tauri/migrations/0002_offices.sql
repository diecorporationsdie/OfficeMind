-- SPDX-License-Identifier: AGPL-3.0-or-later
-- OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.
--
-- v1.3 architecture: Offices → Director (orchestrator) → Desks (workers).
--
-- An Office is an isolated workspace. Every office owns exactly one Director — the
-- orchestrator that receives normalized payloads from desks, dedupes them, merges
-- duplicates and writes the CRM. A Desk is a worker bound to one channel account;
-- it can be given a task (what to extract) and input data types (what to accept).

CREATE TABLE IF NOT EXISTS offices (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    description  TEXT,
    color        TEXT NOT NULL DEFAULT 'amber',
    status       TEXT NOT NULL DEFAULT 'idle',   -- idle | working | paused
    -- Director tuning, per office.
    auto_merge   INTEGER NOT NULL DEFAULT 1,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

-- One Director per office. Kept as its own row so the office's orchestration
-- settings and counters can evolve without touching the office record.
CREATE TABLE IF NOT EXISTS directors (
    id                 TEXT PRIMARY KEY,
    office_id          TEXT NOT NULL UNIQUE REFERENCES offices(id) ON DELETE CASCADE,
    name               TEXT NOT NULL DEFAULT 'Директор',
    -- What the director is allowed to do with what the desks hand over.
    merge_strategy     TEXT NOT NULL DEFAULT 'hard_keys_then_semantic',
    dedupe_enabled     INTEGER NOT NULL DEFAULT 1,
    crm_autocreate     INTEGER NOT NULL DEFAULT 1,
    instructions       TEXT,
    last_report_at     TEXT,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS desks (
    id             TEXT PRIMARY KEY,
    office_id      TEXT NOT NULL REFERENCES offices(id) ON DELETE CASCADE,
    channel_id     TEXT REFERENCES channels(id) ON DELETE SET NULL,
    name           TEXT NOT NULL,
    -- The task assigned to this desk, e.g. "разбирать заявки на сайты".
    task           TEXT,
    -- JSON array of accepted input kinds: ["message","email","whatsapp"].
    input_kinds    TEXT NOT NULL DEFAULT '[]',
    -- JSON object of desk-level extraction hints / field mapping.
    output_schema  TEXT NOT NULL DEFAULT '{}',
    status         TEXT NOT NULL DEFAULT 'idle', -- idle | working | paused | error
    last_error     TEXT,
    last_run_at    TEXT,
    processed_count INTEGER NOT NULL DEFAULT 0,
    -- Normalized payloads waiting for the director (0 = queue is drained).
    queue_depth    INTEGER NOT NULL DEFAULT 0,
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_desks_office ON desks(office_id);
CREATE INDEX IF NOT EXISTS idx_desks_channel ON desks(channel_id);

-- Which desk produced an application, and which office it belongs to.
ALTER TABLE applications ADD COLUMN desk_id TEXT REFERENCES desks(id) ON DELETE SET NULL;
ALTER TABLE applications ADD COLUMN office_id TEXT REFERENCES offices(id) ON DELETE SET NULL;
ALTER TABLE applications ADD COLUMN director_report TEXT;

CREATE INDEX IF NOT EXISTS idx_applications_office ON applications(office_id);
CREATE INDEX IF NOT EXISTS idx_applications_desk ON applications(desk_id);

-- The director's audit trail: what each desk handed over and what it decided.
CREATE TABLE IF NOT EXISTS director_events (
    id             TEXT PRIMARY KEY,
    office_id      TEXT NOT NULL REFERENCES offices(id) ON DELETE CASCADE,
    desk_id        TEXT,
    application_id TEXT,
    client_id      TEXT,
    action         TEXT NOT NULL, -- received | merged | created_client | skipped | error
    detail         TEXT,
    created_at     TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_director_events_office ON director_events(office_id, created_at);
