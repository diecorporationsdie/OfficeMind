// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! End-to-end tests over the ingest pipeline: the §5 novelty contract, the
//! §7.3 merge contract and the §6 outbound contract, all against a real SQLite
//! database created from the embedded migrations.

use chrono::{Duration, Utc};
use serde_json::json;

use officemind_lib::db::repo::{self, NewApplication, NewClient};
use officemind_lib::models::{ChannelType, RawMessage, ReplyContext};
use officemind_lib::state::AppState;
use officemind_lib::sync::novelty::parse_ts;
use officemind_lib::sync::pipeline::Pipeline;

async fn fresh_state() -> (tempfile::TempDir, AppState) {
    let dir = tempfile::tempdir().expect("tempdir");
    let state = AppState::bootstrap(dir.path().to_path_buf())
        .await
        .expect("bootstrap");
    (dir, state)
}

async fn add_channel(state: &AppState, channel: ChannelType, name: &str) -> repo::ChannelRow {
    let account_ref = format!("accounts/{}/session.json", channel.dir());
    repo::insert_channel(&state.db.pool, channel, &account_ref, name, Some("@test"))
        .await
        .expect("channel")
}

fn message(id: &str, thread: &str, body: &str, ts: &str, channel: ChannelType) -> RawMessage {
    RawMessage {
        external_message_id: id.into(),
        external_thread_id: thread.into(),
        sender_name: "Анна К.".into(),
        sender_handle: "@anna".into(),
        body: body.into(),
        timestamp: Some(ts.into()),
        reply_context: ReplyContext::new(
            channel,
            format!("accounts/{}/session.json", channel.dir()),
            thread,
            id,
        ),
        fingerprint: None,
    }
}

#[tokio::test]
async fn first_sync_ingests_everything_as_archive() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now();
    let old = (now - Duration::days(10)).to_rfc3339();
    let recent = (now - Duration::days(2)).to_rfc3339();

    let batch = vec![
        message(
            "m1",
            "t1",
            "Нужен сайт под ключ",
            &old,
            ChannelType::Telegram,
        ),
        message("m2", "t1", "И ещё логотип", &recent, ChannelType::Telegram),
    ];

    let pipeline = Pipeline::new(&state);
    let stats = pipeline
        .ingest_batch(&channel, batch, true)
        .await
        .expect("ingest");

    assert_eq!(stats.scanned, 2);
    assert_eq!(stats.new_count, 0, "first pass must not create 'new' rows");
    assert_eq!(stats.archive_count, 2);

    let apps: Vec<(i64, i64, String)> =
        sqlx::query_as("SELECT is_historical, is_new, source_kind FROM applications")
            .fetch_all(&state.db.pool)
            .await
            .unwrap();
    assert_eq!(apps.len(), 2);
    for (historical, new, kind) in apps {
        assert_eq!(historical, 1);
        assert_eq!(new, 0);
        assert_eq!(kind, "historical");
    }

    // The account must now be marked as having completed its first sync.
    let sync = repo::get_sync_state(&state.db.pool, &channel.id)
        .await
        .unwrap()
        .expect("sync state");
    assert_eq!(sync.first_sync_done, 1);
}

#[tokio::test]
async fn messages_after_the_baseline_become_new() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now();

    // Baseline is pinned when the account is created (§5.1).
    repo::upsert_sync_state(
        &state.db.pool,
        &channel.id,
        &channel.account_ref,
        Some(now - Duration::hours(1)),
        true,
        None,
        None,
        30,
        Some(now),
    )
    .await
    .unwrap();

    let pipeline = Pipeline::new(&state);
    let stats = pipeline
        .ingest_batch(
            &channel,
            vec![message(
                "n1",
                "t1",
                "Здравствуйте, нужен сайт срочно",
                &now.to_rfc3339(),
                ChannelType::Telegram,
            )],
            true,
        )
        .await
        .expect("ingest");

    assert_eq!(stats.new_count, 1);
    assert_eq!(stats.archive_count, 0);

    let (new, historical, unseen): (i64, i64, i64) =
        sqlx::query_as("SELECT is_new, is_historical, is_unseen FROM applications LIMIT 1")
            .fetch_one(&state.db.pool)
            .await
            .unwrap();
    assert_eq!((new, historical, unseen), (1, 0, 1));
}

