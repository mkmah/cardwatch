//! Statement integrity and hidden-charge checks. Each check is a pure function of the statement.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::model::{Direction, RewardUnit, Statement, Txn, format_inr};

/// HDFC writes off paise in the total due, so sums reconcile only to within ₹1.
pub const TOLERANCE: i64 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Warn,
    Fail,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Warn => "warn",
            Status::Fail => "fail",
        }
    }

    pub fn parse(s: &str) -> Option<Status> {
        [Status::Pass, Status::Warn, Status::Fail].into_iter().find(|x| x.as_str() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    pub id: String,
    pub status: Status,
    pub message: String,
}

fn result(id: &str, status: Status, message: String) -> CheckResult {
    CheckResult { id: id.to_string(), status, message }
}

fn close(a: i64, b: i64) -> bool {
    (a - b).abs() <= TOLERANCE
}

pub fn totals_reconcile(s: &Statement) -> CheckResult {
    let m = &s.summary;
    let expected = m.previous_balance - m.payments_and_credits + m.purchases_and_debits + m.finance_charges;
    if close(expected, m.total_due) {
        return result("totals_reconcile", Status::Pass, format!("total due {} reconciles", format_inr(m.total_due)));
    }
    result(
        "totals_reconcile",
        Status::Fail,
        format!(
            "previous - payments + purchases + charges = {}, stated total {}",
            format_inr(expected),
            format_inr(m.total_due)
        ),
    )
}

fn sum(txns: &[Txn], direction: Direction) -> i64 {
    txns.iter().filter(|t| t.direction == direction).map(|t| t.amount).sum()
}

pub fn rows_match_summary(s: &Statement) -> CheckResult {
    let (debits, credits) = (sum(&s.txns, Direction::Debit), sum(&s.txns, Direction::Credit));
    let want_debits = s.summary.purchases_and_debits + s.summary.finance_charges;
    let want_credits = s.summary.payments_and_credits;
    let mut problems = Vec::new();
    if !close(debits, want_debits) {
        problems.push(format!("debit rows {} vs summary {}", format_inr(debits), format_inr(want_debits)));
    }
    if !close(credits, want_credits) {
        problems.push(format!("credit rows {} vs summary {}", format_inr(credits), format_inr(want_credits)));
    }
    if !problems.is_empty() {
        return result("rows_match_summary", Status::Fail, problems.join("; "));
    }
    result("rows_match_summary", Status::Pass, format!("{} rows match the summary", s.txns.len()))
}

pub fn last_bill_paid(s: &Statement) -> CheckResult {
    let m = &s.summary;
    if m.payments_and_credits + TOLERANCE >= m.previous_balance {
        return result("last_bill_paid", Status::Pass, "previous balance paid in full".into());
    }
    let short = m.previous_balance - m.payments_and_credits;
    result(
        "last_bill_paid",
        Status::Warn,
        format!("last bill not paid in full ({} short), interest likely", format_inr(short)),
    )
}

static CHARGE_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)MARK-?UP|FOREX|CROSS CURRENCY|LATE (PAYMENT )?FEE|ANNUAL FEE|RENEWAL FEE").unwrap()
});

pub fn is_charge(t: &Txn) -> bool {
    t.direction == Direction::Debit && (t.kind.is_charge() || CHARGE_WORDS.is_match(&t.description))
}

pub fn charges(s: &Statement) -> CheckResult {
    let found: Vec<&Txn> = s.txns.iter().filter(|t| is_charge(t)).collect();
    if found.is_empty() {
        return result("charges", Status::Pass, "no fees, interest or taxes".into());
    }
    let listed: Vec<String> = found
        .iter()
        .map(|t| format!("{} {} {}", t.date.format("%d %b"), t.description, format_inr(t.amount)))
        .collect();
    result("charges", Status::Warn, format!("{} charge(s): {}", found.len(), listed.join("; ")))
}

static NON_LETTERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^A-Z ]+").unwrap());

