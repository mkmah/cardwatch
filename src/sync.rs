//! Gmail -> statements, payment receipts and transaction alerts. Safe to rerun: known messages and PDFs are skipped,
//! and a cursor narrows later searches to recent mail.

use std::collections::HashSet;

use chrono::{NaiveDate, NaiveDateTime};

use crate::alerts::{self, Alert};
use crate::checks::run_checks;
use crate::gmail::{self, GmailError, Mailbox, Meta};
use crate::model::Bank;
use crate::parsers;
use crate::pdf::{self, sha256_hex};
use crate::store::{Ingested, PaymentEvent, Store};

const STATEMENT_CURSOR: &str = "gmail_statement_cursor_ms";
const PAYMENT_CURSOR: &str = "gmail_payment_cursor_ms";
pub const ALERT_CURSOR: &str = "gmail_alert_cursor_ms";
/// Set once the statements stored before limits were parsed have been read again.
const STATEMENT_LIMITS_BACKFILLED: &str = "backfill_statement_limits";
/// Set once each card's newest alert stored before alert limits were parsed has been read again.
const ALERT_LIMITS_BACKFILLED: &str = "backfill_alert_limits";
/// The first alert search looks back this far. Older alerts are long covered by statements.
const ALERT_FIRST_WINDOW: &str = "newer_than:120d";
/// Re-search this far behind the cursor, so mail that arrives late is not missed.
const CURSOR_OVERLAP_MS: i64 = 2 * 24 * 3600 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    New,
    /// The same statement arrived before, possibly as different bytes.
    Duplicate,
    /// This exact PDF was handled by an earlier sync.
    Known,
    Unparsed(String),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub message_id: String,
    pub bank: Option<Bank>,
    pub year: i32,
    pub statement_date: Option<NaiveDate>,
    pub outcome: Outcome,
    pub statement_id: Option<String>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub messages: usize,
    pub messages_skipped: usize,
    pub items: Vec<Item>,
    pub payments: Vec<PaymentEvent>,
    /// Alert messages read this run, whether or not they parsed.
    pub alert_messages: usize,
    pub alerts: Vec<Alert>,
    /// Alert messages that matched no known format.
    pub alerts_skipped: usize,
    /// Stored statements whose limits were filled in from their PDF this run.
    pub limits_backfilled: usize,
    /// Stored alerts whose available limit was filled in from their email this run.
    pub alert_limits_backfilled: usize,
    pub errors: Vec<String>,
}

impl Report {
    pub fn new_statement_ids(&self) -> Vec<String> {
        self.items.iter().filter(|i| i.outcome == Outcome::New).filter_map(|i| i.statement_id.clone()).collect()
    }
}

fn cursor(store: &Store, key: &str) -> anyhow::Result<Option<i64>> {
    Ok(store.get_state(key)?.and_then(|v| v.parse::<i64>().ok()))
}

fn after(base: &str, ms: i64) -> String {
    format!("{base} after:{}", (ms - CURSOR_OVERLAP_MS) / 1000)
}

fn with_cursor(store: &Store, key: &str, base: &str) -> anyhow::Result<String> {
    Ok(cursor(store, key)?.map_or_else(|| base.to_string(), |ms| after(base, ms)))
}

fn advance_cursor(store: &Store, key: &str, ms: i64) -> anyhow::Result<()> {
    let current = store.get_state(key)?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    if ms > current {
        store.set_state(key, &ms.to_string())?;
    }
    Ok(())
}

/// Run one sync. A dry run reads mail and parses PDFs in memory but writes nothing.
pub fn sync(
    store: &mut Store,
    mailbox: &dyn Mailbox,
    passwords: &[String],
    dry_run: bool,
    now: NaiveDateTime,
) -> Result<Report, SyncError> {
    sync_saving(store, mailbox, passwords, dry_run, now, None)
}

