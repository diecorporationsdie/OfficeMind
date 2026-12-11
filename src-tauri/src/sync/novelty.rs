// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Novelty detection: "old (historical) vs new" (§5).
//!
//! This module is deliberately free of I/O so the rules from §5.2 can be
//! unit-tested exhaustively. The database layer feeds it a [`SyncState`], the
//! per-thread cursor and a [`KnownIndex`] of ids/fingerprints already stored.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};

use crate::models::{RawMessage, SourceKind};

/// Default "archive depth" from §5.1: 30 days.
pub const DEFAULT_ARCHIVE_DEPTH_DAYS: i64 = 30;

/// Baseline and cursors for one account — the `sync_state` row (§8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncState {
    pub channel_id: String,
    pub account_ref: String,
    /// The moment the account was connected: anything strictly older is historical.
    pub baseline_ts: Option<DateTime<Utc>>,
    pub baseline_external_id: Option<String>,
    /// False until the first full sync finished; everything before that is historical
    /// and must not raise notifications (§5.2 rule 5).
    pub first_sync_done: bool,
    pub last_seen_external_id: Option<String>,
    pub last_seen_ts: Option<DateTime<Utc>>,
    /// 7 / 30 / 90 days, or a very large number for "everything".
    pub archive_depth_days: i64,
    pub last_scan_at: Option<DateTime<Utc>>,
}

impl SyncState {
    /// A fresh state for a newly connected account: baseline is "now".
    pub fn fresh(
        channel_id: impl Into<String>,
        account_ref: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            channel_id: channel_id.into(),
            account_ref: account_ref.into(),
            baseline_ts: Some(now),
            baseline_external_id: None,
            first_sync_done: false,
            last_seen_external_id: None,
            last_seen_ts: None,
            archive_depth_days: DEFAULT_ARCHIVE_DEPTH_DAYS,
            last_scan_at: None,
        }
    }

    /// "Move the start point to now" (§5.7): everything accumulated becomes archive.
    pub fn shift_baseline_to_now(&mut self, now: DateTime<Utc>) {
        self.baseline_ts = Some(now);
        self.last_seen_ts = Some(now);
        self.updated_stamp(now);
    }

    fn updated_stamp(&mut self, now: DateTime<Utc>) {
        self.last_scan_at = Some(now);
    }
}

/// Per-thread cursor: "everything after the cursor is new" (§5.2 rule 3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadCursor {
    pub external_thread_id: String,
    pub last_seen_external_id: Option<String>,
    pub last_seen_ts: Option<DateTime<Utc>>,
}

/// What the database already holds for the messages being considered.
#[derive(Debug, Clone, Default)]
pub struct KnownIndex {
    pub external_ids: HashSet<String>,
    pub fingerprints: HashSet<String>,
}

impl KnownIndex {
    pub fn with_ids<I, S>(ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            external_ids: ids.into_iter().map(Into::into).collect(),
            fingerprints: HashSet::new(),
        }
    }

    pub fn insert_id(&mut self, id: impl Into<String>) {
        self.external_ids.insert(id.into());
    }

    pub fn insert_fingerprint(&mut self, fp: impl Into<String>) {
        self.fingerprints.insert(fp.into());
    }
}

/// Why the detector decided what it decided — surfaced in the AI `reason` and in logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoveltyReason {
    /// The provider id is already stored: a repeat, never "new" (§5.2 rule 1).
    DuplicateExternalId,
    /// Same (from, subject, date, body hash) fingerprint as a stored message.
    DuplicateFingerprint,
    /// First full sync has not completed yet: treat everything as history (§5.2 rule 5).
    FirstSyncInProgress,
    /// Older than (or exactly at) the account baseline.
    OlderThanBaseline,
    /// Newer than the account baseline.
    AfterBaseline,
    /// Newer than the per-thread cursor.
    AfterCursor,
    /// Older than (or exactly at) the per-thread cursor.
    OlderThanCursor,
    /// No timestamp and no cursor: the message simply appeared after the first sync.
    ArrivedAfterFirstSync,
    /// Nothing to compare against — conservative: historical, no notifications.
    NoReference,
}

