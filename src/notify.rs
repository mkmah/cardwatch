//! Discord: one embed per card event. Never merchants, names, addresses or full card numbers.

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use serde_json::{Value, json};

use crate::activity::{self, Activity};
use crate::cards::Registry;
use crate::checks::{CHECKS, CheckResult, Status};
use crate::keychain;
use crate::model::{RewardUnit, format_inr, format_inr_whole};
use crate::store::{NotificationKind, Store, StoredStatement};
use crate::views::current_statements;

pub const RED: u32 = 0xE5484D;
pub const AMBER: u32 = 0xF5A524;
pub const YELLOW: u32 = 0xF5D90A;
pub const BLUE: u32 = 0x3B82F6;
pub const GREEN: u32 = 0x30A46C;
pub const GREY: u32 = 0x8B8D98;

pub struct ReminderRule {
    pub kind: NotificationKind,
    pub min_days_left: i64,
    pub max_days_left: i64,
    pub color: u32,
}

/// A reminder fires once when the days until the due date fall inside its window. Overdue stops
/// after 30 days so a statement nobody marked paid does not nag forever.
pub const REMINDERS: [ReminderRule; 3] = [
    ReminderRule { kind: NotificationKind::DueIn5, min_days_left: 2, max_days_left: 5, color: YELLOW },
    ReminderRule { kind: NotificationKind::DueIn1, min_days_left: 0, max_days_left: 1, color: AMBER },
    ReminderRule { kind: NotificationKind::Overdue, min_days_left: -30, max_days_left: -1, color: RED },
];

pub fn reminder_for(days_left: i64) -> Option<&'static ReminderRule> {
    REMINDERS.iter().find(|r| (r.min_days_left..=r.max_days_left).contains(&days_left))
}

