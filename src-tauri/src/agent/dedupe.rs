// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Duplicate merging, stage A: deterministic hard keys (§7.3).
//!
//! Stage B (semantic) lives in the pipeline because it needs the DeepSeek client;
//! this module is pure so the merge policy is testable without a network.

use crate::models::HardKeys;

/// Which hard key matched, for the merge log and the UI reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKey {
    Phone,
    Email,
    Username,
    TelegramId,
    WhatsAppId,
    MaxId,
}

impl MatchKey {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchKey::Phone => "phone",
            MatchKey::Email => "email",
            MatchKey::Username => "username",
            MatchKey::TelegramId => "tg_id",
            MatchKey::WhatsAppId => "wa_id",
            MatchKey::MaxId => "max_id",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MatchKey::Phone => "телефон",
            MatchKey::Email => "e-mail",
            MatchKey::Username => "@username",
            MatchKey::TelegramId => "Telegram ID",
            MatchKey::WhatsAppId => "WhatsApp ID",
            MatchKey::MaxId => "MAX ID",
        }
    }
}

/// Result of stage-A matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupeOutcome {
    /// The client id we should attach the new application to, if any.
    pub client_id: Option<String>,
    /// Which key produced the match.
    pub matched_on: Option<MatchKey>,
}

impl DedupeOutcome {
    pub fn no_match() -> Self {
        Self {
            client_id: None,
            matched_on: None,
        }
    }

    pub fn matched(client_id: impl Into<String>, key: MatchKey) -> Self {
        Self {
            client_id: Some(client_id.into()),
            matched_on: Some(key),
        }
    }

    pub fn is_match(&self) -> bool {
        self.client_id.is_some()
    }
}

/// A client as far as matching is concerned.
#[derive(Debug, Clone, Default)]
pub struct MatchCandidate {
    pub client_id: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    /// Usernames/ids observed for this client, already lowercased.
    pub usernames: Vec<String>,
    pub channel_ids: Vec<String>,
}

/// Compare two hard keys for equality, normalising phone/email/case.
pub fn keys_equal(a: &str, b: &str, key: MatchKey) -> bool {
    match key {
        MatchKey::Phone => {
            let na = normalize_digits(a);
            let nb = normalize_digits(b);
            !na.is_empty() && na == nb
        }
        MatchKey::Email | MatchKey::Username => a.trim().eq_ignore_ascii_case(b.trim()),
        MatchKey::TelegramId | MatchKey::WhatsAppId | MatchKey::MaxId => {
            a.trim() == b.trim() && !a.trim().is_empty()
        }
    }
}

fn normalize_digits(s: &str) -> String {
    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
    // Russian domestic 8XXXXXXXXXX and +7XXXXXXXXXX must compare equal.
    if digits.len() == 11 && digits.starts_with('8') {
        format!("7{}", &digits[1..])
    } else if digits.len() == 10 {
        format!("7{digits}")
    } else {
        digits
    }
}

/// Stage A: match the incoming hard keys against existing clients, in priority order.
pub fn dedupe_hard_keys(keys: &HardKeys, candidates: &[MatchCandidate]) -> DedupeOutcome {
    // Order matters: a phone match is stronger evidence than a shared username.
    for candidate in candidates {
        if let (Some(a), Some(b)) = (keys.phone.as_deref(), candidate.phone.as_deref()) {
            if keys_equal(a, b, MatchKey::Phone) {
                return DedupeOutcome::matched(candidate.client_id.clone(), MatchKey::Phone);
            }
        }
    }
    for candidate in candidates {
        if let (Some(a), Some(b)) = (keys.email.as_deref(), candidate.email.as_deref()) {
            if keys_equal(a, b, MatchKey::Email) {
                return DedupeOutcome::matched(candidate.client_id.clone(), MatchKey::Email);
            }
        }
    }
    for candidate in candidates {
        if let Some(a) = keys.username.as_deref() {
            let a = a.trim_start_matches('@');
            if candidate
                .usernames
                .iter()
                .any(|u| keys_equal(a, u.trim_start_matches('@'), MatchKey::Username))
            {
                return DedupeOutcome::matched(candidate.client_id.clone(), MatchKey::Username);
            }
        }
    }
    // Channel-specific ids.
    let id_pairs: [(Option<&String>, MatchKey); 3] = [
        (keys.tg_id.as_ref(), MatchKey::TelegramId),
        (keys.wa_id.as_ref(), MatchKey::WhatsAppId),
        (keys.max_id.as_ref(), MatchKey::MaxId),
    ];
    for (id, key) in id_pairs {
        let Some(id) = id else { continue };
        for candidate in candidates {
            if candidate.channel_ids.iter().any(|c| keys_equal(id, c, key)) {
                return DedupeOutcome::matched(candidate.client_id.clone(), key);
            }
        }
    }
    DedupeOutcome::no_match()
}

