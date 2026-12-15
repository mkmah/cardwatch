//! Read models for the HTTP API, the CLI and the notifier. Pure functions of stored data.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, Duration, NaiveDate};
use serde::Serialize;

use crate::cards::{Card, Registry};
use crate::checks::{CheckResult, Status, worst};
use crate::fees::{self, FeeWaiver};
use crate::limits::{self, LimitUse};
use crate::model::{Direction, Paise, RewardUnit, TxnKind};
use crate::pending::{self, PendingCount, PendingTxn};
use crate::store::{StoredStatement, StoredTxn};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DueState {
    Paid,
    Upcoming,
    DueSoon,
    DueTomorrow,
    DueToday,
    Overdue,
}

pub fn due_state(s: &StoredStatement, today: NaiveDate) -> DueState {
    if s.paid_on.is_some() || s.summary.total_due <= 0 {
        return DueState::Paid;
    }
    match (s.due_date - today).num_days() {
        ..0 => DueState::Overdue,
        0 => DueState::DueToday,
        1 => DueState::DueTomorrow,
        2..=5 => DueState::DueSoon,
        _ => DueState::Upcoming,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RewardsView {
    pub earned: i64,
    pub bonus: i64,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StatementSummary {
    pub id: String,
    pub bank: String,
    pub product: String,
    pub card_ids: Vec<String>,
    pub statement_date: NaiveDate,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub due_date: NaiveDate,
    pub total_due: Paise,
    pub minimum_due: Paise,
    pub previous_balance: Paise,
    pub payments_and_credits: Paise,
    pub purchases_and_debits: Paise,
    pub finance_charges: Paise,
    pub rewards: Option<RewardsView>,
    pub checks: Vec<CheckResult>,
    pub worst: Status,
    pub due_state: DueState,
    pub paid_on: Option<NaiveDate>,
}

/// The registry's product name when the statement maps to a card, else the parser's.
pub fn product(s: &StoredStatement, registry: &Registry) -> String {
    s.card_last4s
        .iter()
        .find_map(|l| registry.find(s.bank, l))
        .map_or_else(|| format!("{} {}", s.bank.label(), s.product), |c| c.product.clone())
}

/// The API reports cashback in whole rupees (stored as paise) and points or coins as they are.
pub fn display_reward(unit: RewardUnit, amount: i64) -> i64 {
    match unit {
        RewardUnit::InrCashback => (amount + 50).div_euclid(100),
        _ => amount,
    }
}

pub fn statement_summary(s: &StoredStatement, registry: &Registry, today: NaiveDate) -> StatementSummary {
    StatementSummary {
        id: s.id.clone(),
        bank: s.bank.as_str().into(),
        product: product(s, registry),
        card_ids: registry.ids_for(s.bank, &s.card_last4s),
        statement_date: s.statement_date,
        period_start: s.period_start,
        period_end: s.period_end,
        due_date: s.due_date,
        total_due: s.summary.total_due,
        minimum_due: s.summary.minimum_due,
        previous_balance: s.summary.previous_balance,
        payments_and_credits: s.summary.payments_and_credits,
        purchases_and_debits: s.summary.purchases_and_debits,
        finance_charges: s.summary.finance_charges,
        rewards: s.rewards.map(|r| RewardsView {
            earned: display_reward(r.unit, r.earned),
            bonus: display_reward(r.unit, r.bonus),
            unit: r.unit.as_str().into(),
        }),
        checks: s.checks.clone(),
        worst: worst(&s.checks),
        due_state: due_state(s, today),
        paid_on: s.paid_on,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RewardView {
    pub amount: i64,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TxnView {
    pub id: i64,
    pub statement_id: String,
    pub card_id: String,
    pub date: NaiveDate,
    pub description: String,
    pub merchant: String,
    pub category: String,
    pub amount: Paise,
    pub direction: Direction,
    pub kind: TxnKind,
    pub reward: Option<RewardView>,
}

pub fn card_id(t: &StoredTxn, registry: &Registry) -> String {
    registry.find(t.bank, &t.card_last4).map_or_else(String::new, |c| c.id.clone())
}

pub fn txn_view(t: &StoredTxn, registry: &Registry) -> TxnView {
    TxnView {
        id: t.id,
        statement_id: t.statement_id.clone(),
        card_id: card_id(t, registry),
        date: t.date,
        description: t.description.clone(),
        merchant: t.merchant.clone(),
        category: t.category.clone(),
        amount: t.amount,
        direction: t.direction,
        kind: t.kind,
        reward: t.reward.map(|r| RewardView { amount: r.amount, unit: r.unit.as_str().into() }),
    }
}

/// Each card's latest statement, in registry order.
pub fn latest_per_card<'a>(
    statements: &'a [StoredStatement],
    registry: &'a Registry,
) -> Vec<(&'a Card, Option<&'a StoredStatement>)> {
    registry
        .cards
        .iter()
        .map(|c| {
            let latest = statements
                .iter()
                .filter(|s| registry.ids_for(s.bank, &s.card_last4s).contains(&c.id))
                .max_by_key(|s| s.statement_date);
            (c, latest)
        })
        .collect()
}

/// Latest statements of active cards, each once even when it covers several cards.
pub fn current_statements<'a>(statements: &'a [StoredStatement], registry: &'a Registry) -> Vec<&'a StoredStatement> {
    let mut out: Vec<&StoredStatement> = Vec::new();
    for (card, latest) in latest_per_card(statements, registry) {
        if let Some(s) = latest.filter(|_| card.active)
            && !out.iter().any(|o| o.id == s.id)
        {
            out.push(s);
        }
    }
    out
}

#[derive(Debug, Serialize)]
pub struct CardWithLatest {
    pub card: Card,
    pub latest: Option<StatementSummary>,
    /// Alerts no statement covers yet. Never part of any total.
    pub pending: PendingCount,
    /// None for a closed card or when no statement states the limit.
    pub limit: Option<LimitUse>,
    /// None for a closed card or one with no fee in cards.toml.
    pub fee_waiver: Option<FeeWaiver>,
}

#[derive(Debug, Serialize)]
pub struct NextDue {
    pub date: NaiveDate,
    pub card_ids: Vec<String>,
    pub amount: Paise,
}

#[derive(Debug, Serialize)]
pub struct Upcoming {
    pub date: NaiveDate,
    pub statement_id: String,
    pub card_ids: Vec<String>,
    pub amount: Paise,
    pub due_state: DueState,
}

#[derive(Debug, Serialize)]
pub struct Alert {
    pub level: Status,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statement_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SyncState {
    pub last_gmail_sync: Option<String>,
    pub gmail_ok: bool,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub total_outstanding: Paise,
    pub next_due: Option<NextDue>,
    pub cards: Vec<CardWithLatest>,
    pub upcoming: Vec<Upcoming>,
    pub alerts: Vec<Alert>,
    pub sync: SyncState,
}

pub fn overview(
    statements: &[StoredStatement],
    txns: &[StoredTxn],
    bank_alerts: &[crate::alerts::Alert],
    registry: &Registry,
    today: NaiveDate,
    sync: SyncState,
    pending: &[PendingTxn],
) -> Overview {
    let current = current_statements(statements, registry);
    let unpaid: Vec<&&StoredStatement> = current.iter().filter(|s| due_state(s, today) != DueState::Paid).collect();
    let mut upcoming: Vec<Upcoming> = unpaid
        .iter()
        .filter(|s| s.due_date <= today + Duration::days(30))
        .map(|s| Upcoming {
            date: s.due_date,
            statement_id: s.id.clone(),
            card_ids: registry.ids_for(s.bank, &s.card_last4s),
            amount: s.summary.total_due,
            due_state: due_state(s, today),
        })
        .collect();
    upcoming.sort_by_key(|u| u.date);
    let next_due = unpaid.iter().filter(|s| s.due_date >= today).min_by_key(|s| s.due_date).map(|s| NextDue {
        date: s.due_date,
        card_ids: registry.ids_for(s.bank, &s.card_last4s),
        amount: s.summary.total_due,
    });

    let mut alerts = Vec::new();
    if !sync.gmail_ok {
        alerts.push(Alert {
            level: Status::Warn,
            message: "Gmail sign-in needed: run `cardwatch login`".into(),
            statement_id: None,
        });
    }
    for s in &current {
        let label = registry.label(s.bank, &s.card_last4s, &s.product);
        if due_state(s, today) == DueState::Overdue {
            let days = (today - s.due_date).num_days();
            alerts.push(Alert {
                level: Status::Fail,
                message: format!("{label}: overdue by {days} day{}", if days == 1 { "" } else { "s" }),
                statement_id: Some(s.id.clone()),
            });
        }
        for c in s.checks.iter().filter(|c| c.status != Status::Pass) {
            alerts.push(Alert {
                level: c.status,
                message: format!("{label}: {}", c.message),
                statement_id: Some(s.id.clone()),
            });
        }
    }

    Overview {
        total_outstanding: unpaid.iter().map(|s| s.summary.total_due).sum(),
        next_due,
        cards: latest_per_card(statements, registry)
            .into_iter()
            .map(|(c, s)| CardWithLatest {
                card: c.clone(),
                latest: s.map(|s| statement_summary(s, registry, today)),
                pending: pending::count(pending, &c.id),
                limit: s.filter(|_| c.active).and_then(|s| limits::limit_use(s, bank_alerts)),
                fee_waiver: c.active.then(|| fees::fee_waiver(c, statements, txns, pending, registry, today)).flatten(),
            })
            .collect(),
        upcoming,
        alerts,
        sync,
    }
}

/// Debit purchases, fees, interest, tax and EMIs count; refunds subtract; payments and cashback don't.
pub fn spend(t: &StoredTxn) -> Paise {
    match (t.direction, t.kind) {
        (Direction::Debit, TxnKind::Purchase | TxnKind::Fee | TxnKind::Interest | TxnKind::Tax | TxnKind::Emi) => {
            t.amount
        }
        (Direction::Credit, TxnKind::Refund) => -t.amount,
        _ => 0,
    }
}

pub fn month(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

fn prev_month(m: &str) -> String {
    let d = NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").unwrap_or_default();
    month(d - Duration::days(1))
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct MonthlySpend {
    pub month: String,
    pub card_id: String,
    pub spend: Paise,
}

pub fn monthly_spend(
    txns: &[StoredTxn],
    registry: &Registry,
    from: Option<&str>,
    to: Option<&str>,
) -> Vec<MonthlySpend> {
    let mut by: BTreeMap<(String, String), Paise> = BTreeMap::new();
    for t in txns {
        let m = month(t.date);
        if from.is_some_and(|f| m.as_str() < f) || to.is_some_and(|x| m.as_str() > x) || spend(t) == 0 {
            continue;
        }
        *by.entry((m, card_id(t, registry))).or_default() += spend(t);
    }
    by.into_iter().map(|((month, card_id), spend)| MonthlySpend { month, card_id, spend }).collect()
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct CategorySpend {
    pub category: String,
    pub spend: Paise,
    pub prev_month: Paise,
}

pub fn category_spend(txns: &[StoredTxn], month_: Option<&str>) -> Vec<CategorySpend> {
    let Some(m) = month_.map(String::from).or_else(|| txns.iter().map(|t| month(t.date)).max()) else {
        return Vec::new();
    };
    let prev = prev_month(&m);
    let mut by: BTreeMap<String, (Paise, Paise)> = BTreeMap::new();
    for t in txns {
        let tm = month(t.date);
        if spend(t) == 0 || (tm != m && tm != prev) {
            continue;
        }
        let e = by.entry(t.category.clone()).or_default();
        if tm == m { e.0 += spend(t) } else { e.1 += spend(t) }
    }
    let mut out: Vec<CategorySpend> =
        by.into_iter().map(|(category, (spend, prev_month))| CategorySpend { category, spend, prev_month }).collect();
    out.sort_by(|a, b| b.spend.cmp(&a.spend).then(a.category.cmp(&b.category)));
    out
}

pub fn in_range(d: NaiveDate, from: Option<NaiveDate>, to: Option<NaiveDate>) -> bool {
    from.is_none_or(|f| d >= f) && to.is_none_or(|t| d <= t)
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct MerchantSpend {
    pub merchant: String,
    pub spend: Paise,
    pub count: usize,
}

pub fn top_merchants(
    txns: &[StoredTxn],
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    limit: usize,
) -> Vec<MerchantSpend> {
    let mut by: HashMap<&str, (Paise, usize)> = HashMap::new();
    for t in txns.iter().filter(|t| in_range(t.date, from, to) && spend(t) != 0) {
        let e = by.entry(&t.merchant).or_default();
        e.0 += spend(t);
        e.1 += usize::from(t.direction == Direction::Debit);
    }
    let mut out: Vec<MerchantSpend> =
        by.into_iter().map(|(m, (spend, count))| MerchantSpend { merchant: m.into(), spend, count }).collect();
    out.sort_by(|a, b| b.spend.cmp(&a.spend).then(a.merchant.cmp(&b.merchant)));
    out.truncate(limit);
    out
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct PricePoint {
    pub month: String,
    pub amount: Paise,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Subscription {
    pub merchant: String,
    pub card_id: String,
    pub monthly: Paise,
    pub last_charged: NaiveDate,
    pub months_seen: usize,
    pub price_history: Vec<PricePoint>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Emi {
    pub description: String,
    pub card_id: String,
    pub monthly: Paise,
    pub months_left: Option<i64>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Recurring {
    pub subscriptions: Vec<Subscription>,
    pub emis: Vec<Emi>,
    pub annual_subscription_cost: Paise,
}

fn month_index(m: &str) -> i32 {
    let d = NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").unwrap_or_default();
    d.year() * 12 + d.month0() as i32
}

/// A merchant charged on one card in at least 3 months, never skipping more than one month, with
/// the latest charge in the last two months of data.
pub fn recurring(txns: &[StoredTxn], registry: &Registry) -> Recurring {
    let latest = txns.iter().map(|t| month(t.date)).max().unwrap_or_default();
    let mut groups: BTreeMap<(String, String), BTreeMap<String, (Paise, NaiveDate)>> = BTreeMap::new();
    let mut emi_groups: BTreeMap<(String, String), Vec<&StoredTxn>> = BTreeMap::new();
    for t in txns.iter().filter(|t| t.direction == Direction::Debit) {
        let key = (t.merchant.clone(), card_id(t, registry));
        match t.kind {
            TxnKind::Purchase => {
                let e = groups.entry(key).or_default().entry(month(t.date)).or_insert((0, t.date));
                e.0 += t.amount;
                e.1 = e.1.max(t.date);
            }
            TxnKind::Emi => emi_groups.entry(key).or_default().push(t),
            _ => {}
        }
    }
    let mut subscriptions = Vec::new();
    for ((merchant, card_id), months) in groups {
        let idx: Vec<i32> = months.keys().map(|m| month_index(m)).collect();
        let regular = idx.windows(2).all(|w| w[1] - w[0] <= 2);
        let recent = idx.last().is_some_and(|l| month_index(&latest) - l <= 1);
        if months.len() < 3 || !regular || !recent {
            continue;
        }
        let (monthly, last_charged) = *months.values().last().expect("non-empty");
        subscriptions.push(Subscription {
            merchant,
            card_id,
            monthly,
            last_charged,
            months_seen: months.len(),
            price_history: months.iter().map(|(m, (a, _))| PricePoint { month: m.clone(), amount: *a }).collect(),
        });
    }
    let progress = regex::Regex::new(r"(\d+)\s*(?:/|OF)\s*(\d+)").expect("valid");
    let mut emis = Vec::new();
    for ((_, card_id), rows) in emi_groups {
        let last = rows.iter().max_by_key(|t| t.date).expect("non-empty");
        if month_index(&latest) - month_index(&month(last.date)) > 1 {
            continue;
        }
        let months_left = progress
            .captures(&last.description.to_uppercase())
            .and_then(|c| Some(c[2].parse::<i64>().ok()? - c[1].parse::<i64>().ok()?));
        emis.push(Emi { description: last.description.clone(), card_id, monthly: last.amount, months_left });
    }
    let annual_subscription_cost = subscriptions.iter().map(|s| s.monthly * 12).sum();
    Recurring { subscriptions, emis, annual_subscription_cost }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Fixed {
    pub subscriptions: Paise,
    pub emis: Paise,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Variable {
    pub p25: Paise,
    pub median: Paise,
    pub p75: Paise,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Total {
    pub low: Paise,
    pub mid: Paise,
    pub high: Paise,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Forecast {
    pub month: String,
    pub fixed: Fixed,
    pub variable: Variable,
    pub total: Total,
    pub months_of_history: usize,
}

fn percentile(sorted: &[Paise], p: usize) -> Paise {
    if sorted.is_empty() {
        return 0;
    }
    // Nearest rank.
    let rank = (p * sorted.len()).div_ceil(100).max(1);
    sorted[rank - 1]
}

/// Next month's spend: fixed (subscriptions, EMIs) plus the spread of the rest over up to 12 months.
pub fn forecast(txns: &[StoredTxn], registry: &Registry, today: NaiveDate) -> Forecast {
    let rec = recurring(txns, registry);
    let fixed_merchants: BTreeSet<(&str, &str)> =
        rec.subscriptions.iter().map(|s| (s.merchant.as_str(), s.card_id.as_str())).collect();
    let current = month(today);
    let mut by_month: BTreeMap<String, Paise> = BTreeMap::new();
    for t in txns {
        let m = month(t.date);
        let cid = card_id(t, registry);
        if m >= current || t.kind == TxnKind::Emi || fixed_merchants.contains(&(t.merchant.as_str(), cid.as_str())) {
            continue;
        }
        *by_month.entry(m).or_default() += spend(t);
    }
    let mut variable: Vec<Paise> = by_month.values().rev().take(12).copied().collect();
    variable.sort();
    let fixed = Fixed {
        subscriptions: rec.subscriptions.iter().map(|s| s.monthly).sum(),
        emis: rec.emis.iter().map(|e| e.monthly).sum(),
    };
    let v =
        Variable { p25: percentile(&variable, 25), median: percentile(&variable, 50), p75: percentile(&variable, 75) };
    let base = fixed.subscriptions + fixed.emis;
    let next = NaiveDate::from_ymd_opt(today.year() + i32::from(today.month() == 12), today.month() % 12 + 1, 1)
        .unwrap_or(today);
    Forecast {
        month: month(next),
        total: Total { low: base + v.p25, mid: base + v.median, high: base + v.p75 },
        fixed,
        variable: v,
        months_of_history: variable.len(),
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct YearTotal {
    pub year: i32,
    pub total: Paise,
}

#[derive(Debug, Serialize)]
pub struct Charges {
    pub charges: Vec<TxnView>,
    pub yearly: Vec<YearTotal>,
}

pub fn charges(txns: &[StoredTxn], registry: &Registry, from: Option<NaiveDate>, to: Option<NaiveDate>) -> Charges {
    let rows: Vec<&StoredTxn> = txns
        .iter()
        .filter(|t| t.kind.is_charge() && t.direction == Direction::Debit && in_range(t.date, from, to))
        .collect();
    let mut yearly: BTreeMap<i32, Paise> = BTreeMap::new();
    for t in &rows {
        *yearly.entry(t.date.year()).or_default() += t.amount;
    }
    Charges {
        charges: rows.iter().rev().map(|t| txn_view(t, registry)).collect(),
        yearly: yearly.into_iter().map(|(year, total)| YearTotal { year, total }).collect(),
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct RewardMonth {
    pub month: String,
    pub card_id: String,
    pub earned: i64,
    pub unit: String,
    pub inr_value: Paise,
}

/// Rewards by statement month. A shared statement splits by its rows' rewards when it has them.
pub fn rewards_monthly(statements: &[StoredStatement], txns: &[StoredTxn], registry: &Registry) -> Vec<RewardMonth> {
    let mut by: BTreeMap<(String, String), (i64, String, Paise)> = BTreeMap::new();
    for s in statements {
        let Some(r) = s.rewards else { continue };
        let ids = registry.ids_for(s.bank, &s.card_last4s);
        let Some(first) = ids.first() else { continue };
        let mut per_card: BTreeMap<String, i64> = BTreeMap::new();
        let rows: Vec<&StoredTxn> = txns.iter().filter(|t| t.statement_id == s.id && t.reward.is_some()).collect();
        if ids.len() > 1 && !rows.is_empty() {
            for t in rows {
                *per_card.entry(card_id(t, registry)).or_default() += t.reward.map_or(0, |r| r.amount);
            }
            let split: i64 = per_card.values().sum();
            *per_card.entry(first.clone()).or_default() += r.earned - split;
        } else {
            per_card.insert(first.clone(), r.earned);
        }
        for (cid, earned) in per_card {
            let value = registry.get(&cid).map_or(0, |c| c.point_value_paise) * earned;
            let e = by.entry((month(s.statement_date), cid)).or_insert((0, r.unit.as_str().into(), 0));
            e.0 += earned;
            e.2 += value;
        }
    }
    by.into_iter()
        .map(|((month, card_id), (earned, unit, inr_value))| {
            let earned = RewardUnit::parse(&unit).map_or(earned, |u| display_reward(u, earned));
            RewardMonth { month, card_id, earned, unit, inr_value }
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct TxnFilter {
    pub q: Option<String>,
    pub card: Option<String>,
    pub category: Option<String>,
    pub kind: Option<TxnKind>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

pub fn filter_txns<'a>(txns: &'a [StoredTxn], registry: &Registry, f: &TxnFilter) -> Vec<&'a StoredTxn> {
    let q = f.q.as_ref().map(|q| q.to_lowercase());
    let mut out: Vec<&StoredTxn> = txns
        .iter()
        .filter(|t| {
            in_range(t.date, f.from, f.to)
                && f.kind.is_none_or(|k| k == t.kind)
                && f.category.as_ref().is_none_or(|c| c == &t.category)
                && f.card.as_ref().is_none_or(|c| *c == card_id(t, registry))
                && q.as_ref()
                    .is_none_or(|q| t.description.to_lowercase().contains(q) || t.merchant.to_lowercase().contains(q))
        })
        .collect();
    out.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::fixtures::d;
    use crate::model::{Bank, Summary};

    fn stmt(id: &str, last4s: &[&str], date: NaiveDate, due: NaiveDate, total: i64) -> StoredStatement {
        StoredStatement {
            id: id.into(),
            bank: Bank::Icici,
            product: "Voyager".into(),
            card_last4s: last4s.iter().map(|s| s.to_string()).collect(),
            statement_date: date,
            period_start: date - Duration::days(30),
            period_end: date,
            due_date: due,
            summary: Summary {
                previous_balance: 0,
                payments_and_credits: 0,
                purchases_and_debits: total,
                finance_charges: 0,
                total_due: total,
                minimum_due: 100,
            },
            rewards: None,
            limits: None,
            paid_on: None,
            checks: vec![],
        }
    }

    fn txn(id: i64, merchant: &str, kind: TxnKind, direction: Direction, amount: i64, date: NaiveDate) -> StoredTxn {
        StoredTxn {
            id,
            statement_id: "s".into(),
            bank: Bank::Icici,
            date,
            description: merchant.into(),
            merchant: merchant.into(),
            category: "Other".into(),
            amount,
            direction,
            kind,
            card_last4: "3333".into(),
            reward: None,
        }
    }

    #[test]
    fn due_state_follows_the_reminder_windows() {
        let today = d(2026, 12, 12);
        let s = |due| stmt("a", &["3333"], d(2026, 11, 21), due, 100);
        assert_eq!(due_state(&s(d(2026, 12, 11)), today), DueState::Overdue);
        assert_eq!(due_state(&s(d(2026, 12, 12)), today), DueState::DueToday);
        assert_eq!(due_state(&s(d(2026, 12, 13)), today), DueState::DueTomorrow);
        assert_eq!(due_state(&s(d(2026, 12, 17)), today), DueState::DueSoon);
        assert_eq!(due_state(&s(d(2026, 12, 18)), today), DueState::Upcoming);
        let paid = StoredStatement { paid_on: Some(today), ..s(d(2026, 12, 11)) };
        assert_eq!(due_state(&paid, today), DueState::Paid);
    }

    #[test]
    fn cashback_rewards_are_reported_in_whole_rupees() {
        let registry = Registry::parse(crate::cards::SAMPLE).unwrap();
        let rewards = |unit, earned| crate::model::RewardSummary { earned, unit, stated_by_bank: true, bonus: 0 };
        let mut s = stmt("a", &["3333"], d(2026, 11, 21), d(2026, 12, 9), 100);
        s.rewards = Some(rewards(RewardUnit::InrCashback, 118400));
        assert_eq!(statement_summary(&s, &registry, d(2026, 12, 1)).rewards.unwrap().earned, 1184);
        s.rewards = Some(rewards(RewardUnit::Points, 76));
        assert_eq!(statement_summary(&s, &registry, d(2026, 12, 1)).rewards.unwrap().earned, 76);
    }

    #[test]
    fn shared_statement_counts_once_in_outstanding() {
        let registry = Registry::parse(crate::cards::SAMPLE).unwrap();
        let statements = vec![
            stmt("new", &["3333", "4444"], d(2026, 11, 21), d(2026, 12, 15), 25075),
            stmt("old", &["3333", "4444"], d(2026, 10, 21), d(2026, 11, 9), 99999),
        ];
        let o = overview(
            &statements,
            &[],
            &[],
            &registry,
            d(2026, 12, 12),
            SyncState { last_gmail_sync: None, gmail_ok: true },
            &[],
        );
        assert_eq!(o.total_outstanding, 25075);
        assert_eq!(o.next_due.as_ref().unwrap().card_ids, ["icici-voyager-3333", "icici-voyager-4444"]);
        assert_eq!(o.upcoming.len(), 1);
        let with_latest: Vec<&str> =
            o.cards.iter().filter(|c| c.latest.is_some()).map(|c| c.card.id.as_str()).collect();
        assert_eq!(with_latest, ["icici-voyager-3333", "icici-voyager-4444"]);
    }

    #[test]
    fn spend_counts_purchases_and_fees_minus_refunds() {
        let registry = Registry::parse(crate::cards::SAMPLE).unwrap();
        let day = d(2026, 11, 5);
        let txns = vec![
            txn(1, "SHOP", TxnKind::Purchase, Direction::Debit, 1000, day),
            txn(2, "LATE FEE", TxnKind::Fee, Direction::Debit, 500, day),
            txn(3, "SHOP", TxnKind::Refund, Direction::Credit, 200, day),
            txn(4, "BPPY PYMT", TxnKind::Payment, Direction::Credit, 9999, day),
            txn(5, "CASHBACK", TxnKind::Cashback, Direction::Credit, 50, day),
        ];
        assert_eq!(
            monthly_spend(&txns, &registry, None, None),
            [MonthlySpend { month: "2026-11".into(), card_id: "icici-voyager-3333".into(), spend: 1300 }]
        );
        let top = top_merchants(&txns, None, None, 10);
        assert_eq!(top[0], MerchantSpend { merchant: "SHOP".into(), spend: 800, count: 1 });
    }

    #[test]
    fn monthly_charge_on_three_months_is_a_subscription() {
        let registry = Registry::parse(crate::cards::SAMPLE).unwrap();
        let txns: Vec<StoredTxn> = [d(2026, 9, 3), d(2026, 10, 3), d(2026, 11, 3)]
            .into_iter()
            .enumerate()
            .map(|(i, day)| txn(i as i64, "NETFLIX", TxnKind::Purchase, Direction::Debit, 64900, day))
            .chain([txn(9, "ONE OFF", TxnKind::Purchase, Direction::Debit, 100, d(2026, 11, 4))])
            .collect();
        let r = recurring(&txns, &registry);
        assert_eq!(r.subscriptions.len(), 1);
        assert_eq!((r.subscriptions[0].monthly, r.subscriptions[0].months_seen), (64900, 3));
        assert_eq!(r.annual_subscription_cost, 64900 * 12);
        let f = forecast(&txns, &registry, d(2026, 12, 12));
        assert_eq!(f.month, "2027-01");
        assert_eq!(f.fixed.subscriptions, 64900);
        assert_eq!((f.months_of_history, f.variable.median), (1, 100));
    }
}