/// `sync`, also writing each unparsed PDF into `save_unparsed` for parser work.
pub fn sync_saving(
    store: &mut Store,
    mailbox: &dyn Mailbox,
    passwords: &[String],
    dry_run: bool,
    now: NaiveDateTime,
    save_unparsed: Option<&std::path::Path>,
) -> Result<Report, SyncError> {
    let mut report = Report::default();
    let mut seen_shas = HashSet::new();
    let mut seen_statements = HashSet::new();

    let q = with_cursor(store, STATEMENT_CURSOR, gmail::STATEMENT_QUERY)?;
    for id in mailbox.search(&q)? {
        report.messages += 1;
        if store.gmail_message_seen(&id)? {
            report.messages_skipped += 1;
            continue;
        }
        let meta = mailbox.meta(&id)?;
        for att in mailbox.pdfs(&id)? {
            let item =
                handle_pdf(store, &meta, &att.bytes, passwords, dry_run, now, &mut seen_shas, &mut seen_statements)?;
            if let (Some(dir), Outcome::Unparsed(_)) = (save_unparsed, &item.outcome) {
                std::fs::create_dir_all(dir).map_err(anyhow::Error::from)?;
                let name = format!("{}-{}-{}.pdf", item.bank.map_or("unknown", Bank::as_str), item.year, id);
                std::fs::write(dir.join(name), &att.bytes).map_err(anyhow::Error::from)?;
            }
            report.items.push(item);
        }
        if !dry_run {
            store.record_gmail_message(&id, "statement", meta.internal_date_ms, now)?;
            advance_cursor(store, STATEMENT_CURSOR, meta.internal_date_ms)?;
        }
    }

    for base in [gmail::ICICI_PAYMENT_QUERY, gmail::CRED_PAYMENT_QUERY] {
        let q = with_cursor(store, PAYMENT_CURSOR, base)?;
        let mut newest = 0;
        for id in mailbox.search(&q)? {
            if store.gmail_message_seen(&id)? {
                continue;
            }
            let meta = mailbox.meta(&id)?;
            newest = newest.max(meta.internal_date_ms);
            match gmail::payment_from_snippet(&meta) {
                Some(event) => {
                    if !dry_run {
                        store.record_payment_event(&event)?;
                    }
                    report.payments.push(event);
                }
                None => report.errors.push(format!("payment receipt {id}: snippet not recognized")),
            }
            if !dry_run {
                store.record_gmail_message(&id, "payment", meta.internal_date_ms, now)?;
            }
        }
        if !dry_run && newest > 0 {
            advance_cursor(store, PAYMENT_CURSOR, newest)?;
        }
    }
    if !dry_run {
        backfill_statement_limits(store, mailbox, passwords, &mut report)?;
    }
    sync_alerts(store, mailbox, dry_run, now, &mut report)?;
    Ok(report)
}

/// Read each card's latest statement again when it was stored before limits were parsed. Runs
/// once per database; a statement whose limits still do not parse waits for the next statement.
fn backfill_statement_limits(
    store: &Store,
    mailbox: &dyn Mailbox,
    passwords: &[String],
    report: &mut Report,
) -> Result<(), SyncError> {
    if store.get_state(STATEMENT_LIMITS_BACKFILLED)?.is_some() {
        return Ok(());
    }
    for (statement_id, message_id) in store.latest_statements_without_limits()? {
        let pdf = mailbox.pdfs(&message_id)?.into_iter().find(|a| sha256_hex(&a.bytes) == statement_id);
        let limits = pdf
            .and_then(|a| pdf::pdf_text(&a.bytes, passwords).ok())
            .and_then(|(bank, text)| parsers::parse(bank, &text).ok())
            .and_then(|s| s.limits);
        if let Some(limits) = limits {
            store.set_statement_limits(&statement_id, limits)?;
            report.limits_backfilled += 1;
        }
    }
    store.set_state(STATEMENT_LIMITS_BACKFILLED, "done")?;
    Ok(())
}

fn sync_alerts(
    store: &Store,
    mailbox: &dyn Mailbox,
    dry_run: bool,
    now: NaiveDateTime,
    report: &mut Report,
) -> Result<(), SyncError> {
    let q = match cursor(store, ALERT_CURSOR)? {
        Some(ms) => after(gmail::ALERT_QUERY, ms),
        None => format!("{} {ALERT_FIRST_WINDOW}", gmail::ALERT_QUERY),
    };
    let mut newest = 0;
    for id in mailbox.search(&q)? {
        if store.gmail_message_seen(&id)? {
            continue;
        }
        let meta = mailbox.meta(&id)?;
        report.alert_messages += 1;
        newest = newest.max(meta.internal_date_ms);
        match alerts::parse(&id, &meta.subject, &mailbox.body_text(&id)?) {
            Some(alert) => {
                if !dry_run {
                    store.record_alert(&alert, meta.internal_date_ms)?;
                }
                report.alerts.push(alert);
            }
            None => report.alerts_skipped += 1,
        }
        if !dry_run {
            store.record_gmail_message(&id, "alert", meta.internal_date_ms, now)?;
        }
    }
    if !dry_run && newest > 0 {
        advance_cursor(store, ALERT_CURSOR, newest)?;
    }
    if !dry_run {
        backfill_alert_limits(store, mailbox, report)?;
    }
    Ok(())
}

