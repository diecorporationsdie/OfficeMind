// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Gmail.com and Mail.ru mail adapter (§10).
//!
//! Both providers are real, working implementations over plain IMAP/SMTP inside
//! implicit TLS:
//!
//! * IMAP — `imap.gmail.com:993` / `imap.mail.ru:993` for reading. The adapter
//!   speaks the tiny subset of the protocol it needs (`LOGIN`, `SELECT`,
//!   `UID SEARCH`, `UID FETCH`) and parses every message with
//!   [`mailparse`], so MIME/encodings/headers are handled by a real parser
//!   instead of hand-rolled string surgery.
//! * SMTP — `smtp.gmail.com:465` / `smtp.mail.ru:465` for sending, with
//!   `AUTH LOGIN` (falling back to `AUTH PLAIN`) and a base64 `text/plain`
//!   body.
//!
//! `stable_ids` is `true`: the RFC 5322 `Message-ID` is the provider-side id,
//! and the thread is the last id of `References`/`In-Reply-To`, which is exactly
//! what a mail client needs to keep a reply inside the original conversation.
//!
//! Everything here is I/O-fallible: no `unwrap`/`expect` on network or parsing
//! results, every failure becomes an [`AppError`] whose message is Russian and
//! prefixed with the channel label.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use mailparse::{MailHeaderMap as _, ParsedMail};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::TlsConnector;

use crate::error::{AppError, AppResult};
use crate::integrations::{
    AccountContext, Capabilities, ChannelAdapter, FetchBatch, ReplyContext, SendReceipt,
};
use crate::models::{ChannelType, RawMessage};

/// IMAP port (implicit TLS) for both providers.
const IMAP_PORT: u16 = 993;
/// SMTP port (implicit TLS / SMTPS) for both providers.
const SMTP_PORT: u16 = 465;
/// Upper bound for a single protocol line — a runaway server must not eat RAM.
const MAX_LINE: usize = 64 * 1024;
/// Connect/handshake timeout.
const IO_TIMEOUT: Duration = Duration::from_secs(30);

/// How many bytes of an individual message we are willing to download.
///
/// A single RFC822 message larger than this is skipped instead of being parsed:
/// the CRM only needs the text, and a 40 MB attachment is not worth the RAM.
const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;

/// Gmail.com / Mail.ru adapter — one stateless instance per mail channel.
#[derive(Debug, Clone)]
pub struct MailAdapter {
    channel: ChannelType,
}

impl MailAdapter {
    /// Build an adapter for `channel`.
    ///
    /// This never panics: the channel is stored as given and only the I/O
    /// methods validate that it really is a mail channel
    /// ([`ChannelType::is_mail`]). The registry in
    /// [`crate::integrations::adapter_for`] only constructs mail channels, so
    /// that check is a safety net for direct construction.
    pub fn new(channel: ChannelType) -> Self {
        Self { channel }
    }

    /// `(imap_host, smtp_host)` for this channel, or a `BadRequest` when the
    /// adapter was constructed for a non-mail channel.
    fn hosts(&self) -> AppResult<(&'static str, &'static str)> {
        match self.channel {
            ChannelType::Gmailcom => Ok(("imap.gmail.com", "smtp.gmail.com")),
            ChannelType::Mailru => Ok(("imap.mail.ru", "smtp.mail.ru")),
            other => Err(AppError::BadRequest(format!(
                "{}: почтовый адаптер не поддерживает этот канал",
                other.label()
            ))),
        }
    }