fn plural(n: i64, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

pub fn title(kind: NotificationKind, days_left: i64) -> String {
    match kind {
        NotificationKind::NewStatement => "New statement".into(),
        NotificationKind::PaymentReceived => "Payment received".into(),
        NotificationKind::DueIn5 => format!("Due in {}", plural(days_left, "day")),
        NotificationKind::DueIn1 if days_left == 0 => "Due today".into(),
        NotificationKind::DueIn1 => "Due tomorrow".into(),
        NotificationKind::Overdue => format!("Overdue by {}", plural(-days_left, "day")),
    }
}

fn color(kind: NotificationKind) -> u32 {
    match kind {
        NotificationKind::NewStatement => BLUE,
        NotificationKind::PaymentReceived => GREEN,
        k => REMINDERS.iter().find(|r| r.kind == k).map_or(BLUE, |r| r.color),
    }
}

fn day(d: NaiveDate) -> String {
    d.format("%a, %-d %b").to_string()
}

fn field(name: &str, value: String, inline: bool) -> Value {
    json!({ "name": name, "value": value, "inline": inline })
}

/// Check text safe to post: charges and duplicates list merchants, so only their counts go out.
fn public_message(c: &CheckResult) -> String {
    match c.id.as_str() {
        "charges" | "duplicates" => c.message.split(':').next().unwrap_or_default().to_string(),
        _ => c.message.clone(),
    }
}

pub fn rewards_text(unit: RewardUnit, earned: i64) -> String {
    match unit {
        RewardUnit::InrCashback => format!("{} cashback", format_inr_whole(earned)),
        RewardUnit::Points => plural(earned, "point"),
        RewardUnit::Neucoins => format!("{earned} NeuCoins"),
    }
}

/// The embed for one statement event.
pub fn statement_embed(
    kind: NotificationKind,
    s: &StoredStatement,
    registry: &Registry,
    today: NaiveDate,
    now: DateTime<Local>,
    base_url: &str,
) -> Value {
    let days_left = (s.due_date - today).num_days();
    let mut fields = vec![
        field("Total due", format!("**{}**", format_inr(s.summary.total_due)), true),
        field("Minimum", format_inr(s.summary.minimum_due), true),
        field("Due date", day(s.due_date), true),
    ];
    match kind {
        NotificationKind::NewStatement => {
            let spent = s.summary.purchases_and_debits + s.summary.finance_charges;
            fields.push(field("Spent this cycle", format_inr(spent), true));
            let rewards = s.rewards.map_or_else(|| "—".to_string(), |r| rewards_text(r.unit, r.earned + r.bonus));
            fields.push(field("Rewards", rewards, true));
            fields.push(field("Statement date", day(s.statement_date), true));
        }
        NotificationKind::PaymentReceived => {
            if let Some(paid) = s.paid_on {
                fields.push(field("Paid on", day(paid), true));
            }
        }
        _ => {}
    }
    let flagged: Vec<String> = s
        .checks
        .iter()
        .filter(|c| c.status != Status::Pass)
        .map(|c| format!("{} {}", if c.status == Status::Fail { "❌" } else { "⚠️" }, public_message(c)))
        .collect();
    let passed = s.checks.iter().filter(|c| c.status == Status::Pass).count();
    let footer = if flagged.is_empty() {
        format!("cardwatch · ✓ {passed} checks passed")
    } else {
        fields.push(field("Checks", flagged.join("\n"), false));
        format!("cardwatch · {passed} of {} checks passed", CHECKS.len())
    };
    json!({
        "author": { "name": registry.label(s.bank, &s.card_last4s, &s.product) },
        "title": title(kind, days_left),
        "url": format!("{base_url}/statements/{}", s.id),
        "color": color(kind),
        "fields": fields,
        "footer": { "text": footer },
        "timestamp": now.to_rfc3339(),
    })
}

pub fn gmail_expired_embed(now: DateTime<Local>) -> Value {
    json!({
        "title": "Gmail sign-in expired",
        "description": "Statement sync is paused. Run `cardwatch login` on the Mac to resume.",
        "color": GREY,
        "footer": { "text": "cardwatch" },
        "timestamp": now.to_rfc3339(),
    })
}

/// Activity lines past this many are summed up in one last line, so the embed stays readable.
const MAX_ACTIVITY_LINES: usize = 20;

/// One embed for every new unusual-activity event: the card, amount, date and time of each.
pub fn activity_embed(events: &[Activity], registry: &Registry, now: DateTime<Local>, base_url: &str) -> Value {
    let mut lines: Vec<String> = events
        .iter()
        .take(MAX_ACTIVITY_LINES)
        .map(|e| {
            let time = e.time.as_deref().map(|t| format!(" {}", &t[..t.len().min(5)])).unwrap_or_default();
            format!(
                "{} · {} · {} · {}{time}",
                e.kind.label(),
                registry.label(e.bank, std::slice::from_ref(&e.card_last4), "card"),
                format_inr(e.amount),
                e.date.format("%a, %-d %b"),
            )
        })
        .collect();
    if events.len() > MAX_ACTIVITY_LINES {
        lines.push(format!("and {} more", events.len() - MAX_ACTIVITY_LINES));
    }
    json!({
        "title": "Unusual card activity",
        "description": lines.join("\n"),
        "url": format!("{base_url}/transactions?view=unbilled"),
        "color": AMBER,
        "footer": { "text": "cardwatch" },
        "timestamp": now.to_rfc3339(),
    })
}

pub fn payload(embed: Value) -> Value {
    json!({ "embeds": [embed], "allowed_mentions": { "parse": [] } })
}

#[derive(Debug)]
pub struct NotifyError(pub String);

impl std::fmt::Display for NotifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotifyError {}

pub trait Notifier {
    fn send(&self, payload: &Value) -> Result<(), NotifyError>;
}

pub struct Webhook {
    url: String,
    agent: ureq::Agent,
}

impl Webhook {
    pub fn new(url: String) -> Webhook {
        Webhook { url, agent: crate::http::agent() }
    }

    pub fn from_keychain() -> Result<Webhook, NotifyError> {
        keychain::read(keychain::DISCORD_WEBHOOK, None)
            .map(Webhook::new)
            .ok_or_else(|| NotifyError(format!("no Discord webhook in Keychain {:?}", keychain::DISCORD_WEBHOOK)))
    }
}

impl Notifier for Webhook {
    /// Errors name the status or failure kind only, so the webhook URL never reaches a log.
    fn send(&self, payload: &Value) -> Result<(), NotifyError> {
        let resp = self
            .agent
            .post(&self.url)
            .header("Content-Type", "application/json")
            .send(payload.to_string())
            .map_err(|e| NotifyError(format!("Discord webhook unreachable: {}", error_kind(&e))))?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(NotifyError(format!("Discord webhook returned HTTP {status}")))
        }
    }
}

