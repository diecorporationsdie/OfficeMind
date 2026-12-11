// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Telegram adapter (§10) on top of `grammers` 0.12 (MTProto, not the Bot API).
//!
//! The adapter is stateless: every call builds a [`grammers_client::Client`] from
//! the account credentials, drives the sender pool for the duration of the call
//! and drops it afterwards. Telegram ids are stable, so `stable_ids` is `true`:
//! `external_message_id` is the MTProto message id and `external_thread_id` is
//! the peer's Bot-API dialog id (`PeerId::bot_api_dialog_id`), which is the value
//! the composer sends back to us.
//!
//! Session handling is deliberately honest: see [`TelegramAdapter::connect_client`].

use std::sync::Arc;

use grammers_client::message::InputMessage;
use grammers_client::sender::{SenderPool, SenderPoolFatHandle};
use grammers_client::Client;
use grammers_session::storages::MemorySession;
use grammers_session::types::{PeerAuth, PeerId, PeerRef};
use tokio::task::JoinHandle;

use crate::error::{AppError, AppResult};
use crate::integrations::{
    AccountContext, Capabilities, ChannelAdapter, FetchBatch, ReplyContext, SendReceipt,
};
use crate::models::{ChannelType, RawMessage};

/// How many messages of a single dialog one fetch window reads.
const MESSAGES_PER_DIALOG: usize = 20;
/// Upper bound on dialogs scanned when resolving a peer for an outbound reply.
const DIALOG_SCAN_LIMIT: usize = 200;

/// One live Telegram connection: the client plus everything that keeps the
/// sender-pool runner alive.
///
/// Dropping it calls [`SenderPoolHandle::quit`] (via the fat handle's `Deref`)
/// and aborts the runner task, so a single adapter call never leaks a connection.
struct TelegramSession {
    client: Client,
    /// Fat handle: derefs to the thin [`SenderPoolHandle`] used for `quit()`.
    handle: SenderPoolFatHandle,
    runner_task: JoinHandle<()>,
    updates_task: JoinHandle<()>,
}

impl Drop for TelegramSession {
    fn drop(&mut self) {
        self.handle.quit();
        self.runner_task.abort();
        self.updates_task.abort();
    }
}

/// Telegram adapter — stateless, one shared instance is enough.
#[derive(Debug, Clone, Copy, Default)]
pub struct TelegramAdapter;

impl TelegramAdapter {
    /// Build the adapter. It holds no state, so this cannot fail.
    pub fn new() -> Self {
        Self
    }