    /// Resolve `(login, password)` from the account credentials.
    fn credentials(&self, account: &AccountContext) -> AppResult<(String, String)> {
        let label = self.channel.label();
        let login = account
            .credentials
            .login
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AppError::BadRequest(format!("{label}: не задан логин почтового ящика"))
            })?;
        let password = account
            .credentials
            .password
            .as_deref()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                AppError::BadRequest(format!(
                    "{label}: не задан пароль приложения — создайте его в настройках почты"
                ))
            })?;
        Ok((login.to_string(), password.to_string()))
    }

    /// The address we must answer to, taken from the reply context.
    fn recipient_of(&self, ctx: &ReplyContext) -> AppResult<String> {
        let label = self.channel.label();
        let candidate = if ctx.recipient.trim().is_empty() {
            ctx.external_thread_id.trim()
        } else {
            ctx.recipient.trim()
        };
        if candidate.is_empty() || !candidate.contains('@') {
            return Err(AppError::BadRequest(format!(
                "{label}: в контексте ответа нет адреса получателя — отправка заблокирована"
            )));
        }
        Ok(candidate.to_string())
    }

    /// `check`: connect, `LOGIN`, `LOGOUT`.
    async fn check_impl(&self, account: &AccountContext) -> AppResult<()> {
        let label = self.channel.label();
        let (imap_host, _) = self.hosts()?;
        let (login, password) = self.credentials(account)?;

        let stream = connect_tls(imap_host, IMAP_PORT).await.map_err(|err| {
            AppError::ChannelUnavailable(format!(
                "{label}: IMAP недоступен ({imap_host}:{IMAP_PORT}) — {}",
                detail(&err)
            ))
        })?;
        let mut conn = ImapConn::new(stream);
        let greeting = conn.read_line().await.map_err(|err| {
            AppError::ChannelUnavailable(format!(
                "{label}: сервер IMAP не ответил — {}",
                detail(&err)
            ))
        })?;
        if !is_imap_ok(&greeting) {
            return Err(AppError::ChannelUnavailable(format!(
                "{label}: сервер IMAP ответил неожиданно: {greeting}"
            )));
        }
        imap_login(&mut conn, "A1", &login, &password)
            .await
            .map_err(|err| {
                AppError::ChannelUnavailable(format!(
                    "{label}: не удалось войти — проверьте пароль приложения ({})",
                    detail(&err)
                ))
            })?;
        // Best effort: we already know the credentials work.
        let _ = imap_command(&mut conn, "A2", "LOGOUT").await;
        Ok(())
    }

    /// `fetch`: newest `limit` messages of `INBOX` (optionally since a date).
    async fn fetch_impl(
        &self,
        account: &AccountContext,
        since: Option<&str>,
        limit: usize,
    ) -> AppResult<FetchBatch> {
        let label = self.channel.label();
        let (imap_host, _) = self.hosts()?;
        let (login, password) = self.credentials(account)?;

        let stream = connect_tls(imap_host, IMAP_PORT).await?;
        let mut conn = ImapConn::new(stream);
        let greeting = conn.read_line().await?;
        if !is_imap_ok(&greeting) {
            return Err(AppError::ChannelUnavailable(format!(
                "{label}: сервер IMAP ответил неожиданно: {greeting}"
            )));
        }
        imap_login(&mut conn, "A1", &login, &password).await?;
        imap_command(&mut conn, "A2", "SELECT \"INBOX\"").await?;

        let search = match since.and_then(imap_since_date) {
            Some(date) => format!("UID SEARCH SINCE {date}"),
            None => "UID SEARCH ALL".to_string(),
        };
        let lines = imap_command(&mut conn, "A3", &search).await?;
        let mut uids: Vec<u32> = Vec::new();
        for line in &lines {
            if let Some(rest) = line.strip_prefix("* SEARCH") {
                for token in rest.split_whitespace() {
                    if let Ok(uid) = token.parse::<u32>() {
                        uids.push(uid);
                    }
                }
            }
        }
        uids.sort_unstable();

        let take = limit.max(1);
        let start = uids.len().saturating_sub(take);
        let selected: Vec<u32> = uids[start..].to_vec();
        // "Fewer candidates than the window" means the mailbox has no more history.
        let exhausted = selected.len() < take;

        let mut messages = Vec::with_capacity(selected.len());
        let fetched = selected.len();
        for (index, uid) in selected.into_iter().enumerate() {
            let tag = format!("A{}", index + 4);
            match imap_fetch_rfc822(&mut conn, &tag, uid).await? {
                Some(raw) if raw.len() <= MAX_MESSAGE_BYTES => {
                    if let Some(message) = self.map_message(account, &login, uid, &raw) {
                        messages.push(message);
                    }
                }
                _ => continue,
            }
        }
        // The logout tag must not collide with any tag used above.
        let _ = imap_command(&mut conn, &format!("A{}", fetched + 4), "LOGOUT").await;
        Ok(FetchBatch {
            messages,
            exhausted,
        })
    }

    /// Turn one raw RFC822 message into a [`RawMessage`].
    fn map_message(
        &self,
        account: &AccountContext,
        login: &str,
        uid: u32,
        raw: &[u8],
    ) -> Option<RawMessage> {
        let mail = mailparse::parse_mail(raw).ok()?;
        let body = extract_body(&mail)?.trim().to_string();
        if body.is_empty() {
            return None;
        }

        let message_id = header_value(&mail, "Message-ID")
            .map(|value| normalize_msgid(&value))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| format!("uid:{uid}"));
        let references = header_value(&mail, "References");
        let in_reply_to = header_value(&mail, "In-Reply-To");
        let thread_id = thread_id_from(references.as_deref(), in_reply_to.as_deref())
            .unwrap_or_else(|| message_id.clone());

        let (sender_name, sender_handle) = sender_of(&mail);
        let subject = header_value(&mail, "Subject").unwrap_or_default();
        let timestamp = header_value(&mail, "Date").and_then(|value| parse_date_header(&value));
        let fingerprint = Some(crate::sync::novelty::fingerprint(
            &sender_handle,
            &subject,
            timestamp.as_deref(),
            &body,
        ));

        let mut reply_context = ReplyContext::new(
            self.channel,
            account.account_ref.clone(),
            thread_id.clone(),
            message_id.clone(),
        );
        reply_context.recipient = sender_handle.clone();
        reply_context.account_label = login.to_string();

        Some(RawMessage {
            external_message_id: message_id,
            external_thread_id: thread_id,
            sender_name,
            sender_handle,
            body,
            timestamp,
            reply_context,
            fingerprint,
        })
    }

    /// `send`: SMTP over implicit TLS on port 465.
    async fn send_impl(
        &self,
        account: &AccountContext,
        ctx: &ReplyContext,
        body: &str,
    ) -> AppResult<SendReceipt> {
        let label = self.channel.label();
        if body.trim().is_empty() {
            return Err(AppError::BadRequest(format!(
                "{label}: нельзя отправить пустое письмо"
            )));
        }
        let (_, smtp_host) = self.hosts()?;
        let (login, password) = self.credentials(account)?;
        let recipient = self.recipient_of(ctx)?;
        let in_reply_to = if ctx.reply_to_external_id.trim().is_empty() {
            None
        } else {
            Some(ctx.reply_to_external_id.trim())
        };

        let message_id = format!("{}@officemind.local", uuid::Uuid::new_v4());
        let message = build_rfc5322(
            &login,
            &recipient,
            "Re: OfficeMind",
            body,
            in_reply_to,
            &message_id,
        );

        let stream = connect_tls(smtp_host, SMTP_PORT).await.map_err(|err| {
            AppError::ChannelUnavailable(format!(
                "{label}: SMTP недоступен ({smtp_host}:{SMTP_PORT}) — {}",
                detail(&err)
            ))
        })?;
        let mut conn = ImapConn::new(stream);

        let greeting = read_smtp_reply(&mut conn).await?;
        expect_2xx(label, "приветствие", &greeting)?;

        conn.write_line("EHLO officemind").await?;
        let ehlo = read_smtp_reply(&mut conn).await?;
        expect_2xx(label, "EHLO", &ehlo)?;

        smtp_auth(&mut conn, label, &login, &password).await?;

        conn.write_line(&format!("MAIL FROM:<{login}>")).await?;
        expect_2xx(label, "MAIL FROM", &read_smtp_reply(&mut conn).await?)?;

        conn.write_line(&format!("RCPT TO:<{recipient}>")).await?;
        expect_2xx(label, "RCPT TO", &read_smtp_reply(&mut conn).await?)?;

        conn.write_line("DATA").await?;
        let data = read_smtp_reply(&mut conn).await?;
        if data.0 != 354 {
            return Err(AppError::Integration(format!(
                "{label}: сервер SMTP отказался принимать письмо — {}",
                data.1
            )));
        }

        // RFC 5321 §4.5.2: dot-stuff the payload and terminate with CRLF "." CRLF.
        let payload = format!("{}\r\n.\r\n", dot_stuff(&message));
        conn.write_raw(payload.as_bytes()).await?;
        expect_2xx(label, "передача письма", &read_smtp_reply(&mut conn).await?)?;

        let _ = conn.write_line("QUIT").await;
        let _ = read_smtp_reply(&mut conn).await;

        Ok(SendReceipt {
            external_id: message_id,
            thread_id: ctx.external_thread_id.clone(),
        })
    }
}