/// Read each card's newest alert again when it was stored before alert limits were parsed and
/// its bank's emails state one. Runs once per database.
fn backfill_alert_limits(store: &Store, mailbox: &dyn Mailbox, report: &mut Report) -> Result<(), SyncError> {
    if store.get_state(ALERT_LIMITS_BACKFILLED)?.is_some() {
        return Ok(());
    }
    let banks: Vec<Bank> = Bank::ALL.into_iter().filter(|b| alerts::states_limit(*b)).collect();
    for id in store.newest_alerts_without_limit(&banks)? {
        let meta = mailbox.meta(&id)?;
        if let Some(available) = alerts::parse(&id, &meta.subject, &mailbox.body_text(&id)?).and_then(|a| a.available) {
            store.set_alert_available(&id, available)?;
            report.alert_limits_backfilled += 1;
        }
    }
    store.set_state(ALERT_LIMITS_BACKFILLED, "done")?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_pdf(
    store: &mut Store,
    meta: &Meta,
    bytes: &[u8],
    passwords: &[String],
    dry_run: bool,
    now: NaiveDateTime,
    seen_shas: &mut HashSet<String>,
    seen_statements: &mut HashSet<(Bank, Vec<String>, NaiveDate)>,
) -> anyhow::Result<Item> {
    let sha = sha256_hex(bytes);
    let received = meta.received_on();
    let source = format!("gmail:{}", meta.id);
    let mut item = Item {
        message_id: meta.id.clone(),
        bank: gmail::bank_of(meta),
        year: chrono::Datelike::year(&received),
        statement_date: None,
        outcome: Outcome::Known,
        statement_id: None,
    };
    if store.document(&sha)?.is_some() || !seen_shas.insert(sha.clone()) {
        return Ok(item);
    }
    let parsed = pdf::pdf_text(bytes, passwords)
        .map_err(|e| e.to_string())
        .and_then(|(bank, text)| parsers::parse(bank, &text).map_err(|e| e.to_string()));
    let statement = match parsed {
        Ok(s) => s,
        Err(reason) => {
            if !dry_run {
                store.record_unparsed(&sha, item.bank, &reason, &source, Some(received), now)?;
            }
            item.outcome = Outcome::Unparsed(reason);
            return Ok(item);
        }
    };
    item.bank = Some(statement.bank);
    item.year = chrono::Datelike::year(&statement.statement_date);
    item.statement_date = Some(statement.statement_date);
    let key = (statement.bank, statement.card_last4s.clone(), statement.statement_date);
    if dry_run {
        let stored =
            store.statements()?.iter().any(|s| s.bank == key.0 && s.card_last4s == key.1 && s.statement_date == key.2);
        item.outcome = if stored || !seen_statements.insert(key) { Outcome::Duplicate } else { Outcome::New };
        return Ok(item);
    }
    let results = run_checks(&statement);
    item.outcome = match store.ingest(&sha, &statement, &results, &source, Some(received), now)? {
        Ingested::New => {
            item.statement_id = Some(sha);
            Outcome::New
        }
        Ingested::AlreadyStored { .. } => Outcome::Duplicate,
    };
    Ok(item)
}

#[derive(Debug)]
pub enum SyncError {
    Gmail(GmailError),
    Store(anyhow::Error),
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SyncError::Gmail(e) => e.fmt(f),
            SyncError::Store(e) => write!(f, "store: {e:#}"),
        }
    }
}

impl From<GmailError> for SyncError {
    fn from(e: GmailError) -> Self {
        SyncError::Gmail(e)
    }
}

impl From<anyhow::Error> for SyncError {
    fn from(e: anyhow::Error) -> Self {
        SyncError::Store(e)
    }
}

#[cfg(test)]
pub mod fake {
    use std::cell::RefCell;

    use super::*;
    use crate::gmail::Attachment;

    /// An in-memory mailbox. Each message has a subject, a snippet and PDF attachments. Alert
    /// messages have a body text instead, and only the alert query finds them.
    #[derive(Default)]
    pub struct FakeMailbox {
        pub messages: Vec<(Meta, Vec<Vec<u8>>)>,
        pub alerts: Vec<(Meta, String)>,
        pub queries: RefCell<Vec<String>>,
        /// Message ids whose PDFs or bodies were fetched, in order.
        pub fetched: RefCell<Vec<String>>,
        pub fail_sign_in: bool,
    }