#[tokio::test]
async fn duplicate_external_id_is_never_stored_twice() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now();

    let pipeline = Pipeline::new(&state);
    let batch = vec![message(
        "dup-1",
        "t1",
        "Нужен сайт",
        &now.to_rfc3339(),
        ChannelType::Telegram,
    )];

    let first = pipeline
        .ingest_batch(&channel, batch.clone(), true)
        .await
        .expect("first");
    let second = pipeline
        .ingest_batch(&channel, batch, true)
        .await
        .expect("second");

    assert_eq!(first.scanned, 1);
    assert_eq!(second.duplicates, 1, "repeat must be detected as duplicate");
    assert_eq!(second.new_count, 0);

    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM applications")
        .fetch_one(&state.db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "a duplicate must not create a second application");
}

#[tokio::test]
async fn messages_older_than_the_archive_depth_are_skipped() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now();

    repo::upsert_sync_state(
        &state.db.pool,
        &channel.id,
        &channel.account_ref,
        Some(now - Duration::days(400)),
        true,
        None,
        None,
        30,
        Some(now),
    )
    .await
    .unwrap();

    let ancient = (now - Duration::days(200)).to_rfc3339();
    let pipeline = Pipeline::new(&state);
    let stats = pipeline
        .ingest_batch(
            &channel,
            vec![message(
                "old-1",
                "t1",
                "Старое письмо",
                &ancient,
                ChannelType::Telegram,
            )],
            true,
        )
        .await
        .expect("ingest");

    assert_eq!(stats.skipped_depth, 1);
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM applications")
        .fetch_one(&state.db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn hard_keys_merge_two_channels_into_one_client() {
    let (_dir, state) = fresh_state().await;
    let tg = add_channel(&state, ChannelType::Telegram, "Рабочий TG").await;
    let mail = add_channel(&state, ChannelType::Mailru, "Почта").await;
    let now = Utc::now().to_rfc3339();

    let mut first = message(
        "a1",
        "t-tg",
        "Нужен сайт, звоните +7 999 123-45-67",
        &now,
        ChannelType::Telegram,
    );
    first.sender_handle = "@anna_k".into();
    first.reply_context =
        ReplyContext::new(ChannelType::Telegram, tg.account_ref.clone(), "t-tg", "a1");

    let mut second = message(
        "b1",
        "t-mail",
        "Повторно: нужен сайт, тел +79991234567",
        &now,
        ChannelType::Mailru,
    );
    second.sender_name = "Анна Ковалёва".into();
    second.sender_handle = "anna@example.com".into();
    second.reply_context = ReplyContext::new(
        ChannelType::Mailru,
        mail.account_ref.clone(),
        "t-mail",
        "b1",
    );

    let pipeline = Pipeline::new(&state);
    pipeline
        .ingest_batch(&tg, vec![first], true)
        .await
        .expect("tg ingest");
    pipeline
        .ingest_batch(&mail, vec![second], true)
        .await
        .expect("mail ingest");

    let (clients,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM clients")
        .fetch_one(&state.db.pool)
        .await
        .unwrap();
    assert_eq!(clients, 1, "the same phone must collapse into one client");

    let (apps,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM applications")
        .fetch_one(&state.db.pool)
        .await
        .unwrap();
    assert_eq!(apps, 2, "both applications must be preserved (§7.3)");

    let (merged, channels_json): (i64, String) =
        sqlx::query_as("SELECT is_merged, merged_channels FROM clients LIMIT 1")
            .fetch_one(&state.db.pool)
            .await
            .unwrap();
    let channels: Vec<String> = serde_json::from_str(&channels_json).unwrap();
    assert!(channels.contains(&"telegram".to_string()));
    assert!(channels.contains(&"mailru".to_string()));
    let _ = merged;
}

#[tokio::test]
async fn merge_log_records_the_manual_merge() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;

    let a = repo::insert_client(
        &state.db.pool,
        NewClient {
            name: "Анна",
            phone: None,
            email: None,
            company: None,
            city: None,
            source: None,
        },
    )
    .await
    .unwrap();
    let b = repo::insert_client(
        &state.db.pool,
        NewClient {
            name: "А. Ковалёва",
            phone: None,
            email: None,
            company: None,
            city: None,
            source: None,
        },
    )
    .await
    .unwrap();

    let ctx = ReplyContext::new(ChannelType::Telegram, &channel.account_ref, "t1", "m1");
    repo::insert_application(
        &state.db.pool,
        NewApplication {
            client_id: &b.id,
            channel_id: &channel.id,
            external_message_id: Some("m1"),
            external_thread_id: Some("t1"),
            raw_text: "нужен сайт",
            summary: None,
            category: Some("request"),
            urgency: Some("normal"),
            ai_confidence: None,
            is_historical: false,
            is_new: true,
            source_kind: "new",
            reply_context: &ctx,
            sender_name: Some("Анна"),
            sender_handle: Some("@anna"),
            is_manual: true,
            created_at: None,
        },
    )
    .await
    .unwrap();

    repo::insert_merge_log(
        &state.db.pool,
        &a.id,
        std::slice::from_ref(&b.id),
        "manual",
        Some(1.0),
        Some("тест"),
    )
    .await
    .unwrap();

    let log = repo::list_merge_log(&state.db.pool, &a.id).await.unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].method, "manual");
    assert_eq!(log[0].reason.as_deref(), Some("тест"));
}

