//! Alerts that no statement covers yet. Derived from stored alerts and statements at read time,
//! never stored, so it re-derives when statements or cards.toml change. Pending money never
//! enters spend, totals, forecast or any other statement view.

use std::collections::HashMap;

use chrono::{Duration, NaiveDate};
use serde::Serialize;

use crate::alerts::{Alert, Channel};
use crate::cards::Registry;
use crate::model::{Bank, Direction, Paise, TxnKind};
use crate::store::{StoredStatement, StoredTxn};
use crate::views::latest_per_card;

/// How far an alert's date may sit from its statement row, and how long before a statement's
/// date an unmatched alert still counts as pending.
const WINDOW_DAYS: i64 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PendingTxn {
    /// The Gmail message id.
    pub id: String,
    /// None when no card in cards.toml has this (bank, last4).
    pub card_id: Option<String>,
    pub bank: Bank,
    pub card_last4: String,
    pub date: NaiveDate,
    pub time: Option<String>,
    pub merchant: String,
    pub amount: Paise,
    pub channel: Channel,
}

#[derive(Debug, Default)]
pub struct Reconciled {
    /// Unmatched alerts after the card's statement coverage, newest first.
    pub pending: Vec<PendingTxn>,
    /// Unmatched alerts inside the coverage: declined, reversed, or posted at another amount.
    pub not_posted: Vec<PendingTxn>,
    /// (alert id, statement txn id): the statement row stands for both.
    pub merged: Vec<(String, i64)>,
    /// Each card's latest statement date.
    pub coverage: HashMap<String, NaiveDate>,
}

fn matchable(t: &StoredTxn) -> bool {
    t.direction == Direction::Debit && matches!(t.kind, TxnKind::Purchase | TxnKind::Emi | TxnKind::Fee)
}

