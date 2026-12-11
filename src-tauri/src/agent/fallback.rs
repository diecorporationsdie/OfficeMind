// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Manual mode: classification and extraction without DeepSeek (§7.2).
//!
//! Deliberately conservative — the goal is to surface likely requests and to pull
//! out hard contact keys, never to pretend it understood semantics.

use std::sync::LazyLock;

use regex::Regex;

use crate::models::{Classification, Extraction, HardKeys};

fn phone_re() -> Regex {
    // E.164-ish plus the usual Russian formats, tolerating spaces/dashes/parens.
    Regex::new(r"(?:\+?\d[\d\s\-\(\)]{8,20}\d)").expect("phone regex")
}

fn email_re() -> Regex {
    Regex::new(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}").expect("email regex")
}

fn username_re() -> Regex {
    Regex::new(r"(?m)(?:^|\s)@([A-Za-z][A-Za-z0-9_]{4,31})\b").expect("username regex")
}

fn url_re() -> Regex {
    Regex::new(r"https?://\S+").expect("url regex")
}

static PHONE: LazyLock<Regex> = LazyLock::new(phone_re);
static EMAIL: LazyLock<Regex> = LazyLock::new(email_re);
static USERNAME: LazyLock<Regex> = LazyLock::new(username_re);
static URL: LazyLock<Regex> = LazyLock::new(url_re);

/// Words that reliably signal a request in Russian/English business mail.
const REQUEST_MARKERS: &[&str] = &[
    "нужн",
    "нужен",
    "нужна",
    "нужно",
    "требует",
    "требуется",
    "заказ",
    "заказать",
    "купить",
    "сколько стоит",
    "стоимость",
    "цена",
    "прайс",
    "сроки",
    "срок",
    "консультац",
    "помогите",
    "подскажите",
    "интересует",
    "хочу",
    "можно ли",
    "предложение",
    "коммерческ",
    "смет",
    "бюджет",
    "проект",
    "разработ",
    "сделать",
    "починить",
    "ремонт",
    "доставк",
    "счет",
    "счёт",
    "договор",
    "встреч",
    "need",
    "want",
    "quote",
    "price",
    "order",
    "help",
    "request",
    "budget",
    "deadline",
];

/// Words that mark bulk/system/ad traffic.
const NOISE_MARKERS: &[&str] = &[
    "рассылк",
    "unsubscribe",
    "отписат",
    "акция",
    "скидк",
    "промокод",
    "спам",
    "вебинар",
    "подписк",
    "новост",
    "дайджест",
    "не отвечайте",
    "no-reply",
    "noreply",
    "автоматическ",
    "робот",
    "уведомлен",
    "код подтвержден",
];

const SYSTEM_MARKERS: &[&str] = &[
    "ваш заказ",
    "статус заказа",
    "доставлен",
    "платеж",
    "платёж",
    "списан",
    "зачислен",
    "баланс",
    "квитанц",
    "чек №",
    "подтверждение регистрац",
    "сброс пароля",
    "код входа",
    "two-factor",
    "verification code",
];

/// Words that signal an explicit deadline or urgency.
const URGENCY_MARKERS: &[&str] = &[
    "срочно",
    "asap",
    "сегодня",
    "до завтра",
    "дедлайн",
    "горит",
    "немедленно",
    "как можно скорее",
    "urgent",
    "deadline",
    "today",
];