/// Should two applications be auto-merged given a semantic score? (§7.3)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticVerdict {
    AutoMerge,
    SuggestMerge,
    Ignore,
}

pub fn semantic_verdict(score: f32, auto_threshold: f32, soft_threshold: f32) -> SemanticVerdict {
    if !score.is_finite() {
        return SemanticVerdict::Ignore;
    }
    if score >= auto_threshold {
        SemanticVerdict::AutoMerge
    } else if score >= soft_threshold {
        SemanticVerdict::SuggestMerge
    } else {
        SemanticVerdict::Ignore
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys_phone(p: &str) -> HardKeys {
        HardKeys {
            phone: Some(p.into()),
            ..Default::default()
        }
    }

    fn cand(id: &str, phone: Option<&str>, email: Option<&str>) -> MatchCandidate {
        MatchCandidate {
            client_id: id.into(),
            phone: phone.map(str::to_string),
            email: email.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn matches_on_phone_across_formats() {
        let out = dedupe_hard_keys(
            &keys_phone("+7 999 123-45-67"),
            &[cand("c1", Some("89991234567"), None)],
        );
        assert_eq!(out.client_id.as_deref(), Some("c1"));
        assert_eq!(out.matched_on, Some(MatchKey::Phone));
    }

    #[test]
    fn matches_on_email_case_insensitively() {
        let keys = HardKeys {
            email: Some("Anna@Example.COM".into()),
            ..Default::default()
        };
        let out = dedupe_hard_keys(&keys, &[cand("c2", None, Some("anna@example.com"))]);
        assert_eq!(out.client_id.as_deref(), Some("c2"));
    }

    #[test]
    fn phone_beats_email_when_both_match_different_clients() {
        let keys = HardKeys {
            phone: Some("+79991234567".into()),
            email: Some("a@b.ru".into()),
            ..Default::default()
        };
        let out = dedupe_hard_keys(
            &keys,
            &[
                cand("byEmail", None, Some("a@b.ru")),
                cand("byPhone", Some("+79991234567"), None),
            ],
        );
        assert_eq!(out.client_id.as_deref(), Some("byPhone"));
    }

    #[test]
    fn no_match_returns_none() {
        let out = dedupe_hard_keys(
            &keys_phone("+79990000000"),
            &[cand("c1", Some("+79991111111"), None)],
        );
        assert!(!out.is_match());
    }

    #[test]
    fn empty_keys_never_match() {
        let out = dedupe_hard_keys(
            &HardKeys::default(),
            &[cand("c1", Some("+79991234567"), None)],
        );
        assert!(!out.is_match());
    }

    #[test]
    fn username_match_is_case_insensitive_and_at_tolerant() {
        let keys = HardKeys {
            username: Some("@Anna_K".into()),
            ..Default::default()
        };
        let c = MatchCandidate {
            client_id: "c3".into(),
            usernames: vec!["anna_k".into()],
            ..Default::default()
        };
        let out = dedupe_hard_keys(&keys, &[c]);
        assert_eq!(out.matched_on, Some(MatchKey::Username));
    }

    #[test]
    fn semantic_thresholds_follow_the_spec() {
        assert_eq!(
            semantic_verdict(0.85, 0.80, 0.55),
            SemanticVerdict::AutoMerge
        );
        assert_eq!(
            semantic_verdict(0.80, 0.80, 0.55),
            SemanticVerdict::AutoMerge
        );
        assert_eq!(
            semantic_verdict(0.60, 0.80, 0.55),
            SemanticVerdict::SuggestMerge
        );
        assert_eq!(semantic_verdict(0.54, 0.80, 0.55), SemanticVerdict::Ignore);
        assert_eq!(
            semantic_verdict(f32::NAN, 0.80, 0.55),
            SemanticVerdict::Ignore
        );
    }
}
