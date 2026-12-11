// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! WhatsApp adapter (§10) — a Baileys-compatible bridge over a local HTTP sidecar.
//!
//! WhatsApp has no supported multi-device text API for third-party desktop
//! clients, so OfficeMind talks to a small local bridge process that speaks the
//! Baileys protocol and exposes a plain JSON HTTP surface:
//!
//! ```text
//! GET  {base}/status                          -> { "connected": bool, "user": string }
//! GET  {base}/messages?since=<rfc3339>&limit= -> [ BridgeMessage, ... ]
//! POST {base}/send                            -> { "id": string }
//! ```
//!
//! The base URL comes from `credentials.extra["bridge_url"]` and defaults to
//! `http://127.0.0.1:3100`. The bridge owns the WhatsApp session: the JSON files
//! under `accounts/whatsapp/` are OfficeMind metadata only (which account this
//! is, when it was connected, which keyring entry holds its secret) and never
//! contain Baileys auth material.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::integrations::{
    AccountContext, Capabilities, ChannelAdapter, FetchBatch, ReplyContext, SendReceipt,
};
use crate::models::{ChannelType, RawMessage};

/// Bridge used when the account does not override it.
const DEFAULT_BRIDGE_URL: &str = "http://127.0.0.1:3100";
/// Sidecar calls are local, so a short timeout is enough and keeps the UI snappy.
const BRIDGE_TIMEOUT: Duration = Duration::from_secs(30);

/// WhatsApp adapter — stateless, one shared instance is enough.
#[derive(Debug, Clone, Copy, Default)]
pub struct WhatsAppAdapter;

impl WhatsAppAdapter {
    /// Build the adapter. It holds no state, so this cannot fail.
    pub fn new() -> Self {
        Self
    }

    /// Base URL of the local Baileys bridge, without a trailing slash.
    fn base_url(account: &AccountContext) -> String {
        let raw = account
            .credentials
            .extra
            .get("bridge_url")
            .map(String::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(DEFAULT_BRIDGE_URL);
        raw.trim_end_matches('/').to_string()
    }

    /// An HTTP client with the bridge timeout applied.
    fn http_client(&self) -> AppResult<reqwest::Client> {
        reqwest::Client::builder()
            .timeout(BRIDGE_TIMEOUT)
            .build()
            .map_err(|err| {
                AppError::Internal(format!("WhatsApp: не удалось создать HTTP-клиент — {err}"))
            })
    }

    /// Send a request and decode the JSON body, mapping transport errors to a
    /// Russian `ChannelUnavailable` that names the bridge address.
    async fn json_call<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
        base: &str,
        action: &str,
    ) -> AppResult<T> {
        let response = request.send().await.map_err(|err| {
            AppError::ChannelUnavailable(format!(
                "WhatsApp: мост Baileys недоступен по адресу {base} ({action}) — {err}"
            ))
        })?;
        let status = response.status();
        let body = response.text().await.map_err(|err| {
            AppError::Integration(format!(
                "WhatsApp: не удалось прочитать ответ моста Baileys ({action}) — {err}"
            ))
        })?;
        if !status.is_success() {
            return Err(AppError::Integration(format!(
                "WhatsApp: мост Baileys ответил {status} на {action} — {}",
                truncate(&body, 300)
            )));
        }
        serde_json::from_str(&body).map_err(|err| {
            AppError::Integration(format!(
                "WhatsApp: неожиданный ответ моста Baileys на {action} — {err}: {}",
                truncate(&body, 300)
            ))
        })
    }

    /// `check`: `GET {base}/status`.
    async fn check_impl(&self, account: &AccountContext) -> AppResult<()> {
        let base = Self::base_url(account);
        let client = self.http_client()?;
        let status: BridgeStatus = self
            .json_call(client.get(format!("{base}/status")), &base, "статус")
            .await?;
        if status.connected {
            Ok(())
        } else {
            let user = status.user.unwrap_or_default();
            let suffix = if user.trim().is_empty() {
                String::new()
            } else {
                format!(" (аккаунт {user})")
            };
            Err(AppError::ChannelUnavailable(format!(
                "WhatsApp: мост Baileys работает, но не подключён к WhatsApp{suffix} — отсканируйте QR-код в мосте"
            )))
        }
    }

