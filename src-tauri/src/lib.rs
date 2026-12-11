// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! OfficeMind — AI office worker with a multi-channel CRM core.
//!
//! The library hosts the whole backend so it can be exercised by integration
//! tests without starting a window: database, ingest pipeline, outbound router,
//! channel adapters and the Axum IPC bridge.

pub mod agent;
pub mod api;
pub mod db;
pub mod error;
pub mod events;
pub mod integrations;
pub mod logging;
pub mod models;
pub mod office;
pub mod outbound;
pub mod secrets;
pub mod state;
pub mod sync;

pub use error::{AppError, AppResult};
pub use state::AppState;

/// Application version, surfaced in the menu bar and «О программе».
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Product metadata shown in the UI.
pub const PRODUCT_NAME: &str = "OfficeMind";

/// Commercial licensing contact (§12.4).
pub const COMMERCIAL_CONTACT: &str = "diecorporationsdie@gmail.com";

/// The required notice line (§12.6).
pub const LICENSE_NOTICE: &str =
    "Публичная версия — AGPLv3/GPLv3. Для коммерческого использования без копилефт-требований требуется коммерческая лицензия.";

#[cfg(test)]
mod smoke {
    use super::*;

    #[test]
    fn version_is_wired_from_the_manifest() {
        assert_eq!(VERSION, "1.2.0");
    }

    #[test]
    fn licensing_constants_are_present() {
        assert_eq!(PRODUCT_NAME, "OfficeMind");
        assert!(COMMERCIAL_CONTACT.contains('@'));
        assert!(LICENSE_NOTICE.contains("AGPLv3"));
    }
}