    impl Mailbox for FakeMailbox {
        fn search(&self, q: &str) -> Result<Vec<String>, GmailError> {
            if self.fail_sign_in {
                return Err(GmailError::SignIn("token refresh refused: invalid_grant".into()));
            }
            self.queries.borrow_mut().push(q.to_string());
            if q.starts_with(gmail::ALERT_QUERY) {
                return Ok(self.alerts.iter().map(|(m, _)| m.id.clone()).collect());
            }
            let statements = q.contains("credit card statement");
            Ok(self
                .messages
                .iter()
                .filter(|(m, pdfs)| {
                    if statements {
                        !pdfs.is_empty()
                    } else {
                        pdfs.is_empty() && q.contains(if m.subject.contains("ICICI") { "ICICI" } else { "cred" })
                    }
                })
                .map(|(m, _)| m.id.clone())
                .collect())
        }

        fn meta(&self, id: &str) -> Result<Meta, GmailError> {
            let messages = self.messages.iter().map(|(m, _)| m);
            Ok(messages.chain(self.alerts.iter().map(|(m, _)| m)).find(|m| m.id == id).unwrap().clone())
        }

        fn pdfs(&self, id: &str) -> Result<Vec<Attachment>, GmailError> {
            self.fetched.borrow_mut().push(id.to_string());
            let (_, pdfs) = self.messages.iter().find(|(m, _)| m.id == id).unwrap();
            Ok(pdfs.iter().map(|b| Attachment { filename: "s.pdf".into(), bytes: b.clone() }).collect())
        }

        fn body_text(&self, id: &str) -> Result<String, GmailError> {
            self.fetched.borrow_mut().push(id.to_string());
            Ok(self.alerts.iter().find(|(m, _)| m.id == id).unwrap().1.clone())
        }
    }

