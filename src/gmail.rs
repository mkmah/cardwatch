//! Gmail, read-only: OAuth (loopback + PKCE), message search, PDF attachments, payment receipts,
//! and the body text of transaction alerts.
//!
//! The OAuth client and refresh token live only in the Keychain. Tokens never reach logs or errors.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Local, NaiveDate};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ureq::Agent;

use crate::http::{self, query};
use crate::keychain;
use crate::model::{Bank, paise};
use crate::store::PaymentEvent;

pub const STATEMENT_QUERY: &str = r#"has:attachment filename:pdf subject:"credit card statement""#;
pub const ICICI_PAYMENT_QUERY: &str = r#"subject:"Payment received on your ICICI Bank Credit Card""#;
pub const CRED_PAYMENT_QUERY: &str = r#"from:protect@cred.club subject:"credit card bill payment was successful""#;
pub const ALERT_QUERY: &str = r#"(from:alerts@hdfcbank.bank.in OR from:alerts@hdfcbank.net OR from:alerts@axis.bank.in OR from:alerts@axisbank.com OR from:credit_cards@icici.bank.in OR from:credit_cards@icicibank.com) (subject:"payment was made using your Credit Card" OR subject:"UPI txn" OR subject:"spent on credit card" OR subject:"Transaction alert")"#;
const SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";
const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

#[derive(Debug)]
pub enum GmailError {
    /// No client or refresh token in the Keychain, or Google refused the token. Needs `cardwatch login`.
    SignIn(String),
    Other(String),
}

impl std::fmt::Display for GmailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GmailError::SignIn(why) => write!(f, "Gmail sign-in needed ({why}); run `cardwatch login`"),
            GmailError::Other(why) => write!(f, "Gmail: {why}"),
        }
    }
}

impl std::error::Error for GmailError {}

type Result<T> = std::result::Result<T, GmailError>;

fn other(e: impl std::fmt::Display) -> GmailError {
    GmailError::Other(e.to_string())
}

#[derive(Deserialize)]
struct ClientFile {
    installed: Client,
}

#[derive(Deserialize)]
struct Client {
    client_id: String,
    client_secret: String,
    auth_uri: String,
    token_uri: String,
}

fn client() -> Result<Client> {
    let raw = keychain::read(keychain::GOOGLE_CLIENT, None)
        .ok_or_else(|| GmailError::SignIn(format!("no OAuth client in Keychain {:?}", keychain::GOOGLE_CLIENT)))?;
    serde_json::from_str::<ClientFile>(&raw).map(|f| f.installed).map_err(|_| other("OAuth client JSON is malformed"))
}

fn post_form(agent: &Agent, url: &str, form: &[(&str, &str)]) -> Result<(u16, Value)> {
    let mut resp = agent
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(query(form))
        .map_err(|e| other(format!("token endpoint unreachable: {e}")))?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(other)?;
    Ok((status, serde_json::from_str(&body).unwrap_or(Value::Null)))
}

/// Message metadata, from a `format=metadata` read.
#[derive(Clone, Debug)]
pub struct Meta {
    pub id: String,
    pub internal_date_ms: i64,
    pub from: String,
    pub subject: String,
    pub snippet: String,
}

impl Meta {
    pub fn received_on(&self) -> NaiveDate {
        DateTime::from_timestamp_millis(self.internal_date_ms)
            .map(|d| d.with_timezone(&Local).date_naive())
            .unwrap_or_default()
    }
}

pub struct Attachment {
    pub filename: String,
    pub bytes: Vec<u8>,
}

/// What sync needs from a mailbox. The real one is `Gmail`; tests use a fake.
pub trait Mailbox {
    fn search(&self, q: &str) -> Result<Vec<String>>;
    fn meta(&self, id: &str) -> Result<Meta>;
    fn pdfs(&self, id: &str) -> Result<Vec<Attachment>>;
    /// The message's text, see `message_text`.
    fn body_text(&self, id: &str) -> Result<String>;
}

pub struct Gmail {
    agent: Agent,
    access_token: String,
}

