// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Tests for the Office → Director → Desk architecture.
//!
//! These pin the contract the user asked for: desks hand normalized payloads to a
//! single Director per office, and the Director is the only thing that writes the
//! CRM and merges duplicates.

use chrono::Utc;
use serde_json::json;

use officemind_lib::db::repo;
use officemind_lib::models::{ChannelType, ReplyContext};
use officemind_lib::office::repo as office_repo;
use officemind_lib::office::{
    director::Director, DeskStatus, DirectorAction, InputKind, MergeStrategy, NormalizedPayload,
    OfficeStatus,
};
use officemind_lib::state::AppState;

async fn fresh_state() -> (tempfile::TempDir, AppState) {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = AppState::bootstrap(dir.path().to_path_buf())
        .await
        .expect("bootstrap");
    (dir, state)
}

async fn setup() -> (
    tempfile::TempDir,
    AppState,
    office_repo::OfficeRow,
    office_repo::DeskRow,
    repo::ChannelRow,
) {
    let (dir, state) = fresh_state().await;
    let office = office_repo::create_office(
        &state.db.pool,
        office_repo::NewOffice {
            name: "Офис продаж",
            description: Some("Заявки на сайты"),
            color: Some("amber"),
        },
    )
    .await
    .expect("office");

    let channel = repo::insert_channel(
        &state.db.pool,
        ChannelType::Telegram,
        "accounts/telegram/a.json",
        "Рабочий",
        Some("@rom"),
    )
    .await
    .expect("channel");

    let desk = office_repo::create_desk(
        &state.db.pool,
        office_repo::NewDesk {
            office_id: &office.id,
            channel_id: Some(&channel.id),
            name: "Стол заявок",
            task: Some("разбирать заявки на сайты"),
            input_kinds: &[InputKind::Message, InputKind::Chat],
            output_schema: None,
        },
    )
    .await
    .expect("desk");

    (dir, state, office, desk, channel)
}

fn payload(
    office_id: &str,
    desk_id: &str,
    account_ref: &str,
    id: &str,
    body: &str,
    sender: &str,
    handle: &str,
) -> NormalizedPayload {
    NormalizedPayload {
        desk_id: desk_id.into(),
        office_id: office_id.into(),
        channel_type: "telegram".into(),
        account_ref: account_ref.into(),
        external_message_id: id.into(),
        external_thread_id: "t1".into(),
        sender_name: sender.into(),
        sender_handle: handle.into(),
        body: body.into(),
        timestamp: Some(Utc::now().to_rfc3339()),
        reply_context: ReplyContext::new(ChannelType::Telegram, account_ref, "t1", id),
        category_hint: Some("request".into()),
        extracted: json!({}),
        is_historical: false,
        novelty_reason: "after_baseline".into(),
    }
}

#[tokio::test]
async fn creating_an_office_also_creates_its_director() {
    let (_dir, state) = fresh_state().await;
    let office = office_repo::create_office(
        &state.db.pool,
        office_repo::NewOffice {
            name: "Офис",
            description: None,
            color: None,
        },
    )
    .await
    .expect("office");

    let director = office_repo::get_director(&state.db.pool, &office.id)
        .await
        .expect("director must exist");
    assert_eq!(director.office_id, office.id);
    assert_eq!(director.name, "Директор");
    assert_eq!(director.strategy(), MergeStrategy::HardKeysThenSemantic);
    assert_eq!(director.crm_autocreate, 1);
}

#[tokio::test]
async fn director_creates_a_client_from_the_first_payload() {
    let (_dir, state, office, desk, channel) = setup().await;
    let director = Director::new(&state, &office.id);

    let outcome = director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m1",
            "Нужен сайт под ключ, тел +79991234567",
            "Анна",
            "@anna",
        ))
        .await
        .expect("receive");

    assert_eq!(outcome.action, DirectorAction::CreatedClient);
    assert!(outcome.client_id.is_some());
    assert!(outcome.application_id.is_some());

    let stats = office_repo::office_stats(&state.db.pool, &office.id)
        .await
        .unwrap();
    assert_eq!(stats.clients, 1);
    assert_eq!(stats.applications, 1);
    assert_eq!(stats.desks, 1);
}