/// Classify without AI: keyword scoring, transparent and deterministic.
pub fn heuristic_classify(body: &str, sender_handle: &str) -> Classification {
    let text = body.to_lowercase();
    let handle = sender_handle.to_lowercase();

    let noise_score = NOISE_MARKERS.iter().filter(|m| text.contains(**m)).count();
    let system_score = SYSTEM_MARKERS.iter().filter(|m| text.contains(**m)).count();
    let request_score = REQUEST_MARKERS
        .iter()
        .filter(|m| text.contains(**m))
        .count();
    let urgency_score = URGENCY_MARKERS
        .iter()
        .filter(|m| text.contains(**m))
        .count();

    // A no-reply sender is system traffic almost by definition.
    let system_sender = handle.contains("noreply")
        || handle.contains("no-reply")
        || handle.contains("donotreply")
        || handle.contains("mailer-daemon");

    let has_contact = PHONE.is_match(body) || EMAIL.is_match(body) || USERNAME.is_match(body);
    let is_question = text.contains('?') || text.contains("？");

    if system_score > 0 || system_sender {
        return Classification {
            is_request: false,
            confidence: 0.72,
            category: "system".into(),
            urgency: "low".into(),
        };
    }
    if noise_score >= 2 && request_score == 0 {
        return Classification {
            is_request: false,
            confidence: 0.65,
            category: "ad".into(),
            urgency: "low".into(),
        };
    }
    // A deadline word is itself a strong "someone wants something" signal.
    if request_score >= 2
        || (request_score >= 1 && (has_contact || is_question || urgency_score > 0))
        || (request_score == 0 && urgency_score >= 2)
    {
        return Classification {
            is_request: true,
            confidence: 0.6,
            category: "request".into(),
            urgency: if urgency_score > 0 { "high" } else { "normal" }.into(),
        };
    }
    if request_score == 0 && has_contact && is_question {
        // A bare "who is this?" with contacts is still worth a human look.
        return Classification {
            is_request: false,
            confidence: 0.4,
            category: "noise".into(),
            urgency: "normal".into(),
        };
    }

    Classification {
        is_request: false,
        confidence: 0.35,
        category: "noise".into(),
        urgency: "normal".into(),
    }
}

/// Extract only what regexes can honestly give us (§7.2).
pub fn heuristic_extract(body: &str, sender_name: &str, sender_handle: &str) -> Extraction {
    let phone = PHONE
        .find(body)
        .map(|m| m.as_str().trim().to_string())
        .and_then(|raw| normalize_phone(&raw));

    let email = EMAIL.find(body).map(|m| m.as_str().to_lowercase());

    let username = USERNAME
        .captures(body)
        .and_then(|c| c.get(1).map(|m| format!("@{}", m.as_str())));

    let summary = build_summary(body);

    Extraction {
        name: if sender_name.trim().is_empty() {
            username.clone().or_else(|| {
                let h = sender_handle.trim();
                (!h.is_empty()).then(|| h.to_string())
            })
        } else {
            Some(sender_name.trim().to_string())
        },
        phone,
        email,
        company: None,
        city: None,
        request_summary: summary,
        request_details: Some(first_sentences(body, 2)),
        budget: None,
        deadline: None,
    }
}

/// Pull the hard keys that stage-A dedupe relies on (§7.3).
pub fn hard_keys(
    body: &str,
    sender_name: &str,
    sender_handle: &str,
    channel: crate::models::ChannelType,
) -> HardKeys {
    let phone = PHONE
        .find(body)
        .map(|m| m.as_str().trim().to_string())
        .and_then(|raw| normalize_phone(&raw));
    let email = EMAIL.find(body).map(|m| m.as_str().to_lowercase());
    let username = USERNAME
        .captures(body)
        .and_then(|c| c.get(1).map(|m| m.as_str().to_lowercase()));

    let handle = sender_handle.trim().to_lowercase();
    let handle_is_email = EMAIL.is_match(&handle);
    let handle_is_phone =
        handle.starts_with('+') || handle.chars().filter(char::is_ascii_digit).count() >= 10;
    let handle_is_username = handle.starts_with('@');

    let mut keys = HardKeys {
        phone: phone.clone(),
        email: email.clone(),
        username: username.clone(),
        tg_id: None,
        wa_id: None,
        max_id: None,
    };

    if handle_is_email && keys.email.is_none() {
        keys.email = Some(handle.clone());
    }
    if handle_is_phone && keys.phone.is_none() {
        keys.phone = normalize_phone(&handle);
    }
    if handle_is_username && keys.username.is_none() {
        keys.username = Some(handle.trim_start_matches('@').to_lowercase());
    }

    // Channel-specific ids double as hard keys.
    if handle.chars().all(|c| c.is_ascii_digit()) && !handle.is_empty() {
        match channel {
            crate::models::ChannelType::Telegram => keys.tg_id = Some(handle.clone()),
            crate::models::ChannelType::Whatsapp => keys.wa_id = Some(handle.clone()),
            crate::models::ChannelType::Max => keys.max_id = Some(handle.clone()),
            _ => {}
        }
    }

    let _ = sender_name;
    keys
}