impl Gmail {
    /// Exchange the stored refresh token for an access token.
    pub fn connect(agent: Agent) -> Result<Gmail> {
        let c = client()?;
        let refresh = keychain::read(keychain::GOOGLE_TOKEN, Some(keychain::GOOGLE_TOKEN_ACCOUNT))
            .ok_or_else(|| GmailError::SignIn("no refresh token in Keychain".into()))?;
        let (status, body) = post_form(
            &agent,
            &c.token_uri,
            &[
                ("client_id", &c.client_id),
                ("client_secret", &c.client_secret),
                ("refresh_token", &refresh),
                ("grant_type", "refresh_token"),
            ],
        )?;
        match body["access_token"].as_str() {
            Some(t) if status == 200 => Ok(Gmail { agent, access_token: t.to_string() }),
            _ => {
                let code = body["error"].as_str().unwrap_or("unknown error");
                if code == "invalid_grant" || status == 400 || status == 401 {
                    Err(GmailError::SignIn(format!("token refresh refused: {code}")))
                } else {
                    Err(other(format!("token refresh failed: HTTP {status} {code}")))
                }
            }
        }
    }

    /// Retries rate limits (429, or 403 with a rate-limit reason) and 5xx with exponential backoff.
    fn get(&self, path: &str, q: &[(&str, &str)]) -> Result<Value> {
        let url = if q.is_empty() { format!("{API}/{path}") } else { format!("{API}/{path}?{}", query(q)) };
        let route = path.split('/').next().unwrap_or("");
        let mut attempt = 0;
        loop {
            let mut resp = self
                .agent
                .get(&url)
                .header("Authorization", &format!("Bearer {}", self.access_token))
                .call()
                .map_err(|e| other(format!("Gmail API unreachable: {e}")))?;
            let status = resp.status().as_u16();
            if status == 401 {
                return Err(GmailError::SignIn("access token rejected".into()));
            }
            let body = resp.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string().map_err(other)?;
            if status == 200 {
                return serde_json::from_str(&body).map_err(other);
            }
            let reason = error_reason(&body);
            if attempt < RETRIES && retryable(status, &reason) {
                std::thread::sleep(std::time::Duration::from_secs(1 << attempt));
                attempt += 1;
                continue;
            }
            return Err(other(format!("Gmail API HTTP {status} on {route}: {reason}")));
        }
    }
}

const RETRIES: u32 = 5;

/// The `reason` of Gmail's first error detail, such as `rateLimitExceeded`, or "unknown".
fn error_reason(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    v["error"]["errors"][0]["reason"]
        .as_str()
        .or_else(|| v["error"]["status"].as_str())
        .unwrap_or("unknown")
        .to_string()
}

fn retryable(status: u16, reason: &str) -> bool {
    status == 429 || status >= 500 || (status == 403 && reason.to_ascii_lowercase().contains("ratelimit"))
}

