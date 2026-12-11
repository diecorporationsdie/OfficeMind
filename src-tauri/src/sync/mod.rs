// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! The ingest pipeline (§7.1):
//! `[Ingest] → [Normalize] → [Novelty detect] → [Classify] → [Extract] → [Match/Dedupe] → [CRM upsert] → [Notify UI]`.

pub mod novelty;
pub mod pipeline;
pub mod runner;

pub use novelty::{
    advance_account_cursor, advance_cursor, detect, fingerprint, parse_ts, KnownIndex,
    NoveltyReason, NoveltyVerdict, SyncState, ThreadCursor, DEFAULT_ARCHIVE_DEPTH_DAYS,
};
pub use pipeline::{IngestOutcome, IngestStats, Pipeline};