fn error_kind(e: &ureq::Error) -> &'static str {
    match e {
        ureq::Error::Timeout(_) => "timeout",
        ureq::Error::Io(_) => "connection failed",
        ureq::Error::HostNotFound => "host not found",
        _ => "request failed",
    }
}

/// What a planned message reports, and so what is recorded once it is sent.
#[derive(Debug, Clone)]
pub enum Event {
    Statement {
        statement_id: String,
        kind: NotificationKind,
    },
    /// Every new unusual-activity event, sent together in one embed.
    Activity(Vec<Activity>),
}

/// A message due to be sent.
#[derive(Debug, Clone)]
pub struct Planned {
    pub event: Event,
    pub payload: Value,
    pub summary: String,
}

/// Every unsent event for the current statement of each active card: a new statement still ahead
/// of its due date and not yet paid, a payment seen in the last 7 days, and the reminder window it
/// sits in. A statement already paid when first seen gets only "Payment received". Then one
/// message for any unusual card activity not yet sent.
pub fn plan(
    store: &Store,
    registry: &Registry,
    today: NaiveDate,
    now: DateTime<Local>,
    base_url: &str,
) -> anyhow::Result<Vec<Planned>> {
    let statements = store.statements()?;
    let mut out = Vec::new();
    for s in current_statements(&statements, registry) {
        let days_left = (s.due_date - today).num_days();
        let mut kinds = Vec::new();
        if s.due_date >= today && s.paid_on.is_none() {
            kinds.push(NotificationKind::NewStatement);
        }
        match s.paid_on {
            Some(paid)
                if (today - paid).num_days() <= 7 && store.payment_source(&s.id)?.as_deref() != Some("manual") =>
            {
                kinds.push(NotificationKind::PaymentReceived)
            }
            None if s.summary.total_due > 0 => kinds.extend(reminder_for(days_left).map(|r| r.kind)),
            _ => {}
        }
        for kind in kinds {
            if store.was_notified(&s.id, kind)? {
                continue;
            }
            out.push(Planned {
                event: Event::Statement { statement_id: s.id.clone(), kind },
                payload: payload(statement_embed(kind, s, registry, today, now, base_url)),
                summary: format!("{}: {}", title(kind, days_left), registry.label(s.bank, &s.card_last4s, &s.product)),
            });
        }
    }
    activity::seed_if_new(store, registry)?;
    let events = activity::unsent(store, registry)?;
    if !events.is_empty() {
        out.push(Planned {
            payload: payload(activity_embed(&events, registry, now, base_url)),
            summary: format!("Unusual card activity: {} event(s)", events.len()),
            event: Event::Activity(events),
        });
    }
    Ok(out)
}

/// Send unless already sent; record only after a 2xx.
pub fn send_once(store: &Store, notifier: &dyn Notifier, p: &Planned, now: NaiveDateTime) -> anyhow::Result<bool> {
    match &p.event {
        Event::Statement { statement_id, kind } => {
            if store.was_notified(statement_id, *kind)? {
                return Ok(false);
            }
            notifier.send(&p.payload)?;
            store.record_notification(statement_id, *kind, now)?;
        }
        Event::Activity(events) => {
            let keys = activity::keys(events);
            let mut sent = true;
            for (alert_id, kind) in &keys {
                sent &= store.activity_sent(alert_id, kind)?;
            }
            if sent {
                return Ok(false);
            }
            notifier.send(&p.payload)?;
            store.record_activity(&keys, &now.to_string())?;
        }
    }
    Ok(true)
}