impl Mailbox for Gmail {
    fn search(&self, q: &str) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let mut params = vec![("q", q), ("maxResults", "500")];
            if let Some(p) = &page {
                params.push(("pageToken", p));
            }
            let r = self.get("messages", &params)?;
            ids.extend(
                r["messages"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(String::from)),
            );
            match r["nextPageToken"].as_str() {
                Some(p) => page = Some(p.to_string()),
                None => return Ok(ids),
            }
        }
    }

    fn meta(&self, id: &str) -> Result<Meta> {
        let m = self.get(
            &format!("messages/{id}"),
            &[("format", "metadata"), ("metadataHeaders", "From"), ("metadataHeaders", "Subject")],
        )?;
        let header = |name: &str| {
            m["payload"]["headers"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|h| h["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)))
                .and_then(|h| h["value"].as_str())
                .unwrap_or("")
                .to_string()
        };
        Ok(Meta {
            id: id.to_string(),
            internal_date_ms: m["internalDate"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0),
            from: header("From"),
            subject: header("Subject"),
            snippet: m["snippet"].as_str().unwrap_or("").to_string(),
        })
    }

    fn pdfs(&self, id: &str) -> Result<Vec<Attachment>> {
        let m = self.get(&format!("messages/{id}"), &[("format", "full")])?;
        let mut parts = Vec::new();
        collect_pdf_parts(&m["payload"], &mut parts);
        let mut out = Vec::new();
        for (filename, data, attachment_id) in parts {
            let data = match (data, attachment_id) {
                (Some(d), _) => d,
                (None, Some(a)) => self.get(&format!("messages/{id}/attachments/{a}"), &[])?["data"]
                    .as_str()
                    .map(String::from)
                    .ok_or_else(|| other("attachment has no data"))?,
                (None, None) => continue,
            };
            let bytes = URL_SAFE_NO_PAD.decode(data.trim_end_matches('=')).map_err(other)?;
            out.push(Attachment { filename, bytes });
        }
        Ok(out)
    }

    fn body_text(&self, id: &str) -> Result<String> {
        Ok(message_text(&self.get(&format!("messages/{id}"), &[("format", "full")])?["payload"]))
    }
}

type PdfPart = (String, Option<String>, Option<String>);

fn collect_pdf_parts(part: &Value, out: &mut Vec<PdfPart>) {
    let filename = part["filename"].as_str().unwrap_or("");
    if filename.to_ascii_lowercase().ends_with(".pdf") {
        out.push((
            filename.to_string(),
            part["body"]["data"].as_str().map(String::from),
            part["body"]["attachmentId"].as_str().map(String::from),
        ));
    }
    for p in part["parts"].as_array().into_iter().flatten() {
        collect_pdf_parts(p, out);
    }
}

/// Every text/plain part, then every text/html part stripped to text, with whitespace collapsed.
/// Both, since some banks send only HTML and some put a stub in the plain part.
pub fn message_text(payload: &Value) -> String {
    let mut parts = Vec::new();
    collect_text_parts(payload, &mut parts);
    let plain = parts.iter().filter(|(html, _)| !html).map(|(_, t)| t.as_str());
    let html = parts.iter().filter(|(html, _)| *html).map(|(_, t)| html_to_text(t));
    collapse(&plain.map(String::from).chain(html).collect::<Vec<_>>().join(" "))
}

fn collect_text_parts(part: &Value, out: &mut Vec<(bool, String)>) {
    let html = match part["mimeType"].as_str().unwrap_or("").to_ascii_lowercase().as_str() {
        "text/plain" => Some(false),
        "text/html" => Some(true),
        _ => None,
    };
    if let Some(html) = html
        && let Some(data) = part["body"]["data"].as_str()
        && let Ok(bytes) = URL_SAFE_NO_PAD.decode(data.trim_end_matches('='))
    {
        out.push((html, String::from_utf8_lossy(&bytes).into_owned()));
    }
    for p in part["parts"].as_array().into_iter().flatten() {
        collect_text_parts(p, out);
    }
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

static INVISIBLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<!--.*?-->|<style\b.*?</style\s*>|<script\b.*?</script\s*>|<head\b.*?</head\s*>").unwrap()
});
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static ENTITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)&(#x[0-9a-f]+|#[0-9]+|[a-z]+);").unwrap());

/// Visible text of an HTML body: tags become spaces and entities are decoded.
pub fn html_to_text(html: &str) -> String {
    let text = TAG.replace_all(&INVISIBLE.replace_all(html, " "), " ").into_owned();
    let decoded = ENTITY.replace_all(&text, |c: &regex::Captures| {
        let e = c[1].to_ascii_lowercase();
        let code = match e.strip_prefix("#x") {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => e.strip_prefix('#').and_then(|n| n.parse().ok()),
        };
        match (code.and_then(char::from_u32), e.as_str()) {
            (Some(ch), _) => ch.to_string(),
            (None, "amp") => "&".into(),
            (None, "lt") => "<".into(),
            (None, "gt") => ">".into(),
            (None, "quot") => "\"".into(),
            (None, "apos") => "'".into(),
            (None, "nbsp") => " ".into(),
            _ => c[0].to_string(),
        }
    });
    collapse(&decoded)
}

/// The bank a statement email is from, by subject, since senders moved to .bank.in in 2026.
pub fn bank_of(meta: &Meta) -> Option<Bank> {
    let s = format!("{} {}", meta.subject, meta.from).to_ascii_lowercase();
    [(Bank::Hdfc, "hdfc"), (Bank::Icici, "icici"), (Bank::Axis, "axis")]
        .into_iter()
        .find(|(_, k)| s.contains(k))
        .map(|(b, _)| b)
}

static ICICI_RECEIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"received payment of INR ([\d,]+(?:\.\d{2})?) on your ICICI Bank Credit Card account \d{4} X{4} X{4} (\d{4}) on (\d{2}-[A-Za-z]{3}-\d{4})").unwrap()
});
static CRED_RECEIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(HDFC|ICICI|Axis) Bank •••• (\d{4}) payment details amount paid ₹([\d,]+(?:\.\d{2})?) payment date ([A-Z][a-z]{2} \d{1,2}, \d{4})").unwrap()
});

