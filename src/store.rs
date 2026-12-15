//! SQLite store. Every write is one transaction, and every write converges: running it twice
//! leaves the same database as running it once.

use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::alerts::{Alert, Channel};
use crate::cards::Registry;
use crate::categorize;
use crate::checks::{CheckResult, Status};
use crate::model::{Bank, Direction, Limits, Paise, Reward, RewardSummary, RewardUnit, Statement, Summary, TxnKind};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS cards (
    id TEXT PRIMARY KEY,
    bank TEXT NOT NULL,
    product TEXT NOT NULL,
    last4 TEXT,
    reward_unit TEXT NOT NULL,
    active INTEGER NOT NULL,
    color TEXT NOT NULL,
    point_value_paise INTEGER NOT NULL,
    position INTEGER NOT NULL,
    UNIQUE (bank, last4)
);
CREATE TABLE IF NOT EXISTS statements (
    id TEXT PRIMARY KEY,  -- sha256 of the source PDF
    bank TEXT NOT NULL,
    product TEXT NOT NULL,
    card_last4s TEXT NOT NULL,
    statement_date TEXT NOT NULL,
    period_start TEXT NOT NULL,
    period_end TEXT NOT NULL,
    due_date TEXT NOT NULL,
    previous_balance INTEGER NOT NULL,
    payments_and_credits INTEGER NOT NULL,
    purchases_and_debits INTEGER NOT NULL,
    finance_charges INTEGER NOT NULL,
    total_due INTEGER NOT NULL,
    minimum_due INTEGER NOT NULL,
    rewards_earned INTEGER,
    rewards_unit TEXT,
    rewards_bonus INTEGER,
    rewards_stated INTEGER,
    source TEXT NOT NULL,
    ingested_at TEXT NOT NULL,
    UNIQUE (bank, card_last4s, statement_date)
);
CREATE TABLE IF NOT EXISTS statement_cards (
    statement_id TEXT NOT NULL REFERENCES statements (id),
    card_last4 TEXT NOT NULL,
    PRIMARY KEY (statement_id, card_last4)
);
CREATE TABLE IF NOT EXISTS txns (
    id INTEGER PRIMARY KEY,
    statement_id TEXT NOT NULL REFERENCES statements (id),
    seq INTEGER NOT NULL,
    date TEXT NOT NULL,
    description TEXT NOT NULL,
    merchant TEXT NOT NULL,
    category TEXT NOT NULL,
    amount INTEGER NOT NULL,
    direction TEXT NOT NULL,
    kind TEXT NOT NULL,
    card_last4 TEXT NOT NULL,
    reward_amount INTEGER,
    reward_unit TEXT,
    UNIQUE (statement_id, seq)
);
CREATE INDEX IF NOT EXISTS txns_merchant ON txns (merchant);
CREATE INDEX IF NOT EXISTS txns_date ON txns (date);
CREATE TABLE IF NOT EXISTS check_results (
    statement_id TEXT NOT NULL REFERENCES statements (id),
    seq INTEGER NOT NULL,
    check_id TEXT NOT NULL,
    status TEXT NOT NULL,
    message TEXT NOT NULL,
    PRIMARY KEY (statement_id, check_id)
);
CREATE TABLE IF NOT EXISTS notifications (
    statement_id TEXT NOT NULL REFERENCES statements (id),
    kind TEXT NOT NULL,
    sent_at TEXT NOT NULL,
    UNIQUE (statement_id, kind)
);
CREATE TABLE IF NOT EXISTS payments (
    statement_id TEXT PRIMARY KEY REFERENCES statements (id),
    paid_on TEXT NOT NULL,
    source TEXT NOT NULL,
    marked_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS merchant_categories (
    merchant TEXT PRIMARY KEY,
    category TEXT NOT NULL
);
-- Every PDF seen, whether it became a statement or not, so a sync never retries a known file.
CREATE TABLE IF NOT EXISTS documents (
    sha256 TEXT PRIMARY KEY,
    status TEXT NOT NULL CHECK (status IN ('ingested', 'duplicate', 'unparsed')),
    statement_id TEXT,
    bank TEXT,
    reason TEXT,
    source TEXT NOT NULL,
    received_on TEXT,
    seen_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS gmail_messages (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    internal_date INTEGER NOT NULL,
    processed_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS payment_events (
    id TEXT PRIMARY KEY,  -- source:gmail message id
    source TEXT NOT NULL,
    bank TEXT NOT NULL,
    card_last4 TEXT NOT NULL,
    amount INTEGER NOT NULL,
    paid_on TEXT NOT NULL
);
-- One row per bank alert email, stored raw. Matching to statement rows happens at read time.
CREATE TABLE IF NOT EXISTS alert_txns (
    id TEXT PRIMARY KEY,  -- gmail message id
    bank TEXT NOT NULL,
    card_last4 TEXT NOT NULL,
    date TEXT NOT NULL,
    time TEXT,
    amount INTEGER NOT NULL,
    merchant TEXT NOT NULL,
    channel TEXT NOT NULL CHECK (channel IN ('card', 'upi')),
    received_ms INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
-- Unusual-activity messages sent to Discord, one row per (alert, kind). sent_at is 'seeded' for
-- events the data already held when the table was created.
CREATE TABLE IF NOT EXISTS activity_notifications (
    alert_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    sent_at TEXT NOT NULL,
    PRIMARY KEY (alert_id, kind)
);
"#;

/// Set when activity_notifications is created, until the events already in the data are seeded.
pub const ACTIVITY_SEED_PENDING: &str = "activity_seed_pending";

/// Columns added after their table first shipped, as (table, column, type). Each is added once,
/// to a new database and to an older one alike, after SCHEMA has run.
const ADDED_COLUMNS: [(&str, &str, &str); 3] = [
    ("statements", "limit_total", "INTEGER"),
    ("statements", "limit_available", "INTEGER"),
    ("alert_txns", "available_limit", "INTEGER"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NotificationKind {
    NewStatement,
    DueIn5,
    DueIn1,
    Overdue,
    PaymentReceived,
}

impl NotificationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NotificationKind::NewStatement => "new_statement",
            NotificationKind::DueIn5 => "due_in_5",
            NotificationKind::DueIn1 => "due_in_1",
            NotificationKind::Overdue => "overdue",
            NotificationKind::PaymentReceived => "payment_received",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Ingested {
    New,
    /// The same PDF, or the same statement from a different PDF, is already stored.
    AlreadyStored {
        statement_id: String,
    },
}

/// A statement as stored, with its checks and payment state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredStatement {
    pub id: String,
    pub bank: Bank,
    pub product: String,
    pub card_last4s: Vec<String>,
    pub statement_date: NaiveDate,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub due_date: NaiveDate,
    pub summary: Summary,
    pub rewards: Option<RewardSummary>,
    pub limits: Option<Limits>,
    pub paid_on: Option<NaiveDate>,
    pub checks: Vec<CheckResult>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredTxn {
    pub id: i64,
    pub statement_id: String,
    pub bank: Bank,
    pub date: NaiveDate,
    pub description: String,
    pub merchant: String,
    pub category: String,
    pub amount: Paise,
    pub direction: Direction,
    pub kind: TxnKind,
    pub card_last4: String,
    pub reward: Option<Reward>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaymentEvent {
    pub id: String,
    pub source: String,
    pub bank: Bank,
    pub card_last4: String,
    pub amount: Paise,
    pub paid_on: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub sha256: String,
    pub status: String,
    pub bank: Option<Bank>,
    pub reason: Option<String>,
    pub source: String,
    pub received_on: Option<NaiveDate>,
}

pub struct Store {
    pub conn: Connection,
}

pub fn default_db_path() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join("Library/Application Support/cardwatch/cardwatch.db")
}

fn date(s: String) -> rusqlite::Result<NaiveDate> {
    NaiveDate::parse_from_str(&s, "%Y-%m-%d")
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

fn parse_enum<T>(s: String, f: impl Fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    f(&s).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, format!("bad value {s:?}").into())
    })
}

const STATEMENT_COLUMNS: &str = "s.id, s.bank, s.product, s.card_last4s, s.statement_date, s.period_start, \
    s.period_end, s.due_date, s.previous_balance, s.payments_and_credits, s.purchases_and_debits, \
    s.finance_charges, s.total_due, s.minimum_due, s.rewards_earned, s.rewards_unit, s.rewards_bonus, \
    s.rewards_stated, p.paid_on, s.limit_total, s.limit_available";

fn statement_row(r: &Row) -> rusqlite::Result<StoredStatement> {
    let rewards = match r.get::<_, Option<i64>>(14)? {
        Some(earned) => Some(RewardSummary {
            earned,
            unit: parse_enum(r.get(15)?, RewardUnit::parse)?,
            bonus: r.get(16)?,
            stated_by_bank: r.get(17)?,
        }),
        None => None,
    };
    let last4s: String = r.get(3)?;
    Ok(StoredStatement {
        id: r.get(0)?,
        bank: parse_enum(r.get(1)?, Bank::parse)?,
        product: r.get(2)?,
        card_last4s: last4s.split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
        statement_date: date(r.get(4)?)?,
        period_start: date(r.get(5)?)?,
        period_end: date(r.get(6)?)?,
        due_date: date(r.get(7)?)?,
        summary: Summary {
            previous_balance: r.get(8)?,
            payments_and_credits: r.get(9)?,
            purchases_and_debits: r.get(10)?,
            finance_charges: r.get(11)?,
            total_due: r.get(12)?,
            minimum_due: r.get(13)?,
        },
        rewards,
        limits: match (r.get(19)?, r.get(20)?) {
            (Some(total), Some(available)) => Some(Limits { total, available }),
            _ => None,
        },
        paid_on: r.get::<_, Option<String>>(18)?.map(date).transpose()?,
        checks: Vec::new(),
    })
}

pub const TXN_COLUMNS: &str = "t.id, t.statement_id, s.bank, t.date, t.description, t.merchant, t.category, \
    t.amount, t.direction, t.kind, t.card_last4, t.reward_amount, t.reward_unit";

pub fn txn_row(r: &Row) -> rusqlite::Result<StoredTxn> {
    let reward = match r.get::<_, Option<i64>>(11)? {
        Some(amount) => Some(Reward { amount, unit: parse_enum(r.get(12)?, RewardUnit::parse)? }),
        None => None,
    };
    Ok(StoredTxn {
        id: r.get(0)?,
        statement_id: r.get(1)?,
        bank: parse_enum(r.get(2)?, Bank::parse)?,
        date: date(r.get(3)?)?,
        description: r.get(4)?,
        merchant: r.get(5)?,
        category: r.get(6)?,
        amount: r.get(7)?,
        direction: parse_enum(r.get(8)?, Direction::parse)?,
        kind: parse_enum(r.get(9)?, TxnKind::parse)?,
        card_last4: r.get(10)?,
        reward,
    })
}

impl Store {
    pub fn open(path: &Path) -> anyhow::Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
        }
        let conn = Connection::open(path).with_context(|| path.display().to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Store::init(conn)
    }

    pub fn open_in_memory() -> anyhow::Result<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> anyhow::Result<Store> {
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let new_activity_table: bool = conn.query_row(
            "SELECT count(*) = 0 FROM sqlite_master WHERE type = 'table' AND name = 'activity_notifications'",
            [],
            |r| r.get(0),
        )?;
        conn.execute_batch(SCHEMA)?;
        if new_activity_table {
            conn.execute("INSERT OR REPLACE INTO state VALUES (?1, '1')", [ACTIVITY_SEED_PENDING])?;
        }
        for (table, column, kind) in ADDED_COLUMNS {
            let present: bool = conn.query_row(
                "SELECT count(*) > 0 FROM pragma_table_info(?1) WHERE name = ?2",
                [table, column],
                |r| r.get(0),
            )?;
            if !present {
                conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
            }
        }
        Ok(Store { conn })
    }

    pub fn sync_cards(&mut self, registry: &Registry) -> anyhow::Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM cards", [])?;
        for (i, c) in registry.cards.iter().enumerate() {
            tx.execute(
                "INSERT INTO cards VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    c.id,
                    c.bank.as_str(),
                    c.product,
                    c.last4,
                    c.reward_unit.as_str(),
                    c.active,
                    c.color,
                    c.point_value_paise,
                    i as i64
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn existing_statement(&self, sha: &str, s: &Statement) -> anyhow::Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM statements WHERE id = ?1 OR (bank = ?2 AND card_last4s = ?3 AND statement_date = ?4)",
                params![sha, s.bank.as_str(), s.card_last4s.join(","), s.statement_date.to_string()],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Store a parsed statement in one transaction. Dedupes by sha256 and by (bank, cards, date).
    pub fn ingest(
        &mut self,
        sha: &str,
        s: &Statement,
        results: &[CheckResult],
        source: &str,
        received_on: Option<NaiveDate>,
        now: NaiveDateTime,
    ) -> anyhow::Result<Ingested> {
        if let Some(statement_id) = self.existing_statement(sha, s)? {
            if statement_id != sha {
                self.record_document(
                    sha,
                    "duplicate",
                    Some(&statement_id),
                    Some(s.bank),
                    None,
                    source,
                    received_on,
                    now,
                )?;
            }
            return Ok(Ingested::AlreadyStored { statement_id });
        }
        let tx = self.conn.transaction()?;
        let (m, r) = (&s.summary, s.rewards.as_ref());
        tx.execute(
            "INSERT INTO statements VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
            params![
                sha,
                s.bank.as_str(),
                s.product,
                s.card_last4s.join(","),
                s.statement_date.to_string(),
                s.period_start.to_string(),
                s.period_end.to_string(),
                s.due_date.to_string(),
                m.previous_balance,
                m.payments_and_credits,
                m.purchases_and_debits,
                m.finance_charges,
                m.total_due,
                m.minimum_due,
                r.map(|r| r.earned),
                r.map(|r| r.unit.as_str()),
                r.map(|r| r.bonus),
                r.map(|r| r.stated_by_bank),
                source,
                now.to_string(),
                s.limits.map(|l| l.total),
                s.limits.map(|l| l.available),
            ],
        )?;
        for last4 in &s.card_last4s {
            tx.execute("INSERT OR IGNORE INTO statement_cards VALUES (?1, ?2)", params![sha, last4])?;
        }
        for (seq, t) in s.txns.iter().enumerate() {
            let merchant = categorize::merchant(&t.description);
            let category: Option<String> = tx
                .query_row("SELECT category FROM merchant_categories WHERE merchant = ?1", [&merchant], |r| r.get(0))
                .optional()?;
            let category = category.unwrap_or_else(|| categorize::category(&merchant, t.kind));
            tx.execute(
                "INSERT INTO txns (statement_id, seq, date, description, merchant, category, amount, direction, \
                 kind, card_last4, reward_amount, reward_unit) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    sha,
                    seq as i64,
                    t.date.to_string(),
                    t.description,
                    merchant,
                    category,
                    t.amount,
                    t.direction.as_str(),
                    t.kind.as_str(),
                    t.card_last4,
                    t.reward.map(|r| r.amount),
                    t.reward.map(|r| r.unit.as_str()),
                ],
            )?;
        }
        for (seq, c) in results.iter().enumerate() {
            tx.execute(
                "INSERT INTO check_results VALUES (?1, ?2, ?3, ?4, ?5)",
                params![sha, seq as i64, c.id, c.status.as_str(), c.message],
            )?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO documents VALUES (?1, 'ingested', ?1, ?2, NULL, ?3, ?4, ?5)",
            params![sha, s.bank.as_str(), source, received_on.map(|d| d.to_string()), now.to_string()],
        )?;
        tx.commit()?;
        Ok(Ingested::New)
    }

    #[allow(clippy::too_many_arguments)]
    fn record_document(
        &self,
        sha: &str,
        status: &str,
        statement_id: Option<&str>,
        bank: Option<Bank>,
        reason: Option<&str>,
        source: &str,
        received_on: Option<NaiveDate>,
        now: NaiveDateTime,
    ) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO documents VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                sha,
                status,
                statement_id,
                bank.map(Bank::as_str),
                reason,
                source,
                received_on.map(|d| d.to_string()),
                now.to_string()
            ],
        )?;
        Ok(())
    }

    /// A PDF no parser handles. Kept with its reason, never retried automatically.
    pub fn record_unparsed(
        &self,
        sha: &str,
        bank: Option<Bank>,
        reason: &str,
        source: &str,
        received_on: Option<NaiveDate>,
        now: NaiveDateTime,
    ) -> anyhow::Result<()> {
        self.record_document(sha, "unparsed", None, bank, Some(reason), source, received_on, now)
    }

    pub fn document(&self, sha: &str) -> anyhow::Result<Option<Document>> {
        Ok(self
            .conn
            .query_row(
                "SELECT sha256, status, bank, reason, source, received_on FROM documents WHERE sha256 = ?1",
                [sha],
                |r| {
                    Ok(Document {
                        sha256: r.get(0)?,
                        status: r.get(1)?,
                        bank: r.get::<_, Option<String>>(2)?.and_then(|b| Bank::parse(&b)),
                        reason: r.get(3)?,
                        source: r.get(4)?,
                        received_on: r.get::<_, Option<String>>(5)?.map(date).transpose()?,
                    })
                },
            )
            .optional()?)
    }

    pub fn unparsed(&self) -> anyhow::Result<Vec<Document>> {
        let mut stmt =
            self.conn.prepare("SELECT sha256 FROM documents WHERE status = 'unparsed' ORDER BY received_on")?;
        let shas: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        shas.iter().map(|s| self.document(s).map(|d| d.expect("listed"))).collect()
    }

    pub fn statements(&self) -> anyhow::Result<Vec<StoredStatement>> {
        let sql = format!(
            "SELECT {STATEMENT_COLUMNS} FROM statements s LEFT JOIN payments p ON p.statement_id = s.id \
             ORDER BY s.statement_date DESC, s.id"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut out: Vec<StoredStatement> = stmt.query_map([], statement_row)?.collect::<Result<_, _>>()?;
        let mut checks = self
            .conn
            .prepare("SELECT statement_id, check_id, status, message FROM check_results ORDER BY statement_id, seq")?;
        let rows = checks.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                CheckResult { id: r.get(1)?, status: parse_enum(r.get(2)?, Status::parse)?, message: r.get(3)? },
            ))
        })?;
        for row in rows {
            let (id, result) = row?;
            if let Some(s) = out.iter_mut().find(|s| s.id == id) {
                s.checks.push(result);
            }
        }
        Ok(out)
    }

    /// Statements stored before their limits were parsed: the latest one per (bank, cards) whose
    /// PDF came from Gmail, as (statement id, Gmail message id).
    pub fn latest_statements_without_limits(&self) -> anyhow::Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, substr(source, 7) FROM statements s WHERE limit_total IS NULL AND source LIKE 'gmail:%' \
             AND statement_date = (SELECT max(statement_date) FROM statements o \
                                   WHERE o.bank = s.bank AND o.card_last4s = s.card_last4s) ORDER BY id",
        )?;
        Ok(stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }

    pub fn set_statement_limits(&self, statement_id: &str, limits: Limits) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE statements SET limit_total = ?2, limit_available = ?3 WHERE id = ?1",
            params![statement_id, limits.total, limits.available],
        )?;
        Ok(())
    }

    pub fn statement(&self, id: &str) -> anyhow::Result<Option<StoredStatement>> {
        Ok(self.statements()?.into_iter().find(|s| s.id == id))
    }

    pub fn statement_txns(&self, statement_id: &str) -> anyhow::Result<Vec<StoredTxn>> {
        let sql = format!(
            "SELECT {TXN_COLUMNS} FROM txns t JOIN statements s ON s.id = t.statement_id WHERE t.statement_id = ?1 ORDER BY t.seq"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        Ok(stmt.query_map([statement_id], txn_row)?.collect::<Result<_, _>>()?)
    }

    pub fn all_txns(&self) -> anyhow::Result<Vec<StoredTxn>> {
        let sql = format!(
            "SELECT {TXN_COLUMNS} FROM txns t JOIN statements s ON s.id = t.statement_id ORDER BY t.date, t.id"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        Ok(stmt.query_map([], txn_row)?.collect::<Result<_, _>>()?)
    }

    pub fn was_notified(&self, statement_id: &str, kind: NotificationKind) -> anyhow::Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM notifications WHERE statement_id = ?1 AND kind = ?2",
                params![statement_id, kind.as_str()],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn record_notification(
        &self,
        statement_id: &str,
        kind: NotificationKind,
        now: NaiveDateTime,
    ) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO notifications VALUES (?1, ?2, ?3)",
            params![statement_id, kind.as_str(), now.to_string()],
        )?;
        Ok(())
    }

    /// Mark a statement paid. The first record wins, so re-marking keeps the original date.
    pub fn mark_paid(
        &self,
        statement_id: &str,
        paid_on: NaiveDate,
        source: &str,
        now: NaiveDateTime,
    ) -> anyhow::Result<()> {
        let found = self.conn.execute(
            "INSERT OR IGNORE INTO payments SELECT id, ?2, ?3, ?4 FROM statements WHERE id = ?1",
            params![statement_id, paid_on.to_string(), source, now.to_string()],
        )?;
        if found == 0 && self.statement(statement_id)?.is_none() {
            bail!("unknown statement {statement_id}");
        }
        Ok(())
    }

    /// The card's latest statement, or the one on `statement_date`.
    pub fn card_statement(
        &self,
        registry: &Registry,
        card_id: &str,
        statement_date: Option<NaiveDate>,
    ) -> anyhow::Result<StoredStatement> {
        registry.get(card_id).ok_or_else(|| anyhow!("unknown card {card_id:?}"))?;
        self.statements()?
            .into_iter()
            .find(|s| {
                registry.ids_for(s.bank, &s.card_last4s).iter().any(|id| id == card_id)
                    && statement_date.is_none_or(|d| d == s.statement_date)
            })
            .ok_or_else(|| {
                anyhow!(
                    "no statement for {card_id}{}",
                    statement_date.map(|d| format!(" dated {d}")).unwrap_or_default()
                )
            })
    }

    pub fn payment_source(&self, statement_id: &str) -> anyhow::Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT source FROM payments WHERE statement_id = ?1", [statement_id], |r| r.get(0))
            .optional()?)
    }

    pub fn set_merchant_category(&mut self, merchant: &str, category: &str) -> anyhow::Result<usize> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO merchant_categories VALUES (?1, ?2) ON CONFLICT (merchant) DO UPDATE SET category = excluded.category",
            params![merchant, category],
        )?;
        let n = tx.execute("UPDATE txns SET category = ?2 WHERE merchant = ?1", params![merchant, category])?;
        tx.commit()?;
        Ok(n)
    }

    pub fn get_state(&self, key: &str) -> anyhow::Result<Option<String>> {
        Ok(self.conn.query_row("SELECT value FROM state WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_state(&self, key: &str, value: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO state VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn gmail_message_seen(&self, id: &str) -> anyhow::Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM gmail_messages WHERE id = ?1", [id], |_| Ok(())).optional()?.is_some())
    }

    pub fn record_gmail_message(
        &self,
        id: &str,
        kind: &str,
        internal_date: i64,
        now: NaiveDateTime,
    ) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO gmail_messages VALUES (?1, ?2, ?3, ?4)",
            params![id, kind, internal_date, now.to_string()],
        )?;
        Ok(())
    }

    pub fn record_payment_event(&self, e: &PaymentEvent) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO payment_events VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![e.id, e.source, e.bank.as_str(), e.card_last4, e.amount, e.paid_on.to_string()],
        )?;
        Ok(())
    }

    pub fn payment_events(&self) -> anyhow::Result<Vec<PaymentEvent>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, source, bank, card_last4, amount, paid_on FROM payment_events ORDER BY paid_on, id")?;
        Ok(stmt
            .query_map([], |r| {
                Ok(PaymentEvent {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    bank: parse_enum(r.get(2)?, Bank::parse)?,
                    card_last4: r.get(3)?,
                    amount: r.get(4)?,
                    paid_on: date(r.get(5)?)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Store one alert. Returns false when its message was stored before.
    pub fn record_alert(&self, a: &Alert, received_ms: i64) -> anyhow::Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO alert_txns VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                a.id,
                a.bank.as_str(),
                a.card_last4,
                a.date.to_string(),
                a.time,
                a.amount,
                a.merchant,
                a.channel.as_str(),
                received_ms,
                a.available
            ],
        )?;
        Ok(n == 1)
    }

    pub fn alerts(&self) -> anyhow::Result<Vec<Alert>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, bank, card_last4, date, time, amount, merchant, channel, available_limit FROM alert_txns \
             ORDER BY date, time, id",
        )?;
        Ok(stmt
            .query_map([], |r| {
                Ok(Alert {
                    id: r.get(0)?,
                    bank: parse_enum(r.get(1)?, Bank::parse)?,
                    card_last4: r.get(2)?,
                    date: date(r.get(3)?)?,
                    time: r.get(4)?,
                    amount: r.get(5)?,
                    merchant: r.get(6)?,
                    channel: parse_enum(r.get(7)?, Channel::parse)?,
                    available: r.get(8)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Each card's newest alert when it has no available limit, for the banks in `banks`.
    pub fn newest_alerts_without_limit(&self, banks: &[Bank]) -> anyhow::Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, bank FROM alert_txns a WHERE available_limit IS NULL AND id = \
             (SELECT id FROM alert_txns o WHERE o.bank = a.bank AND o.card_last4 = a.card_last4 \
              ORDER BY date DESC, time DESC, id DESC LIMIT 1) ORDER BY id",
        )?;
        let rows: Vec<(String, String)> =
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(rows
            .into_iter()
            .filter(|(_, b)| Bank::parse(b).is_some_and(|b| banks.contains(&b)))
            .map(|(id, _)| id)
            .collect())
    }

    pub fn set_alert_available(&self, id: &str, available: Paise) -> anyhow::Result<()> {
        self.conn.execute("UPDATE alert_txns SET available_limit = ?2 WHERE id = ?1", params![id, available])?;
        Ok(())
    }

    pub fn activity_sent(&self, alert_id: &str, kind: &str) -> anyhow::Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM activity_notifications WHERE alert_id = ?1 AND kind = ?2",
                [alert_id, kind],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Record each (alert id, kind) once; `sent_at` is a timestamp or 'seeded'.
    pub fn record_activity(&self, events: &[(String, &str)], sent_at: &str) -> anyhow::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (alert_id, kind) in events {
            tx.execute(
                "INSERT OR IGNORE INTO activity_notifications VALUES (?1, ?2, ?3)",
                params![alert_id, kind, sent_at],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_state(&self, key: &str) -> anyhow::Result<()> {
        self.conn.execute("DELETE FROM state WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn statement_count(&self) -> anyhow::Result<i64> {
        Ok(self.conn.query_row("SELECT count(*) FROM statements", [], |r| r.get(0))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::fixtures::*;
    use crate::checks::run_checks;

    fn now() -> NaiveDateTime {
        d(2026, 12, 1).and_hms_opt(9, 0, 0).unwrap()
    }

    fn registry() -> Registry {
        Registry::parse(
            "[[card]]\nid='test-card'\nbank='hdfc'\nproduct='HDFC Test'\nlast4='1111'\nreward_unit='points'",
        )
        .unwrap()
    }

    fn sample() -> Statement {
        S {
            txns: vec![debit(400000, "SECRET MERCHANT"), credit(500000, "BPPY PYMT")],
            previous: 500000,
            payments: 500000,
            purchases: 400000,
            minimum: 20000,
            ..S::default()
        }
        .build()
    }

    fn store() -> Store {
        let mut st = Store::open_in_memory().unwrap();
        st.sync_cards(&registry()).unwrap();
        st
    }

    fn dump(st: &Store) -> Vec<String> {
        let mut out = Vec::new();
        for table in ["statements", "statement_cards", "txns", "check_results", "documents"] {
            let mut stmt = st.conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let n = stmt.column_count();
            let rows = stmt
                .query_map([], |r| {
                    Ok((0..n).map(|i| format!("{:?}", r.get_ref(i).unwrap())).collect::<Vec<_>>().join("|"))
                })
                .unwrap();
            out.extend(rows.map(|r| format!("{table}:{}", r.unwrap())));
        }
        out
    }

    #[test]
    fn ingest_twice_is_a_no_op() {
        let mut st = store();
        let s = sample();
        assert_eq!(st.ingest(&"a".repeat(64), &s, &run_checks(&s), "file:x.pdf", None, now()).unwrap(), Ingested::New);
        let before = dump(&st);
        let again = st.ingest(&"a".repeat(64), &s, &run_checks(&s), "file:x.pdf", None, now()).unwrap();
        assert_eq!(again, Ingested::AlreadyStored { statement_id: "a".repeat(64) });
        assert_eq!(dump(&st), before);
    }

    #[test]
    fn same_statement_from_a_different_file_is_not_stored_twice() {
        let mut st = store();
        let s = sample();
        st.ingest(&"a".repeat(64), &s, &run_checks(&s), "gmail:1", None, now()).unwrap();
        let again = st.ingest(&"b".repeat(64), &s, &run_checks(&s), "gmail:2", None, now()).unwrap();
        assert_eq!(again, Ingested::AlreadyStored { statement_id: "a".repeat(64) });
        assert_eq!(st.statement_count().unwrap(), 1);
        assert_eq!(st.document(&"b".repeat(64)).unwrap().unwrap().status, "duplicate");
    }

    #[test]
    fn statements_round_trip_with_checks_and_payment() {
        let mut st = store();
        let s = sample();
        let sha = "a".repeat(64);
        st.ingest(&sha, &s, &run_checks(&s), "file:x.pdf", None, now()).unwrap();
        st.mark_paid(&sha, d(2026, 12, 5), "manual", now()).unwrap();
        st.mark_paid(&sha, d(2026, 12, 9), "gmail", now()).unwrap();
        let got = st.statement(&sha).unwrap().unwrap();
        assert_eq!(got.summary, s.summary);
        assert_eq!(got.card_last4s, ["1111"]);
        assert_eq!(got.paid_on, Some(d(2026, 12, 5)));
        assert_eq!(got.checks, run_checks(&s));
        let txns = st.statement_txns(&sha).unwrap();
        assert_eq!(txns.len(), 2);
        assert_eq!(txns[0].merchant, "SECRET MERCHANT");
        assert_eq!(txns[1].category, "Payments");
        assert!(st.mark_paid("nope", d(2026, 12, 5), "manual", now()).is_err());
    }

    #[test]
    fn an_older_database_gains_the_limit_columns_and_keeps_its_rows() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute(
            "INSERT INTO statements VALUES ('old', 'hdfc', 'P', '1111', '2026-11-23', '2026-10-24', '2026-11-23', \
             '2026-12-13', 0, 0, 0, 0, 0, 0, NULL, NULL, NULL, NULL, 'gmail:m1', 'now')",
            [],
        )
        .unwrap();
        let st = Store::init(conn).unwrap();
        let st = Store::init(st.conn).unwrap();
        assert_eq!(st.statement("old").unwrap().unwrap().limits, None);
        assert_eq!(st.latest_statements_without_limits().unwrap(), [("old".to_string(), "m1".to_string())]);
        st.set_statement_limits("old", Limits { total: 100, available: 40 }).unwrap();
        assert_eq!(st.statement("old").unwrap().unwrap().limits, Some(Limits { total: 100, available: 40 }));
        assert!(st.latest_statements_without_limits().unwrap().is_empty());
    }

    #[test]
    fn limits_round_trip_and_only_the_latest_gmail_statement_needs_a_backfill() {
        let mut st = store();
        let limits = Some(Limits { total: 40000000, available: 39725000 });
        let new = Statement { limits, ..sample() };
        let old = Statement { statement_date: d(2026, 10, 23), ..sample() };
        st.ingest(&"a".repeat(64), &new, &run_checks(&new), "gmail:m2", None, now()).unwrap();
        st.ingest(&"b".repeat(64), &old, &run_checks(&old), "gmail:m1", None, now()).unwrap();
        assert_eq!(st.statement(&"a".repeat(64)).unwrap().unwrap().limits, limits);
        assert!(st.latest_statements_without_limits().unwrap().is_empty());
        let mut st = store();
        st.ingest(&"b".repeat(64), &old, &run_checks(&old), "gmail:m1", None, now()).unwrap();
        let local = Statement { statement_date: d(2026, 9, 23), card_last4s: vec!["2222".into()], ..sample() };
        st.ingest(&"c".repeat(64), &local, &run_checks(&local), "file:x.pdf", None, now()).unwrap();
        assert_eq!(st.latest_statements_without_limits().unwrap(), [("b".repeat(64), "m1".to_string())]);
    }

    #[test]
    fn card_statement_finds_latest_or_dated() {
        let mut st = store();
        let old = Statement { statement_date: d(2026, 10, 23), ..sample() };
        let new = sample();
        st.ingest(&"b".repeat(64), &old, &run_checks(&old), "f", None, now()).unwrap();
        st.ingest(&"a".repeat(64), &new, &run_checks(&new), "f", None, now()).unwrap();
        let r = registry();
        assert_eq!(st.card_statement(&r, "test-card", None).unwrap().statement_date, d(2026, 11, 23));
        assert_eq!(st.card_statement(&r, "test-card", Some(d(2026, 10, 23))).unwrap().id, "b".repeat(64));
        assert!(st.card_statement(&r, "nope", None).is_err());
    }

    #[test]
    fn merchant_category_applies_to_past_and_future_rows() {
        let mut st = store();
        let s = sample();
        st.ingest(&"a".repeat(64), &s, &run_checks(&s), "f", None, now()).unwrap();
        assert_eq!(st.set_merchant_category("SECRET MERCHANT", "Gifts").unwrap(), 1);
        let later = Statement { statement_date: d(2026, 12, 23), ..sample() };
        st.ingest(&"c".repeat(64), &later, &run_checks(&later), "f", None, now()).unwrap();
        let cats: Vec<String> = st
            .all_txns()
            .unwrap()
            .into_iter()
            .filter(|t| t.merchant == "SECRET MERCHANT")
            .map(|t| t.category)
            .collect();
        assert_eq!(cats, ["Gifts", "Gifts"]);
    }

    #[test]
    fn alerts_round_trip_and_insert_once() {
        let st = store();
        let a = Alert {
            id: "m1".into(),
            bank: Bank::Axis,
            card_last4: "5555".into(),
            date: d(2026, 12, 13),
            time: None,
            amount: 20900,
            merchant: "SHOP".into(),
            channel: Channel::Card,
            available: Some(18500000),
        };
        assert!(st.record_alert(&a, 1).unwrap());
        assert!(!st.record_alert(&Alert { amount: 1, ..a.clone() }, 2).unwrap());
        assert_eq!(st.alerts().unwrap(), std::slice::from_ref(&a));

        let later =
            |id: &str, time: &str| Alert { id: id.into(), time: Some(time.into()), available: None, ..a.clone() };
        st.record_alert(&later("m2", "09:00:00"), 3).unwrap();
        st.record_alert(&later("m3", "10:00:00"), 4).unwrap();
        st.record_alert(&Alert { bank: Bank::Hdfc, card_last4: "1111".into(), ..later("h1", "11:00:00") }, 5).unwrap();
        assert_eq!(st.newest_alerts_without_limit(&[Bank::Axis, Bank::Icici]).unwrap(), ["m3"]);
        st.set_alert_available("m3", 100).unwrap();
        assert!(st.newest_alerts_without_limit(&[Bank::Axis, Bank::Icici]).unwrap().is_empty());
        assert_eq!(st.alerts().unwrap().iter().find(|x| x.id == "m3").unwrap().available, Some(100));
    }

    #[test]
    fn unparsed_documents_keep_their_reason() {
        let st = store();
        st.record_unparsed(
            "f".repeat(64).as_str(),
            Some(Bank::Icici),
            "icici: cannot parse summary: not found",
            "gmail:9",
            Some(d(2021, 9, 6)),
            now(),
        )
        .unwrap();
        st.record_unparsed("f".repeat(64).as_str(), Some(Bank::Icici), "other", "gmail:9", None, now()).unwrap();
        let docs = st.unparsed().unwrap();
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].reason.as_deref(), Some("icici: cannot parse summary: not found"));
    }
}
