//! Workflows shared by the CLI and the server: ingest files, sync Gmail, send pending card events.

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};
use serde_json::Value;

use crate::cards::Registry;
use crate::checks::{CheckResult, run_checks};
use crate::gmail::{GmailError, Mailbox};
use crate::model::Statement;
use crate::notify::{self, Notifier, NotifyError, Planned, Webhook};
use crate::payments;
use crate::pdf::{self, sha256_hex};
use crate::store::{Ingested, Store};
use crate::sync::{self, Report, SyncError};
use crate::{parsers, views};

pub const DEFAULT_PORT: u16 = 7733;

#[derive(Clone)]
pub struct Ctx {
    pub db_path: PathBuf,
    pub registry: Registry,
    pub base_url: String,
}

impl Ctx {
    pub fn open_store(&self) -> anyhow::Result<Store> {
        let mut store = Store::open(&self.db_path)?;
        store.sync_cards(&self.registry)?;
        Ok(store)
    }
}

/// Reads the webhook from the Keychain only when a message is actually sent.
#[derive(Default)]
pub struct KeychainWebhook(OnceCell<Webhook>);

impl Notifier for KeychainWebhook {
    fn send(&self, payload: &Value) -> Result<(), NotifyError> {
        if self.0.get().is_none() {
            let _ = self.0.set(Webhook::from_keychain()?);
        }
        self.0.get().expect("set above").send(payload)
    }
}

pub struct IngestRow {
    pub file: String,
    pub statement: Statement,
    pub checks: Vec<CheckResult>,
    pub new: bool,
}

/// Unlock, parse, check and store each file. Failures are reported per file, never fatal.
pub fn ingest_paths(
    store: &mut Store,
    paths: &[PathBuf],
    passwords: &[String],
    now: NaiveDateTime,
) -> (Vec<IngestRow>, Vec<String>) {
    let (mut rows, mut errors) = (Vec::new(), Vec::new());
    for path in paths {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        match ingest_one(store, path, &name, passwords, now) {
            Ok(row) => rows.push(row),
            Err(e) => errors.push(format!("{name}: {e:#}")),
        }
    }
    (rows, errors)
}

fn ingest_one(
    store: &mut Store,
    path: &Path,
    name: &str,
    passwords: &[String],
    now: NaiveDateTime,
) -> anyhow::Result<IngestRow> {
    let bytes = std::fs::read(path)?;
    let (bank, text) = pdf::pdf_text(&bytes, passwords)?;
    let statement = parsers::parse(bank, &text)?;
    let checks = run_checks(&statement);
    let sha = sha256_hex(&bytes);
    let new = store.ingest(&sha, &statement, &checks, &format!("file:{name}"), None, now)? == Ingested::New;
    Ok(IngestRow { file: name.to_string(), statement, checks, new })
}

pub const GMAIL_OK: &str = "gmail_ok";
pub const LAST_GMAIL_SYNC: &str = "last_gmail_sync";
const GMAIL_ALERT_SENT: &str = "gmail_alert_sent";

