// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! HTTP-level tests for the office API: routing, auth, and the office →
//! director → desk lifecycle as the UI drives it.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use officemind_lib::api::{router, ApiToken};
use officemind_lib::state::AppState;

const TOKEN: &str = "test-token-1234";

async fn app() -> (tempfile::TempDir, axum::Router) {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = AppState::bootstrap(dir.path().to_path_buf())
        .await
        .expect("bootstrap");
    let token = ApiToken(Arc::new(TOKEN.to_string()));
    let router = router(state, token);
    (dir, router)
}

async fn call(
    router: &axum::Router,
    method: &str,
    path: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("x-officemind-token", TOKEN);
    let body = match body {
        Some(v) => {
            req = req.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let response = router
        .clone()
        .oneshot(req.body(body).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let json: serde_json::Value = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
    };
    (status, json)
}

#[tokio::test]
async fn health_is_public() {
    let (_dir, router) = app().await;
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn api_requires_the_launch_token() {
    let (_dir, router) = app().await;
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/offices")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    // A wrong token is rejected too.
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/offices")
                .header("x-officemind-token", "wrong")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn office_lifecycle_over_http() {
    let (_dir, router) = app().await;

    // Empty list to start.
    let (status, body) = call(&router, "GET", "/api/offices", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().unwrap().len(), 0);

    // Create an office.
    let (status, office) = call(
        &router,
        "POST",
        "/api/offices",
        Some(serde_json::json!({
            "name": "Офис продаж",
            "description": "Заявки на сайты",
            "color": "plasma"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create office: {office}");
    let office_id = office["id"].as_str().expect("office id").to_string();
    assert_eq!(office["name"], "Офис продаж");
    // A Director is created with the office.
    assert_eq!(office["director"]["name"], "Директор");
    assert_eq!(
        office["director"]["merge_strategy"],
        "hard_keys_then_semantic"
    );

    // The list now has one office.
    let (_, list) = call(&router, "GET", "/api/offices", None).await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    // Create a desk on it.
    let (status, desk) = call(
        &router,
        "POST",
        &format!("/api/offices/{office_id}/desks"),
        Some(serde_json::json!({
            "name": "Стол заявок",
            "task": "разбирать заявки на сайты",
            "input_kinds": ["message", "chat"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create desk: {desk}");
    assert_eq!(desk["name"], "Стол заявок");
    assert_eq!(desk["status"], "idle");
    assert_eq!(desk["input_kinds"][0], "message");

    // The office now reports one desk.
    let (_, detail) = call(&router, "GET", &format!("/api/offices/{office_id}"), None).await;
    assert_eq!(detail["desks"].as_array().unwrap().len(), 1);
    assert_eq!(detail["stats"]["desks"], 1);

    // The director is reachable and patchable.
    let (status, director) = call(
        &router,
        "PATCH",
        &format!("/api/offices/{office_id}/director"),
        Some(serde_json::json!({ "merge_strategy": "hard_keys_only" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(director["merge_strategy"], "hard_keys_only");

    // Pause the office.
    let (status, paused) = call(
        &router,
        "PATCH",
        &format!("/api/offices/{office_id}"),
        Some(serde_json::json!({ "status": "paused" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(paused["status"], "paused");

    // A paused office refuses to run.
    let (status, _) = call(
        &router,
        "POST",
        &format!("/api/offices/{office_id}/run"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Delete the office.
    let (status, _) = call(
        &router,
        "DELETE",
        &format!("/api/offices/{office_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, list) = call(&router, "GET", "/api/offices", None).await;
    assert_eq!(list.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn empty_office_name_is_rejected() {
    let (_dir, router) = app().await;
    let (status, _) = call(
        &router,
        "POST",
        "/api/offices",
        Some(serde_json::json!({ "name": "   " })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn desk_requires_a_name_and_an_existing_office() {
    let (_dir, router) = app().await;

    let (status, _) = call(
        &router,
        "POST",
        "/api/offices/does-not-exist/desks",
        Some(serde_json::json!({ "name": "Стол" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, office) = call(
        &router,
        "POST",
        "/api/offices",
        Some(serde_json::json!({ "name": "Офис" })),
    )
    .await;
    let office_id = office["id"].as_str().unwrap();

    let (status, _) = call(
        &router,
        "POST",
        &format!("/api/offices/{office_id}/desks"),
        Some(serde_json::json!({ "name": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn bootstrap_includes_offices() {
    let (_dir, router) = app().await;
    let (_, office) = call(
        &router,
        "POST",
        "/api/offices",
        Some(serde_json::json!({ "name": "Офис поддержки" })),
    )
    .await;
    assert!(office["id"].is_string());

    let (status, boot) = call(&router, "GET", "/api/bootstrap", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(boot["offices"].as_array().unwrap().len(), 1);
    assert_eq!(boot["offices"][0]["name"], "Офис поддержки");
    assert_eq!(boot["authors"]["names"][0], "Роман Агафонов");
}

#[tokio::test]
async fn offices_overview_aggregates_counts() {
    let (_dir, router) = app().await;
    for name in ["Офис A", "Офис B"] {
        let (_, office) = call(
            &router,
            "POST",
            "/api/offices",
            Some(serde_json::json!({ "name": name })),
        )
        .await;
        let id = office["id"].as_str().unwrap();
        call(
            &router,
            "POST",
            &format!("/api/offices/{id}/desks"),
            Some(serde_json::json!({ "name": "Стол", "task": "задача" })),
        )
        .await;
    }

    let (status, overview) = call(&router, "GET", "/api/offices/overview", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["offices"], 2);
    assert_eq!(overview["desks"], 2);
    assert_eq!(overview["queue_depth"], 0);
}

#[tokio::test]
async fn director_report_is_available() {
    let (_dir, router) = app().await;
    let (_, office) = call(
        &router,
        "POST",
        "/api/offices",
        Some(serde_json::json!({ "name": "Офис" })),
    )
    .await;
    let id = office["id"].as_str().unwrap();

    let (status, report) = call(
        &router,
        "GET",
        &format!("/api/offices/{id}/director/report"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["office"]["name"], "Офис");
    assert_eq!(report["director"]["name"], "Директор");
    assert!(report["events"].is_array());
}

#[tokio::test]
async fn desk_preview_exposes_the_normalized_contract() {
    let (_dir, router) = app().await;
    let (_, office) = call(
        &router,
        "POST",
        "/api/offices",
        Some(serde_json::json!({ "name": "Офис" })),
    )
    .await;
    let office_id = office["id"].as_str().unwrap();
    let (_, desk) = call(
        &router,
        "POST",
        &format!("/api/offices/{office_id}/desks"),
        Some(serde_json::json!({ "name": "Стол" })),
    )
    .await;
    let desk_id = desk["id"].as_str().unwrap();

    let (status, preview) = call(
        &router,
        "GET",
        &format!("/api/desks/{desk_id}/preview"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preview["contract"]["desk_id"], "string");
    assert_eq!(preview["contract"]["is_historical"], "bool");
    assert_eq!(preview["office"]["name"], "Офис");
}

#[tokio::test]
async fn unknown_routes_are_404() {
    let (_dir, router) = app().await;
    let (status, _) = call(&router, "GET", "/api/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