#[async_trait::async_trait]
impl ChannelAdapter for MailAdapter {
    fn channel_type(&self) -> ChannelType {
        self.channel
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

// ---------------------------------------------------------------------------
// TLS
// ---------------------------------------------------------------------------

/// Open a TLS connection to `host:port` using the Mozilla root store.
///
/// `tokio-rustls` 0.26 wraps rustls 0.23, so the rustls types are taken from the
/// `tokio_rustls::rustls` re-export — that keeps a single rustls version in the
/// build even when `reqwest` pulls rustls in as well.
async fn connect_tls(host: &str, port: u16) -> AppResult<TlsStream<TcpStream>> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(config));
    let server_name = ServerName::try_from(host.to_string())
        .map_err(|_| AppError::Integration(format!("некорректное имя сервера '{host}'")))?;

    let tcp = tokio::time::timeout(IO_TIMEOUT, TcpStream::connect((host, port)))
        .await
        .map_err(|_| AppError::Integration(format!("таймаут подключения к {host}:{port}")))?
        .map_err(|err| {
            AppError::Integration(format!("не удалось подключиться к {host}:{port} — {err}"))
        })?;

    connector.connect(server_name, tcp).await.map_err(|err| {
        AppError::Integration(format!("TLS-рукопожатие с {host} не удалось — {err}"))
    })
}