    pub fn meta(id: &str, ms: i64, subject: &str, snippet: &str) -> Meta {
        Meta {
            id: id.into(),
            internal_date_ms: ms,
            from: "bank@example.com".into(),
            subject: subject.into(),
            snippet: snippet.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::*;
    use super::*;
    use crate::checks::fixtures::d;

    fn now() -> NaiveDateTime {
        d(2026, 12, 12).and_hms_opt(9, 0, 0).unwrap()
    }

    fn mailbox() -> FakeMailbox {
        FakeMailbox {
            messages: vec![
                (
                    meta("s1", 1_700_000_000_000, "ICICI Bank Credit Card Statement for the period", ""),
                    vec![b"not a pdf".to_vec()],
                ),
                (
                    meta(
                        "p1",
                        1_765_000_000_000,
                        "Payment received on your ICICI Bank Credit Card.",
                        "We have received payment of INR 250.75 on your ICICI Bank Credit Card account 4073 XXXX XXXX 3333 on 30-Nov-2026.",
                    ),
                    vec![],
                ),
            ],
            ..FakeMailbox::default()
        }
    }

    #[test]
    fn unreadable_pdf_is_recorded_unparsed_with_reason_not_crashed_on() {
        let mut store = Store::open_in_memory().unwrap();
        let report = sync(&mut store, &mailbox(), &[], false, now()).unwrap();
        assert_eq!(report.items.len(), 1);
        assert!(matches!(&report.items[0].outcome, Outcome::Unparsed(r) if r.starts_with("not a readable PDF")));
        assert_eq!(report.items[0].bank, Some(Bank::Icici));
        let docs = store.unparsed().unwrap();
        assert_eq!(docs.len(), 1);
        assert_eq!(report.payments.len(), 1);
        assert_eq!(store.payment_events().unwrap()[0].amount, 25075);
    }

    #[test]
    fn second_sync_is_incremental_and_skips_known_messages() {
        let mut store = Store::open_in_memory().unwrap();
        let mb = mailbox();
        sync(&mut store, &mb, &[], false, now()).unwrap();
        let again = sync(&mut store, &mb, &[], false, now()).unwrap();
        assert_eq!((again.messages, again.messages_skipped, again.items.len(), again.payments.len()), (1, 1, 0, 0));
        let queries = mb.queries.borrow();
        assert_eq!(queries[0], gmail::STATEMENT_QUERY);
        assert_eq!(
            queries[4],
            format!("{} after:{}", gmail::STATEMENT_QUERY, (1_700_000_000_000 - CURSOR_OVERLAP_MS) / 1000)
        );
        assert_eq!(store.unparsed().unwrap().len(), 1);
    }

    fn alert_mailbox() -> FakeMailbox {
        FakeMailbox {
            alerts: vec![
                (
                    meta("a1", 1_765_500_000_000, "Transaction alert for your ICICI Bank Credit Card", ""),
                    "Your ICICI Bank Credit Card XX3333 has been used for a transaction of INR 2,150.00 on \
                     Dec 12, 2026 at 14:05:00. Info: SHOP."
                        .into(),
                ),
                (
                    meta("a2", 1_765_600_000_000, "Your Axis Bank Credit Card is ready for Apple Pay", ""),
                    "Add your card to Wallet.".into(),
                ),
            ],
            ..FakeMailbox::default()
        }
    }

    #[test]
    fn alerts_are_stored_once_and_searched_from_their_own_cursor() {
        let mut store = Store::open_in_memory().unwrap();
        let mb = alert_mailbox();
        let report = sync(&mut store, &mb, &[], false, now()).unwrap();
        assert_eq!((report.alert_messages, report.alerts.len(), report.alerts_skipped), (2, 1, 1));
        assert_eq!(store.alerts().unwrap(), report.alerts);
        assert_eq!(store.alerts().unwrap()[0].amount, 215000);
        assert!(store.gmail_message_seen("a2").unwrap());

        let again = sync(&mut store, &mb, &[], false, now()).unwrap();
        assert_eq!((again.alert_messages, again.alerts.len(), again.alerts_skipped), (0, 0, 0));
        let queries = mb.queries.borrow();
        let alert_queries: Vec<&String> = queries.iter().filter(|q| q.starts_with(gmail::ALERT_QUERY)).collect();
        assert_eq!(alert_queries[0], &format!("{} newer_than:120d", gmail::ALERT_QUERY));
        assert_eq!(alert_queries[1], &after(gmail::ALERT_QUERY, 1_765_600_000_000));
        assert_eq!(store.get_state(STATEMENT_CURSOR).unwrap(), None);
    }

    #[test]
    fn alert_limit_backfill_reads_the_newest_stored_alert_once() {
        let mut store = Store::open_in_memory().unwrap();
        let body = "Your ICICI Bank Credit Card XX3333 has been used for a transaction of INR 2,150.00 on \
                    Dec 12, 2026 at 14:05:00. Info: SHOP. The Available Credit Limit on your card is INR 50,000.00";
        let mut stored = alerts::parse("a1", "Transaction alert for your ICICI Bank Credit Card", body).unwrap();
        stored.available = None;
        store.record_alert(&stored, 1).unwrap();
        store.record_gmail_message("a1", "alert", 1, now()).unwrap();
        let mb = FakeMailbox {
            alerts: vec![(meta("a1", 1, "Transaction alert for your ICICI Bank Credit Card", ""), body.into())],
            ..FakeMailbox::default()
        };
        let report = sync(&mut store, &mb, &[], false, now()).unwrap();
        assert_eq!(report.alert_limits_backfilled, 1);
        assert_eq!(store.alerts().unwrap()[0].available, Some(5000000));
        sync(&mut store, &mb, &[], false, now()).unwrap();
        assert_eq!(*mb.fetched.borrow(), ["a1"]);
    }

    #[test]
    fn dry_run_reads_alerts_but_stores_none() {
        let mut store = Store::open_in_memory().unwrap();
        let report = sync(&mut store, &alert_mailbox(), &[], true, now()).unwrap();
        assert_eq!(report.alerts.len(), 1);
        assert!(store.alerts().unwrap().is_empty());
        assert!(!store.gmail_message_seen("a1").unwrap());
        assert_eq!(store.get_state(ALERT_CURSOR).unwrap(), None);
    }

    #[test]
    fn limit_backfill_reads_each_stored_pdf_once_and_then_never_again() {
        let mut store = Store::open_in_memory().unwrap();
        let s = crate::checks::fixtures::S::default().build();
        let sha = sha256_hex(b"not a pdf");
        store.ingest(&sha, &s, &[], "gmail:s1", None, now()).unwrap();
        let mb = mailbox();
        let report = sync(&mut store, &mb, &[], false, now()).unwrap();
        assert_eq!(report.limits_backfilled, 0, "the PDF does not parse, so its limits stay unknown");
        assert_eq!(store.get_state(STATEMENT_LIMITS_BACKFILLED).unwrap().as_deref(), Some("done"));
        assert_eq!(*mb.fetched.borrow(), ["s1", "s1"], "once as new mail, once for the backfill");
        sync(&mut store, &mb, &[], false, now()).unwrap();
        assert_eq!(mb.fetched.borrow().len(), 2);
    }

    #[test]
    fn dry_run_writes_nothing() {
        let mut store = Store::open_in_memory().unwrap();
        let report = sync(&mut store, &mailbox(), &[], true, now()).unwrap();
        assert_eq!(report.items.len(), 1);
        assert!(store.unparsed().unwrap().is_empty());
        assert!(store.payment_events().unwrap().is_empty());
        assert_eq!(store.get_state(STATEMENT_CURSOR).unwrap(), None);
    }
}
