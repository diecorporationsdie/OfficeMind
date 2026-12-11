// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! The AI agent pipeline (§7).
//!
//! Everything here degrades gracefully: with no DeepSeek key the heuristics in
//! [`fallback`] keep classification, extraction and hard-key dedupe working, and
//! the novelty detector — which is not AI-dependent at all — is untouched.

pub mod dedupe;
pub mod deepseek;
pub mod fallback;

pub use dedupe::{dedupe_hard_keys, DedupeOutcome};
pub use deepseek::{AiSettings, DeepSeekClient};
pub use fallback::{heuristic_classify, heuristic_extract};

/// Prompt templates are embedded at compile time from `agent/prompts/*.md` (§7.4).
pub mod prompts {
    pub const CLASSIFY: &str = include_str!("prompts/classify.md");
    pub const EXTRACT: &str = include_str!("prompts/extract.md");
    pub const MATCH: &str = include_str!("prompts/match.md");

    /// Every prompt carries a version line so reprocessing stays traceable.
    pub fn all() -> [(&'static str, &'static str); 3] {
        [
            ("classify", CLASSIFY),
            ("extract", EXTRACT),
            ("match", MATCH),
        ]
    }
}