/// A payment receipt read from a message snippet (metadata only, never the body).
pub fn payment_from_snippet(meta: &Meta) -> Option<PaymentEvent> {
    if let Some(m) = ICICI_RECEIPT.captures(&meta.snippet) {
        return Some(PaymentEvent {
            id: format!("icici:{}", meta.id),
            source: "icici".into(),
            bank: Bank::Icici,
            card_last4: m[2].to_string(),
            amount: paise(&m[1])?,
            paid_on: NaiveDate::parse_from_str(&m[3], "%d-%b-%Y").ok()?,
        });
    }
    let m = CRED_RECEIPT.captures(&meta.snippet)?;
    Some(PaymentEvent {
        id: format!("cred:{}", meta.id),
        source: "cred".into(),
        bank: Bank::parse(&m[1].to_ascii_lowercase())?,
        card_last4: m[2].to_string(),
        amount: paise(&m[3])?,
        paid_on: NaiveDate::parse_from_str(&m[4], "%b %d, %Y").ok()?,
    })
}

fn random_token(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).expect("read /dev/urandom");
    URL_SAFE_NO_PAD.encode(buf)
}

/// Loopback + PKCE sign-in. Opens the browser and stores the refresh token in the Keychain.
pub fn login() -> anyhow::Result<()> {
    let c = client()?;
    let verifier = random_token(64);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random_token(16);
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let url = format!(
        "{}?{}",
        c.auth_uri,
        query(&[
            ("client_id", &c.client_id),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ])
    );
    std::process::Command::new("open").arg(&url).status()?;
    println!("Opened the browser for Google sign-in. Waiting for the redirect…");

    let code = loop {
        let (mut stream, _) = listener.accept()?;
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line)?;
        let path = line.split_whitespace().nth(1).unwrap_or("");
        let params = http::parse_query(path.split_once('?').map_or("", |(_, q)| q));
        let get = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let body = "cardwatch: sign-in received. You can close this tab.";
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        if get("state").as_deref() != Some(state.as_str()) {
            continue;
        }
        if let Some(e) = get("error") {
            anyhow::bail!("Google sign-in denied: {e}");
        }
        if let Some(code) = get("code") {
            break code;
        }
    };

    let (status, tok) = post_form(
        &http::agent(),
        &c.token_uri,
        &[
            ("code", &code),
            ("client_id", &c.client_id),
            ("client_secret", &c.client_secret),
            ("redirect_uri", &redirect),
            ("grant_type", "authorization_code"),
            ("code_verifier", &verifier),
        ],
    )?;
    let refresh = tok["refresh_token"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("token exchange returned no refresh token (HTTP {status})"))?;
    keychain::write(keychain::GOOGLE_TOKEN, keychain::GOOGLE_TOKEN_ACCOUNT, refresh)?;
    println!("Signed in. Refresh token stored in Keychain {:?}.", keychain::GOOGLE_TOKEN);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_rate_limits_and_server_errors_but_not_other_refusals() {
        let limited =
            r#"{"error":{"code":403,"errors":[{"reason":"userRateLimitExceeded"}],"status":"PERMISSION_DENIED"}}"#;
        assert_eq!(error_reason(limited), "userRateLimitExceeded");
        assert!(retryable(403, &error_reason(limited)));
        assert!(retryable(429, "unknown"));
        assert!(retryable(503, "backendError"));
        let denied = r#"{"error":{"code":403,"status":"PERMISSION_DENIED"}}"#;
        assert_eq!(error_reason(denied), "PERMISSION_DENIED");
        assert!(!retryable(403, &error_reason(denied)));
        assert_eq!(error_reason("not json"), "unknown");
    }

    fn meta(subject: &str, snippet: &str) -> Meta {
        Meta {
            id: "m1".into(),
            internal_date_ms: 0,
            from: "x@y".into(),
            subject: subject.into(),
            snippet: snippet.into(),
        }
    }

    #[test]
    fn reads_icici_and_cred_receipts_from_snippets() {
        let icici = meta(
            "Payment received on your ICICI Bank Credit Card.",
            "Dear Customer, Nov 30,2026 Greetings from ICICI Bank! We have received payment of INR 250.75 on your \
             ICICI Bank Credit Card account 4073 XXXX XXXX 3333 on 30-Nov-2026. Looking forward",
        );
        let e = payment_from_snippet(&icici).unwrap();
        assert_eq!((e.bank, e.card_last4.as_str(), e.amount), (Bank::Icici, "3333", 25075));
        assert_eq!(e.paid_on, NaiveDate::from_ymd_opt(2026, 11, 30).unwrap());

        let cred = meta(
            "your credit card bill payment was successful",
            "Someone, here is your payment confirmation Your credit card payment was successful in 2.1 seconds \
             HDFC Bank •••• 1111 payment details amount paid ₹2750.00 payment date Dec 5, 2026 credited to card",
        );
        let e = payment_from_snippet(&cred).unwrap();
        assert_eq!((e.bank, e.card_last4.as_str(), e.amount, e.source.as_str()), (Bank::Hdfc, "1111", 275000, "cred"));
        assert_eq!(e.paid_on, NaiveDate::from_ymd_opt(2026, 12, 5).unwrap());

        assert!(payment_from_snippet(&meta("A payment was made using your Credit Card", "Rs. 100 spent")).is_none());
    }

    #[test]
    fn html_body_becomes_visible_text() {
        let html = "<html><head><title>t</title><style>p { color: red }</style></head><body><!-- x -->\
                    <p>Rs.&nbsp;<b>512.00</b> has been debited</p><td>Date&amp;Time:</td>\
                    <td>&#8377;1&#x2c;000</td></body></html>";
        assert_eq!(html_to_text(html), "Rs. 512.00 has been debited Date&Time: ₹1,000");
        assert_eq!(html_to_text("a &bogus; b"), "a &bogus; b");
    }

    #[test]
    fn message_text_reads_plain_then_html_parts() {
        let enc = |s: &str| URL_SAFE_NO_PAD.encode(s);
        let payload = serde_json::json!({
            "mimeType": "multipart/mixed",
            "parts": [
                { "mimeType": "multipart/alternative", "parts": [
                    { "mimeType": "text/html", "body": { "data": enc("<p>from\n html</p>") } },
                    { "mimeType": "text/plain", "body": { "data": enc("from\r\n  plain") } },
                ] },
                { "mimeType": "application/pdf", "filename": "x.pdf", "body": { "attachmentId": "a1" } },
            ],
        });
        assert_eq!(message_text(&payload), "from plain from html");
    }

    #[test]
    fn bank_comes_from_subject_or_sender() {
        assert_eq!(
            bank_of(&meta("Your Axis Bank Select Credit Card Statement ending 1234 - July 26", "")),
            Some(Bank::Axis)
        );
        assert_eq!(bank_of(&meta("ICICI Bank Credit Card Statement for the period", "")), Some(Bank::Icici));
    }
}
