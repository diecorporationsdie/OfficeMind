// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Development server: boots the OfficeMind backend with a **fixed** API token and
//! optional demo data, so the built frontend can be inspected in a normal browser.
//!
//! This is a dev tool. The shipped application generates a random token per launch
//! (see `src/main.rs`) and never exposes it.
//!
//! Usage:
//!   cargo run --example dev_server -- [--seed] [--dir <path>]

use std::path::PathBuf;
use std::sync::Arc;

use officemind_lib::api::ApiToken;
use officemind_lib::models::ChannelType;
use officemind_lib::office::repo as office_repo;
use officemind_lib::office::InputKind;
use officemind_lib::state::AppState;

const DEV_TOKEN: &str = "officemind-dev-token";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let seed = args.iter().any(|a| a == "--seed");
    let dir = args
        .iter()
        .position(|a| a == "--dir")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("officemind-dev"));

    std::fs::create_dir_all(&dir)?;
    let state = AppState::bootstrap(dir.clone()).await?;

    if seed {
        seed_demo(&state).await?;
    }

    let token = ApiToken(Arc::new(DEV_TOKEN.to_string()));
    let (addr, _) = officemind_lib::api::bind(state, token).await?;

    println!("DIR={}", dir.display());
    println!("API=http://{addr}");
    println!("TOKEN={DEV_TOKEN}");
    println!("READY");

    // Keep the process alive until interrupted.
    tokio::signal::ctrl_c().await?;
    Ok(())
}

async fn seed_demo(state: &AppState) -> Result<(), Box<dyn std::error::Error>> {
    // Two channels to bind desks to.
    let tg = officemind_lib::db::repo::insert_channel(
        &state.db.pool,
        ChannelType::Telegram,
        "accounts/telegram/demo.json",
        "Рабочий TG",
        Some("@rom_agafonov"),
    )
    .await?;
    let mail = officemind_lib::db::repo::insert_channel(
        &state.db.pool,
        ChannelType::Mailru,
        "accounts/mailru/demo.json",
        "Почта продаж",
        Some("sales@example.ru"),
    )
    .await?;

    let sales = office_repo::create_office(
        &state.db.pool,
        office_repo::NewOffice {
            name: "Офис продаж",
            description: Some("Заявки на сайты, рекламу и поддержку"),
            color: Some("plasma"),
        },
    )
    .await?;

    office_repo::create_desk(
        &state.db.pool,
        office_repo::NewDesk {
            office_id: &sales.id,
            channel_id: Some(&tg.id),
            name: "Стол входящих",
            task: Some("разбирать заявки на сайты и собирать контакты"),
            input_kinds: &[InputKind::Message, InputKind::Chat],
            output_schema: None,
        },
    )
    .await?;

    office_repo::create_desk(
        &state.db.pool,
        office_repo::NewDesk {
            office_id: &sales.id,
            channel_id: Some(&mail.id),
            name: "Почтовый стол",
            task: Some("собирать счета и реквизиты из почты"),
            input_kinds: &[InputKind::Email, InputKind::Document],
            output_schema: None,
        },
    )
    .await?;

    let support = office_repo::create_office(
        &state.db.pool,
        office_repo::NewOffice {
            name: "Офис поддержки",
            description: Some("Вопросы действующих клиентов"),
            color: Some("flux"),
        },
    )
    .await?;

    office_repo::create_desk(
        &state.db.pool,
        office_repo::NewDesk {
            office_id: &support.id,
            channel_id: Some(&tg.id),
            name: "Стол поддержки",
            task: Some("отвечать на вопросы и эскалировать баги"),
            input_kinds: &[InputKind::Message],
            output_schema: None,
        },
    )
    .await?;

    office_repo::create_office(
        &state.db.pool,
        office_repo::NewOffice {
            name: "Офис партнёров",
            description: Some("Партнёрские заявки и интеграции"),
            color: Some("neon"),
        },
    )
    .await?;

    Ok(())
}