/// Normalise a phone number to a comparable form (digits with a leading +).
pub fn normalize_phone(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 10 || digits.len() > 15 {
        return None;
    }
    // 8XXXXXXXXXX (Russian domestic) → +7XXXXXXXXXX
    if digits.len() == 11 && digits.starts_with('8') {
        return Some(format!("+7{}", &digits[1..]));
    }
    if raw.trim_start().starts_with('+') {
        return Some(format!("+{digits}"));
    }
    if digits.len() == 11 && digits.starts_with('7') {
        return Some(format!("+{digits}"));
    }
    Some(format!("+{digits}"))
}

fn build_summary(body: &str) -> Option<String> {
    let cleaned = URL.replace_all(body, " ").to_string();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        return None;
    }
    let max = 120;
    if cleaned.chars().count() <= max {
        Some(cleaned)
    } else {
        let head: String = cleaned.chars().take(max).collect();
        Some(format!("{}…", head.trim_end()))
    }
}

fn first_sentences(body: &str, n: usize) -> String {
    let mut out = String::new();
    let mut count = 0;
    for ch in body.chars() {
        out.push(ch);
        if matches!(ch, '.' | '!' | '?' | '\n') {
            count += 1;
            if count >= n {
                break;
            }
        }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        body.chars().take(280).collect()
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ChannelType;

    #[test]
    fn detects_a_real_request() {
        let c = heuristic_classify(
            "Здравствуйте! Нужен сайт под ключ, сколько стоит и какие сроки?",
            "@anna",
        );
        assert!(c.is_request);
        assert_eq!(c.category, "request");
    }

    #[test]
    fn detects_newsletter_as_ad() {
        let c = heuristic_classify(
            "Скидки! Промокод внутри. Рассылка: отписаться можно внизу письма.",
            "news@shop.ru",
        );
        assert!(!c.is_request);
        assert_eq!(c.category, "ad");
    }

    #[test]
    fn detects_system_mail() {
        let c = heuristic_classify(
            "Ваш заказ доставлен. Статус заказа: 12345",
            "noreply@shop.ru",
        );
        assert_eq!(c.category, "system");
        assert!(!c.is_request);
    }

    #[test]
    fn urgency_is_high_for_explicit_deadline() {
        let c = heuristic_classify("Срочно нужен сайт, дедлайн до завтра!", "@x");
        assert_eq!(c.urgency, "high");
    }

    #[test]
    fn extracts_contacts() {
        let e = heuristic_extract(
            "Пишите на anna@example.com или +7 999 123-45-67, я @anna_k",
            "Анна К.",
            "@anna_k",
        );
        assert_eq!(e.email.as_deref(), Some("anna@example.com"));
        assert_eq!(e.phone.as_deref(), Some("+79991234567"));
        assert_eq!(e.name.as_deref(), Some("Анна К."));
    }

    #[test]
    fn normalizes_russian_domestic_phone() {
        assert_eq!(
            normalize_phone("8 (999) 123-45-67").as_deref(),
            Some("+79991234567")
        );
        assert_eq!(
            normalize_phone("+7 999 123 45 67").as_deref(),
            Some("+79991234567")
        );
        assert_eq!(normalize_phone("123"), None);
    }

    #[test]
    fn hard_keys_use_the_sender_handle() {
        let k = hard_keys(
            "текст без контактов",
            "Анна",
            "anna@example.com",
            ChannelType::Gmailcom,
        );
        assert_eq!(k.email.as_deref(), Some("anna@example.com"));
    }

    #[test]
    fn hard_keys_capture_telegram_id() {
        let k = hard_keys("привет", "Анна", "123456789", ChannelType::Telegram);
        assert_eq!(k.tg_id.as_deref(), Some("123456789"));
    }

    #[test]
    fn summary_is_bounded() {
        let long = "слово ".repeat(100);
        let s = heuristic_extract(&long, "A", "@a").request_summary.unwrap();
        assert!(s.chars().count() <= 121);
    }
}
