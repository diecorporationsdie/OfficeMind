// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind вЂ” dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Axum IPC bridge between the local Rust backend and the React frontend (В§2.1).
//!
//! Bound to `127.0.0.1:<random_port>` and protected by a per-launch token the
//! frontend receives through the Tauri bootstrap payload.

pub mod dto;
pub mod office_routes;
pub mod routes;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde_json::json;
use tower_http::cors::{Any, CorsLayer};

use crate::error::AppResult;
use crate::state::AppState;

/// Shared secret required on every request except `/health`.
#[derive(Clone)]
pub struct ApiToken(pub Arc<String>);

/// Build the full router.
pub fn router(state: AppState, token: ApiToken) -> Router {
    let protected = Router::new()
        // --- offices / director / desks ---
        .route(
            "/api/offices",
            get(office_routes::list_offices).post(office_routes::create_office),
        )
        .route(
            "/api/offices/overview",
            get(office_routes::offices_overview),
        )
        .route(
            "/api/offices/{id}",
            get(office_routes::get_office)
                .patch(office_routes::patch_office)
                .delete(office_routes::delete_office),
        )
        .route(
            "/api/offices/{id}/events",
            get(office_routes::office_events),
        )
        .route("/api/offices/{id}/run", post(office_routes::run_office))
        .route(
            "/api/offices/{id}/director",
            get(office_routes::get_director).patch(office_routes::patch_director),
        )
        .route(
            "/api/offices/{id}/director/report",
            get(office_routes::director_report),
        )
        .route(
            "/api/offices/{id}/desks",
            get(office_routes::list_desks).post(office_routes::create_desk),
        )
        .route(
            "/api/desks/{id}",
            get(office_routes::get_desk)
                .patch(office_routes::patch_desk)
                .delete(office_routes::delete_desk),
        )
        .route("/api/desks/{id}/run", post(office_routes::run_desk))
        .route("/api/desks/{id}/preview", get(office_routes::preview_desk))
        // --- meta ---
        .route("/api/bootstrap", get(routes::bootstrap))
        .route("/api/stats", get(routes::stats))
        // --- settings ---
        .route(
            "/api/settings",
            get(routes::get_settings).put(routes::put_settings),
        )
        .route(
            "/api/settings/ai-key",
            put(routes::put_ai_key).delete(routes::delete_ai_key),
        )
        .route("/api/settings/ai-key/test", post(routes::test_ai_key))
        .route("/api/settings/ai-key/masked", get(routes::masked_ai_key))
        .route("/api/settings/storage", get(routes::storage_info))
        .route("/api/settings/cache", delete(routes::clear_cache))
        .route("/api/settings/erase", delete(routes::erase_all_data))
        .route("/api/settings/export", get(routes::export_crm))
        // --- channels ---
        .route(
            "/api/channels",
            get(routes::list_channels).post(routes::create_channel),
        )
        .route(
            "/api/channels/{id}",
            delete(routes::delete_channel).patch(routes::patch_channel),
        )
        .route("/api/channels/{id}/check", post(routes::check_channel))
        .route("/api/channels/{id}/sync", post(routes::sync_channel))
        .route(
            "/api/channels/{id}/import",
            post(routes::import_channel_files),
        )
        .route(
            "/api/channels/{id}/folder",
            post(routes::open_channel_folder),
        )
        // --- sync ---
        .route("/api/sync/state", get(routes::sync_states))
        .route("/api/sync/shift-baseline", post(routes::shift_baseline))
        .route("/api/sync/reprocess", post(routes::reprocess_with_ai))
        .route("/api/sync/scan", post(routes::scan_all))
        // --- CRM ---
        .route("/api/clients", get(routes::list_clients))
        .route(
            "/api/clients/{id}",
            get(routes::get_client).patch(routes::patch_client),
        )
        .route("/api/clients/{id}/seen", post(routes::mark_client_seen))
        .route("/api/clients/{id}/merge", post(routes::merge_clients))
        .route("/api/clients/{id}/merge-log", get(routes::client_merge_log))
        // --- applications ---
        .route(
            "/api/applications/{id}",
            get(routes::get_application).patch(routes::patch_application),
        )
        .route(
            "/api/applications/{id}/novelty",
            post(routes::set_application_novelty),
        )
        .route(
            "/api/applications/{id}/sources",
            get(routes::application_sources),
        )
        .route(
            "/api/applications/{id}/ai-log",
            get(routes::application_ai_log),
        )
        .route(
            "/api/applications/{id}/messages",
            get(routes::application_messages),
        )
        .route(
            "/api/applications/{id}/reply-context",
            get(routes::reply_context),
        )
        .route(
            "/api/applications/{id}/suggest-reply",
            post(routes::suggest_reply),
        )
        // --- drafts ---
        .route("/api/drafts", put(routes::save_draft))
        .route("/api/drafts", delete(routes::delete_draft))
        .route("/api/clients/{id}/drafts", get(routes::client_drafts))
        // --- outbound ---
        .route("/api/outbound/send", post(routes::send_reply))
        .route("/api/outbound/{id}/retry", post(routes::retry_reply))
        // --- inbox (manual mode) ---
        .route("/api/inbox", get(routes::list_inbox))
        .route("/api/inbox/{id}/promote", post(routes::promote_inbox))
        // --- realtime ---
        .route("/api/ws", get(routes::ws_handler))
        .route_layer(middleware::from_fn_with_state(token.clone(), require_token))
        .with_state(state.clone());

    Router::new()
        .route("/health", get(health))
        .merge(protected)
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        .with_state(state)
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "ok": true, "app": "OfficeMind", "version": env!("CARGO_PKG_VERSION") }))
}

/// Reject anything without the launch token.
async fn require_token(
    State(token): State<ApiToken>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let provided = headers
        .get("x-officemind-token")
        .and_then(|v| v.to_str().ok())
        .or_else(|| {
            headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
        });
    match provided {
        Some(v) if constant_time_eq(v.as_bytes(), token.0.as_bytes()) => {
            Ok(next.run(request).await)
        }
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Bind to a random free port on the loopback interface (В§2.1).
pub async fn bind(state: AppState, token: ApiToken) -> AppResult<(SocketAddr, Router)> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let app = router(state, token);
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("api server stopped: {e}");
        }
    });
    Ok((addr, Router::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_behaves_like_eq() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }
}