    /// `fetch`: `GET {base}/messages?since=..&limit=..`.
    async fn fetch_impl(
        &self,
        account: &AccountContext,
        since: Option<&str>,
        limit: usize,
    ) -> AppResult<FetchBatch> {
        let base = Self::base_url(account);
        let client = self.http_client()?;
        let take = limit.max(1);
        let mut request = client
            .get(format!("{base}/messages"))
            .query(&[("limit", take.to_string())]);
        if let Some(since) = since.map(str::trim).filter(|value| !value.is_empty()) {
            request = request.query(&[("since", since.to_string())]);
        }

        let bridge_messages: Vec<BridgeMessage> =
            self.json_call(request, &base, "чтение сообщений").await?;

        let mut messages = Vec::with_capacity(bridge_messages.len());
        for bridge in bridge_messages {
            if bridge.body.trim().is_empty() {
                continue;
            }
            let reply_context = ReplyContext::new(
                ChannelType::Whatsapp,
                account.account_ref.clone(),
                bridge.chat.clone(),
                bridge.id.clone(),
            );
            messages.push(RawMessage {
                external_message_id: bridge.id,
                external_thread_id: bridge.chat,
                sender_name: bridge.name,
                sender_handle: bridge.from,
                body: bridge.body,
                timestamp: Some(bridge.timestamp),
                reply_context,
                // The bridge exposes stable stanza ids, so no fallback is needed.
                fingerprint: None,
            });
        }

        let exhausted = messages.len() < take;
        Ok(FetchBatch {
            messages,
            exhausted,
        })
    }

    /// `send`: `POST {base}/send`.
    async fn send_impl(
        &self,
        account: &AccountContext,
        ctx: &ReplyContext,
        body: &str,
    ) -> AppResult<SendReceipt> {
        if body.trim().is_empty() {
            return Err(AppError::BadRequest(
                "WhatsApp: нельзя отправить пустое сообщение".into(),
            ));
        }
        let chat = ctx.external_thread_id.trim();
        if chat.is_empty() {
            return Err(AppError::BadRequest(
                "WhatsApp: в контексте ответа нет чата — отправка заблокирована".into(),
            ));
        }
        let base = Self::base_url(account);
        let client = self.http_client()?;
        let payload = SendRequest {
            account: account.account_ref.clone(),
            chat: chat.to_string(),
            reply_to: ctx.reply_to_external_id.trim().to_string(),
            text: body.to_string(),
        };
        let receipt: SendResponse = self
            .json_call(
                client.post(format!("{base}/send")).json(&payload),
                &base,
                "отправка",
            )
            .await?;
        if receipt.id.trim().is_empty() {
            return Err(AppError::Integration(
                "WhatsApp: мост Baileys не вернул идентификатор отправленного сообщения".into(),
            ));
        }
        Ok(SendReceipt {
            external_id: receipt.id,
            thread_id: ctx.external_thread_id.clone(),
        })
    }
}

#[async_trait::async_trait]
impl ChannelAdapter for WhatsAppAdapter {
    fn channel_type(&self) -> ChannelType {
        ChannelType::Whatsapp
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

/// `GET {base}/status` body.
#[derive(Debug, Clone, Deserialize)]
struct BridgeStatus {
    #[serde(default)]
    connected: bool,
    #[serde(default)]
    user: Option<String>,
}

/// One element of the `GET {base}/messages` array.
#[derive(Debug, Clone, Deserialize)]
struct BridgeMessage {
    /// WhatsApp stanza id — stable across refetches.
    #[serde(default)]
    id: String,
    /// Chat (JID) the message belongs to.
    #[serde(default)]
    chat: String,
    /// Sender JID.
    #[serde(default)]
    from: String,
    /// Sender display name, when the bridge knows it.
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    /// RFC3339 timestamp.
    #[serde(default)]
    timestamp: String,
}

/// `POST {base}/send` request body.
#[derive(Debug, Clone, Serialize)]
struct SendRequest {
    account: String,
    chat: String,
    reply_to: String,
    text: String,
}

/// `POST {base}/send` response body.
#[derive(Debug, Clone, Deserialize)]
struct SendResponse {
    #[serde(default)]
    id: String,
}

/// Clip a server body so error messages stay readable.
fn truncate(value: &str, max: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_message_deserializes_with_missing_fields() {
        let parsed: BridgeMessage =
            serde_json::from_str(r#"{"id":"A1","chat":"c@s.whatsapp.net"}"#)
                .expect("partial message must deserialize");
        assert_eq!(parsed.id, "A1");
        assert_eq!(parsed.chat, "c@s.whatsapp.net");
        assert!(parsed.body.is_empty());
    }

    #[test]
    fn bridge_url_defaults_and_strips_trailing_slash() {
        let account = AccountContext {
            channel_id: "ch1".into(),
            account_ref: "accounts/whatsapp/a.json".into(),
            credentials: Default::default(),
        };
        assert_eq!(WhatsAppAdapter::base_url(&account), DEFAULT_BRIDGE_URL);

        let mut custom = account;
        custom
            .credentials
            .extra
            .insert("bridge_url".into(), "http://127.0.0.1:4000/".into());
        assert_eq!(WhatsAppAdapter::base_url(&custom), "http://127.0.0.1:4000");
    }

    #[test]
    fn truncate_keeps_short_bodies_intact() {
        assert_eq!(truncate("  short  ", 10), "short");
        assert_eq!(truncate("abcdefghij", 4), "abcd…");
    }
}