impl NoveltyReason {
    pub fn as_str(self) -> &'static str {
        match self {
            NoveltyReason::DuplicateExternalId => "duplicate_external_id",
            NoveltyReason::DuplicateFingerprint => "duplicate_fingerprint",
            NoveltyReason::FirstSyncInProgress => "first_sync_in_progress",
            NoveltyReason::OlderThanBaseline => "older_than_baseline",
            NoveltyReason::AfterBaseline => "after_baseline",
            NoveltyReason::AfterCursor => "after_cursor",
            NoveltyReason::OlderThanCursor => "older_than_cursor",
            NoveltyReason::ArrivedAfterFirstSync => "arrived_after_first_sync",
            NoveltyReason::NoReference => "no_reference",
        }
    }
}

/// The verdict for a single inbound message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoveltyVerdict {
    pub kind: SourceKind,
    pub is_duplicate: bool,
    pub reason: NoveltyReason,
    /// Whether the message falls inside the configured archive depth window (§5.1).
    pub within_archive_depth: bool,
}

impl NoveltyVerdict {
    /// Only genuinely new, non-duplicate messages trigger toasts/auto-replies (§5.3, §5.4).
    pub fn triggers_notification(&self) -> bool {
        !self.is_duplicate && self.kind == SourceKind::New
    }

    pub fn is_new(&self) -> bool {
        !self.is_duplicate && self.kind == SourceKind::New
    }
}

/// Parse the provider timestamp, tolerating a missing/garbage value.
pub fn parse_ts(raw: Option<&str>) -> Option<DateTime<Utc>> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Some(dt.with_timezone(&Utc));
    }
    // Some IMAP providers only give a date; try the common layouts.
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f%:z",
        "%Y-%m-%d %H:%M:%S%:z",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(dt) = DateTime::parse_from_str(raw, fmt) {
            return Some(dt.with_timezone(&Utc));
        }
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        return d.and_hms_opt(0, 0, 0).map(|n| n.and_utc());
    }
    None
}

