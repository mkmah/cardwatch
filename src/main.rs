use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use chrono::{Local, NaiveDate};
use clap::{Parser, Subcommand};

use cardwatch::app::{self, Ctx, DEFAULT_PORT, KeychainWebhook, SyncOutcome};
use cardwatch::cards::Registry;
use cardwatch::checks::{CheckResult, Status};
use cardwatch::gmail::{self, Mailbox};
use cardwatch::model::{Bank, format_inr};
use cardwatch::server::{self, AppState};
use cardwatch::store::{Store, default_db_path};
use cardwatch::sync::Outcome;
use cardwatch::{agent, http, pdf, views};

/// Verify credit card statements and remind before due dates.
#[derive(Parser)]
#[command(name = "cardwatch", version)]
struct Cli {
    /// SQLite database [default: ~/Library/Application Support/cardwatch/cardwatch.db]
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    /// Card registry [default: the cards.toml built into the binary]
    #[arg(long, global = true)]
    cards: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the dashboard and API on 127.0.0.1 and run the daily sync and reminders
    Serve {
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Serve only: no sync or reminders at startup or 09:00
        #[arg(long)]
        no_schedule: bool,
    },
    /// Sign in to Gmail (read-only) and store the refresh token in the Keychain
    Login,
    /// Fetch statement PDFs and payment receipts from Gmail and ingest them
    Sync {
        /// Read mail and parse PDFs, but write nothing
        #[arg(long)]
        dry_run: bool,
        #[arg(long, hide = true)]
        save_unparsed: Option<PathBuf>,
    },
    /// Unlock, parse, check and store statement PDFs
    Ingest {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Do not send Discord messages
        #[arg(long)]
        no_notify: bool,
    },
    /// Send due reminders and other pending card events to Discord
    Remind {
        /// Act as if today were YYYY-MM-DD
        #[arg(long)]
        today: Option<NaiveDate>,
        /// Print what would be sent without sending
        #[arg(long)]
        dry_run: bool,
    },
    /// Mark a card's latest statement (or the one on --statement) paid
    Paid {
        card_id: String,
        /// Statement date YYYY-MM-DD
        #[arg(long)]
        statement: Option<NaiveDate>,
    },
    /// Each card's latest statement
    Status,
    /// Install a launchd agent that runs `cardwatch serve` at login
    InstallAgent {
        /// Write the plist without loading it
        #[arg(long)]
        no_load: bool,
    },
    /// Print a PDF's extracted text (for parser work; contains statement data)
    #[command(hide = true)]
    Text { path: PathBuf },
}

