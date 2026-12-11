// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! DeepSeek client: chat completions with strict JSON responses (§3, §7.4).
//!
//! The client is deliberately tiny — one endpoint, one retry, JSON-only parsing
//! with a tolerant extractor, because models sometimes wrap JSON in prose.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

/// Everything from Settings → AI (§3.1, §11).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSettings {
    pub model: String,
    pub temperature: f32,
    pub max_tokens: u32,
    pub timeout_secs: u64,
    /// 0.55–0.95, auto-merge threshold (§7.3).
    pub auto_merge_threshold: f32,
    /// 0.55–0.80, "looks like a duplicate" chip threshold.
    pub soft_merge_threshold: f32,
    /// Base URL so the app can be pointed at a proxy or self-hosted gateway.
    pub base_url: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            model: "deepseek-chat".into(),
            temperature: 0.2,
            max_tokens: 1024,
            timeout_secs: 45,
            auto_merge_threshold: 0.80,
            soft_merge_threshold: 0.55,
            base_url: "https://api.deepseek.com".into(),
        }
    }
}

impl AiSettings {
    pub fn validate(&self) -> AppResult<()> {
        if !matches!(self.model.as_str(), "deepseek-chat" | "deepseek-reasoner") {
            return Err(AppError::BadRequest(format!(
                "неизвестная модель '{}': допустимы deepseek-chat и deepseek-reasoner",
                self.model
            )));
        }
        if !(0.0..=2.0).contains(&self.temperature) {
            return Err(AppError::BadRequest(
                "температура должна быть в диапазоне 0..2".into(),
            ));
        }
        if !(0.5..=1.0).contains(&self.auto_merge_threshold) {
            return Err(AppError::BadRequest(
                "порог автоклейки должен быть в диапазоне 0.55..0.95".into(),
            ));
        }
        if self.soft_merge_threshold >= self.auto_merge_threshold {
            return Err(AppError::BadRequest(
                "порог мягкого дубля должен быть меньше порога автоклейки".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: ChoiceMessage,
}

#[derive(Debug, Deserialize)]
struct ChoiceMessage {
    #[serde(default)]
    content: Option<String>,
}

/// A thin, reusable DeepSeek chat client.
#[derive(Clone)]
pub struct DeepSeekClient {
    http: reqwest::Client,
    api_key: String,
    settings: AiSettings,
}

impl std::fmt::Debug for DeepSeekClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key.
        f.debug_struct("DeepSeekClient")
            .field("model", &self.settings.model)
            .field("base_url", &self.settings.base_url)
            .finish()
    }
}

impl DeepSeekClient {
    pub fn new(api_key: impl Into<String>, settings: AiSettings) -> AppResult<Self> {
        settings.validate()?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(settings.timeout_secs))
            .user_agent(format!("OfficeMind/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AppError::Ai(format!("не удалось создать HTTP-клиент: {e}")))?;
        Ok(Self {
            http,
            api_key: api_key.into(),
            settings,
        })
    }

    pub fn settings(&self) -> &AiSettings {
        &self.settings
    }

    /// Ping `chat/completions` — the «Проверить ключ» button (§3).
    pub async fn ping(&self) -> AppResult<String> {
        let reply = self
            .complete(
                "Ты — служебный пинг-обработчик.",
                "Ответь одним словом: ok",
                8,
            )
            .await?;
        Ok(reply.trim().to_string())
    }

    /// One completion, returning raw text.
    async fn complete(&self, system: &str, user: &str, max_tokens: u32) -> AppResult<String> {
        let url = format!(
            "{}/chat/completions",
            self.settings.base_url.trim_end_matches('/')
        );
        let body = json!({
            "model": self.settings.model,
            "messages": [
                ChatMessage { role: "system", content: system.to_string() },
                ChatMessage { role: "user", content: user.to_string() },
            ],
            "temperature": self.settings.temperature,
            "max_tokens": max_tokens,
            "stream": false,
        });

        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                if e.is_timeout() {
                    AppError::Ai(
                        "DeepSeek не ответил вовремя — увеличьте таймаут в настройках".into(),
                    )
                } else if e.is_connect() {
                    AppError::Ai("нет соединения с api.deepseek.com — проверьте сеть".into())
                } else {
                    AppError::Ai(format!("ошибка запроса к DeepSeek: {e}"))
                }
            })?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();

        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(AppError::Ai(
                "DeepSeek отклонил ключ (401) — проверьте API key".into(),
            ));
        }
        if status == reqwest::StatusCode::PAYMENT_REQUIRED {
            return Err(AppError::Ai(
                "на балансе DeepSeek закончились средства (402)".into(),
            ));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(AppError::Ai(
                "слишком много запросов к DeepSeek (429) — попробуйте позже".into(),
            ));
        }
        if !status.is_success() {
            return Err(AppError::Ai(format!("DeepSeek вернул {status}: {text}")));
        }

        let parsed: ChatResponse = serde_json::from_str(&text)
            .map_err(|e| AppError::Ai(format!("не удалось разобрать ответ DeepSeek: {e}")))?;
        let content = parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .ok_or_else(|| AppError::Ai("DeepSeek вернул пустой ответ".into()))?;
        Ok(content)
    }

