//! Unusual card activity worth a Discord message: large purchases, possible double charges and
//! charges that never posted. Detected from stored alerts at read time; only what was sent, or
//! seeded as sent, is stored.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};

use crate::alerts::Alert;
use crate::cards::Registry;
use crate::model::{Bank, Paise};
use crate::pending::{self, PendingTxn};
use crate::store::{ACTIVITY_SEED_PENDING, Store};
use crate::sync::ALERT_CURSOR;

/// Two equal charges on one card this close together may be one purchase charged twice.
const DOUBLE_WINDOW: Duration = Duration::minutes(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKind {
    Large,
    Double,
    NotPosted,
}

impl ActivityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ActivityKind::Large => "large",
            ActivityKind::Double => "double",
            ActivityKind::NotPosted => "not_posted",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ActivityKind::Large => "Large purchase",
            ActivityKind::Double => "Possible double charge",
            ActivityKind::NotPosted => "Never posted",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    pub alert_id: String,
    pub kind: ActivityKind,
    pub bank: Bank,
    pub card_last4: String,
    pub date: NaiveDate,
    pub time: Option<String>,
    pub amount: Paise,
}

fn at(a: &Alert) -> Option<NaiveDateTime> {
    let time = NaiveTime::parse_from_str(a.time.as_deref()?, "%H:%M:%S").ok()?;
    Some(a.date.and_time(time))
}

/// Within the window when both alerts have a time, else on the same date.
fn close(a: &Alert, b: &Alert) -> bool {
    match (at(a), at(b)) {
        (Some(x), Some(y)) => (x - y).abs() <= DOUBLE_WINDOW,
        _ => a.date == b.date,
    }
}

/// Every event the alerts qualify for, oldest alert first. Of two close, equal charges on one
/// card, the later one is the possible double.
pub fn detect(alerts: &[Alert], not_posted: &[PendingTxn], large_purchase: Paise) -> Vec<Activity> {
    let mut oldest_first: Vec<&Alert> = alerts.iter().collect();
    oldest_first.sort_by(|a, b| (a.date, &a.time, &a.id).cmp(&(b.date, &b.time, &b.id)));
    let mut out = Vec::new();
    for (i, a) in oldest_first.iter().enumerate() {
        let twin =
            |b: &&&Alert| b.bank == a.bank && b.card_last4 == a.card_last4 && b.amount == a.amount && close(a, b);
        let kinds = [
            (a.amount >= large_purchase).then_some(ActivityKind::Large),
            oldest_first[..i].iter().any(|b| twin(&b)).then_some(ActivityKind::Double),
            not_posted.iter().any(|t| t.id == a.id).then_some(ActivityKind::NotPosted),
        ];
        out.extend(kinds.into_iter().flatten().map(|kind| Activity {
            alert_id: a.id.clone(),
            kind,
            bank: a.bank,
            card_last4: a.card_last4.clone(),
            date: a.date,
            time: a.time.clone(),
            amount: a.amount,
        }));
    }
    out
}

/// Events in the stored data that were neither sent nor seeded.
pub fn unsent(store: &Store, registry: &Registry) -> anyhow::Result<Vec<Activity>> {
    let alerts = store.alerts()?;
    let reconciled = pending::reconcile(&alerts, &store.statements()?, &store.all_txns()?, registry);
    let mut out = Vec::new();
    for e in detect(&alerts, &reconciled.not_posted, registry.large_purchase) {
        if !store.activity_sent(&e.alert_id, e.kind.as_str())? {
            out.push(e);
        }
    }
    Ok(out)
}

pub fn keys(events: &[Activity]) -> Vec<(String, &'static str)> {
    events.iter().map(|e| (e.alert_id.clone(), e.kind.as_str())).collect()
}