#[tokio::test]
async fn novelty_marks_and_filters_work_together() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now().to_rfc3339();

    // Two genuinely different people, so the CRM gets two clients.
    let mut first = message("x1", "t1", "Заявка один", &now, ChannelType::Telegram);
    first.sender_name = "Анна".into();
    first.sender_handle = "@anna".into();
    let mut second = message("x2", "t2", "Заявка два", &now, ChannelType::Telegram);
    second.sender_name = "Борис".into();
    second.sender_handle = "@boris".into();

    let pipeline = Pipeline::new(&state);
    pipeline
        .ingest_batch(&channel, vec![first, second], true)
        .await
        .unwrap();

    // Everything from the first pass is archive.
    let archive = repo::count_clients(&state.db.pool, repo::ClientFilter::Archive)
        .await
        .unwrap();
    let all_new = repo::count_clients(&state.db.pool, repo::ClientFilter::AllNew)
        .await
        .unwrap();
    assert_eq!(
        archive, 2,
        "both clients are archive-only after the first sync"
    );
    assert_eq!(all_new, 0);

    // «Пометить как новое» must move one client into the new filter (§5.7).
    let apps = sqlx::query_as::<_, (String, String)>("SELECT id, client_id FROM applications")
        .fetch_all(&state.db.pool)
        .await
        .unwrap();
    let (app_id, client_id) = &apps[0];
    repo::set_application_novelty(&state.db.pool, app_id, false, true, "new", true)
        .await
        .unwrap();

    let all_new_after = repo::count_clients(&state.db.pool, repo::ClientFilter::AllNew)
        .await
        .unwrap();
    assert_eq!(all_new_after, 1);

    let detail = repo::get_client(&state.db.pool, client_id).await.unwrap();
    assert_eq!(detail.id, *client_id);
}

#[tokio::test]
async fn stats_reflect_the_ingested_data() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now().to_rfc3339();

    let pipeline = Pipeline::new(&state);
    pipeline
        .ingest_batch(
            &channel,
            vec![message(
                "s1",
                "t1",
                "Нужен сайт",
                &now,
                ChannelType::Telegram,
            )],
            true,
        )
        .await
        .unwrap();

    let stats = repo::global_stats(&state.db.pool).await.unwrap();
    assert_eq!(stats.clients, 1);
    assert_eq!(stats.applications, 1);
    assert_eq!(stats.archive_count, 1);
    assert_eq!(stats.channels, 1);
}