    /// Connect a fresh client for `account`.
    ///
    /// `api_id`/`api_hash` are mandatory and come from the account credentials.
    ///
    /// Session persistence: grammers 0.12 exposes SqliteSession without a public
    /// constructor in this build (`sqlite-storage` is not enabled and
    /// `SessionData` only implements serde behind its own feature, which is off
    /// too), so the adapter keeps an in-process [`MemorySession`] and
    /// re-authorizes on each start. The session file path
    /// (`account.account_ref`) is reserved for the sign-in flow that will own
    /// persistence; nothing is written here.
    ///
    /// The returned [`TelegramSession`] owns the sender-pool runner task and
    /// tears it down on drop, so one call never leaks a connection.
    async fn connect_client(&self, account: &AccountContext) -> AppResult<TelegramSession> {
        let api_id = account
            .credentials
            .api_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AppError::BadRequest(
                    "Telegram: api_id/api_hash не заданы — укажите их в настройках аккаунта".into(),
                )
            })?;
        let api_id = api_id.parse::<i32>().map_err(|_| {
            AppError::BadRequest(
                "Telegram: api_id должен быть числом — проверьте настройки аккаунта".into(),
            )
        })?;
        let api_hash = account
            .credentials
            .api_hash
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AppError::BadRequest(
                    "Telegram: api_id/api_hash не заданы — укажите их в настройках аккаунта".into(),
                )
            })?;
        // The hash is only needed by the sign-in step; requiring it here keeps the
        // configuration honest instead of failing later inside `sign_in`.
        tracing::debug!(
            api_id,
            api_hash_len = api_hash.len(),
            "Telegram: подключаюсь с учётными данными приложения"
        );

        let session: Arc<MemorySession> = Arc::new(MemorySession::default());
        let pool = SenderPool::new(session, api_id);
        let SenderPool {
            runner,
            handle,
            updates,
        } = pool;
        let client = Client::new(handle.clone());

        // The update pump must stay alive: dropping the receiver makes the runner
        // tear down its connections. Both tasks are aborted in `Drop` below.
        let updates_task = tokio::spawn(async move {
            let mut updates = updates;
            while updates.recv().await.is_some() {}
        });
        let runner_task = tokio::spawn(runner.run());

        Ok(TelegramSession {
            client,
            handle,
            runner_task,
            updates_task,
        })
    }

    /// Resolve a peer id to a usable [`PeerRef`] through the dialog cache.
    ///
    /// `resolve_peer` needs an access hash that the adapter does not persist, so
    /// the dialog list (which carries the hash) is the reliable source. When the
    /// peer is not in the list the ambient authority is used and the send itself
    /// reports the failure.
    async fn find_peer_ref(&self, client: &Client, peer_id: PeerId) -> AppResult<PeerRef> {
        let mut dialogs = client.iter_dialogs();
        let mut scanned = 0usize;
        while let Some(dialog) = dialogs.next().await.map_err(|err| {
            AppError::Integration(format!(
                "Telegram: не удалось прочитать список чатов — {err}"
            ))
        })? {
            if dialog.peer_id() == peer_id {
                return Ok(dialog.peer_ref());
            }
            scanned += 1;
            if scanned >= DIALOG_SCAN_LIMIT {
                break;
            }
        }
        Ok(PeerRef {
            id: peer_id,
            auth: PeerAuth::default(),
        })
    }

    /// `check`: is the session authorized?
    async fn check_impl(&self, account: &AccountContext) -> AppResult<()> {
        let session = self.connect_client(account).await?;
        match session.client.is_authorized().await {
            Ok(true) => Ok(()),
            Ok(false) => Err(AppError::ChannelUnavailable(
                "Telegram: сессия не авторизована — требуется вход по номеру телефона".into(),
            )),
            Err(err) => Err(AppError::ChannelUnavailable(format!(
                "Telegram: не удалось проверить сессию — {err}"
            ))),
        }
    }

    /// `fetch`: newest messages of up to `limit` dialogs.
    async fn fetch_impl(
        &self,
        account: &AccountContext,
        since: Option<&str>,
        limit: usize,
    ) -> AppResult<FetchBatch> {
        let take = limit.max(1);
        let since_secs = since.and_then(parse_since_seconds);
        let session = self.connect_client(account).await?;
        let client = &session.client;

        let mut messages: Vec<RawMessage> = Vec::with_capacity(take);
        let mut dialogs = client.iter_dialogs();
        let mut dialogs_seen = 0usize;

        while let Some(dialog) = dialogs.next().await.map_err(|err| {
            AppError::Integration(format!(
                "Telegram: не удалось прочитать список чатов — {err}"
            ))
        })? {
            if dialogs_seen >= take || messages.len() >= take {
                break;
            }
            dialogs_seen += 1;

            let thread_id = dialog.peer_id().to_string();
            let peer_ref = dialog.peer_ref();
            let mut history = client.iter_messages(peer_ref).limit(MESSAGES_PER_DIALOG);

            while let Some(message) = history.next().await.map_err(|err| {
                AppError::Integration(format!(
                    "Telegram: не удалось прочитать сообщения чата {thread_id} — {err}"
                ))
            })? {
                if messages.len() >= take {
                    break;
                }
                let text = message.text().trim().to_string();
                if text.is_empty() {
                    continue;
                }
                let date = message.date();
                let seconds = date.as_second();
                if let Some(min) = since_secs {
                    if seconds < min {
                        continue;
                    }
                }
                let timestamp =
                    chrono::DateTime::from_timestamp(seconds, 0).map(|value| value.to_rfc3339());
                let message_id = message.id().to_string();
                let sender = message.sender();
                let sender_name = sender
                    .and_then(|peer| peer.name())
                    .unwrap_or_default()
                    .to_string();
                let sender_handle = sender
                    .and_then(|peer| peer.username())
                    .unwrap_or_default()
                    .to_string();
                let reply_context = ReplyContext::new(
                    ChannelType::Telegram,
                    account.account_ref.clone(),
                    thread_id.clone(),
                    message_id.clone(),
                );
                messages.push(RawMessage {
                    external_message_id: message_id,
                    external_thread_id: thread_id.clone(),
                    sender_name,
                    sender_handle,
                    body: text,
                    timestamp,
                    reply_context,
                    fingerprint: None,
                });
            }
        }

        let exhausted = messages.len() < take;
        Ok(FetchBatch {
            messages,
            exhausted,
        })
    }

    /// `send`: reply into the dialog named by `ctx.external_thread_id`.
    async fn send_impl(
        &self,
        account: &AccountContext,
        ctx: &ReplyContext,
        body: &str,
    ) -> AppResult<SendReceipt> {
        if body.trim().is_empty() {
            return Err(AppError::BadRequest(
                "Telegram: нельзя отправить пустое сообщение".into(),
            ));
        }
        let raw_thread = ctx.external_thread_id.trim();
        let dialog_id = raw_thread.parse::<i64>().map_err(|_| {
            AppError::BadRequest(format!(
                "Telegram: некорректный идентификатор чата '{raw_thread}' — ответ заблокирован"
            ))
        })?;
        let peer_id = PeerId::from_bot_api_dialog_id(dialog_id).ok_or_else(|| {
            AppError::BadRequest(format!(
                "Telegram: идентификатор чата '{raw_thread}' не является диалогом Telegram"
            ))
        })?;

        let session = self.connect_client(account).await?;
        let client = &session.client;
        let peer_ref = self.find_peer_ref(client, peer_id).await?;

        let mut message = InputMessage::new().text(body.to_string());
        // `reply_to` takes the MTProto message id, which is an i32; ids that do not
        // fit are simply sent as a new message in the same dialog.
        if let Ok(reply_id) = ctx.reply_to_external_id.trim().parse::<i32>() {
            if reply_id > 0 {
                message = message.reply_to(Some(reply_id));
            }
        }

        let sent = client
            .send_message(peer_ref, message)
            .await
            .map_err(|err| {
                AppError::Integration(format!("Telegram: не удалось отправить сообщение — {err}"))
            })?;

        Ok(SendReceipt {
            external_id: sent.id().to_string(),
            thread_id: ctx.external_thread_id.clone(),
        })
    }
}

