//! How much of each card's credit limit is in use. Derived at read time from the latest
//! statement's limit and the newest available-limit reading, never stored.

use chrono::NaiveDate;
use serde::Serialize;

use crate::alerts::Alert;
use crate::model::Paise;
use crate::store::StoredStatement;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LimitSource {
    Alert,
    Statement,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LimitUse {
    pub total: Paise,
    pub available: Paise,
    pub used: Paise,
    /// The date of the reading `available` comes from.
    pub as_of: NaiveDate,
    pub source: LimitSource,
}

/// The total from the card's latest statement. The available amount comes from the newest alert
/// dated after that statement on any card it covers (cards on one statement share one limit),
/// else from the statement itself.
pub fn limit_use(latest: &StoredStatement, alerts: &[Alert]) -> Option<LimitUse> {
    let limits = latest.limits?;
    let newest_alert = alerts
        .iter()
        .filter(|a| a.bank == latest.bank && latest.card_last4s.contains(&a.card_last4))
        .filter(|a| a.date > latest.statement_date)
        .filter_map(|a| a.available.map(|available| (a, available)))
        .max_by(|(a, _), (b, _)| (a.date, &a.time, &a.id).cmp(&(b.date, &b.time, &b.id)));
    let (available, as_of, source) = match newest_alert {
        Some((a, available)) => (available, a.date, LimitSource::Alert),
        None => (limits.available, latest.statement_date, LimitSource::Statement),
    };
    Some(LimitUse { total: limits.total, available, used: limits.total - available, as_of, source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::Channel;
    use crate::checks::fixtures::d;
    use crate::model::{Bank, Limits, Summary};

    fn statement(bank: Bank, last4s: &[&str], limits: Option<Limits>) -> StoredStatement {
        StoredStatement {
            id: "s".into(),
            bank,
            product: "Test".into(),
            card_last4s: last4s.iter().map(|s| s.to_string()).collect(),
            statement_date: d(2026, 11, 21),
            period_start: d(2026, 10, 22),
            period_end: d(2026, 11, 21),
            due_date: d(2026, 12, 9),
            summary: Summary {
                previous_balance: 0,
                payments_and_credits: 0,
                purchases_and_debits: 0,
                finance_charges: 0,
                total_due: 0,
                minimum_due: 0,
            },
            rewards: None,
            limits,
            paid_on: None,
            checks: vec![],
        }
    }

    fn alert(id: &str, last4: &str, date: NaiveDate, time: &str, available: Option<Paise>) -> Alert {
        Alert {
            id: id.into(),
            bank: Bank::Icici,
            card_last4: last4.into(),
            date,
            time: Some(time.into()),
            amount: 100,
            merchant: "SHOP".into(),
            channel: Channel::Card,
            available,
        }
    }

    const LIMITS: Option<Limits> = Some(Limits { total: 30000000, available: 29000000 });

    #[test]
    fn without_a_newer_alert_the_statement_is_the_reading() {
        let s = statement(Bank::Icici, &["3333", "4444"], LIMITS);
        let on_statement_day = alert("a", "3333", d(2026, 11, 21), "23:00:00", Some(1));
        assert_eq!(
            limit_use(&s, &[on_statement_day]),
            Some(LimitUse {
                total: 30000000,
                available: 29000000,
                used: 1000000,
                as_of: d(2026, 11, 21),
                source: LimitSource::Statement
            })
        );
    }

    #[test]
    fn the_newest_alert_on_any_card_of_a_shared_statement_wins() {
        let s = statement(Bank::Icici, &["3333", "4444"], LIMITS);
        let alerts = [
            alert("older", "3333", d(2026, 12, 1), "10:00:00", Some(25000000)),
            alert("newest", "4444", d(2026, 12, 1), "11:00:00", Some(24000000)),
            alert("no-limit", "4444", d(2026, 12, 2), "09:00:00", None),
            alert("other-card", "9999", d(2026, 12, 3), "09:00:00", Some(1)),
            Alert { bank: Bank::Axis, ..alert("other-bank", "3333", d(2026, 12, 3), "09:00:00", Some(1)) },
        ];
        let got = limit_use(&s, &alerts).unwrap();
        assert_eq!(
            (got.available, got.used, got.as_of, got.source),
            (24000000, 6000000, d(2026, 12, 1), LimitSource::Alert)
        );
    }

    #[test]
    fn a_statement_without_a_limit_has_no_reading() {
        let s = statement(Bank::Icici, &["3333"], None);
        assert_eq!(limit_use(&s, &[alert("a", "3333", d(2026, 12, 1), "10:00:00", Some(1))]), None);
    }
}
