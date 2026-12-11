// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Outbound routing: reply into the *same* account and the *same* channel (§6.4).
//!
//! Hard rules enforced here:
//! * never send through a different account of the same channel;
//! * an invalid reply context blocks the send with an explicit error;
//! * a reply to a historical message is allowed, but stays marked as such;
//! * every attempt is persisted in `messages_out` and broadcast to the UI.

use chrono::Utc;
use serde::Serialize;
use serde_json::json;

use crate::db::repo;
use crate::error::{AppError, AppResult};
use crate::events::UiEvent;
use crate::integrations::{self, AccountContext, SendReceipt};
use crate::models::ReplyContext;
use crate::state::AppState;

/// What the UI gets back after asking to send.
#[derive(Debug, Clone, Serialize)]
pub struct SendOutcome {
    pub message_id: String,
    pub status: String,
    pub external_id: Option<String>,
    pub channel: String,
    pub recipient: String,
    pub account_ref: String,
    pub is_historical: bool,
    pub error: Option<String>,
    pub sent_at: Option<String>,
}

/// Resolve the account + reply context for an outgoing reply.
///
/// `override_channel` implements the explicit dropdown choice for merged clients
/// (§5.6, §6.4): the user may answer through the channel of a different source
/// application, but never through a different *account*.
pub async fn resolve_context(
    state: &AppState,
    application_id: &str,
    override_channel: Option<&str>,
) -> AppResult<(repo::ChannelRow, ReplyContext, repo::ApplicationRow)> {
    let application = repo::get_application(&state.db.pool, application_id).await?;
    let original = application.reply_context()?;

    let (channel, ctx) = match override_channel {
        Some(channel_type) if channel_type != original.channel => {
            // The user explicitly picked another channel of the same merge group:
            // find that client's application on the requested channel.
            let apps =
                repo::list_client_applications(&state.db.pool, &application.client_id).await?;
            let mut chosen = None;
            for app in &apps {
                let ch = repo::get_channel(&state.db.pool, &app.channel_id).await?;
                if ch.type_ == channel_type {
                    let ctx = app.reply_context()?;
                    chosen = Some((ch, ctx));
                    break;
                }
            }
            chosen.ok_or_else(|| {
                AppError::BadRequest(format!(
                    "у этого клиента нет заявок в канале '{channel_type}' — выберите канал из склейки"
                ))
            })?
        }
        _ => {
            let channel = repo::get_channel(&state.db.pool, &application.channel_id).await?;
            (channel, original)
        }
    };

    ctx.validate().map_err(AppError::BadRequest)?;
    Ok((channel, ctx, application))
}

/// Send a reply. Always persists an attempt row, whatever the outcome.
pub async fn send(
    state: &AppState,
    application_id: &str,
    body: &str,
    attachments: &serde_json::Value,
    override_channel: Option<&str>,
) -> AppResult<SendOutcome> {
    if body.trim().is_empty() && attachments.as_array().map(Vec::is_empty).unwrap_or(true) {
        return Err(AppError::BadRequest(
            "нельзя отправить пустое сообщение".into(),
        ));
    }

    let (channel, ctx, application) =
        resolve_context(state, application_id, override_channel).await?;

    // A disabled account cannot send — surfaced as the explicit "channel unavailable"
    // banner with a reconnect shortcut (§6.3).
    if channel.is_active == 0 {
        return Err(AppError::ChannelUnavailable(format!(
            "{}: аккаунт отключён — включите его в списке каналов",
            channel.label
        )));
    }

    let queued = repo::insert_message_out(
        &state.db.pool,
        Some(&application.id),
        Some(&application.client_id),
        Some(&channel.id),
        &ctx,
        body,
        attachments,
    )
    .await?;

    let channel_type = channel.channel_type().ok_or_else(|| {
        AppError::Internal(format!(
            "channel {} has unknown type {}",
            channel.id, channel.type_
        ))
    })?;

    let credentials = crate::secrets::load_channel_credentials(&channel.id).unwrap_or_default();
    let account = AccountContext {
        channel_id: channel.id.clone(),
        account_ref: channel.account_ref.clone(),
        credentials,
    };

    let adapter = integrations::adapter_for(channel_type);
    let result = adapter.send(&account, &ctx, body).await;

    let recipient = if ctx.recipient.is_empty() {
        application
            .sender_handle
            .clone()
            .unwrap_or_else(|| ctx.external_thread_id.clone())
    } else {
        ctx.recipient.clone()
    };

    match result {
        Ok(SendReceipt { external_id, .. }) => {
            repo::finish_message_out(&state.db.pool, &queued.id, "sent", None, Some(&external_id))
                .await?;

            // «автопереводить заявку в Отвечено» (on by default, §11).
            let settings = state.settings().await;
            if settings.auto_mark_answered {
                repo::set_application_status(&state.db.pool, &application.id, "answered").await?;
            }

            state.events.publish(UiEvent::OutboundSent {
                message_id: queued.id.clone(),
                application_id: Some(application.id.clone()),
                channel: channel_type.dir().to_string(),
                recipient: recipient.clone(),
                external_id: external_id.clone(),
            });

            Ok(SendOutcome {
                message_id: queued.id,
                status: "sent".into(),
                external_id: Some(external_id),
                channel: channel_type.dir().to_string(),
                recipient,
                account_ref: channel.account_ref.clone(),
                is_historical: application.is_historical == 1,
                error: None,
                sent_at: Some(Utc::now().to_rfc3339()),
            })
        }
        Err(err) => {
            let message = err.to_string();
            repo::finish_message_out(&state.db.pool, &queued.id, "failed", Some(&message), None)
                .await?;

            state.events.publish(UiEvent::OutboundFailed {
                message_id: queued.id.clone(),
                application_id: Some(application.id.clone()),
                channel: channel_type.dir().to_string(),
                error: message.clone(),
            });

            Ok(SendOutcome {
                message_id: queued.id,
                status: "failed".into(),
                external_id: None,
                channel: channel_type.dir().to_string(),
                recipient,
                account_ref: channel.account_ref.clone(),
                is_historical: application.is_historical == 1,
                error: Some(message),
                sent_at: None,
            })
        }
    }
}