/// Once the dedup table exists and the first alert sync has finished, mark every event the data
/// already holds as sent, so old alerts never reach Discord, on an upgraded database or a fresh
/// one. Returns how many were seeded.
pub fn seed_if_new(store: &Store, registry: &Registry) -> anyhow::Result<usize> {
    if store.get_state(ACTIVITY_SEED_PENDING)?.is_none() || store.get_state(ALERT_CURSOR)?.is_none() {
        return Ok(0);
    }
    let events = unsent(store, registry)?;
    store.record_activity(&keys(&events), "seeded")?;
    store.delete_state(ACTIVITY_SEED_PENDING)?;
    Ok(events.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::Channel;
    use crate::checks::fixtures::d;

    fn alert(id: &str, last4: &str, date: NaiveDate, time: Option<&str>, amount: Paise) -> Alert {
        Alert {
            id: id.into(),
            bank: Bank::Hdfc,
            card_last4: last4.into(),
            date,
            time: time.map(String::from),
            amount,
            merchant: "SHOP".into(),
            channel: Channel::Card,
            available: None,
        }
    }

    fn found(events: &[Activity]) -> Vec<(&str, &str)> {
        events.iter().map(|e| (e.alert_id.as_str(), e.kind.as_str())).collect()
    }

    #[test]
    fn large_purchases_start_at_the_threshold() {
        let alerts =
            [alert("under", "1111", d(2026, 12, 1), None, 999999), alert("at", "1111", d(2026, 12, 2), None, 1000000)];
        assert_eq!(found(&detect(&alerts, &[], 1000000)), [("at", "large")]);
    }

    #[test]
    fn the_later_of_two_equal_charges_within_ten_minutes_is_a_possible_double() {
        let alerts = [
            alert("first", "1111", d(2026, 12, 1), Some("10:00:00"), 50000),
            alert("second", "1111", d(2026, 12, 1), Some("10:10:00"), 50000),
            alert("eleven-min", "1111", d(2026, 12, 1), Some("10:21:00"), 50000),
            alert("other-amount", "1111", d(2026, 12, 1), Some("10:00:30"), 50001),
            alert("other-card", "2222", d(2026, 12, 1), Some("10:00:30"), 50000),
            alert("midnight-a", "1111", d(2026, 12, 2), Some("23:55:00"), 700),
            alert("midnight-b", "1111", d(2026, 12, 3), Some("00:04:00"), 700),
        ];
        assert_eq!(found(&detect(&alerts, &[], 1000000)), [("second", "double"), ("midnight-b", "double")]);
    }

    #[test]
    fn without_a_time_equal_charges_on_one_date_are_a_possible_double() {
        let alerts = [
            alert("upi-a", "2222", d(2026, 12, 1), None, 70000),
            alert("upi-b", "2222", d(2026, 12, 1), None, 70000),
            alert("next-day", "2222", d(2026, 12, 2), None, 70000),
        ];
        assert_eq!(found(&detect(&alerts, &[], 1000000)), [("upi-b", "double")]);
    }

    #[test]
    fn charges_the_statement_never_showed_are_reported() {
        let alerts = [alert("gone", "1111", d(2026, 11, 1), None, 2000000)];
        let row = PendingTxn {
            id: "gone".into(),
            card_id: None,
            bank: Bank::Hdfc,
            card_last4: "1111".into(),
            date: d(2026, 11, 1),
            time: None,
            merchant: "SHOP".into(),
            amount: 2000000,
            channel: Channel::Card,
        };
        assert_eq!(found(&detect(&alerts, &[row], 1000000)), [("gone", "large"), ("gone", "not_posted")]);
    }

    #[test]
    fn seeding_waits_for_the_first_alert_sync_then_marks_existing_events_sent_once() {
        let registry = Registry::parse(crate::cards::SAMPLE).unwrap();
        let store = Store::open_in_memory().unwrap();
        assert_eq!(seed_if_new(&store, &registry).unwrap(), 0, "fresh database: no alert sync yet");
        store.record_alert(&alert("old", "1111", d(2026, 12, 1), None, 2000000), 1).unwrap();
        store.set_state(ALERT_CURSOR, "1").unwrap();
        assert_eq!(seed_if_new(&store, &registry).unwrap(), 1);
        assert!(unsent(&store, &registry).unwrap().is_empty());
        store.record_alert(&alert("new", "1111", d(2026, 12, 2), None, 2000000), 2).unwrap();
        assert_eq!(seed_if_new(&store, &registry).unwrap(), 0, "seeding runs once");
        assert_eq!(found(&unsent(&store, &registry).unwrap()), [("new", "large")]);
    }
}