pub enum SyncOutcome {
    Synced {
        report: Report,
        newly_paid: Vec<(String, &'static str)>,
    },
    /// The Gmail sign-in is missing or expired. `alerted` is true when the grey embed went out now.
    SignedOut {
        why: String,
        alerted: bool,
    },
    Failed(String),
}

/// One alert per expiry: the grey embed is sent once, and re-armed by the next good sync.
fn signed_out(store: &Store, notifier: Option<&dyn Notifier>, why: String, now: DateTime<Local>) -> SyncOutcome {
    let _ = store.set_state(GMAIL_OK, "false");
    let already = store.get_state(GMAIL_ALERT_SENT).ok().flatten().as_deref() == Some("1");
    let mut alerted = false;
    if let (Some(n), false) = (notifier, already)
        && n.send(&notify::payload(notify::gmail_expired_embed(now))).is_ok()
    {
        let _ = store.set_state(GMAIL_ALERT_SENT, "1");
        alerted = true;
    }
    SyncOutcome::SignedOut { why, alerted }
}

pub fn run_sync(
    store: &mut Store,
    connect: impl FnOnce() -> Result<Box<dyn Mailbox>, GmailError>,
    passwords: &[String],
    notifier: Option<&dyn Notifier>,
    dry_run: bool,
    now: DateTime<Local>,
) -> SyncOutcome {
    let mailbox = match connect() {
        Ok(m) => m,
        Err(GmailError::SignIn(why)) if !dry_run => return signed_out(store, notifier, why, now),
        Err(e) => return SyncOutcome::Failed(e.to_string()),
    };
    match sync::sync(store, mailbox.as_ref(), passwords, dry_run, now.naive_local()) {
        Ok(report) if dry_run => SyncOutcome::Synced { report, newly_paid: Vec::new() },
        Ok(report) => {
            let result = (|| -> anyhow::Result<Vec<(String, &'static str)>> {
                store.set_state(GMAIL_OK, "true")?;
                store.set_state(GMAIL_ALERT_SENT, "0")?;
                store.set_state(LAST_GMAIL_SYNC, &now.to_rfc3339())?;
                payments::reconcile(store, now.naive_local())
            })();
            match result {
                Ok(newly_paid) => SyncOutcome::Synced { report, newly_paid },
                Err(e) => SyncOutcome::Failed(format!("{e:#}")),
            }
        }
        Err(SyncError::Gmail(GmailError::SignIn(why))) if !dry_run => signed_out(store, notifier, why, now),
        Err(e) => SyncOutcome::Failed(e.to_string()),
    }
}

pub fn gmail_state(store: &Store) -> views::SyncState {
    views::SyncState {
        last_gmail_sync: store.get_state(LAST_GMAIL_SYNC).ok().flatten(),
        gmail_ok: store.get_state(GMAIL_OK).ok().flatten().as_deref() != Some("false"),
    }
}

pub struct Sent {
    pub planned: Planned,
    pub result: Result<bool, String>,
}

/// Send every pending card event. Stops at the first failed send so a broken webhook is not
/// hammered; the rest go out on the next run.
pub fn send_pending(
    store: &Store,
    registry: &Registry,
    notifier: &dyn Notifier,
    today: NaiveDate,
    now: DateTime<Local>,
    base_url: &str,
    dry_run: bool,
) -> anyhow::Result<Vec<Sent>> {
    let mut out = Vec::new();
    for planned in notify::plan(store, registry, today, now, base_url)? {
        if dry_run {
            out.push(Sent { planned, result: Ok(false) });
            continue;
        }
        let result = notify::send_once(store, notifier, &planned, now.naive_local()).map_err(|e| format!("{e:#}"));
        let failed = result.is_err();
        out.push(Sent { planned, result });
        if failed {
            break;
        }
    }
    Ok(out)
}

/// The daily job: sync Gmail, then send card events. Safe to run any number of times.
pub fn daily(
    ctx: &Ctx,
    connect: impl FnOnce() -> Result<Box<dyn Mailbox>, GmailError>,
    notifier: &dyn Notifier,
    now: DateTime<Local>,
) -> anyhow::Result<String> {
    let mut store = ctx.open_store()?;
    let sync = match run_sync(&mut store, connect, &pdf::keychain_passwords(), Some(notifier), false, now) {
        SyncOutcome::Synced { report, newly_paid } => format!(
            "sync: {} new statements, {} payment receipts, {} newly paid, {} new alerts",
            report.new_statement_ids().len(),
            report.payments.len(),
            newly_paid.len(),
            report.alerts.len()
        ),
        SyncOutcome::SignedOut { why, alerted } => format!("sync: signed out ({why}); alert sent: {alerted}"),
        SyncOutcome::Failed(e) => format!("sync failed: {e}"),
    };
    let sent = send_pending(&store, &ctx.registry, notifier, now.date_naive(), now, &ctx.base_url, false)?;
    let ok = sent.iter().filter(|s| s.result == Ok(true)).count();
    let failed: Vec<&str> = sent.iter().filter_map(|s| s.result.as_ref().err().map(String::as_str)).collect();
    Ok(format!(
        "{sync}; discord: {ok} sent{}",
        if failed.is_empty() { String::new() } else { format!(", failed: {}", failed.join("; ")) }
    ))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;
    use crate::notify::fake::Recorder;
    use crate::sync::fake::FakeMailbox;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 12, 9, 0, 0).unwrap()
    }

    fn signed_out_box() -> Result<Box<dyn Mailbox>, GmailError> {
        Err(GmailError::SignIn("token refresh refused: invalid_grant".into()))
    }

    #[test]
    fn expired_sign_in_alerts_once_and_rearms_after_a_good_sync() {
        let mut store = Store::open_in_memory().unwrap();
        let rec = Recorder::default();
        for _ in 0..3 {
            let outcome = run_sync(&mut store, signed_out_box, &[], Some(&rec), false, now());
            assert!(matches!(outcome, SyncOutcome::SignedOut { .. }));
        }
        assert_eq!(rec.sent.borrow().len(), 1);
        assert_eq!(rec.sent.borrow()[0]["embeds"][0]["color"], notify::GREY);
        assert!(!gmail_state(&store).gmail_ok);

        let ok = run_sync(&mut store, || Ok(Box::new(FakeMailbox::default())), &[], Some(&rec), false, now());
        assert!(matches!(ok, SyncOutcome::Synced { .. }));
        assert!(gmail_state(&store).gmail_ok);
        run_sync(&mut store, signed_out_box, &[], Some(&rec), false, now());
        assert_eq!(rec.sent.borrow().len(), 2);
    }

    #[test]
    fn revoked_token_mid_sync_is_handled_like_an_expired_one() {
        let mut store = Store::open_in_memory().unwrap();
        let rec = Recorder::default();
        let failing = || Ok(Box::new(FakeMailbox { fail_sign_in: true, ..FakeMailbox::default() }) as Box<dyn Mailbox>);
        assert!(matches!(
            run_sync(&mut store, failing, &[], Some(&rec), false, now()),
            SyncOutcome::SignedOut { alerted: true, .. }
        ));
    }

    #[test]
    fn failed_alert_is_retried_next_run() {
        let mut store = Store::open_in_memory().unwrap();
        let rec = Recorder::default();
        *rec.fail.borrow_mut() = true;
        run_sync(&mut store, signed_out_box, &[], Some(&rec), false, now());
        *rec.fail.borrow_mut() = false;
        run_sync(&mut store, signed_out_box, &[], Some(&rec), false, now());
        assert_eq!(rec.sent.borrow().len(), 1);
    }
}