/// Retry a previously failed message (§6.3 «Повторить»).
pub async fn retry(state: &AppState, message_id: &str) -> AppResult<SendOutcome> {
    let row = repo::get_message_out(&state.db.pool, message_id).await?;
    let Some(application_id) = row.application_id.clone() else {
        return Err(AppError::BadRequest(
            "у этого сообщения нет связанной заявки — повторить нельзя".into(),
        ));
    };
    if row.status == "sent" {
        return Err(AppError::BadRequest("сообщение уже отправлено".into()));
    }
    let attachments: serde_json::Value =
        serde_json::from_str(&row.attachments_json).unwrap_or_else(|_| json!([]));
    send(state, &application_id, &row.body, &attachments, None).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo::{NewApplication, NewClient};

    async fn seed(state: &AppState) -> (String, String, String) {
        let channel = repo::insert_channel(
            &state.db.pool,
            crate::models::ChannelType::Telegram,
            "accounts/telegram/a.json",
            "Роман",
            Some("@rom_agafonov"),
        )
        .await
        .expect("channel");
        let client = repo::insert_client(
            &state.db.pool,
            NewClient {
                name: "Анна К.",
                phone: Some("+79991234567"),
                email: None,
                company: None,
                city: None,
                source: Some("Telegram"),
            },
        )
        .await
        .expect("client");

        let ctx = ReplyContext::new(
            crate::models::ChannelType::Telegram,
            "accounts/telegram/a.json",
            "thread-1",
            "42",
        );
        let app = repo::insert_application(
            &state.db.pool,
            NewApplication {
                client_id: &client.id,
                channel_id: &channel.id,
                external_message_id: Some("42"),
                external_thread_id: Some("thread-1"),
                raw_text: "Нужен сайт",
                summary: Some("сайт"),
                category: Some("request"),
                urgency: Some("normal"),
                ai_confidence: Some(0.9),
                is_historical: false,
                is_new: true,
                source_kind: "new",
                reply_context: &ctx,
                sender_name: Some("Анна К."),
                sender_handle: Some("@anna"),
                is_manual: false,
                created_at: None,
            },
        )
        .await
        .expect("application");

        (channel.id, client.id, app.id)
    }

    #[tokio::test]
    async fn empty_body_is_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::bootstrap(dir.path().to_path_buf())
            .await
            .expect("state");
        let (_ch, _cl, app) = seed(&state).await;
        let err = send(&state, &app, "   ", &json!([]), None)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::BadRequest(_)));
    }

    #[tokio::test]
    async fn disabled_account_is_reported_as_unavailable() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::bootstrap(dir.path().to_path_buf())
            .await
            .expect("state");
        let (channel_id, _cl, app) = seed(&state).await;
        repo::set_channel_active(&state.db.pool, &channel_id, false)
            .await
            .unwrap();
        let err = send(&state, &app, "привет", &json!([]), None)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::ChannelUnavailable(_)));
    }

    #[tokio::test]
    async fn failed_send_is_persisted_with_the_body_intact() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::bootstrap(dir.path().to_path_buf())
            .await
            .expect("state");
        let (_ch, _cl, app) = seed(&state).await;

        // No Telegram credentials are configured, so the adapter must fail —
        // and the draft text must survive in messages_out.
        let outcome = send(
            &state,
            &app,
            "Здравствуйте, берём в работу",
            &json!([]),
            None,
        )
        .await
        .expect("send returns an outcome even on adapter failure");
        assert_eq!(outcome.status, "failed");
        assert!(outcome.error.is_some());

        let rows = repo::list_application_messages(&state.db.pool, &app)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].body, "Здравствуйте, берём в работу");
        assert_eq!(rows[0].status, "failed");
    }

    #[tokio::test]
    async fn reply_context_never_switches_account() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::bootstrap(dir.path().to_path_buf())
            .await
            .expect("state");
        let (_ch, _cl, app) = seed(&state).await;
        let (channel, ctx, _app_row) = resolve_context(&state, &app, None).await.expect("ctx");
        assert_eq!(channel.account_ref, "accounts/telegram/a.json");
        assert_eq!(ctx.account_ref, "accounts/telegram/a.json");
        assert_eq!(ctx.reply_to_external_id, "42");
    }

    #[tokio::test]
    async fn unknown_channel_override_is_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::bootstrap(dir.path().to_path_buf())
            .await
            .expect("state");
        let (_ch, _cl, app) = seed(&state).await;
        let err = resolve_context(&state, &app, Some("mailru"))
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::BadRequest(_)));
    }
}