/// Build the fingerprint used when a provider has no stable id (§5.2 rule 4).
pub fn fingerprint(sender: &str, subject_or_thread: &str, ts: Option<&str>, body: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(sender.trim().to_lowercase().as_bytes());
    hasher.update(b"\x1f");
    hasher.update(subject_or_thread.trim().to_lowercase().as_bytes());
    hasher.update(b"\x1f");
    hasher.update(ts.unwrap_or("").as_bytes());
    hasher.update(b"\x1f");
    // Collapse whitespace so re-wrapped bodies still hash the same.
    let collapsed = body.split_whitespace().collect::<Vec<_>>().join(" ");
    hasher.update(collapsed.to_lowercase().as_bytes());
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Does this timestamp fall inside the configured archive depth?
///
/// Messages older than the window are not loaded at all, *except* when their
/// thread carries a new message — the caller handles that "thread context"
/// exception by ingesting the whole thread as historical (§5.1).
pub fn within_archive_depth(
    state: &SyncState,
    ts: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    if state.archive_depth_days <= 0 {
        // 0 is treated as "no limit" so the UI's "everything" option works.
        return true;
    }
    match ts {
        None => true,
        Some(ts) => ts >= now - Duration::days(state.archive_depth_days),
    }
}

/// The decision procedure from §5.2, in priority order.
///
/// 1. `external_message_id` already stored → duplicate, never new.
/// 2. Fingerprint already stored → duplicate (providers without stable ids).
/// 3. First sync not finished → historical, no notifications.
/// 4. Newer than the per-thread cursor → new.
/// 5. Otherwise compare the server timestamp with the account baseline.
pub fn detect(
    state: &SyncState,
    cursor: Option<&ThreadCursor>,
    msg: &RawMessage,
    known: &KnownIndex,
    now: DateTime<Utc>,
) -> NoveltyVerdict {
    let ts = parse_ts(msg.timestamp.as_deref());
    let within = within_archive_depth(state, ts, now);

    // Rule 1 — stable provider id wins over everything.
    if !msg.external_message_id.is_empty() && known.external_ids.contains(&msg.external_message_id)
    {
        return NoveltyVerdict {
            kind: SourceKind::Historical,
            is_duplicate: true,
            reason: NoveltyReason::DuplicateExternalId,
            within_archive_depth: within,
        };
    }

    // Rule 2 — fingerprint fallback for providers without stable ids.
    if let Some(fp) = msg.fingerprint.as_deref() {
        if !fp.is_empty() && known.fingerprints.contains(fp) {
            return NoveltyVerdict {
                kind: SourceKind::Historical,
                is_duplicate: true,
                reason: NoveltyReason::DuplicateFingerprint,
                within_archive_depth: within,
            };
        }
    }

    // Rule 3 — before the first full sync everything is history.
    if !state.first_sync_done {
        return NoveltyVerdict {
            kind: SourceKind::Historical,
            is_duplicate: false,
            reason: NoveltyReason::FirstSyncInProgress,
            within_archive_depth: within,
        };
    }

    // Rule 4 — per-thread cursor.
    if let Some(cur) = cursor {
        match (ts, cur.last_seen_ts) {
            (Some(ts), Some(cur_ts)) => {
                if ts > cur_ts {
                    return NoveltyVerdict {
                        kind: SourceKind::New,
                        is_duplicate: false,
                        reason: NoveltyReason::AfterCursor,
                        within_archive_depth: within,
                    };
                }
                // Equal or older: fall through to the baseline check below, which is
                // authoritative for "old vs new" across the whole account.
            }
            (None, Some(_)) => {
                // No timestamp: rely on id inequality within the thread.
                if let Some(last_id) = cur.last_seen_external_id.as_deref() {
                    if !msg.external_message_id.is_empty() && msg.external_message_id != last_id {
                        return NoveltyVerdict {
                            kind: SourceKind::New,
                            is_duplicate: false,
                            reason: NoveltyReason::AfterCursor,
                            within_archive_depth: within,
                        };
                    }
                }
            }
            _ => {}
        }
    }

    // Rule 5 — server timestamp versus the account baseline.
    match (ts, state.baseline_ts) {
        (Some(ts), Some(baseline)) => {
            if ts > baseline {
                NoveltyVerdict {
                    kind: SourceKind::New,
                    is_duplicate: false,
                    reason: NoveltyReason::AfterBaseline,
                    within_archive_depth: within,
                }
            } else {
                NoveltyVerdict {
                    kind: SourceKind::Historical,
                    is_duplicate: false,
                    reason: NoveltyReason::OlderThanBaseline,
                    within_archive_depth: within,
                }
            }
        }
        (None, Some(_)) => {
            // First sync is done and the message has no timestamp: it can only have
            // been discovered now, so it is new.
            NoveltyVerdict {
                kind: SourceKind::New,
                is_duplicate: false,
                reason: NoveltyReason::ArrivedAfterFirstSync,
                within_archive_depth: within,
            }
        }
        (Some(ts), None) => match state.last_seen_ts {
            Some(last) if ts <= last => NoveltyVerdict {
                kind: SourceKind::Historical,
                is_duplicate: false,
                reason: NoveltyReason::OlderThanCursor,
                within_archive_depth: within,
            },
            _ => NoveltyVerdict {
                kind: SourceKind::New,
                is_duplicate: false,
                reason: NoveltyReason::AfterCursor,
                within_archive_depth: within,
            },
        },
        (None, None) => NoveltyVerdict {
            kind: SourceKind::Historical,
            is_duplicate: false,
            reason: NoveltyReason::NoReference,
            within_archive_depth: within,
        },
    }
}

/// Advance the per-thread cursor after a message was ingested.
pub fn advance_cursor(cursor: &mut ThreadCursor, msg: &RawMessage) {
    if let Some(ts) = parse_ts(msg.timestamp.as_deref()) {
        if cursor.last_seen_ts.map(|c| ts > c).unwrap_or(true) {
            cursor.last_seen_ts = Some(ts);
            if !msg.external_message_id.is_empty() {
                cursor.last_seen_external_id = Some(msg.external_message_id.clone());
            }
        }
    } else if !msg.external_message_id.is_empty() && cursor.last_seen_external_id.is_none() {
        cursor.last_seen_external_id = Some(msg.external_message_id.clone());
    }
}

/// Advance the account-wide cursor after a scan.
pub fn advance_account_cursor(state: &mut SyncState, msg: &RawMessage) {
    if let Some(ts) = parse_ts(msg.timestamp.as_deref()) {
        if state.last_seen_ts.map(|c| ts > c).unwrap_or(true) {
            state.last_seen_ts = Some(ts);
            if !msg.external_message_id.is_empty() {
                state.last_seen_external_id = Some(msg.external_message_id.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ReplyContext;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2025-05-12T14:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn msg(id: &str, ts: Option<&str>) -> RawMessage {
        RawMessage {
            external_message_id: id.to_string(),
            external_thread_id: "thread-1".into(),
            sender_name: "Анна К.".into(),
            sender_handle: "@anna".into(),
            body: "Нужен сайт под ключ".into(),
            timestamp: ts.map(str::to_string),
            reply_context: ReplyContext::new(
                crate::models::ChannelType::Telegram,
                "accounts/telegram/a.json",
                "thread-1",
                id,
            ),
            fingerprint: None,
        }
    }

    fn done_state() -> SyncState {
        let mut s = SyncState::fresh("ch1", "accounts/telegram/a.json", now());
        s.first_sync_done = true;
        s
    }

    #[test]
    fn first_sync_marks_everything_historical() {
        let state = SyncState::fresh("ch1", "acc", now());
        let v = detect(
            &state,
            None,
            &msg("m1", Some("2025-05-01T10:00:00Z")),
            &KnownIndex::default(),
            now(),
        );
        assert_eq!(v.kind, SourceKind::Historical);
        assert_eq!(v.reason, NoveltyReason::FirstSyncInProgress);
        assert!(!v.triggers_notification());
    }

    #[test]
    fn message_after_baseline_is_new() {
        let state = done_state();
        let v = detect(
            &state,
            None,
            &msg("m2", Some("2025-05-12T15:00:00Z")),
            &KnownIndex::default(),
            now(),
        );
        assert_eq!(v.kind, SourceKind::New);
        assert_eq!(v.reason, NoveltyReason::AfterBaseline);
        assert!(v.triggers_notification());
    }

    #[test]
    fn message_before_baseline_is_historical() {
        let state = done_state();
        let v = detect(
            &state,
            None,
            &msg("m3", Some("2025-04-01T09:00:00Z")),
            &KnownIndex::default(),
            now(),
        );
        assert_eq!(v.kind, SourceKind::Historical);
        assert_eq!(v.reason, NoveltyReason::OlderThanBaseline);
        assert!(!v.triggers_notification());
    }

    #[test]
    fn message_exactly_at_baseline_is_historical() {
        let state = done_state();
        let v = detect(
            &state,
            None,
            &msg("m4", Some("2025-05-12T14:00:00Z")),
            &KnownIndex::default(),
            now(),
        );
        assert_eq!(v.kind, SourceKind::Historical);
    }

    #[test]
    fn duplicate_external_id_never_new() {
        let state = done_state();
        let known = KnownIndex::with_ids(["m2"]);
        let v = detect(
            &state,
            None,
            &msg("m2", Some("2025-05-12T15:00:00Z")),
            &known,
            now(),
        );
        assert!(v.is_duplicate);
        assert_eq!(v.reason, NoveltyReason::DuplicateExternalId);
        assert!(!v.triggers_notification());
    }

    #[test]
    fn duplicate_by_fingerprint_for_imap() {
        let state = done_state();
        let fp = fingerprint(
            "@anna",
            "site",
            Some("2025-05-12T15:00:00Z"),
            "Нужен  сайт под ключ",
        );
        let mut known = KnownIndex::default();
        known.insert_fingerprint(fp.clone());
        let mut m = msg("imap-1", Some("2025-05-12T15:00:00Z"));
        m.fingerprint = Some(fp);
        let v = detect(&state, None, &m, &known, now());
        assert!(v.is_duplicate);
        assert_eq!(v.reason, NoveltyReason::DuplicateFingerprint);
    }

    #[test]
    fn cursor_wins_over_baseline_for_new_messages() {
        let state = done_state();
        let cursor = ThreadCursor {
            external_thread_id: "thread-1".into(),
            last_seen_external_id: Some("m10".into()),
            last_seen_ts: Some(parse_ts(Some("2025-05-12T16:00:00Z")).unwrap()),
        };
        let v = detect(
            &state,
            Some(&cursor),
            &msg("m11", Some("2025-05-12T17:00:00Z")),
            &KnownIndex::default(),
            now(),
        );
        assert_eq!(v.kind, SourceKind::New);
        assert_eq!(v.reason, NoveltyReason::AfterCursor);
    }

    #[test]
    fn no_timestamp_after_first_sync_is_new() {
        let state = done_state();
        let v = detect(
            &state,
            None,
            &msg("m12", None),
            &KnownIndex::default(),
            now(),
        );
        assert_eq!(v.kind, SourceKind::New);
        assert_eq!(v.reason, NoveltyReason::ArrivedAfterFirstSync);
    }

    #[test]
    fn archive_depth_excludes_very_old_messages() {
        let state = done_state();
        let old = parse_ts(Some("2025-01-01T00:00:00Z"));
        assert!(!within_archive_depth(&state, old, now()));
        let recent = parse_ts(Some("2025-05-01T00:00:00Z"));
        assert!(within_archive_depth(&state, recent, now()));
    }

    #[test]
    fn archive_depth_zero_means_everything() {
        let mut state = done_state();
        state.archive_depth_days = 0;
        let old = parse_ts(Some("2001-01-01T00:00:00Z"));
        assert!(within_archive_depth(&state, old, now()));
    }

    #[test]
    fn shift_baseline_makes_everything_archive() {
        let mut state = done_state();
        let later = parse_ts(Some("2025-06-01T00:00:00Z")).unwrap();
        state.shift_baseline_to_now(later);
        let v = detect(
            &state,
            None,
            &msg("m20", Some("2025-05-20T00:00:00Z")),
            &KnownIndex::default(),
            later,
        );
        assert_eq!(v.kind, SourceKind::Historical);
    }

    #[test]
    fn fingerprint_is_whitespace_and_case_stable() {
        let a = fingerprint(
            "@Anna",
            "Site",
            Some("2025-05-12T15:00:00Z"),
            "Нужен  сайт\nпод ключ",
        );
        let b = fingerprint(
            "@anna",
            "site",
            Some("2025-05-12T15:00:00Z"),
            "нужен сайт под ключ",
        );
        assert_eq!(a, b);
        let c = fingerprint("@anna", "site", Some("2025-05-12T15:00:00Z"), "нужен сайт");
        assert_ne!(a, c);
    }

    #[test]
    fn cursor_advances_monotonically() {
        let mut cursor = ThreadCursor::default();
        advance_cursor(&mut cursor, &msg("m1", Some("2025-05-12T15:00:00Z")));
        advance_cursor(&mut cursor, &msg("m2", Some("2025-05-12T14:00:00Z")));
        assert_eq!(cursor.last_seen_external_id.as_deref(), Some("m1"));
        advance_cursor(&mut cursor, &msg("m3", Some("2025-05-12T16:00:00Z")));
        assert_eq!(cursor.last_seen_external_id.as_deref(), Some("m3"));
    }
}