// ---------------------------------------------------------------------------
// Minimal line-oriented IMAP/SMTP connection
// ---------------------------------------------------------------------------

/// A TLS stream that reads and writes whole CRLF-terminated protocol lines.
///
/// IMAP and SMTP are both line protocols, so one helper serves both. The only
/// difference — IMAP literals (`{123}` followed by that many raw bytes) — is
/// handled by [`ImapConn::read_bytes`].
struct ImapConn {
    stream: TlsStream<TcpStream>,
    buf: Vec<u8>,
}

impl ImapConn {
    /// Wrap an established TLS stream.
    fn new(stream: TlsStream<TcpStream>) -> Self {
        Self {
            stream,
            buf: Vec::with_capacity(256),
        }
    }

    /// Read one line, without its trailing CRLF.
    async fn read_line(&mut self) -> AppResult<String> {
        self.buf.clear();
        loop {
            let mut byte = [0u8; 1];
            let read = self.stream.read(&mut byte).await.map_err(|err| {
                AppError::Integration(format!("ошибка чтения от сервера — {err}"))
            })?;
            if read == 0 {
                return Err(AppError::Integration(
                    "сервер закрыл соединение до конца ответа".into(),
                ));
            }
            match byte[0] {
                b'\n' => break,
                b'\r' => {}
                other => self.buf.push(other),
            }
            if self.buf.len() > MAX_LINE {
                return Err(AppError::Integration(
                    "сервер прислал слишком длинную строку".into(),
                ));
            }
        }
        Ok(String::from_utf8_lossy(&self.buf).into_owned())
    }

    /// Read exactly `len` raw bytes (an IMAP literal).
    async fn read_bytes(&mut self, len: usize) -> AppResult<Vec<u8>> {
        let mut data = vec![0u8; len];
        self.stream.read_exact(&mut data).await.map_err(|err| {
            AppError::Integration(format!("ошибка чтения тела письма от сервера — {err}"))
        })?;
        Ok(data)
    }

    /// Write one line, appending CRLF.
    async fn write_line(&mut self, line: &str) -> AppResult<()> {
        let mut out = String::with_capacity(line.len() + 2);
        out.push_str(line);
        out.push_str("\r\n");
        self.write_raw(out.as_bytes()).await
    }

    /// Write raw bytes and flush.
    async fn write_raw(&mut self, bytes: &[u8]) -> AppResult<()> {
        self.stream
            .write_all(bytes)
            .await
            .map_err(|err| AppError::Integration(format!("ошибка записи на сервер — {err}")))?;
        self.stream
            .flush()
            .await
            .map_err(|err| AppError::Integration(format!("ошибка записи на сервер — {err}")))
    }
}

// ---------------------------------------------------------------------------
// IMAP dialogue
// ---------------------------------------------------------------------------

