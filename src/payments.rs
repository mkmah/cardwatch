//! Decide which statements are paid, from payment receipts and from the next statement's rows.

use chrono::{NaiveDate, NaiveDateTime};

use crate::checks::TOLERANCE;
use crate::model::{Direction, TxnKind};
use crate::store::{PaymentEvent, Store, StoredStatement};

/// ICICI and CRED both send a receipt for one payment made through CRED. Keep one of each pair:
/// same bank and amount, different source, at most 2 days apart.
pub fn dedupe(events: &[PaymentEvent]) -> Vec<PaymentEvent> {
    let mut kept: Vec<PaymentEvent> = Vec::new();
    for e in events {
        let twin = kept.iter().any(|k| {
            k.source != e.source
                && k.bank == e.bank
                && k.amount == e.amount
                && (k.paid_on - e.paid_on).num_days().abs() <= 2
        });
        if !twin {
            kept.push(e.clone());
        }
    }
    kept
}

/// The first date on which cumulative payments reach the amount due.
fn covered_on(due: i64, payments: impl IntoIterator<Item = (NaiveDate, i64)>) -> Option<NaiveDate> {
    let mut paid = 0;
    let mut rows: Vec<(NaiveDate, i64)> = payments.into_iter().collect();
    rows.sort();
    for (day, amount) in rows {
        paid += amount;
        if paid + TOLERANCE >= due {
            return Some(day);
        }
    }
    None
}

fn shares_card(a: &StoredStatement, b: &StoredStatement) -> bool {
    a.bank == b.bank && a.card_last4s.iter().any(|l| b.card_last4s.contains(l))
}

/// Mark every unpaid statement whose dues are covered. Returns (statement id, source) per new mark.
pub fn reconcile(store: &Store, now: NaiveDateTime) -> anyhow::Result<Vec<(String, &'static str)>> {
    let statements = store.statements()?;
    let events = dedupe(&store.payment_events()?);
    let mut marked = Vec::new();
    for s in statements.iter().filter(|s| s.paid_on.is_none() && s.summary.total_due > 0) {
        let next = statements
            .iter()
            .filter(|n| shares_card(s, n) && n.statement_date > s.statement_date)
            .min_by_key(|n| n.statement_date);

        let from_next_statement = match next {
            Some(n) => {
                let rows = store.statement_txns(&n.id)?;
                covered_on(
                    s.summary.total_due,
                    rows.iter()
                        .filter(|t| t.kind == TxnKind::Payment && t.direction == Direction::Credit)
                        .map(|t| (t.date, t.amount)),
                )
                .map(|d| (d, "statement"))
            }
            None => None,
        };
        let from_receipts = || {
            covered_on(
                s.summary.total_due,
                events
                    .iter()
                    .filter(|e| {
                        e.bank == s.bank
                            && s.card_last4s.contains(&e.card_last4)
                            && e.paid_on > s.statement_date
                            && next.is_none_or(|n| e.paid_on <= n.statement_date)
                    })
                    .map(|e| (e.paid_on, e.amount)),
            )
            .map(|d| (d, "gmail"))
        };
        if let Some((paid_on, source)) = from_next_statement.or_else(from_receipts) {
            store.mark_paid(&s.id, paid_on, source, now)?;
            marked.push((s.id.clone(), source));
        }
    }
    Ok(marked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::fixtures::*;
    use crate::checks::run_checks;
    use crate::model::{Bank, Statement};

    fn now() -> NaiveDateTime {
        d(2026, 12, 12).and_hms_opt(9, 0, 0).unwrap()
    }

    fn event(id: &str, source: &str, amount: i64, day: NaiveDate) -> PaymentEvent {
        PaymentEvent {
            id: id.into(),
            source: source.into(),
            bank: Bank::Hdfc,
            card_last4: "1111".into(),
            amount,
            paid_on: day,
        }
    }

    fn statement(date: NaiveDate, total: i64, payment_rows: &[(i64, NaiveDate)]) -> Statement {
        let mut txns = vec![debit(total, "SHOP")];
        for (amt, day) in payment_rows {
            txns.push(crate::model::Txn { date: *day, ..credit(*amt, "BPPY PYMT") });
        }
        let payments = payment_rows.iter().map(|(a, _)| a).sum();
        Statement {
            statement_date: date,
            due_date: date + chrono::Duration::days(20),
            ..S { txns, previous: payments, payments, purchases: total, ..S::default() }.build()
        }
    }

    #[test]
    fn receipts_from_two_sources_for_one_payment_count_once() {
        let kept = dedupe(&[
            event("cred:1", "cred", 1000, d(2026, 12, 5)),
            event("icici:2", "icici", 1000, d(2026, 12, 6)),
            event("cred:3", "cred", 1000, d(2026, 12, 6)),
        ]);
        assert_eq!(kept.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["cred:1", "cred:3"]);
    }

    #[test]
    fn receipts_covering_the_total_mark_the_statement_paid_once() {
        let st = Store::open_in_memory().unwrap();
        let mut st = st;
        let s = statement(d(2026, 11, 23), 275000, &[]);
        st.ingest("a", &s, &run_checks(&s), "f", None, now()).unwrap();
        st.record_payment_event(&event("cred:1", "cred", 100000, d(2026, 12, 1))).unwrap();
        assert!(reconcile(&st, now()).unwrap().is_empty(), "partial payment does not cover it");
        st.record_payment_event(&event("cred:2", "cred", 209800, d(2026, 12, 5))).unwrap();
        st.record_payment_event(&event("cred:0", "cred", 999999, d(2026, 11, 20))).unwrap();
        assert_eq!(reconcile(&st, now()).unwrap(), [("a".to_string(), "gmail")]);
        assert_eq!(st.statement("a").unwrap().unwrap().paid_on, Some(d(2026, 12, 5)));
        assert!(reconcile(&st, now()).unwrap().is_empty());
    }

    #[test]
    fn next_statement_payment_rows_mark_the_previous_one_paid() {
        let mut st = Store::open_in_memory().unwrap();
        let old = statement(d(2026, 10, 23), 50000, &[]);
        let new = statement(d(2026, 11, 23), 30000, &[(50000, d(2026, 11, 2))]);
        st.ingest("old", &old, &run_checks(&old), "f", None, now()).unwrap();
        st.ingest("new", &new, &run_checks(&new), "f", None, now()).unwrap();
        assert_eq!(reconcile(&st, now()).unwrap(), [("old".to_string(), "statement")]);
        assert_eq!(st.statement("old").unwrap().unwrap().paid_on, Some(d(2026, 11, 2)));
        assert_eq!(st.statement("new").unwrap().unwrap().paid_on, None);
    }
}