/// Match alerts to statement debit rows. Oldest alert first, each takes the unmatched row on the
/// same card with the same amount within the window, closest date first, then lowest txn id.
pub fn reconcile(
    alerts: &[Alert],
    statements: &[StoredStatement],
    txns: &[StoredTxn],
    registry: &Registry,
) -> Reconciled {
    let coverage: HashMap<String, NaiveDate> = latest_per_card(statements, registry)
        .into_iter()
        .filter_map(|(c, s)| s.map(|s| (c.id.clone(), s.statement_date)))
        .collect();
    let mut rows: Vec<(&str, &StoredTxn)> = txns
        .iter()
        .filter(|t| matchable(t))
        .filter_map(|t| registry.find(t.bank, &t.card_last4).map(|c| (c.id.as_str(), t)))
        .collect();
    let mut oldest_first: Vec<&Alert> = alerts.iter().collect();
    oldest_first.sort_by(|a, b| (a.date, &a.time, &a.id).cmp(&(b.date, &b.time, &b.id)));

    let mut out = Reconciled::default();
    for a in oldest_first {
        let card_id = registry.find(a.bank, &a.card_last4).map(|c| c.id.clone());
        if let Some(card) = &card_id {
            let gap = |t: &StoredTxn| (t.date - a.date).num_days().abs();
            let best = rows
                .iter()
                .enumerate()
                .filter(|(_, (c, t))| c == card && t.amount == a.amount && gap(t) <= WINDOW_DAYS)
                .min_by_key(|(_, (_, t))| (gap(t), t.id))
                .map(|(i, _)| i);
            if let Some(i) = best {
                out.merged.push((a.id.clone(), rows.swap_remove(i).1.id));
                continue;
            }
        }
        let covered = card_id
            .as_ref()
            .and_then(|c| coverage.get(c))
            .is_some_and(|end| a.date <= *end - Duration::days(WINDOW_DAYS));
        let row = PendingTxn {
            id: a.id.clone(),
            card_id,
            bank: a.bank,
            card_last4: a.card_last4.clone(),
            date: a.date,
            time: a.time.clone(),
            merchant: a.merchant.clone(),
            amount: a.amount,
            channel: a.channel,
        };
        if covered { out.not_posted.push(row) } else { out.pending.push(row) }
    }
    out.pending.sort_by(|a, b| (b.date, &b.time, &b.id).cmp(&(a.date, &a.time, &a.id)));
    out.coverage = coverage;
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PendingCount {
    pub count: usize,
    pub amount: Paise,
}

pub fn count(rows: &[PendingTxn], card_id: &str) -> PendingCount {
    rows.iter()
        .filter(|t| t.card_id.as_deref() == Some(card_id))
        .fold(PendingCount::default(), |n, t| PendingCount { count: n.count + 1, amount: n.amount + t.amount })
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct CardPending {
    pub card_id: Option<String>,
    pub count: usize,
    pub amount: Paise,
    /// The card's latest statement date, None when it has none.
    pub since: Option<NaiveDate>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct PendingView {
    pub rows: Vec<PendingTxn>,
    pub total: Paise,
    pub by_card: Vec<CardPending>,
    pub not_posted: usize,
}

/// `GET /api/pending`: every card, or one card's. `by_card` follows cards.toml order, with
/// alerts on unknown cards last.
pub fn view(r: &Reconciled, registry: &Registry, card: Option<&str>) -> PendingView {
    let on_card = |t: &&PendingTxn| card.is_none_or(|c| t.card_id.as_deref() == Some(c));
    let rows: Vec<PendingTxn> = r.pending.iter().filter(on_card).cloned().collect();
    let by_card = registry
        .cards
        .iter()
        .map(|c| Some(c.id.as_str()))
        .chain([None])
        .filter_map(|id| {
            let mine: Vec<&PendingTxn> = rows.iter().filter(|t| t.card_id.as_deref() == id).collect();
            (!mine.is_empty()).then(|| CardPending {
                card_id: id.map(String::from),
                count: mine.len(),
                amount: mine.iter().map(|t| t.amount).sum(),
                since: id.and_then(|id| r.coverage.get(id).copied()),
            })
        })
        .collect();
    PendingView {
        total: rows.iter().map(|t| t.amount).sum(),
        by_card,
        not_posted: r.not_posted.iter().filter(on_card).count(),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::fixtures::d;
    use crate::model::Summary;

    fn registry() -> Registry {
        Registry::parse(crate::cards::SAMPLE).unwrap()
    }

    fn statement(bank: Bank, last4s: &[&str], date: NaiveDate) -> StoredStatement {
        StoredStatement {
            id: format!("{bank}-{date}"),
            bank,
            product: "Test".into(),
            card_last4s: last4s.iter().map(|s| s.to_string()).collect(),
            statement_date: date,
            period_start: date - Duration::days(30),
            period_end: date,
            due_date: date + Duration::days(18),
            summary: Summary {
                previous_balance: 0,
                payments_and_credits: 0,
                purchases_and_debits: 0,
                finance_charges: 0,
                total_due: 0,
                minimum_due: 0,
            },
            rewards: None,
            limits: None,
            paid_on: None,
            checks: vec![],
        }
    }

    fn txn(id: i64, bank: Bank, last4: &str, date: NaiveDate, amount: Paise) -> StoredTxn {
        StoredTxn {
            id,
            statement_id: "s".into(),
            bank,
            date,
            description: "SHOP".into(),
            merchant: "SHOP".into(),
            category: "Other".into(),
            amount,
            direction: Direction::Debit,
            kind: TxnKind::Purchase,
            card_last4: last4.into(),
            reward: None,
        }
    }

    fn alert(id: &str, bank: Bank, last4: &str, date: NaiveDate, amount: Paise) -> Alert {
        Alert {
            id: id.into(),
            bank,
            card_last4: last4.into(),
            date,
            time: None,
            amount,
            merchant: "SHOP".into(),
            channel: Channel::Card,
            available: None,
        }
    }

    fn ids(rows: &[PendingTxn]) -> Vec<&str> {
        rows.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn matches_exact_amount_on_the_same_card_within_three_days() {
        let statements = [statement(Bank::Hdfc, &["1111"], d(2026, 11, 30))];
        let txns = [txn(1, Bank::Hdfc, "1111", d(2026, 11, 13), 50000)];
        let alerts = [
            alert("in-window", Bank::Hdfc, "1111", d(2026, 11, 10), 50000),
            alert("off-by-a-paisa", Bank::Hdfc, "1111", d(2026, 11, 13), 50001),
            alert("four-days", Bank::Hdfc, "1111", d(2026, 11, 17), 50000),
            alert("other-card", Bank::Hdfc, "2222", d(2026, 11, 13), 50000),
        ];
        let r = reconcile(&alerts, &statements, &txns, &registry());
        assert_eq!(r.merged, [("in-window".to_string(), 1)]);
        assert_eq!(ids(&r.not_posted), ["off-by-a-paisa", "four-days"]);
        assert_eq!(ids(&r.pending), ["other-card"]);
    }

    #[test]
    fn each_statement_row_absorbs_one_alert_and_the_oldest_alert_goes_first() {
        let statements = [statement(Bank::Hdfc, &["1111"], d(2026, 11, 20))];
        let txns = [txn(1, Bank::Hdfc, "1111", d(2026, 11, 10), 50000)];
        let alerts = [
            alert("later", Bank::Hdfc, "1111", d(2026, 11, 11), 50000),
            alert("earlier", Bank::Hdfc, "1111", d(2026, 11, 10), 50000),
        ];
        let r = reconcile(&alerts, &statements, &txns, &registry());
        assert_eq!(r.merged, [("earlier".to_string(), 1)]);
        assert_eq!(ids(&r.not_posted), ["later"]);
    }

    #[test]
    fn closest_date_wins_then_lowest_txn_id() {
        let statements = [statement(Bank::Hdfc, &["1111"], d(2026, 11, 30))];
        let txns = [
            txn(1, Bank::Hdfc, "1111", d(2026, 11, 12), 50000),
            txn(2, Bank::Hdfc, "1111", d(2026, 11, 9), 50000),
            txn(5, Bank::Hdfc, "1111", d(2026, 11, 19), 70000),
            txn(3, Bank::Hdfc, "1111", d(2026, 11, 21), 70000),
        ];
        let alerts = [
            alert("closest", Bank::Hdfc, "1111", d(2026, 11, 10), 50000),
            alert("tie", Bank::Hdfc, "1111", d(2026, 11, 20), 70000),
        ];
        let r = reconcile(&alerts, &statements, &txns, &registry());
        assert_eq!(r.merged, [("closest".to_string(), 2), ("tie".to_string(), 3)]);
    }

    #[test]
    fn only_debit_purchases_emis_and_fees_absorb_alerts() {
        let statements = [statement(Bank::Hdfc, &["1111"], d(2026, 11, 30))];
        let refund = StoredTxn {
            direction: Direction::Credit,
            kind: TxnKind::Refund,
            ..txn(1, Bank::Hdfc, "1111", d(2026, 11, 10), 50000)
        };
        let tax = StoredTxn { kind: TxnKind::Tax, ..txn(2, Bank::Hdfc, "1111", d(2026, 11, 10), 50000) };
        let emi = StoredTxn { kind: TxnKind::Emi, ..txn(3, Bank::Hdfc, "1111", d(2026, 11, 10), 50000) };
        let alerts = [
            alert("a", Bank::Hdfc, "1111", d(2026, 11, 10), 50000),
            alert("b", Bank::Hdfc, "1111", d(2026, 11, 10), 50000),
        ];
        let r = reconcile(&alerts, &statements, &[refund, tax, emi], &registry());
        assert_eq!(r.merged, [("a".to_string(), 3)]);
        assert_eq!(ids(&r.not_posted), ["b"]);
    }

    #[test]
    fn unmatched_alerts_are_pending_after_coverage_end_minus_three_days() {
        let statements = [statement(Bank::Hdfc, &["1111"], d(2026, 11, 21))];
        let alerts = [
            alert("edge", Bank::Hdfc, "1111", d(2026, 11, 18), 100),
            alert("after-edge", Bank::Hdfc, "1111", d(2026, 11, 19), 100),
            alert("no-statement", Bank::Axis, "5555", d(2026, 1, 1), 100),
            alert("unknown-card", Bank::Hdfc, "9999", d(2025, 1, 1), 100),
        ];
        let r = reconcile(&alerts, &statements, &[], &registry());
        assert_eq!(ids(&r.not_posted), ["edge"]);
        assert_eq!(ids(&r.pending), ["after-edge", "no-statement", "unknown-card"]);
        let unknown = r.pending.iter().find(|t| t.id == "unknown-card").unwrap();
        assert_eq!(unknown.card_id, None);
        assert_eq!(r.pending[0].card_id.as_deref(), Some("hdfc-aurora"));
    }

    #[test]
    fn shared_icici_statement_matches_each_row_to_its_own_card() {
        let statements = [statement(Bank::Icici, &["3333", "4444"], d(2026, 11, 21))];
        let txns =
            [txn(1, Bank::Icici, "3333", d(2026, 11, 20), 9900), txn(2, Bank::Icici, "4444", d(2026, 11, 20), 9900)];
        let alerts = [
            alert("on-4444", Bank::Icici, "4444", d(2026, 11, 20), 9900),
            alert("on-3333", Bank::Icici, "3333", d(2026, 11, 20), 9900),
            alert("later-4444", Bank::Icici, "4444", d(2026, 11, 25), 100),
        ];
        let r = reconcile(&alerts, &statements, &txns, &registry());
        assert_eq!(r.merged, [("on-3333".to_string(), 1), ("on-4444".to_string(), 2)]);
        assert_eq!(ids(&r.pending), ["later-4444"]);
        assert_eq!(r.coverage["icici-voyager-3333"], d(2026, 11, 21));
        assert_eq!(r.coverage["icici-voyager-4444"], d(2026, 11, 21));
    }

    #[test]
    fn view_filters_by_card_and_groups_in_registry_order() {
        let statements = [statement(Bank::Hdfc, &["1111"], d(2026, 11, 21))];
        let alerts = [
            Alert { time: Some("09:00:00".into()), ..alert("a", Bank::Axis, "5555", d(2026, 12, 1), 300) },
            Alert { time: Some("10:00:00".into()), ..alert("b", Bank::Axis, "5555", d(2026, 12, 1), 200) },
            alert("c", Bank::Hdfc, "1111", d(2026, 12, 2), 100),
            alert("d", Bank::Hdfc, "9999", d(2026, 11, 30), 50),
            alert("old", Bank::Hdfc, "1111", d(2026, 11, 1), 7),
        ];
        let reg = registry();
        let r = reconcile(&alerts, &statements, &[], &reg);
        let v = view(&r, &reg, None);
        assert_eq!(ids(&v.rows), ["c", "b", "a", "d"]);
        assert_eq!((v.total, v.not_posted), (650, 1));
        assert_eq!(
            v.by_card,
            [
                CardPending {
                    card_id: Some("hdfc-aurora".into()),
                    count: 1,
                    amount: 100,
                    since: Some(d(2026, 11, 21))
                },
                CardPending { card_id: Some("axis-harbor".into()), count: 2, amount: 500, since: None },
                CardPending { card_id: None, count: 1, amount: 50, since: None },
            ]
        );
        let one = view(&r, &reg, Some("axis-harbor"));
        assert_eq!((ids(&one.rows), one.total, one.by_card.len(), one.not_posted), (vec!["b", "a"], 500, 1, 0));
        assert_eq!(count(&r.pending, "axis-harbor"), PendingCount { count: 2, amount: 500 });
        assert_eq!(count(&r.pending, "hdfc-meadow"), PendingCount::default());
    }
}