/// Letters only, upper case, single spaces: `NETFLIX.COM MUMBAI` and `NETFLIX COM MUMBAI` match.
fn letters(description: &str) -> String {
    NON_LETTERS.replace_all(&description.to_uppercase(), " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn duplicates(s: &Statement) -> CheckResult {
    let debits: Vec<&Txn> = s.txns.iter().filter(|t| t.direction == Direction::Debit).collect();
    let mut pairs = Vec::new();
    for (i, a) in debits.iter().enumerate() {
        for b in &debits[i + 1..] {
            if a.card_last4 == b.card_last4
                && a.amount == b.amount
                && letters(&a.description) == letters(&b.description)
                && (a.date - b.date).num_days().abs() <= 2
            {
                pairs.push((a, b));
            }
        }
    }
    if pairs.is_empty() {
        return result("duplicates", Status::Pass, "no likely duplicates".into());
    }
    let listed: Vec<String> = pairs
        .iter()
        .map(|(a, b)| {
            format!(
                "{} {} on {} and {}",
                a.description,
                format_inr(a.amount),
                a.date.format("%d %b"),
                b.date.format("%d %b")
            )
        })
        .collect();
    result("duplicates", Status::Warn, format!("{} possible duplicate(s): {}", pairs.len(), listed.join("; ")))
}

pub fn rewards_reconcile(s: &Statement) -> CheckResult {
    let Some(r) = s.rewards else {
        return result("rewards_reconcile", Status::Pass, "no rewards summary on this statement".into());
    };
    let per_txn: Vec<i64> = s.txns.iter().filter_map(|t| t.reward.map(|r| r.amount)).collect();
    let fmt = |n: i64| match r.unit {
        RewardUnit::InrCashback => format_inr(n),
        unit => format!("{n} {}", unit.as_str()),
    };
    if per_txn.is_empty() && r.bonus == 0 {
        return result(
            "rewards_reconcile",
            Status::Pass,
            format!("bank states {} earned (no per-row rewards)", fmt(r.earned)),
        );
    }
    let total = per_txn.iter().sum::<i64>() + r.bonus;
    if total == r.earned {
        return result("rewards_reconcile", Status::Pass, format!("{} earned matches the rows", fmt(r.earned)));
    }
    let bonus = if r.bonus != 0 { " + bonus" } else { "" };
    result(
        "rewards_reconcile",
        Status::Fail,
        format!("rows{bonus} give {}, bank states {} earned", fmt(total), fmt(r.earned)),
    )
}

pub const CHECKS: [fn(&Statement) -> CheckResult; 6] =
    [totals_reconcile, rows_match_summary, last_bill_paid, charges, duplicates, rewards_reconcile];

pub fn run_checks(s: &Statement) -> Vec<CheckResult> {
    CHECKS.iter().map(|check| check(s)).collect()
}

pub fn worst(results: &[CheckResult]) -> Status {
    results.iter().map(|r| r.status).max().unwrap_or(Status::Pass)
}

#[cfg(test)]
pub mod fixtures {
    use chrono::NaiveDate;

    use crate::model::*;

    pub fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    pub fn txn(amount: i64, description: &str, direction: Direction) -> Txn {
        Txn {
            date: d(2026, 11, 5),
            description: description.into(),
            amount,
            direction,
            kind: classify(description, direction),
            card_last4: "1111".into(),
            reward: None,
        }
    }

    pub fn debit(amount: i64, description: &str) -> Txn {
        txn(amount, description, Direction::Debit)
    }

    pub fn credit(amount: i64, description: &str) -> Txn {
        txn(amount, description, Direction::Credit)
    }

    #[derive(Default)]
    pub struct S {
        pub txns: Vec<Txn>,
        pub previous: i64,
        pub payments: i64,
        pub purchases: i64,
        pub finance: i64,
        pub total: Option<i64>,
        pub minimum: i64,
        pub rewards: Option<RewardSummary>,
    }

    impl S {
        pub fn build(self) -> Statement {
            Statement {
                bank: Bank::Hdfc,
                product: "Test Card".into(),
                card_last4s: vec!["1111".into()],
                statement_date: d(2026, 11, 23),
                period_start: d(2026, 10, 24),
                period_end: d(2026, 11, 23),
                due_date: d(2026, 12, 13),
                summary: Summary {
                    previous_balance: self.previous,
                    payments_and_credits: self.payments,
                    purchases_and_debits: self.purchases,
                    finance_charges: self.finance,
                    total_due: self.total.unwrap_or(self.previous - self.payments + self.purchases + self.finance),
                    minimum_due: self.minimum,
                },
                txns: self.txns,
                rewards: self.rewards,
                limits: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;
    use crate::model::{Reward, RewardSummary};

    #[test]
    fn clean_statement_passes_every_check() {
        let s = S {
            txns: vec![debit(400000, "SHOP"), credit(1500000, "BPPY PYMT X")],
            previous: 1500040,
            payments: 1500000,
            purchases: 400000,
            total: Some(400000),
            ..S::default()
        }
        .build();
        let results = run_checks(&s);
        let ids: Vec<&str> = results.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            ["totals_reconcile", "rows_match_summary", "last_bill_paid", "charges", "duplicates", "rewards_reconcile"]
        );
        assert!(results.iter().all(|r| r.status == Status::Pass), "{results:?}");
    }

    #[test]
    fn totals_reconcile_fails_beyond_one_rupee() {
        let s = |total| S { previous: 10000, purchases: 5000, total: Some(total), ..S::default() }.build();
        assert_eq!(totals_reconcile(&s(15101)).status, Status::Fail);
        assert_eq!(totals_reconcile(&s(15100)).status, Status::Pass);
    }

    #[test]
    fn rows_match_summary_fails_on_missing_row() {
        let r = rows_match_summary(&S { txns: vec![debit(5000, "SHOP")], purchases: 8000, ..S::default() }.build());
        assert_eq!(r.status, Status::Fail);
        assert!(r.message.contains("debit rows ₹50.00 vs summary ₹80.00"), "{}", r.message);
    }

    #[test]
    fn rows_match_summary_fails_on_credit_mismatch() {
        let s = S { txns: vec![credit(5000, "BPPY PYMT")], previous: 9000, payments: 9000, ..S::default() };
        assert_eq!(rows_match_summary(&s.build()).status, Status::Fail);
    }

    #[test]
    fn last_bill_unpaid_warns() {
        let r = last_bill_paid(&S { previous: 500000, payments: 200000, ..S::default() }.build());
        assert_eq!(r.status, Status::Warn);
        assert!(r.message.contains("₹3,000.00 short"));
    }

    #[test]
    fn fee_and_tax_rows_warn() {
        let txns = vec![
            debit(10000, "SHOP"),
            debit(50000, "LATE FEE"),
            debit(9000, "IGST-VPS LATE FEE"),
            debit(2000, "FX MARKUP"),
        ];
        let r = charges(&S { txns, ..S::default() }.build());
        assert_eq!(r.status, Status::Warn);
        assert!(r.message.starts_with("3 charge(s)"), "{}", r.message);
    }

    #[test]
    fn duplicate_pair_warns_and_far_apart_does_not() {
        let on = |desc: &str, day: u32, card: &str| Txn {
            date: d(2026, 11, day),
            card_last4: card.into(),
            ..debit(29900, desc)
        };
        let check = |txns| duplicates(&S { txns, ..S::default() }.build()).status;
        assert_eq!(check(vec![on("NETFLIX.COM MUMBAI", 1, "1111"), on("NETFLIX COM MUMBAI", 3, "1111")]), Status::Warn);
        assert_eq!(check(vec![on("NETFLIX.COM MUMBAI", 1, "1111"), on("NETFLIX.COM MUMBAI", 4, "1111")]), Status::Pass);
        assert_eq!(check(vec![on("NETFLIX.COM MUMBAI", 1, "1111"), on("NETFLIX.COM MUMBAI", 2, "2222")]), Status::Pass);
    }

    #[test]
    fn rewards_reconcile_nets_reversals_and_fails_on_mismatch() {
        let cb = |n| Some(Reward { amount: n, unit: RewardUnit::InrCashback });
        let rows =
            vec![Txn { reward: cb(500), ..debit(10000, "SHOP") }, Txn { reward: cb(-100), ..credit(2000, "REFUND") }];
        let with = |earned| {
            let rewards = Some(RewardSummary { earned, unit: RewardUnit::InrCashback, stated_by_bank: true, bonus: 0 });
            rewards_reconcile(&S { txns: rows.clone(), rewards, ..S::default() }.build())
        };
        assert_eq!(with(400).status, Status::Pass);
        let failed = with(500);
        assert_eq!(failed.status, Status::Fail);
        assert!(failed.message.contains("₹4.00"), "{}", failed.message);
    }

    #[test]
    fn rewards_total_only_passes_with_info() {
        let rewards = Some(RewardSummary { earned: 20, unit: RewardUnit::Neucoins, stated_by_bank: true, bonus: 0 });
        let r = rewards_reconcile(&S { txns: vec![debit(100, "SHOP")], rewards, ..S::default() }.build());
        assert_eq!(r.status, Status::Pass);
        assert!(r.message.contains("no per-row rewards"));
    }
}