#[tokio::test]
async fn director_merges_a_second_payload_on_a_hard_key() {
    let (_dir, state, office, desk, channel) = setup().await;
    let director = Director::new(&state, &office.id);

    let first = director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m1",
            "Нужен сайт, тел +79991234567",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();
    let second = director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m2",
            "Повторю заявку, тел +7 999 123-45-67",
            "Анна Ковалёва",
            "@anna_k",
        ))
        .await
        .unwrap();

    assert_eq!(second.action, DirectorAction::MergedHardKey);
    assert_eq!(
        first.client_id, second.client_id,
        "same client, two applications"
    );

    let stats = office_repo::office_stats(&state.db.pool, &office.id)
        .await
        .unwrap();
    assert_eq!(stats.clients, 1);
    assert_eq!(stats.applications, 2);
    assert_eq!(stats.merged_clients, 1);

    // Nothing is deleted by a merge (§7.3).
    let apps = repo::list_client_applications(&state.db.pool, first.client_id.as_ref().unwrap())
        .await
        .unwrap();
    assert_eq!(apps.len(), 2);
}

#[tokio::test]
async fn director_drops_duplicate_external_ids() {
    let (_dir, state, office, desk, channel) = setup().await;
    let director = Director::new(&state, &office.id);

    let first = director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "dup",
            "Нужен сайт",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();
    let second = director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "dup",
            "Нужен сайт",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();

    assert_eq!(first.action, DirectorAction::CreatedClient);
    assert_eq!(second.action, DirectorAction::SkippedDuplicate);
    assert!(second.application_id.is_none());

    let stats = office_repo::office_stats(&state.db.pool, &office.id)
        .await
        .unwrap();
    assert_eq!(stats.applications, 1);
}

#[tokio::test]
async fn a_paused_office_rejects_payloads() {
    let (_dir, state, office, desk, channel) = setup().await;
    office_repo::patch_office(
        &state.db.pool,
        &office.id,
        office_repo::OfficePatch {
            name: None,
            description: None,
            color: None,
            status: Some("paused"),
            auto_merge: None,
        },
    )
    .await
    .unwrap();

    let director = Director::new(&state, &office.id);
    let outcome = director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m1",
            "Нужен сайт",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();

    assert_eq!(outcome.action, DirectorAction::SkippedPaused);
    let stats = office_repo::office_stats(&state.db.pool, &office.id)
        .await
        .unwrap();
    assert_eq!(stats.applications, 0);
}

#[tokio::test]
async fn merge_strategy_never_creates_separate_clients() {
    let (_dir, state, office, desk, channel) = setup().await;
    office_repo::patch_director(
        &state.db.pool,
        &office.id,
        office_repo::DirectorPatch {
            name: None,
            merge_strategy: Some("never"),
            dedupe_enabled: None,
            crm_autocreate: None,
            instructions: None,
        },
    )
    .await
    .unwrap();

    let director = Director::new(&state, &office.id);
    director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m1",
            "Нужен сайт, тел +79991234567",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();
    let second = director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m2",
            "Ещё заявка, тел +79991234567",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();

    assert_eq!(
        second.action,
        DirectorAction::CreatedClient,
        "with strategy=never even a matching phone must not merge"
    );
    let stats = office_repo::office_stats(&state.db.pool, &office.id)
        .await
        .unwrap();
    assert_eq!(stats.clients, 2);
}

#[tokio::test]
async fn director_records_an_auditable_event_per_payload() {
    let (_dir, state, office, desk, channel) = setup().await;
    let director = Director::new(&state, &office.id);

    director
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m1",
            "Нужен сайт",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();

    let events = office_repo::list_director_events(&state.db.pool, &office.id, 10)
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].action, "created_client");
    assert_eq!(events[0].desk_id.as_deref(), Some(desk.id.as_str()));
    assert!(events[0].detail.is_some());
}