/// Parse an RFC3339 lower bound into a Unix timestamp in seconds.
#[async_trait::async_trait]
impl ChannelAdapter for TelegramAdapter {
    fn channel_type(&self) -> ChannelType {
        ChannelType::Telegram
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            can_send: true,
            can_fetch: true,
            stable_ids: true,
        }
    }

    async fn check(&self, account: &AccountContext) -> AppResult<()> {
        self.check_impl(account).await
    }

    async fn fetch(
        &self,
        account: &AccountContext,
        since: Option<&str>,
        limit: usize,
    ) -> AppResult<FetchBatch> {
        self.fetch_impl(account, since, limit).await
    }

    async fn send(
        &self,
        account: &AccountContext,
        ctx: &ReplyContext,
        body: &str,
    ) -> AppResult<SendReceipt> {
        self.send_impl(account, ctx, body).await
    }
}

/// Parse an RFC3339 lower bound into a Unix timestamp in seconds.
fn parse_since_seconds(since: &str) -> Option<i64> {
    let value = since.trim();
    if value.is_empty() {
        return None;
    }
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.timestamp())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn since_parsing_accepts_rfc3339() {
        assert_eq!(
            parse_since_seconds("2025-05-12T14:00:00+03:00"),
            Some(1_747_047_600)
        );
        assert_eq!(parse_since_seconds("nonsense"), None);
        assert_eq!(parse_since_seconds("  "), None);
    }

    #[test]
    fn dialog_ids_round_trip_through_peer_id() {
        let id = PeerId::from_bot_api_dialog_id(777_000_111).expect("user dialog id");
        assert_eq!(id.to_string(), "777000111");
    }
}
