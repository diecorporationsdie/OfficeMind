// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! MAX adapter (§10) — the official MAX bot API over HTTPS.
//!
//! MAX (`max.ru`) exposes a bot platform at `https://botapi.max.ru`. The bot
//! token is passed as the `access_token` query parameter on every call:
//!
//! ```text
//! GET  {base}/me?access_token=..                 -> bot profile
//! GET  {base}/updates?access_token=..&timeout=0&limit=N
//! POST {base}/messages?access_token=..&chat_id=..-> { "message": { "body": { "mid": .. } } }
//! ```
//!
//! The update payload is deserialized defensively: MAX adds fields over time and
//! an adapter that rejects unknown or missing keys would drop real messages, so
//! every field carries `#[serde(default)]` and unknown update types are skipped.
//!
//! The base URL can be overridden with `credentials.extra["base_url"]`, which is
//! what the integration tests and a self-hosted gateway use.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::integrations::{
    AccountContext, Capabilities, ChannelAdapter, FetchBatch, ReplyContext, SendReceipt,
};
use crate::models::{ChannelType, RawMessage};

/// Production MAX bot API endpoint.
const DEFAULT_BASE_URL: &str = "https://botapi.max.ru";
/// Long-polling is disabled, but the request itself still needs a ceiling.
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

/// MAX adapter — stateless, one shared instance is enough.
#[derive(Debug, Clone, Copy, Default)]
pub struct MaxAdapter;

impl MaxAdapter {
    /// Build the adapter. It holds no state, so this cannot fail.
    pub fn new() -> Self {
        Self
    }

    /// API base URL without a trailing slash.
    fn base_url(account: &AccountContext) -> String {
        let raw = account
            .credentials
            .extra
            .get("base_url")
            .map(String::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(DEFAULT_BASE_URL);
        raw.trim_end_matches('/').to_string()
    }

    /// Bot token from the credentials.
    fn token(account: &AccountContext) -> AppResult<&str> {
        account
            .credentials
            .token
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| AppError::BadRequest("MAX: не задан токен бота".into()))
    }

    /// An HTTP client with the API timeout applied.
    fn http_client(&self) -> AppResult<reqwest::Client> {
        reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(|err| {
                AppError::Internal(format!("MAX: не удалось создать HTTP-клиент — {err}"))
            })
    }