#[tokio::test]
async fn applications_are_attributed_to_office_and_desk() {
    let (_dir, state, office, desk, channel) = setup().await;
    Director::new(&state, &office.id)
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m1",
            "Нужен сайт",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();

    let (office_id, desk_id): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT office_id, desk_id FROM applications LIMIT 1")
            .fetch_one(&state.db.pool)
            .await
            .unwrap();
    assert_eq!(office_id.as_deref(), Some(office.id.as_str()));
    assert_eq!(desk_id.as_deref(), Some(desk.id.as_str()));
}

#[tokio::test]
async fn deleting_an_office_keeps_the_crm_but_detaches_it() {
    let (_dir, state, office, desk, channel) = setup().await;
    Director::new(&state, &office.id)
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m1",
            "Нужен сайт",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();

    office_repo::delete_office(&state.db.pool, &office.id)
        .await
        .unwrap();

    let (apps,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM applications")
        .fetch_one(&state.db.pool)
        .await
        .unwrap();
    assert_eq!(apps, 1, "applications must survive an office deletion");

    let (office_id,): (Option<String>,) =
        sqlx::query_as("SELECT office_id FROM applications LIMIT 1")
            .fetch_one(&state.db.pool)
            .await
            .unwrap();
    assert!(
        office_id.is_none(),
        "the application is detached, not destroyed"
    );

    let (desks,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM desks")
        .fetch_one(&state.db.pool)
        .await
        .unwrap();
    assert_eq!(desks, 0, "desks belong to the office and go with it");
}

#[tokio::test]
async fn desks_carry_a_task_and_accepted_inputs() {
    let (_dir, state, office, _desk, channel) = setup().await;
    let desk = office_repo::create_desk(
        &state.db.pool,
        office_repo::NewDesk {
            office_id: &office.id,
            channel_id: Some(&channel.id),
            name: "Почтовый стол",
            task: Some("собирать счета и реквизиты"),
            input_kinds: &[InputKind::Email, InputKind::Document],
            output_schema: Some(&json!({ "invoice": "string", "inn": "string" })),
        },
    )
    .await
    .expect("desk");

    assert_eq!(desk.task.as_deref(), Some("собирать счета и реквизиты"));
    let inputs = desk.inputs();
    assert_eq!(inputs, vec![InputKind::Email, InputKind::Document]);
    assert_eq!(desk.output()["invoice"], "string");
    assert_eq!(desk.status(), DeskStatus::Idle);
}

#[tokio::test]
async fn office_stats_aggregate_desks_and_crm() {
    let (_dir, state, office, desk, channel) = setup().await;
    let director = Director::new(&state, &office.id);
    for (i, body) in ["Нужен сайт", "Нужен логотип", "Нужна реклама"]
        .iter()
        .enumerate()
    {
        director
            .receive(payload(
                &office.id,
                &desk.id,
                &channel.account_ref,
                &format!("m{i}"),
                body,
                &format!("Клиент {i}"),
                &format!("@c{i}"),
            ))
            .await
            .unwrap();
    }

    let stats = office_repo::office_stats(&state.db.pool, &office.id)
        .await
        .unwrap();
    assert_eq!(stats.desks, 1);
    assert_eq!(stats.applications, 3);
    assert_eq!(stats.clients, 3);

    let all = office_repo::all_office_stats(&state.db.pool).await.unwrap();
    assert_eq!(all.get(&office.id).unwrap().applications, 3);
}

#[tokio::test]
async fn a_second_office_has_its_own_director_and_scope() {
    let (_dir, state, office_a, desk_a, channel) = setup().await;
    let office_b = office_repo::create_office(
        &state.db.pool,
        office_repo::NewOffice {
            name: "Офис поддержки",
            description: None,
            color: Some("neon"),
        },
    )
    .await
    .unwrap();
    let desk_b = office_repo::create_desk(
        &state.db.pool,
        office_repo::NewDesk {
            office_id: &office_b.id,
            channel_id: Some(&channel.id),
            name: "Стол поддержки",
            task: Some("отвечать на вопросы"),
            input_kinds: &[InputKind::Message],
            output_schema: None,
        },
    )
    .await
    .unwrap();

    let dir_a = office_repo::get_director(&state.db.pool, &office_a.id)
        .await
        .unwrap();
    let dir_b = office_repo::get_director(&state.db.pool, &office_b.id)
        .await
        .unwrap();
    assert_ne!(
        dir_a.id, dir_b.id,
        "each office owns exactly one distinct director"
    );

    Director::new(&state, &office_a.id)
        .receive(payload(
            &office_a.id,
            &desk_a.id,
            &channel.account_ref,
            "a1",
            "Заявка офиса A",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();
    Director::new(&state, &office_b.id)
        .receive(payload(
            &office_b.id,
            &desk_b.id,
            &channel.account_ref,
            "b1",
            "Заявка офиса B",
            "Борис",
            "@boris",
        ))
        .await
        .unwrap();

    let stats_a = office_repo::office_stats(&state.db.pool, &office_a.id)
        .await
        .unwrap();
    let stats_b = office_repo::office_stats(&state.db.pool, &office_b.id)
        .await
        .unwrap();
    assert_eq!(stats_a.applications, 1);
    assert_eq!(stats_b.applications, 1);
    assert_eq!(stats_a.desks, 1);
    assert_eq!(stats_b.desks, 1);
}

#[tokio::test]
async fn pausing_a_desk_stops_it_from_being_runnable() {
    let (_dir, state, office, desk, _channel) = setup().await;
    office_repo::patch_desk(
        &state.db.pool,
        &desk.id,
        office_repo::DeskPatch {
            name: None,
            task: None,
            channel_id: None,
            input_kinds: None,
            output_schema: None,
            status: Some("paused"),
        },
    )
    .await
    .unwrap();

    let runnable = office_repo::runnable_desks(&state.db.pool).await.unwrap();
    assert!(
        runnable.iter().all(|(d, _)| d.id != desk.id),
        "a paused desk must not be picked up by the scanner"
    );

    // Unpause and it comes back.
    office_repo::patch_desk(
        &state.db.pool,
        &desk.id,
        office_repo::DeskPatch {
            name: None,
            task: None,
            channel_id: None,
            input_kinds: None,
            output_schema: None,
            status: Some("idle"),
        },
    )
    .await
    .unwrap();
    let runnable = office_repo::runnable_desks(&state.db.pool).await.unwrap();
    assert!(runnable.iter().any(|(d, _)| d.id == desk.id));

    let _ = office;
}

#[tokio::test]
async fn pausing_an_office_removes_its_desks_from_the_scan() {
    let (_dir, state, office, desk, _channel) = setup().await;
    office_repo::patch_office(
        &state.db.pool,
        &office.id,
        office_repo::OfficePatch {
            name: None,
            description: None,
            color: None,
            status: Some(OfficeStatus::Paused.as_str()),
            auto_merge: None,
        },
    )
    .await
    .unwrap();

    let runnable = office_repo::runnable_desks(&state.db.pool).await.unwrap();
    assert!(runnable.iter().all(|(d, _)| d.id != desk.id));
}

#[tokio::test]
async fn crm_autocreate_off_blocks_client_creation() {
    let (_dir, state, office, desk, channel) = setup().await;
    office_repo::patch_director(
        &state.db.pool,
        &office.id,
        office_repo::DirectorPatch {
            name: None,
            merge_strategy: None,
            dedupe_enabled: None,
            crm_autocreate: Some(false),
            instructions: None,
        },
    )
    .await
    .unwrap();

    let outcome = Director::new(&state, &office.id)
        .receive(payload(
            &office.id,
            &desk.id,
            &channel.account_ref,
            "m1",
            "Нужен сайт",
            "Анна",
            "@anna",
        ))
        .await
        .unwrap();

    assert_eq!(outcome.action, DirectorAction::Error);
    let stats = office_repo::office_stats(&state.db.pool, &office.id)
        .await
        .unwrap();
    assert_eq!(stats.clients, 0);
}