/// Is this a positive IMAP greeting (`* OK` / `* PREAUTH`)?
fn is_imap_ok(line: &str) -> bool {
    let upper = line.trim_start().to_ascii_uppercase();
    upper.starts_with("* OK") || upper.starts_with("* PREAUTH")
}

/// Split `"<tag> STATUS ..."` into the status word, if the line is tagged `tag`.
fn tagged_status<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(tag)?.strip_prefix(' ')?;
    rest.split_whitespace().next()
}

/// Quote a string for IMAP (`\` and `"` escaped).
fn imap_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// `LOGIN` with quoted arguments, tolerating a `+` continuation prompt.
async fn imap_login(conn: &mut ImapConn, tag: &str, login: &str, password: &str) -> AppResult<()> {
    conn.write_line(&format!(
        "{tag} LOGIN {} {}",
        imap_quote(login),
        imap_quote(password)
    ))
    .await?;
    let mut continuations = 0u8;
    loop {
        let line = conn.read_line().await?;
        if line.starts_with('+') {
            // The server asked for the credential separately: send the password,
            // and an empty string if it keeps asking (never loop forever).
            continuations = continuations.saturating_add(1);
            let payload = if continuations == 1 { password } else { "" };
            conn.write_line(&imap_quote(payload)).await?;
            continue;
        }
        if let Some(status) = tagged_status(&line, tag) {
            if status.eq_ignore_ascii_case("OK") {
                return Ok(());
            }
            return Err(AppError::Integration(format!(
                "сервер IMAP отклонил вход: {line}"
            )));
        }
    }
}

/// Run a command and return its untagged response lines.
async fn imap_command(conn: &mut ImapConn, tag: &str, command: &str) -> AppResult<Vec<String>> {
    conn.write_line(&format!("{tag} {command}")).await?;
    let mut untagged = Vec::new();
    loop {
        let line = conn.read_line().await?;
        if let Some(status) = tagged_status(&line, tag) {
            if status.eq_ignore_ascii_case("OK") {
                return Ok(untagged);
            }
            return Err(AppError::Integration(format!(
                "IMAP-команда '{command}' не выполнена: {line}"
            )));
        }
        untagged.push(line);
    }
}

/// `UID FETCH <uid> (UID RFC822)` and return the raw message, if the server sent one.
async fn imap_fetch_rfc822(conn: &mut ImapConn, tag: &str, uid: u32) -> AppResult<Option<Vec<u8>>> {
    conn.write_line(&format!("{tag} UID FETCH {uid} (UID RFC822)"))
        .await?;
    let mut raw: Option<Vec<u8>> = None;
    loop {
        let line = conn.read_line().await?;
        if let Some(size) = literal_size(&line) {
            let data = conn.read_bytes(size).await?;
            if raw.is_none() {
                raw = Some(data);
            }
            continue;
        }
        if let Some(status) = tagged_status(&line, tag) {
            if status.eq_ignore_ascii_case("OK") {
                return Ok(raw);
            }
            return Err(AppError::Integration(format!(
                "IMAP-команда FETCH не выполнена: {line}"
            )));
        }
    }
}

/// Size of a trailing IMAP literal marker (`... {123}`), if present.
fn literal_size(line: &str) -> Option<usize> {
    let open = line.rfind('{')?;
    let close = line.rfind('}')?;
    if close < open {
        return None;
    }
    line.get(open + 1..close)?.trim().parse::<usize>().ok()
}

/// Format `since` as an IMAP `12-May-2025` date.
fn imap_since_date(since: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let value = since.trim();
    if value.is_empty() {
        return None;
    }
    let parsed = DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&Utc))
        .ok()?;
    let month = MONTHS.get(parsed.month0() as usize)?;
    Some(format!("{}-{}-{}", parsed.day(), month, parsed.year()))
}

// ---------------------------------------------------------------------------
// SMTP dialogue
// ---------------------------------------------------------------------------