    /// Ask for JSON and parse it, tolerating fenced code blocks and prose.
    pub async fn complete_json(&self, system: &str, user: &str) -> AppResult<Value> {
        let raw = self
            .complete(system, user, self.settings.max_tokens)
            .await?;
        extract_json(&raw).ok_or_else(|| {
            AppError::Ai(format!("DeepSeek вернул не-JSON: {}", truncate(&raw, 300)))
        })
    }

    /// Classify one message (§7.1 Classify).
    pub async fn classify(&self, body: &str, is_historical: bool) -> AppResult<Value> {
        let system = include_str!("prompts/classify.md");
        let user = format!(
            "is_historical: {}\n\nСообщение:\n{}",
            i32::from(is_historical),
            truncate(body, 4000)
        );
        self.complete_json(system, &user).await
    }

    /// Extract CRM fields (§7.1 Extract).
    pub async fn extract(&self, body: &str, is_historical: bool) -> AppResult<Value> {
        let system = include_str!("prompts/extract.md");
        let user = format!(
            "is_historical: {}\n\nСообщение:\n{}",
            i32::from(is_historical),
            truncate(body, 4000)
        );
        self.complete_json(system, &user).await
    }

    /// Semantic duplicate matching (§7.3 stage B).
    pub async fn match_duplicate(&self, candidate: &str, existing: &str) -> AppResult<Value> {
        let system = include_str!("prompts/match.md");
        let user =
            format!("Новое обращение:\n{candidate}\n\nСуществующие заявки (JSON):\n{existing}");
        self.complete_json(system, &user).await
    }

    /// Optional «✨ Предложить ответ» (§6.5) — a draft the user edits and sends.
    pub async fn suggest_reply(&self, context: &str) -> AppResult<String> {
        let system = "Ты — вежливый офисный ассистент. Напиши короткий деловой ответ клиенту \
                      на русском языке. Без markdown, без подписи, только текст ответа.";
        self.complete(system, context, 512).await
    }
}

/// Pull the first JSON object/array out of a model response.
pub fn extract_json(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();

    // Fast path: the whole answer is JSON.
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Some(v);
    }

    // Strip a ```json ... ``` fence.
    if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        if let Some(end) = after.find("```") {
            let inner = after[..end].trim();
            if let Ok(v) = serde_json::from_str::<Value>(inner) {
                return Some(v);
            }
        }
    }

    // Scan for the first balanced object.
    let bytes: Vec<char> = trimmed.chars().collect();
    let mut depth = 0usize;
    let mut start = None;
    let mut in_string = false;
    let mut escaped = false;
    for (i, ch) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if *ch == '\\' {
                escaped = true;
            } else if *ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let Some(s) = start {
                        let candidate: String = bytes[s..=i].iter().collect();
                        if let Ok(v) = serde_json::from_str::<Value>(&candidate) {
                            return Some(v);
                        }
                        start = None;
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Truncate by characters, not bytes, so we never split a UTF-8 sequence.
pub fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_json() {
        let v = extract_json(r#"{"is_request": true, "confidence": 0.9}"#).unwrap();
        assert_eq!(v["is_request"], true);
    }

    #[test]
    fn parses_fenced_json() {
        let raw = "Вот результат:\n```json\n{\"a\": 1}\n```\nГотово.";
        assert_eq!(extract_json(raw).unwrap()["a"], 1);
    }

    #[test]
    fn parses_json_embedded_in_prose() {
        let raw = "Конечно. {\"name\": \"Анна\", \"nested\": {\"x\": 2}} — как видите.";
        let v = extract_json(raw).unwrap();
        assert_eq!(v["name"], "Анна");
        assert_eq!(v["nested"]["x"], 2);
    }

    #[test]
    fn rejects_non_json() {
        assert!(extract_json("совсем не json").is_none());
    }

    #[test]
    fn settings_validation_enforces_threshold_order() {
        let mut s = AiSettings::default();
        assert!(s.validate().is_ok());
        s.soft_merge_threshold = 0.9;
        assert!(s.validate().is_err());
    }

    #[test]
    fn truncate_is_utf8_safe() {
        let s = "привет мир";
        assert_eq!(truncate(s, 6), "привет…");
        assert_eq!(truncate(s, 100), s);
    }
}