    /// Decode a JSON body, turning transport/HTTP failures into Russian errors.
    async fn json_call<T: serde::de::DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
        action: &str,
    ) -> AppResult<T> {
        let response = request.send().await.map_err(|err| {
            AppError::ChannelUnavailable(format!(
                "MAX: сервер botapi.max.ru недоступен ({action}) — {err}"
            ))
        })?;
        let status = response.status();
        let body = response.text().await.map_err(|err| {
            AppError::Integration(format!(
                "MAX: не удалось прочитать ответ сервера ({action}) — {err}"
            ))
        })?;
        if !status.is_success() {
            return Err(AppError::Integration(format!(
                "MAX: сервер ответил {status} на {action} — {}",
                truncate(&body, 300)
            )));
        }
        serde_json::from_str(&body).map_err(|err| {
            AppError::Integration(format!(
                "MAX: неожиданный ответ сервера на {action} — {err}: {}",
                truncate(&body, 300)
            ))
        })
    }

    /// `check`: `GET {base}/me`.
    async fn check_impl(&self, account: &AccountContext) -> AppResult<()> {
        let token = Self::token(account)?;
        let base = Self::base_url(account);
        let client = self.http_client()?;
        let request = client
            .get(format!("{base}/me"))
            .query(&[("access_token", token)]);
        let _profile: BotProfile = self.json_call(request, "проверка токена").await?;
        Ok(())
    }

    /// `fetch`: `GET {base}/updates` with long-polling disabled.
    async fn fetch_impl(
        &self,
        account: &AccountContext,
        since: Option<&str>,
        limit: usize,
    ) -> AppResult<FetchBatch> {
        let token = Self::token(account)?;
        let base = Self::base_url(account);
        let client = self.http_client()?;
        let take = limit.max(1);
        let since_ms = since.and_then(parse_since_millis);

        let request = client.get(format!("{base}/updates")).query(&[
            ("access_token", token.to_string()),
            ("timeout", "0".to_string()),
            ("limit", take.to_string()),
        ]);
        let updates: UpdatesEnvelope = self.json_call(request, "получение сообщений").await?;

        let mut messages = Vec::with_capacity(updates.updates.len());
        for update in updates.updates {
            if let Some(message) = map_update(account, update, since_ms) {
                messages.push(message);
            }
            if messages.len() >= take {
                break;
            }
        }

        let exhausted = messages.len() < take;
        Ok(FetchBatch {
            messages,
            exhausted,
        })
    }

    /// `send`: `POST {base}/messages?chat_id=..`.
    async fn send_impl(
        &self,
        account: &AccountContext,
        ctx: &ReplyContext,
        body: &str,
    ) -> AppResult<SendReceipt> {
        if body.trim().is_empty() {
            return Err(AppError::BadRequest(
                "MAX: нельзя отправить пустое сообщение".into(),
            ));
        }
        let token = Self::token(account)?;
        let chat_id = ctx.external_thread_id.trim();
        if chat_id.is_empty() {
            return Err(AppError::BadRequest(
                "MAX: в контексте ответа нет чата — отправка заблокирована".into(),
            ));
        }
        let base = Self::base_url(account);
        let client = self.http_client()?;

        // MAX links a reply to the original message with a `link` object rather
        // than a dedicated field. The shape is best-effort: if the server rejects
        // it the message is still delivered as a plain text message in the chat,
        // which is why the fallback below retries without the link.
        let reply_to = ctx.reply_to_external_id.trim();
        let payload = if reply_to.is_empty() {
            SendPayload {
                text: body.to_string(),
                link: None,
            }
        } else {
            SendPayload {
                text: body.to_string(),
                link: Some(MessageLink {
                    link_type: "reply".to_string(),
                    mid: reply_to.to_string(),
                }),
            }
        };

        let url = format!("{base}/messages");
        let query = [
            ("access_token", token.to_string()),
            ("chat_id", chat_id.to_string()),
        ];
        let request = client.post(&url).query(&query).json(&payload);

        let sent: SendEnvelope = match self.json_call(request, "отправка").await {
            Ok(value) => value,
            Err(err) if payload.link.is_some() => {
                // Retry as a plain message: a lost reply link is better than a lost reply.
                tracing::warn!(error = %err, "MAX: отправка со ссылкой на сообщение не удалась, повторяю без неё");
                let fallback = SendPayload {
                    text: body.to_string(),
                    link: None,
                };
                let retry = client.post(&url).query(&query).json(&fallback);
                self.json_call(retry, "отправка").await?
            }
            Err(err) => return Err(err),
        };

        let mid = sent
            .message
            .and_then(|message| message.body)
            .map(|body| body.mid)
            .unwrap_or_default();
        if mid.trim().is_empty() {
            return Err(AppError::Integration(
                "MAX: сервер не вернул идентификатор отправленного сообщения".into(),
            ));
        }
        Ok(SendReceipt {
            external_id: mid,
            thread_id: ctx.external_thread_id.clone(),
        })
    }
}