/// Python-compatible plain table: columns padded by character count, trailing spaces trimmed.
fn table(header: &[&str], rows: &[Vec<String>]) -> String {
    let all: Vec<Vec<String>> =
        std::iter::once(header.iter().map(|h| h.to_string()).collect()).chain(rows.iter().cloned()).collect();
    let widths: Vec<usize> =
        (0..header.len()).map(|i| all.iter().map(|r| r[i].chars().count()).max().unwrap_or(0)).collect();
    all.iter()
        .map(|r| {
            let line: Vec<String> =
                r.iter().zip(&widths).map(|(c, w)| format!("{c}{}", " ".repeat(w - c.chars().count()))).collect();
            line.join("  ").trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn check_summary(results: &[CheckResult]) -> String {
    let flagged: Vec<String> = results
        .iter()
        .filter(|r| r.status != Status::Pass)
        .map(|r| format!("{} {}", r.status.as_str().to_uppercase(), r.id))
        .collect();
    if flagged.is_empty() { "all PASS".into() } else { flagged.join(", ") }
}

fn date(d: NaiveDate) -> String {
    d.format("%d %b %Y").to_string()
}

/// `ICICI Voyager ••3333, ••4444`, as the CLI has always printed it.
fn cli_label(registry: &Registry, bank: Bank, last4s: &[String], product: &str) -> String {
    let name = last4s.iter().find_map(|l| registry.find(bank, l)).map_or(product, |c| c.product.as_str());
    let digits: Vec<String> = last4s.iter().map(|l| format!("••{l}")).collect();
    format!("{name} {}", digits.join(", "))
}

fn connect_gmail() -> Result<Box<dyn Mailbox>, gmail::GmailError> {
    Ok(Box::new(gmail::Gmail::connect(http::agent())?))
}

fn print_sent(sent: &[app::Sent], dry_run: bool) -> bool {
    let mut ok = true;
    for s in sent {
        match (&s.result, dry_run) {
            (_, true) => println!("[dry run] {}", s.planned.summary),
            (Ok(_), _) => println!("sent {}", s.planned.summary),
            (Err(e), _) => {
                eprintln!("{}: {e}", s.planned.summary);
                ok = false;
            }
        }
    }
    ok
}

fn run(cli: Cli) -> anyhow::Result<bool> {
    let registry = Registry::load(cli.cards.as_deref())?;
    let ctx = Ctx {
        db_path: cli.db.unwrap_or_else(default_db_path),
        registry,
        base_url: format!("http://127.0.0.1:{DEFAULT_PORT}"),
    };
    let now = Local::now();
    match cli.command {
        Command::Login => {
            gmail::login()?;
            Ok(true)
        }
        Command::Text { path } => {
            print!("{}", pdf::extract_text(&std::fs::read(path)?, &pdf::keychain_passwords())?);
            Ok(true)
        }
        Command::InstallAgent { no_load } => {
            let mut extra = Vec::new();
            if ctx.db_path != default_db_path() {
                extra.extend(["--db".to_string(), ctx.db_path.display().to_string()]);
            }
            let installed = agent::install(&extra, !no_load)?;
            println!(
                "{} {}{}",
                if installed.loaded { "Installed and loaded" } else { "Wrote" },
                installed.plist_path.display(),
                if installed.loaded { "; logs in ~/Library/Logs/cardwatch" } else { "" }
            );
            Ok(true)
        }
        Command::Serve { port, no_schedule } => {
            let store = ctx.open_store()?;
            let state = Arc::new(AppState {
                ctx: Ctx { base_url: format!("http://127.0.0.1:{port}"), ..ctx },
                port,
                store: Mutex::new(store),
                today: || Local::now().date_naive(),
                connect: Arc::new(connect_gmail),
                notifier: Arc::new(|| Box::new(KeychainWebhook::default())),
                sync_lock: tokio::sync::Mutex::new(()),
            });
            server::serve(state, !no_schedule)?;
            Ok(true)
        }
        Command::Ingest { paths, no_notify } => {
            let mut store = ctx.open_store()?;
            let (rows, errors) = app::ingest_paths(&mut store, &paths, &pdf::keychain_passwords(), now.naive_local());
            for e in &errors {
                eprintln!("{e}");
            }
            let table_rows: Vec<Vec<String>> = rows
                .iter()
                .map(|r| {
                    let s = &r.statement;
                    vec![
                        r.file.clone(),
                        cli_label(&ctx.registry, s.bank, &s.card_last4s, &s.product),
                        date(s.statement_date),
                        format_inr(s.summary.total_due),
                        date(s.due_date),
                        if r.new { "new" } else { "already stored" }.into(),
                        check_summary(&r.checks),
                    ]
                })
                .collect();
            if !table_rows.is_empty() {
                println!(
                    "{}",
                    table(&["FILE", "CARD", "STATEMENT", "TOTAL DUE", "DUE", "STORED", "CHECKS"], &table_rows)
                );
            }
            let mut ok = errors.is_empty();
            if !no_notify {
                let notifier = KeychainWebhook::default();
                let sent =
                    app::send_pending(&store, &ctx.registry, &notifier, now.date_naive(), now, &ctx.base_url, false)?;
                ok &= print_sent(&sent, false);
            }
            Ok(ok)
        }
        Command::Remind { today, dry_run } => {
            let store = ctx.open_store()?;
            let today = today.unwrap_or(now.date_naive());
            let notifier = KeychainWebhook::default();
            let sent = app::send_pending(&store, &ctx.registry, &notifier, today, now, &ctx.base_url, dry_run)?;
            if sent.is_empty() {
                println!("No reminders due on {}.", date(today));
            }
            Ok(print_sent(&sent, dry_run))
        }
        Command::Paid { card_id, statement } => {
            let store = ctx.open_store()?;
            let s = store.card_statement(&ctx.registry, &card_id, statement)?;
            store.mark_paid(&s.id, now.date_naive(), "manual", now.naive_local())?;
            println!("Marked {card_id} statement of {} paid.", date(s.statement_date));
            Ok(true)
        }
        Command::Status => {
            let store = ctx.open_store()?;
            let statements = store.statements()?;
            let latest = views::latest_per_card(&statements, &ctx.registry);
            let rows: Vec<Vec<String>> = latest
                .iter()
                .filter_map(|(c, s)| s.map(|s| (c, s)))
                .map(|(c, s)| {
                    vec![
                        c.id.clone(),
                        format!("{} ••{}", c.product, c.last4.as_deref().unwrap_or("")),
                        date(s.statement_date),
                        format_inr(s.summary.total_due),
                        format_inr(s.summary.minimum_due),
                        date(s.due_date),
                        if s.paid_on.is_some() { "yes" } else { "no" }.into(),
                        check_summary(&s.checks),
                    ]
                })
                .collect();
            if !rows.is_empty() {
                println!(
                    "{}",
                    table(&["CARD", "PRODUCT", "STATEMENT", "TOTAL DUE", "MIN DUE", "DUE", "PAID", "CHECKS"], &rows)
                );
            }
            let missing: Vec<&str> =
                latest.iter().filter(|(c, s)| s.is_none() && c.active).map(|(c, _)| c.id.as_str()).collect();
            if !missing.is_empty() {
                println!("\nNo statement yet: {}", missing.join(", "));
            }
            let gmail = app::gmail_state(&store);
            if !gmail.gmail_ok {
                println!("\nGmail sign-in needed: run `cardwatch login`.");
            }
            Ok(true)
        }
        Command::Sync { dry_run, save_unparsed } => {
            let mut store = if dry_run { Store::open(&ctx.db_path)? } else { ctx.open_store()? };
            let passwords = pdf::keychain_passwords();
            let notifier = KeychainWebhook::default();
            let outcome = match save_unparsed {
                Some(dir) => {
                    let mailbox = connect_gmail()?;
                    let report = cardwatch::sync::sync_saving(
                        &mut store,
                        mailbox.as_ref(),
                        &passwords,
                        dry_run,
                        now.naive_local(),
                        Some(&dir),
                    )
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                    SyncOutcome::Synced { report, newly_paid: Vec::new() }
                }
                None => app::run_sync(
                    &mut store,
                    connect_gmail,
                    &passwords,
                    (!dry_run).then_some(&notifier as _),
                    dry_run,
                    now,
                ),
            };
            match outcome {
                SyncOutcome::Synced { report, newly_paid } => {
                    print_sync_report(&report, dry_run);
                    if !newly_paid.is_empty() {
                        println!("Marked paid: {} statement(s)", newly_paid.len());
                    }
                    Ok(true)
                }
                SyncOutcome::SignedOut { why, alerted } => {
                    eprintln!(
                        "Gmail sign-in needed ({why}); run `cardwatch login`.{}",
                        if alerted { " Discord alerted." } else { "" }
                    );
                    Ok(false)
                }
                SyncOutcome::Failed(e) => {
                    eprintln!("sync failed: {e}");
                    Ok(false)
                }
            }
        }
    }
}

fn print_sync_report(report: &cardwatch::sync::Report, dry_run: bool) {
    let verb = if dry_run { "would ingest" } else { "ingested" };
    let mut counts: BTreeMap<(String, i32), [usize; 4]> = BTreeMap::new();
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for i in &report.items {
        let slot = match &i.outcome {
            Outcome::New => 0,
            Outcome::Duplicate => 1,
            Outcome::Known => 2,
            Outcome::Unparsed(r) => {
                *reasons.entry(r.clone()).or_default() += 1;
                3
            }
        };
        counts.entry((i.bank.map_or("unknown".into(), |b| b.to_string()), i.year)).or_default()[slot] += 1;
    }
    let rows: Vec<Vec<String>> = counts
        .iter()
        .map(|((bank, year), c)| {
            vec![bank.clone(), year.to_string(), c[0].to_string(), c[1].to_string(), c[2].to_string(), c[3].to_string()]
        })
        .collect();
    println!(
        "Gmail: {} statement message(s), {} already synced; {} PDF(s); {} payment receipt(s).",
        report.messages,
        report.messages_skipped,
        report.items.len(),
        report.payments.len()
    );
    println!(
        "Alerts: {} message(s) fetched, {} parsed, {} skipped.",
        report.alert_messages,
        report.alerts.len(),
        report.alerts_skipped
    );
    if report.limits_backfilled > 0 {
        println!("Credit limits read again from {} stored statement(s).", report.limits_backfilled);
    }
    if report.alert_limits_backfilled > 0 {
        println!("Available limits read again from {} stored alert(s).", report.alert_limits_backfilled);
    }
    if !rows.is_empty() {
        println!("{}", table(&["BANK", "YEAR", verb.to_uppercase().as_str(), "DUPLICATE", "KNOWN", "UNPARSED"], &rows));
    }
    for (reason, n) in &reasons {
        println!("unparsed x{n}: {reason}");
    }
    for e in &report.errors {
        println!("warning: {e}");
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("cardwatch: {e:#}");
            ExitCode::FAILURE
        }
    }
}