#[cfg(test)]
pub mod fake {
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Records payloads; fails while `fail` is set.
    #[derive(Default)]
    pub struct Recorder {
        pub sent: RefCell<Vec<Value>>,
        pub fail: RefCell<bool>,
    }

    impl Notifier for Recorder {
        fn send(&self, payload: &Value) -> Result<(), NotifyError> {
            if *self.fail.borrow() {
                return Err(NotifyError("Discord webhook returned HTTP 500".into()));
            }
            self.sent.borrow_mut().push(payload.clone());
            Ok(())
        }
    }

    /// A local HTTP server that answers every POST with `status` and keeps the bodies.
    pub fn fake_discord(status: u16) -> (String, Arc<Mutex<Vec<Value>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api/webhooks/123/secret-token", listener.local_addr().unwrap());
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let seen = bodies.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; len];
                reader.read_exact(&mut body).unwrap();
                seen.lock().unwrap().push(serde_json::from_slice(&body).unwrap());
                write!(stream, "HTTP/1.1 {status} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            }
        });
        (url, bodies)
    }
}

#[cfg(test)]
mod tests {
    use super::fake::*;
    use super::*;
    use crate::checks::fixtures::*;
    use crate::checks::run_checks;
    use crate::model::{Bank, RewardSummary, Statement};
    use chrono::TimeZone;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 8, 9, 0, 0).unwrap()
    }

    fn registry() -> Registry {
        Registry::parse(crate::cards::SAMPLE).unwrap()
    }

    fn aurora() -> Statement {
        Statement {
            card_last4s: vec!["1111".into()],
            product: "Aurora".into(),
            rewards: Some(RewardSummary { earned: 76, unit: RewardUnit::Points, stated_by_bank: true, bonus: 0 }),
            ..S {
                txns: vec![debit(275000, "SECRET MERCHANT"), credit(410000, "BPPY PYMT")],
                previous: 410000,
                payments: 410000,
                purchases: 275000,
                minimum: 20000,
                ..S::default()
            }
            .build()
        }
    }

    fn stored(s: &Statement) -> (Store, StoredStatement) {
        let mut st = Store::open_in_memory().unwrap();
        st.ingest("abc", s, &run_checks(s), "f", None, now().naive_local()).unwrap();
        let got = st.statement("abc").unwrap().unwrap();
        (st, got)
    }

    #[test]
    fn reminder_rule_table() {
        let kind = |d| reminder_for(d).map(|r| r.kind);
        assert_eq!(kind(6), None);
        assert_eq!(kind(5), Some(NotificationKind::DueIn5));
        assert_eq!(kind(2), Some(NotificationKind::DueIn5));
        assert_eq!(kind(1), Some(NotificationKind::DueIn1));
        assert_eq!(kind(0), Some(NotificationKind::DueIn1));
        assert_eq!(kind(-1), Some(NotificationKind::Overdue));
        assert_eq!(kind(-30), Some(NotificationKind::Overdue));
        assert_eq!(kind(-31), None);
        assert_eq!(title(NotificationKind::Overdue, -3), "Overdue by 3 days");
        assert_eq!(title(NotificationKind::Overdue, -1), "Overdue by 1 day");
        assert_eq!(title(NotificationKind::DueIn1, 1), "Due tomorrow");
    }

    #[test]
    fn new_statement_embed_snapshot() {
        let (_, s) = stored(&aurora());
        let embed = statement_embed(
            NotificationKind::NewStatement,
            &s,
            &registry(),
            d(2026, 12, 8),
            now(),
            "http://127.0.0.1:7733",
        );
        assert_eq!(
            embed,
            json!({
                "author": { "name": "HDFC Aurora ••1111" },
                "title": "New statement",
                "url": "http://127.0.0.1:7733/statements/abc",
                "color": 0x3B82F6,
                "fields": [
                    { "name": "Total due", "value": "**₹2,750.00**", "inline": true },
                    { "name": "Minimum", "value": "₹200.00", "inline": true },
                    { "name": "Due date", "value": "Sun, 13 Dec", "inline": true },
                    { "name": "Spent this cycle", "value": "₹2,750.00", "inline": true },
                    { "name": "Rewards", "value": "76 points", "inline": true },
                    { "name": "Statement date", "value": "Mon, 23 Nov", "inline": true }
                ],
                "footer": { "text": "cardwatch · ✓ 6 checks passed" },
                "timestamp": now().to_rfc3339()
            })
        );
        assert!(!embed.to_string().contains("SECRET"));
    }

    #[test]
    fn overdue_embed_with_flagged_checks_snapshot() {
        let mut s = Statement {
            bank: Bank::Icici,
            card_last4s: vec!["3333".into(), "4444".into()],
            product: "Voyager".into(),
            ..aurora()
        };
        s.txns.push(debit(50000, "SECRET LATE FEE"));
        s.summary.previous_balance = 600000;
        let (_, stored) = stored(&s);
        let embed = statement_embed(
            NotificationKind::Overdue,
            &stored,
            &registry(),
            d(2026, 12, 16),
            now(),
            "http://127.0.0.1:7733",
        );
        assert_eq!(embed["author"]["name"], "ICICI Voyager ••3333 ••4444");
        assert_eq!(embed["title"], "Overdue by 3 days");
        assert_eq!(embed["color"], 0xE5484D);
        assert_eq!(embed["fields"].as_array().unwrap().len(), 4);
        assert_eq!(
            embed["fields"][3],
            json!({
                "name": "Checks",
                "value": "❌ previous - payments + purchases + charges = ₹4,650.00, stated total ₹2,750.00\n\
                          ❌ debit rows ₹3,250.00 vs summary ₹2,750.00\n\
                          ⚠️ last bill not paid in full (₹1,900.00 short), interest likely\n\
                          ⚠️ 1 charge(s)",
                "inline": false
            })
        );
        assert_eq!(embed["footer"]["text"], "cardwatch · 2 of 6 checks passed");
        assert!(!embed.to_string().contains("SECRET"));
    }

    #[test]
    fn gmail_expired_embed_snapshot() {
        assert_eq!(
            payload(gmail_expired_embed(now())),
            json!({
                "embeds": [{
                    "title": "Gmail sign-in expired",
                    "description": "Statement sync is paused. Run `cardwatch login` on the Mac to resume.",
                    "color": 0x8B8D98,
                    "footer": { "text": "cardwatch" },
                    "timestamp": now().to_rfc3339()
                }],
                "allowed_mentions": { "parse": [] }
            })
        );
    }

    fn plan_and_send(st: &Store, rec: &Recorder, today: NaiveDate) -> Vec<String> {
        let mut titles = Vec::new();
        for p in plan(st, &registry(), today, now(), "http://x").unwrap() {
            if send_once(st, rec, &p, now().naive_local()).is_ok() {
                titles.push(p.payload["embeds"][0]["title"].as_str().unwrap().to_string());
            }
        }
        titles
    }

    #[test]
    fn reminders_never_send_twice_and_failed_sends_retry() {
        let (mut st, _) = stored(&aurora());
        st.sync_cards(&registry()).unwrap();
        let rec = Recorder::default();
        assert_eq!(plan_and_send(&st, &rec, d(2026, 12, 8)), ["New statement", "Due in 5 days"]);
        assert!(plan_and_send(&st, &rec, d(2026, 12, 8)).is_empty());
        assert!(plan_and_send(&st, &rec, d(2026, 12, 10)).is_empty(), "still inside the 5-day window");
        *rec.fail.borrow_mut() = true;
        assert!(plan_and_send(&st, &rec, d(2026, 12, 12)).is_empty());
        *rec.fail.borrow_mut() = false;
        assert_eq!(plan_and_send(&st, &rec, d(2026, 12, 12)), ["Due tomorrow"]);
        assert_eq!(plan_and_send(&st, &rec, d(2026, 12, 14)), ["Overdue by 1 day"]);
        assert_eq!(rec.sent.borrow().len(), 4);
    }

    #[test]
    fn statements_paid_when_first_seen_get_one_payment_message() {
        let (st, _) = stored(&aurora());
        st.mark_paid("abc", d(2026, 12, 9), "gmail", now().naive_local()).unwrap();
        let rec = Recorder::default();
        assert_eq!(plan_and_send(&st, &rec, d(2026, 12, 12)), ["Payment received"]);
        assert!(plan_and_send(&st, &rec, d(2026, 12, 14)).is_empty());
    }

    #[test]
    fn manual_marks_send_no_payment_message() {
        let (st, _) = stored(&aurora());
        st.mark_paid("abc", d(2026, 12, 9), "manual", now().naive_local()).unwrap();
        let rec = Recorder::default();
        assert_eq!(plan_and_send(&st, &rec, d(2026, 12, 14)), Vec::<String>::new());
    }

    fn big_alert(id: &str, time: &str) -> crate::alerts::Alert {
        crate::alerts::Alert {
            id: id.into(),
            bank: Bank::Hdfc,
            card_last4: "1111".into(),
            date: d(2026, 12, 7),
            time: Some(time.into()),
            amount: 1250000,
            merchant: "SECRET MERCHANT".into(),
            channel: crate::alerts::Channel::Card,
            available: None,
        }
    }

    #[test]
    fn unusual_activity_goes_out_as_one_embed_without_merchants_and_only_once() {
        let st = Store::open_in_memory().unwrap();
        st.record_alert(&big_alert("a1", "11:40:10"), 1).unwrap();
        st.record_alert(&big_alert("a2", "11:45:02"), 2).unwrap();
        let rec = Recorder::default();
        *rec.fail.borrow_mut() = true;
        assert!(plan_and_send(&st, &rec, d(2026, 12, 8)).is_empty(), "nothing is recorded after a failed send");
        *rec.fail.borrow_mut() = false;
        assert_eq!(plan_and_send(&st, &rec, d(2026, 12, 8)), ["Unusual card activity"]);
        assert!(plan_and_send(&st, &rec, d(2026, 12, 8)).is_empty());
        let embed = rec.sent.borrow()[0]["embeds"][0].clone();
        assert_eq!(
            embed,
            json!({
                "title": "Unusual card activity",
                "description": "Large purchase · HDFC Aurora ••1111 · ₹12,500.00 · Mon, 7 Dec 11:40\n\
                                Large purchase · HDFC Aurora ••1111 · ₹12,500.00 · Mon, 7 Dec 11:45\n\
                                Possible double charge · HDFC Aurora ••1111 · ₹12,500.00 · Mon, 7 Dec 11:45",
                "url": "http://x/transactions?view=unbilled",
                "color": AMBER,
                "footer": { "text": "cardwatch" },
                "timestamp": now().to_rfc3339()
            })
        );
        assert!(!embed.to_string().contains("SECRET"));
    }

    #[test]
    fn a_long_activity_list_is_cut_to_twenty_lines() {
        let events: Vec<Activity> = (0..23)
            .map(|i| Activity {
                alert_id: format!("a{i}"),
                kind: crate::activity::ActivityKind::Large,
                bank: Bank::Axis,
                card_last4: "5555".into(),
                date: d(2026, 12, 7),
                time: None,
                amount: 1000000,
            })
            .collect();
        let embed = activity_embed(&events, &registry(), now(), "http://x");
        let lines: Vec<&str> = embed["description"].as_str().unwrap().lines().collect();
        assert_eq!(
            (lines.len(), lines[0], lines[20]),
            (21, "Large purchase · Axis Harbor ••5555 · ₹10,000.00 · Mon, 7 Dec", "and 3 more")
        );
    }

    #[test]
    fn webhook_posts_embed_payload_to_a_local_fake() {
        let (url, bodies) = fake_discord(204);
        let p = payload(json!({ "title": "x" }));
        Webhook::new(url).send(&p).unwrap();
        assert_eq!(*bodies.lock().unwrap(), [p]);
    }

    #[test]
    fn webhook_error_hides_the_url() {
        let (url, _) = fake_discord(500);
        let err = Webhook::new(url).send(&payload(json!({}))).unwrap_err();
        assert_eq!(err.to_string(), "Discord webhook returned HTTP 500");
        assert!(!err.to_string().contains("secret-token"));
    }
}