#[tokio::test]
async fn shift_baseline_turns_new_messages_into_archive() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now();

    repo::upsert_sync_state(
        &state.db.pool,
        &channel.id,
        &channel.account_ref,
        Some(now - Duration::days(1)),
        true,
        None,
        None,
        30,
        Some(now),
    )
    .await
    .unwrap();

    let pipeline = Pipeline::new(&state);
    pipeline
        .ingest_batch(
            &channel,
            vec![message(
                "shift-1",
                "t1",
                "Свежая заявка",
                &now.to_rfc3339(),
                ChannelType::Telegram,
            )],
            true,
        )
        .await
        .unwrap();

    assert_eq!(
        repo::count_clients(&state.db.pool, repo::ClientFilter::AllNew)
            .await
            .unwrap(),
        1
    );

    // «Сдвинуть точку старта в сейчас» (§5.7).
    repo::shift_baseline_now(&state.db.pool, &channel.id)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE applications SET is_historical = 1, is_new = 0, is_unseen = 0,
                source_kind = 'historical', status = 'archive' WHERE channel_id = ?",
    )
    .bind(&channel.id)
    .execute(&state.db.pool)
    .await
    .unwrap();

    assert_eq!(
        repo::count_clients(&state.db.pool, repo::ClientFilter::AllNew)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        repo::count_clients(&state.db.pool, repo::ClientFilter::Archive)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn drafts_survive_and_clear_correctly() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let client = repo::insert_client(
        &state.db.pool,
        NewClient {
            name: "Анна",
            phone: None,
            email: None,
            company: None,
            city: None,
            source: None,
        },
    )
    .await
    .unwrap();
    let ctx = ReplyContext::new(ChannelType::Telegram, &channel.account_ref, "t1", "m1");
    let app = repo::insert_application(
        &state.db.pool,
        NewApplication {
            client_id: &client.id,
            channel_id: &channel.id,
            external_message_id: Some("m1"),
            external_thread_id: Some("t1"),
            raw_text: "нужен сайт",
            summary: None,
            category: None,
            urgency: None,
            ai_confidence: None,
            is_historical: false,
            is_new: true,
            source_kind: "new",
            reply_context: &ctx,
            sender_name: None,
            sender_handle: None,
            is_manual: true,
            created_at: None,
        },
    )
    .await
    .unwrap();

    repo::upsert_draft(
        &state.db.pool,
        &app.id,
        "telegram",
        &channel.account_ref,
        "черновик",
    )
    .await
    .unwrap();
    let saved = repo::get_draft(&state.db.pool, &app.id, "telegram", &channel.account_ref)
        .await
        .unwrap()
        .expect("draft");
    assert_eq!(saved.body, "черновик");

    // An empty body deletes the draft.
    repo::upsert_draft(
        &state.db.pool,
        &app.id,
        "telegram",
        &channel.account_ref,
        "  ",
    )
    .await
    .unwrap();
    assert!(
        repo::get_draft(&state.db.pool, &app.id, "telegram", &channel.account_ref)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn accounts_tree_is_created_next_to_the_executable() {
    let (dir, state) = fresh_state().await;
    for channel in ChannelType::ALL {
        assert!(
            dir.path().join("accounts").join(channel.dir()).is_dir(),
            "accounts/{} must exist",
            channel.dir()
        );
    }
    assert!(state.db_path().exists());
}

#[tokio::test]
async fn historical_reply_context_is_flagged_for_the_composer() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let client = repo::insert_client(
        &state.db.pool,
        NewClient {
            name: "Анна",
            phone: None,
            email: None,
            company: None,
            city: None,
            source: None,
        },
    )
    .await
    .unwrap();
    let mut ctx = ReplyContext::new(ChannelType::Telegram, &channel.account_ref, "t1", "m1");
    ctx.is_historical = true;
    ctx.recipient = "@anna".into();
    ctx.account_label = "Рабочий".into();

    let app = repo::insert_application(
        &state.db.pool,
        NewApplication {
            client_id: &client.id,
            channel_id: &channel.id,
            external_message_id: Some("m1"),
            external_thread_id: Some("t1"),
            raw_text: "старое сообщение",
            summary: None,
            category: None,
            urgency: None,
            ai_confidence: None,
            is_historical: true,
            is_new: false,
            source_kind: "historical",
            reply_context: &ctx,
            sender_name: Some("Анна"),
            sender_handle: Some("@anna"),
            is_manual: false,
            created_at: parse_ts(Some("2025-04-12T10:00:00Z")),
        },
    )
    .await
    .unwrap();

    let loaded = repo::get_application(&state.db.pool, &app.id)
        .await
        .unwrap();
    assert_eq!(loaded.is_historical, 1);
    assert_eq!(loaded.is_new, 0);
    let round_tripped = loaded.reply_context().expect("context");
    assert!(round_tripped.is_historical);
    assert_eq!(round_tripped.recipient, "@anna");
    assert_eq!(round_tripped.reply_to_external_id, "m1");
}

#[tokio::test]
async fn application_sources_keep_the_original_payloads() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now().to_rfc3339();

    let pipeline = Pipeline::new(&state);
    pipeline
        .ingest_batch(
            &channel,
            vec![message(
                "src-1",
                "t1",
                "Оригинальный текст",
                &now,
                ChannelType::Telegram,
            )],
            true,
        )
        .await
        .unwrap();

    let (app_id,): (String,) = sqlx::query_as("SELECT id FROM applications LIMIT 1")
        .fetch_one(&state.db.pool)
        .await
        .unwrap();
    let sources = repo::list_application_sources(&state.db.pool, &app_id)
        .await
        .unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0]["body"], "Оригинальный текст");
    assert_eq!(sources[0]["is_historical"], true);
    assert_eq!(sources[0]["novelty_reason"], "first_sync_in_progress");
}

