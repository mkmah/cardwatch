//! Progress toward each card's annual fee waiver. Derived at read time from statements, never
//! stored. Unbilled alerts are reported beside the billed spend and never added to it.

use std::collections::HashMap;

use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;

use crate::cards::{Card, Registry};
use crate::model::{Direction, Paise, TxnKind};
use crate::pending::PendingTxn;
use crate::store::{StoredStatement, StoredTxn};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FeeWaiver {
    /// The renewal fee before GST.
    pub fee: Paise,
    /// Spend in the card year that waives the fee.
    pub target: Paise,
    /// Purchases minus refunds on statements dated in the card year.
    pub billed: Paise,
    /// Alerts in the card year that no statement covers yet.
    pub unbilled: Paise,
    pub year_start: NaiveDate,
    pub renews_on: NaiveDate,
    pub met: bool,
}

/// `[start, end)` of the card year that contains `today`, a whole number of years from `year_starts`.
pub fn card_year(year_starts: NaiveDate, today: NaiveDate) -> (NaiveDate, NaiveDate) {
    let shift = |years: i32| {
        let months = Months::new(12 * years.unsigned_abs());
        if years < 0 { year_starts - months } else { year_starts + months }
    };
    let mut n = today.year() - year_starts.year();
    if shift(n) > today {
        n -= 1;
    }
    (shift(n), shift(n + 1))
}

/// Purchases count and refunds subtract. Fees, interest, tax, cash, payments and EMIs do not.
fn waiver_spend(t: &StoredTxn) -> Paise {
    match (t.direction, t.kind) {
        (Direction::Debit, TxnKind::Purchase) => t.amount,
        (Direction::Credit, TxnKind::Refund) => -t.amount,
        _ => 0,
    }
}

pub fn fee_waiver(
    card: &Card,
    statements: &[StoredStatement],
    txns: &[StoredTxn],
    pending: &[PendingTxn],
    registry: &Registry,
    today: NaiveDate,
) -> Option<FeeWaiver> {
    let rule = card.fee?;
    let (start, end) = card_year(rule.year_starts, today);
    let in_year = |d: NaiveDate| start <= d && d < end;
    let dated: HashMap<&str, NaiveDate> = statements.iter().map(|s| (s.id.as_str(), s.statement_date)).collect();
    let billed = txns
        .iter()
        .filter(|t| registry.find(t.bank, &t.card_last4).is_some_and(|c| c.id == card.id))
        .filter(|t| dated.get(t.statement_id.as_str()).is_some_and(|d| in_year(*d)))
        .map(waiver_spend)
        .sum();
    let unbilled =
        pending.iter().filter(|p| p.card_id.as_deref() == Some(&card.id) && in_year(p.date)).map(|p| p.amount).sum();
    Some(FeeWaiver {
        fee: rule.amount,
        target: rule.waived_at,
        billed,
        unbilled,
        year_start: start,
        renews_on: end,
        met: billed >= rule.waived_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::Channel;
    use crate::checks::fixtures::d;
    use crate::model::{Bank, Summary};

    fn registry() -> Registry {
        Registry::parse(crate::cards::SAMPLE).unwrap()
    }

    #[test]
    fn the_card_year_rolls_by_whole_years_both_ways() {
        let start = d(2026, 4, 15);
        assert_eq!(card_year(start, d(2026, 12, 13)), (d(2026, 4, 15), d(2027, 4, 15)));
        assert_eq!(card_year(start, d(2027, 4, 15)), (d(2027, 4, 15), d(2028, 4, 15)));
        assert_eq!(card_year(start, d(2027, 4, 14)), (d(2026, 4, 15), d(2027, 4, 15)));
        assert_eq!(card_year(start, d(2025, 1, 1)), (d(2024, 4, 15), d(2025, 4, 15)));
        assert_eq!(card_year(d(2024, 2, 29), d(2025, 3, 1)), (d(2025, 2, 28), d(2026, 2, 28)));
    }

    fn statement(id: &str, date: NaiveDate) -> StoredStatement {
        StoredStatement {
            id: id.into(),
            bank: Bank::Hdfc,
            product: "Test".into(),
            card_last4s: vec!["1111".into()],
            statement_date: date,
            period_start: date - chrono::Duration::days(30),
            period_end: date,
            due_date: date + chrono::Duration::days(20),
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

    fn txn(statement_id: &str, last4: &str, kind: TxnKind, direction: Direction, amount: Paise) -> StoredTxn {
        StoredTxn {
            id: 0,
            statement_id: statement_id.into(),
            bank: Bank::Hdfc,
            date: d(2026, 6, 1),
            description: "X".into(),
            merchant: "X".into(),
            category: "Other".into(),
            amount,
            direction,
            kind,
            card_last4: last4.into(),
            reward: None,
        }
    }

    fn pending(card_id: &str, date: NaiveDate, amount: Paise) -> PendingTxn {
        PendingTxn {
            id: format!("{card_id}-{date}"),
            card_id: Some(card_id.into()),
            bank: Bank::Hdfc,
            card_last4: "1111".into(),
            date,
            time: None,
            merchant: "X".into(),
            amount,
            channel: Channel::Card,
        }
    }

    #[test]
    fn billed_spend_is_purchases_minus_refunds_on_statements_in_the_card_year() {
        use Direction::*;
        let r = registry();
        let statements = [statement("before", d(2026, 4, 14)), statement("in", d(2026, 6, 23))];
        let txns = [
            txn("in", "1111", TxnKind::Purchase, Debit, 100000),
            txn("in", "1111", TxnKind::Refund, Credit, 30000),
            txn("in", "1111", TxnKind::Fee, Debit, 50000),
            txn("in", "1111", TxnKind::Interest, Debit, 50000),
            txn("in", "1111", TxnKind::Emi, Debit, 50000),
            txn("in", "1111", TxnKind::Payment, Credit, 50000),
            txn("in", "2222", TxnKind::Purchase, Debit, 777),
            txn("before", "1111", TxnKind::Purchase, Debit, 999999),
        ];
        let pending = [
            pending("hdfc-aurora", d(2026, 12, 1), 8000),
            pending("hdfc-aurora", d(2026, 4, 1), 1),
            pending("hdfc-meadow", d(2026, 12, 1), 2),
        ];
        let card = r.get("hdfc-aurora").unwrap();
        assert_eq!(
            fee_waiver(card, &statements, &txns, &pending, &r, d(2026, 12, 13)),
            Some(FeeWaiver {
                fee: 200000,
                target: 50000000,
                billed: 70000,
                unbilled: 8000,
                year_start: d(2026, 4, 15),
                renews_on: d(2027, 4, 15),
                met: false
            })
        );
        assert_eq!(
            fee_waiver(r.get("icici-voyager-3333").unwrap(), &statements, &txns, &pending, &r, d(2026, 12, 13)),
            None
        );
    }

    #[test]
    fn the_waiver_is_met_once_billed_spend_reaches_the_target() {
        let r = registry();
        let statements = [statement("in", d(2026, 6, 23))];
        let txns = [txn("in", "1111", TxnKind::Purchase, Direction::Debit, 50000000)];
        let got = fee_waiver(r.get("hdfc-aurora").unwrap(), &statements, &txns, &[], &r, d(2026, 12, 13)).unwrap();
        assert!(got.met);
    }
}