/// Read one (possibly multi-line) SMTP reply: `(code, joined lines)`.
async fn read_smtp_reply(conn: &mut ImapConn) -> AppResult<(u16, String)> {
    let mut lines: Vec<String> = Vec::new();
    loop {
        let line = conn.read_line().await?;
        let bytes = line.as_bytes();
        if bytes.len() < 3 {
            return Err(AppError::Integration(format!(
                "сервер SMTP ответил неожиданной строкой: {line}"
            )));
        }
        let code = std::str::from_utf8(&bytes[..3])
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .ok_or_else(|| {
                AppError::Integration(format!("сервер SMTP ответил неожиданной строкой: {line}"))
            })?;
        // "250-text" means the reply continues on the next line.
        let more = bytes.get(3) == Some(&b'-');
        lines.push(line);
        if !more {
            return Ok((code, lines.join(" | ")));
        }
    }
}

/// Fail unless the reply code is 2xx.
fn expect_2xx(label: &str, step: &str, reply: &(u16, String)) -> AppResult<()> {
    if (200..300).contains(&reply.0) {
        Ok(())
    } else {
        Err(AppError::Integration(format!(
            "{label}: SMTP отклонил шаг '{step}' — {}",
            reply.1
        )))
    }
}

/// `AUTH LOGIN`, falling back to `AUTH PLAIN` when the server refuses it.
async fn smtp_auth(conn: &mut ImapConn, label: &str, login: &str, password: &str) -> AppResult<()> {
    conn.write_line("AUTH LOGIN").await?;
    let reply = read_smtp_reply(conn).await?;
    match reply.0 {
        334 => {
            conn.write_line(&base64_encode(login.as_bytes())).await?;
            let user = read_smtp_reply(conn).await?;
            if user.0 != 334 {
                return Err(AppError::Integration(format!(
                    "{label}: SMTP не принял логин — {}",
                    user.1
                )));
            }
            conn.write_line(&base64_encode(password.as_bytes())).await?;
            let pass = read_smtp_reply(conn).await?;
            if pass.0 != 235 {
                return Err(AppError::Integration(format!(
                    "{label}: не удалось войти — проверьте пароль приложения ({})",
                    pass.1
                )));
            }
            Ok(())
        }
        500..=599 => {
            let mut plain = Vec::with_capacity(login.len() + password.len() + 2);
            plain.push(0u8);
            plain.extend_from_slice(login.as_bytes());
            plain.push(0u8);
            plain.extend_from_slice(password.as_bytes());
            conn.write_line(&format!("AUTH PLAIN {}", base64_encode(&plain)))
                .await?;
            let plain_reply = read_smtp_reply(conn).await?;
            if plain_reply.0 != 235 {
                return Err(AppError::Integration(format!(
                    "{label}: не удалось войти — проверьте пароль приложения ({})",
                    plain_reply.1
                )));
            }
            Ok(())
        }
        code => Err(AppError::Integration(format!(
            "{label}: SMTP ответил {code} на AUTH LOGIN — {}",
            reply.1
        ))),
    }
}

// ---------------------------------------------------------------------------
// Message construction
// ---------------------------------------------------------------------------

/// Build an RFC 5322 message with a base64 `text/plain` body.
fn build_rfc5322(
    from: &str,
    to: &str,
    subject: &str,
    body: &str,
    in_reply_to: Option<&str>,
    message_id: &str,
) -> String {
    let mut out = String::with_capacity(body.len() + 512);
    out.push_str(&format!("From: <{from}>\r\n"));
    out.push_str(&format!("To: <{to}>\r\n"));
    out.push_str(&format!("Subject: {subject}\r\n"));
    out.push_str(&format!("Date: {}\r\n", Utc::now().to_rfc2822()));
    out.push_str(&format!("Message-ID: <{message_id}>\r\n"));
    if let Some(original) = in_reply_to {
        let original = normalize_msgid(original);
        if !original.is_empty() {
            out.push_str(&format!("In-Reply-To: <{original}>\r\n"));
            out.push_str(&format!("References: <{original}>\r\n"));
        }
    }
    out.push_str("MIME-Version: 1.0\r\n");
    out.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    out.push_str("Content-Transfer-Encoding: base64\r\n");
    out.push_str("\r\n");
    out.push_str(&wrap_base64(body.as_bytes()));
    out
}

/// Base64-encode with the standard alphabet and no line breaks.
fn base64_encode(data: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(data)
}

