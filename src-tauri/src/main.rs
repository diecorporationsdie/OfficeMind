// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Tauri entry point: starts the local Axum server on a random loopback port and
//! hands the frontend its base URL + launch token through the window bootstrap.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use officemind_lib::api::ApiToken;
use officemind_lib::state::AppState;
use tauri::Manager;

fn main() {
    let exe_dir = executable_dir();
    let log_dir = exe_dir.join("logs");
    std::fs::create_dir_all(&log_dir).ok();

    // Release builds have no console, so a panic would otherwise be invisible.
    // Write it next to the rolling log before the process dies.
    install_panic_hook(log_dir.clone());

    let guard = officemind_lib::logging::init(&log_dir);
    std::mem::forget(guard);

    tauri::Builder::default()
        .setup(move |app| {
            // Everything relative to the executable so the build stays portable (§2.3).
            let state = tauri::async_runtime::block_on(AppState::bootstrap(exe_dir.clone()))
                .map_err(|e| {
                    tracing::error!("не удалось инициализировать базу данных: {e}");
                    format!("OfficeMind: не удалось инициализировать базу данных: {e}")
                })?;

            let token = ApiToken(std::sync::Arc::new(uuid::Uuid::new_v4().to_string()));

            let (addr, _router) = tauri::async_runtime::block_on(officemind_lib::api::bind(
                state.clone(),
                token.clone(),
            ))
            .map_err(|e| {
                tracing::error!("не удалось запустить локальный API: {e}");
                format!("OfficeMind: не удалось запустить локальный API: {e}")
            })?;

            let api_base = format!("http://{addr}");

            // Expose the bootstrap data to the frontend before it boots.
            let payload = serde_json::json!({
                "apiBase": api_base,
                "token": token.0.as_str(),
                "version": officemind_lib::VERSION,
            });
            app.manage(BootInfo {
                api_base: api_base.clone(),
                token: token.0.to_string(),
            });

            if let Some(window) = app.get_webview_window("main") {
                let init = format!("window.__OFFICEMIND_BOOT__ = {payload};");
                if let Err(e) = window.eval(&init) {
                    tracing::warn!("не удалось передать bootstrap в окно: {e}");
                }
            }

            officemind_lib::sync::runner::spawn_scanner(state);

            tracing::info!("OfficeMind {} API on {api_base}", officemind_lib::VERSION);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![boot_info])
        .run(tauri::generate_context!())
        .expect("error while running OfficeMind");
}

/// Directory of the running executable, falling back to the CWD.
fn executable_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Log panics to `logs/panic.log`, because release builds hide the console.
fn install_panic_hook(log_dir: PathBuf) {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = format!(
            "[{}] PANIC at {}: {info}\n",
            chrono::Utc::now().to_rfc3339(),
            info.location()
                .map(|l| format!("{}:{}", l.file(), l.line()))
                .unwrap_or_else(|| "unknown".to_string()),
        );
        let _ = std::fs::create_dir_all(&log_dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_dir.join("panic.log"))
        {
            use std::io::Write as _;
            let _ = f.write_all(message.as_bytes());
        }
        eprintln!("{message}");
        default_hook(info);
    }));
}

/// The frontend can also pull the bootstrap payload over IPC.
struct BootInfo {
    api_base: String,
    token: String,
}

#[tauri::command]
fn boot_info(state: tauri::State<'_, BootInfo>) -> serde_json::Value {
    serde_json::json!({
        "apiBase": state.api_base,
        "token": state.token,
        "version": officemind_lib::VERSION,
    })
}
