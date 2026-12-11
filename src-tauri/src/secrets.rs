// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Secrets: the DeepSeek API key and channel credentials live in the Windows
//! Credential Manager via `keyring` (§10). `accounts/` only keeps metadata plus a
//! key reference, never a secret.

use crate::error::{AppError, AppResult};
use crate::integrations::AccountCredentials;

const SERVICE: &str = "OfficeMind";
const AI_KEY_ENTRY: &str = "deepseek-api-key";

fn entry(key_ref: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, key_ref)
        .map_err(|e| AppError::Secret(format!("Windows Credential Manager недоступен: {e}")))
}

/// Store a secret under `key_ref`. Empty values delete the entry.
pub fn store(key_ref: &str, value: &str) -> AppResult<()> {
    let entry = entry(key_ref)?;
    if value.is_empty() {
        return match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Secret(format!("не удалось удалить секрет: {e}"))),
        };
    }
    entry
        .set_password(value)
        .map_err(|e| AppError::Secret(format!("не удалось сохранить секрет: {e}")))
}

/// Read a secret, returning `None` when it was never stored.
pub fn load(key_ref: &str) -> AppResult<Option<String>> {
    let entry = entry(key_ref)?;
    match entry.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AppError::Secret(format!(
            "не удалось прочитать секрет: {e}"
        ))),
    }
}

pub fn delete(key_ref: &str) -> AppResult<()> {
    store(key_ref, "")
}

/// The DeepSeek API key entry name (§3).
pub fn ai_key_ref() -> &'static str {
    AI_KEY_ENTRY
}

pub fn load_ai_key() -> AppResult<Option<String>> {
    load(AI_KEY_ENTRY)
}

pub fn store_ai_key(key: &str) -> AppResult<()> {
    store(AI_KEY_ENTRY, key.trim())
}

/// Key reference for a channel account, e.g. `channel:<uuid>`.
pub fn channel_key_ref(channel_id: &str) -> String {
    format!("channel:{channel_id}")
}

/// Persist a channel's credentials as a JSON blob in the credential store.
pub fn store_channel_credentials(channel_id: &str, creds: &AccountCredentials) -> AppResult<()> {
    let blob = serde_json::json!({
        "login": creds.login,
        "password": creds.password,
        "token": creds.token,
        "api_id": creds.api_id,
        "api_hash": creds.api_hash,
        "phone": creds.phone,
        "session_password": creds.session_password,
        "extra": creds.extra,
    });
    store(&channel_key_ref(channel_id), &blob.to_string())
}

pub fn load_channel_credentials(channel_id: &str) -> AppResult<AccountCredentials> {
    let Some(raw) = load(&channel_key_ref(channel_id))? else {
        return Ok(AccountCredentials::default());
    };
    let v: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| AppError::Secret(format!("повреждённые данные доступа аккаунта: {e}")))?;
    let s = |k: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let mut extra = std::collections::BTreeMap::new();
    if let Some(obj) = v.get("extra").and_then(serde_json::Value::as_object) {
        for (k, val) in obj {
            if let Some(sv) = val.as_str() {
                extra.insert(k.clone(), sv.to_string());
            }
        }
    }
    Ok(AccountCredentials {
        login: s("login"),
        password: s("password"),
        token: s("token"),
        api_id: s("api_id"),
        api_hash: s("api_hash"),
        phone: s("phone"),
        session_password: s("session_password"),
        extra,
    })
}

/// Mask a secret for display: keep 4 leading and 4 trailing characters.
pub fn mask(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 10 {
        return "•".repeat(chars.len().max(4));
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}{}{tail}", "•".repeat(8))
}

/// Mask an e-mail for the CRM list (§11 "контакты маскируются").
pub fn mask_email(email: &str) -> String {
    match email.split_once('@') {
        Some((user, domain)) if !user.is_empty() => {
            let first: String = user.chars().take(1).collect();
            format!("{first}***@{domain}")
        }
        _ => email.to_string(),
    }
}

/// Mask a phone keeping the country code and the last two digits.
pub fn mask_phone(phone: &str) -> String {
    let digits: Vec<char> = phone.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 6 {
        return phone.to_string();
    }
    let head: String = digits[..1].iter().collect();
    let tail: String = digits[digits.len() - 2..].iter().collect();
    format!("+{head} *** ** {tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_hides_the_middle() {
        let m = mask("sk-1234567890abcdef");
        assert!(m.starts_with("sk-1"));
        assert!(m.ends_with("cdef"));
        assert!(!m.contains("67890"));
    }

    #[test]
    fn mask_of_short_secret_is_all_dots() {
        assert_eq!(mask("abc"), "••••");
    }

    #[test]
    fn email_masking_keeps_the_domain() {
        assert_eq!(mask_email("anna@example.com"), "a***@example.com");
        assert_eq!(mask_email("not-an-email"), "not-an-email");
    }

    #[test]
    fn phone_masking_keeps_the_tail() {
        let m = mask_phone("+79991234567");
        assert!(m.ends_with("67"));
        assert!(!m.contains("12345"));
    }

    #[test]
    fn channel_key_ref_is_prefixed() {
        assert_eq!(channel_key_ref("abc"), "channel:abc");
    }
}