#[async_trait::async_trait]
impl ChannelAdapter for MaxAdapter {
    fn channel_type(&self) -> ChannelType {
        ChannelType::Max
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

/// Turn one MAX update into a [`RawMessage`], or `None` for anything unusable.
fn map_update(
    account: &AccountContext,
    update: MaxUpdate,
    since_ms: Option<i64>,
) -> Option<RawMessage> {
    if !update.update_type.is_empty() && update.update_type != "message_created" {
        return None;
    }
    let message = update.message?;
    let body = message.body?;
    let text = body.text.trim().to_string();
    if text.is_empty() || body.mid.trim().is_empty() {
        return None;
    }
    if let Some(min) = since_ms {
        if update.timestamp < min {
            return None;
        }
    }
    let chat_id = message
        .recipient
        .as_ref()
        .map(|recipient| recipient.chat_id)
        .unwrap_or_default();
    if chat_id == 0 {
        return None;
    }
    let thread_id = chat_id.to_string();
    let sender = message.sender.unwrap_or_default();
    let sender_name = if sender.name.trim().is_empty() {
        sender.username.clone()
    } else {
        sender.name
    };
    let timestamp = if update.timestamp > 0 {
        chrono::DateTime::from_timestamp_millis(update.timestamp).map(|value| value.to_rfc3339())
    } else {
        None
    };
    let reply_context = ReplyContext::new(
        ChannelType::Max,
        account.account_ref.clone(),
        thread_id.clone(),
        body.mid.clone(),
    );
    Some(RawMessage {
        external_message_id: body.mid,
        external_thread_id: thread_id,
        sender_name,
        sender_handle: sender.username,
        body: text,
        timestamp,
        reply_context,
        fingerprint: None,
    })
}

/// Parse an RFC3339 lower bound into epoch milliseconds.
fn parse_since_millis(since: &str) -> Option<i64> {
    let value = since.trim();
    if value.is_empty() {
        return None;
    }
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.timestamp_millis())
        .ok()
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

/// `GET {base}/me` body — only the fields the adapter inspects.
#[derive(Debug, Clone, Default, Deserialize)]
struct BotProfile {
    #[serde(default)]
    #[allow(dead_code)]
    user_id: Option<i64>,
    #[serde(default)]
    #[allow(dead_code)]
    name: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    username: Option<String>,
}

/// `GET {base}/updates` body.
#[derive(Debug, Clone, Default, Deserialize)]
struct UpdatesEnvelope {
    #[serde(default)]
    updates: Vec<MaxUpdate>,
}

/// One MAX update.
#[derive(Debug, Clone, Default, Deserialize)]
struct MaxUpdate {
    #[serde(default)]
    update_type: String,
    /// Epoch milliseconds.
    #[serde(default)]
    timestamp: i64,
    #[serde(default)]
    message: Option<MaxMessage>,
}

/// The `message` object of a `message_created` update.
#[derive(Debug, Clone, Default, Deserialize)]
struct MaxMessage {
    #[serde(default)]
    body: Option<MaxBody>,
    #[serde(default)]
    sender: Option<MaxSender>,
    #[serde(default)]
    recipient: Option<MaxRecipient>,
}

/// Message payload (`mid` is the stable id).
#[derive(Debug, Clone, Default, Deserialize)]
struct MaxBody {
    #[serde(default)]
    mid: String,
    #[serde(default)]
    #[allow(dead_code)]
    seq: i64,
    #[serde(default)]
    text: String,
}

/// Message author.
#[derive(Debug, Clone, Default, Deserialize)]
struct MaxSender {
    #[serde(default)]
    #[allow(dead_code)]
    user_id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    username: String,
}

/// Conversation the message belongs to.
#[derive(Debug, Clone, Default, Deserialize)]
struct MaxRecipient {
    #[serde(default)]
    chat_id: i64,
}

/// `POST {base}/messages` request body.
#[derive(Debug, Clone, Serialize)]
struct SendPayload {
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<MessageLink>,
}

/// MAX reply linkage — `{ "type": "reply", "mid": "<id>" }`.
#[derive(Debug, Clone, Serialize)]
struct MessageLink {
    #[serde(rename = "type")]
    link_type: String,
    mid: String,
}

/// `POST {base}/messages` response body.
#[derive(Debug, Clone, Default, Deserialize)]
struct SendEnvelope {
    #[serde(default)]
    message: Option<SendMessage>,
}

/// The created message inside [`SendEnvelope`].
#[derive(Debug, Clone, Default, Deserialize)]
struct SendMessage {
    #[serde(default)]
    body: Option<MaxBody>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> AccountContext {
        AccountContext {
            channel_id: "ch-max".into(),
            account_ref: "accounts/max/bot.json".into(),
            credentials: Default::default(),
        }
    }

    #[test]
    fn updates_deserialize_defensively() {
        let raw = r#"{
            "updates": [
                {
                    "update_type": "message_created",
                    "timestamp": 1747047600000,
                    "message": {
                        "body": { "mid": "mid.1", "seq": 7, "text": "Здравствуйте" },
                        "sender": { "user_id": 42, "name": "Анна", "username": "anna" },
                        "recipient": { "chat_id": 900 }
                    }
                },
                { "update_type": "bot_started" }
            ]
        }"#;
        let envelope: UpdatesEnvelope = serde_json::from_str(raw).expect("defensive parse");
        assert_eq!(envelope.updates.len(), 2);

        let mapped = map_update(&account(), envelope.updates[0].clone(), None)
            .expect("message_created must map");
        assert_eq!(mapped.external_message_id, "mid.1");
        assert_eq!(mapped.external_thread_id, "900");
        assert_eq!(mapped.sender_name, "Анна");
        assert_eq!(mapped.sender_handle, "anna");
        assert_eq!(
            mapped.timestamp.as_deref(),
            Some("2025-05-12T11:00:00+00:00")
        );
        assert_eq!(mapped.reply_context.channel, "max");

        assert!(map_update(&account(), envelope.updates[1].clone(), None).is_none());
    }

    #[test]
    fn update_without_body_is_skipped() {
        let update = MaxUpdate {
            update_type: "message_created".into(),
            timestamp: 1,
            message: Some(MaxMessage::default()),
        };
        assert!(map_update(&account(), update, None).is_none());
    }

    #[test]
    fn since_filter_drops_older_updates() {
        let raw = r#"{
            "update_type": "message_created",
            "timestamp": 1000,
            "message": {
                "body": { "mid": "m", "text": "old" },
                "recipient": { "chat_id": 5 }
            }
        }"#;
        let update: MaxUpdate = serde_json::from_str(raw).expect("parse");
        assert!(map_update(&account(), update, Some(2000)).is_none());
    }