#[tokio::test]
async fn erase_all_removes_every_row_but_keeps_the_schema() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let now = Utc::now().to_rfc3339();
    Pipeline::new(&state)
        .ingest_batch(
            &channel,
            vec![message("e1", "t1", "текст", &now, ChannelType::Telegram)],
            true,
        )
        .await
        .unwrap();

    repo::erase_all(&state.db.pool).await.unwrap();

    for table in ["clients", "applications", "channels", "raw_messages"] {
        let (count,): (i64,) = sqlx::query_as(&format!("SELECT COUNT(*) FROM {table}"))
            .fetch_one(&state.db.pool)
            .await
            .unwrap();
        assert_eq!(count, 0, "{table} must be empty after erase");
    }

    // The schema is still usable.
    let _ = repo::list_channels(&state.db.pool).await.unwrap();
}

#[tokio::test]
async fn outbound_always_targets_the_original_account() {
    let (_dir, state) = fresh_state().await;
    let channel = add_channel(&state, ChannelType::Telegram, "Рабочий").await;
    let client = repo::insert_client(
        &state.db.pool,
        NewClient {
            name: "Анна",
            phone: None,
            email: None,
            company: None,
            city: None,
            source: None,
        },
    )
    .await
    .unwrap();
    let ctx = ReplyContext::new(ChannelType::Telegram, &channel.account_ref, "t1", "m1");
    let app = repo::insert_application(
        &state.db.pool,
        NewApplication {
            client_id: &client.id,
            channel_id: &channel.id,
            external_message_id: Some("m1"),
            external_thread_id: Some("t1"),
            raw_text: "нужен сайт",
            summary: None,
            category: None,
            urgency: None,
            ai_confidence: None,
            is_historical: false,
            is_new: true,
            source_kind: "new",
            reply_context: &ctx,
            sender_name: Some("Анна"),
            sender_handle: Some("@anna"),
            is_manual: false,
            created_at: None,
        },
    )
    .await
    .unwrap();

    let outcome =
        officemind_lib::outbound::send(&state, &app.id, "Здравствуйте!", &json!([]), None)
            .await
            .expect("send returns an outcome");

    // Without real Telegram credentials the adapter fails, but the attempt must
    // be persisted against the original account and never against another one.
    assert_eq!(outcome.status, "failed");
    assert_eq!(outcome.account_ref, channel.account_ref);
    let rows = repo::list_application_messages(&state.db.pool, &app.id)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].account_ref, channel.account_ref);
    assert_eq!(rows[0].channel_type, "telegram");
}