/// Base64-encode and wrap at 76 columns with CRLF, as MIME requires.
fn wrap_base64(data: &[u8]) -> String {
    const WIDTH: usize = 76;
    let encoded = base64_encode(data);
    let mut out = String::with_capacity(encoded.len() + encoded.len() / WIDTH * 2 + 2);
    let mut index = 0;
    while index < encoded.len() {
        let end = (index + WIDTH).min(encoded.len());
        if let Some(chunk) = encoded.get(index..end) {
            out.push_str(chunk);
        }
        if end < encoded.len() {
            out.push_str("\r\n");
        }
        index = end;
    }
    out
}

/// Prefix every line that starts with `.` with one more dot (RFC 5321 §4.5.2).
fn dot_stuff(message: &str) -> String {
    let mut out = String::with_capacity(message.len() + 8);
    for (index, line) in message.split("\r\n").enumerate() {
        if index > 0 {
            out.push_str("\r\n");
        }
        if line.starts_with('.') {
            out.push('.');
        }
        out.push_str(line);
    }
    out
}

// ---------------------------------------------------------------------------
// MIME helpers
// ---------------------------------------------------------------------------

/// First non-empty `text/plain` body, falling back to tag-stripped HTML.
fn extract_body(mail: &ParsedMail<'_>) -> Option<String> {
    let mut plain: Option<String> = None;
    let mut html: Option<String> = None;
    collect_bodies(mail, &mut plain, &mut html);
    if let Some(text) = plain {
        if !text.trim().is_empty() {
            return Some(text);
        }
    }
    if let Some(text) = html {
        let stripped = strip_tags(&text);
        if !stripped.trim().is_empty() {
            return Some(stripped);
        }
    }
    None
}

/// Walk the MIME tree collecting the first plain and the first HTML body.
fn collect_bodies(part: &ParsedMail<'_>, plain: &mut Option<String>, html: &mut Option<String>) {
    if part.subparts.is_empty() {
        let mime = part.ctype.mimetype.to_ascii_lowercase();
        if mime == "text/plain" {
            if plain.is_none() {
                if let Ok(body) = part.get_body() {
                    *plain = Some(body);
                }
            }
        } else if mime == "text/html" && html.is_none() {
            if let Ok(body) = part.get_body() {
                *html = Some(body);
            }
        }
        return;
    }
    for subpart in &part.subparts {
        collect_bodies(subpart, plain, html);
    }
}