    #[test]
    fn since_parsing_accepts_rfc3339() {
        assert_eq!(
            parse_since_millis("2025-05-12T11:00:00+00:00"),
            Some(1_747_047_600_000)
        );
        assert_eq!(parse_since_millis("garbage"), None);
    }

    #[test]
    fn send_payload_omits_empty_link() {
        let payload = SendPayload {
            text: "hi".into(),
            link: None,
        };
        assert_eq!(
            serde_json::to_string(&payload).expect("serialize"),
            r#"{"text":"hi"}"#
        );
        let with_link = SendPayload {
            text: "hi".into(),
            link: Some(MessageLink {
                link_type: "reply".into(),
                mid: "mid.1".into(),
            }),
        };
        assert_eq!(
            serde_json::to_string(&with_link).expect("serialize"),
            r#"{"text":"hi","link":{"type":"reply","mid":"mid.1"}}"#
        );
    }

    #[test]
    fn send_envelope_reads_mid() {
        let raw = r#"{"message":{"body":{"mid":"mid.99","seq":1,"text":"ok"}}}"#;
        let envelope: SendEnvelope = serde_json::from_str(raw).expect("parse");
        let mid = envelope
            .message
            .and_then(|message| message.body)
            .map(|body| body.mid)
            .unwrap_or_default();
        assert_eq!(mid, "mid.99");
    }

    #[test]
    fn base_url_override_is_honoured() {
        let mut account = account();
        assert_eq!(MaxAdapter::base_url(&account), DEFAULT_BASE_URL);
        account
            .credentials
            .extra
            .insert("base_url".into(), "http://127.0.0.1:8080/".into());
        assert_eq!(MaxAdapter::base_url(&account), "http://127.0.0.1:8080");
    }
}