/// Tiny regex-free HTML tag stripper for the HTML-only fallback.
///
/// Every tag becomes a space (so `<p>a</p><p>b</p>` cannot glue words together)
/// and the result is collapsed back to a single line of normalised whitespace —
/// the CRM stores plain text, not markup.
fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
                out.push(' ');
            }
        } else if ch == '<' {
            in_tag = true;
        } else {
            out.push(ch);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// First value of a header, trimmed and empty-filtered.
fn header_value(mail: &ParsedMail<'_>, name: &str) -> Option<String> {
    mail.headers
        .get_first_value(name)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// `(display name, address)` of the `From` header.
fn sender_of(mail: &ParsedMail<'_>) -> (String, String) {
    use mailparse::{addrparse_header, MailAddr};
    if let Some(header) = mail.headers.get_first_header("From") {
        if let Ok(list) = addrparse_header(header) {
            if let Some(MailAddr::Single(info)) = list.into_inner().into_iter().next() {
                return (info.display_name.unwrap_or_default(), info.addr);
            }
        }
    }
    (
        String::new(),
        header_value(mail, "From").unwrap_or_default(),
    )
}

/// Strip the surrounding angle brackets from a Message-ID.
fn normalize_msgid(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim()
        .to_string()
}

/// Last id of `References`, else last id of `In-Reply-To`.
fn thread_id_from(references: Option<&str>, in_reply_to: Option<&str>) -> Option<String> {
    let last_id = |value: &str| -> Option<String> {
        value
            .split_whitespace()
            .rev()
            .map(normalize_msgid)
            .find(|id| !id.is_empty())
    };
    references
        .and_then(last_id)
        .or_else(|| in_reply_to.and_then(last_id))
}

/// Parse a `Date` header into an RFC3339 UTC string.
fn parse_date_header(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    // Some providers append a timezone comment: "Mon, 12 May 2025 14:03:05 +0300 (MSK)".
    let without_comment = value.split('(').next().unwrap_or(value).trim();
    if let Ok(parsed) = DateTime::parse_from_rfc2822(without_comment) {
        return Some(parsed.with_timezone(&Utc).to_rfc3339());
    }
    for format in ["%a, %d %b %Y %H:%M:%S %z", "%d %b %Y %H:%M:%S %z"] {
        if let Ok(parsed) = DateTime::parse_from_str(without_comment, format) {
            return Some(parsed.with_timezone(&Utc).to_rfc3339());
        }
    }
    if let Ok(date) = NaiveDate::parse_from_str(without_comment, "%Y-%m-%d") {
        if let Some(naive) = date.and_hms_opt(0, 0, 0) {
            return Some(naive.and_utc().to_rfc3339());
        }
    }
    None
}

/// Extract the human-readable part of an [`AppError`] so composed messages stay readable.
fn detail(err: &AppError) -> String {
    match err {
        AppError::Integration(message)
        | AppError::ChannelUnavailable(message)
        | AppError::BadRequest(message)
        | AppError::NotFound(message)
        | AppError::Ai(message)
        | AppError::Secret(message)
        | AppError::Internal(message) => message.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_wrapping_uses_76_columns() {
        let data = vec![b'x'; 200];
        let wrapped = wrap_base64(&data);
        let lines: Vec<&str> = wrapped.split("\r\n").collect();
        assert!(lines.len() > 1, "200 bytes must wrap into several lines");
        for line in &lines {
            assert!(line.len() <= 76, "line longer than 76 columns: {line}");
        }
        assert!(lines[..lines.len() - 1].iter().all(|line| line.len() == 76));
        assert_eq!(lines.concat(), base64_encode(&data));
    }

    #[test]
    fn base64_wrapping_keeps_short_payload_on_one_line() {
        let wrapped = wrap_base64(b"hello");
        assert!(!wrapped.contains("\r\n"));
        assert_eq!(wrapped, "aGVsbG8=");
    }

    #[test]
    fn dot_stuffing_prefixes_leading_dots_only() {
        let message = ".hidden\r\n..double\r\nplain\r\n";
        assert_eq!(dot_stuff(message), "..hidden\r\n...double\r\nplain\r\n");
    }

    #[test]
    fn dot_stuffing_leaves_clean_message_untouched() {
        let message = "Subject: hi\r\n\r\nbody line";
        assert_eq!(dot_stuff(message), message);
    }

    #[test]
    fn date_header_parses_rfc2822() {
        let parsed = parse_date_header("Mon, 12 May 2025 14:03:05 +0300");
        assert_eq!(parsed.as_deref(), Some("2025-05-12T11:03:05+00:00"));
    }

    #[test]
    fn date_header_tolerates_timezone_comment() {
        let parsed = parse_date_header("Mon, 12 May 2025 14:03:05 +0300 (MSK)");
        assert_eq!(parsed.as_deref(), Some("2025-05-12T11:03:05+00:00"));
    }

    #[test]
    fn date_header_rejects_garbage() {
        assert_eq!(parse_date_header("not a date"), None);
        assert_eq!(parse_date_header("   "), None);
    }

    #[test]
    fn imap_quote_escapes_backslash_and_quote() {
        assert_eq!(imap_quote("pa\\ss\"word"), "\"pa\\\\ss\\\"word\"");
    }

    #[test]
    fn since_date_uses_english_month_names() {
        assert_eq!(
            imap_since_date("2025-05-12T14:00:00+03:00").as_deref(),
            Some("12-May-2025")
        );
        assert_eq!(imap_since_date("garbage"), None);
    }

    #[test]
    fn message_id_keeps_last_reference() {
        let references = Some("<a@x> <b@y> <c@z>");
        assert_eq!(thread_id_from(references, None).as_deref(), Some("c@z"));
        assert_eq!(
            thread_id_from(None, Some("<root@x>")).as_deref(),
            Some("root@x")
        );
        assert_eq!(thread_id_from(None, None), None);
    }

    #[test]
    fn html_fallback_strips_tags_and_collapses_whitespace() {
        let stripped = strip_tags("<p>Привет</p><p>мир</p>");
        assert_eq!(stripped, "Привет мир");
        assert_eq!(strip_tags("a<br/>b"), "a b");
        assert_eq!(strip_tags("  <div> </div>  "), "");
    }
}
