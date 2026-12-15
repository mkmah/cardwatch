use std::fmt;
use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;
use serde::{Deserialize, Serialize};

/// Money is always integer paise. No floats anywhere in money paths.
pub type Paise = i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bank {
    Hdfc,
    Icici,
    Axis,
}

impl Bank {
    pub const ALL: [Bank; 3] = [Bank::Hdfc, Bank::Icici, Bank::Axis];

    pub fn as_str(self) -> &'static str {
        match self {
            Bank::Hdfc => "hdfc",
            Bank::Icici => "icici",
            Bank::Axis => "axis",
        }
    }

    pub fn parse(s: &str) -> Option<Bank> {
        Bank::ALL.into_iter().find(|b| b.as_str() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            Bank::Hdfc => "HDFC",
            Bank::Icici => "ICICI",
            Bank::Axis => "Axis",
        }
    }
}

impl fmt::Display for Bank {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardUnit {
    InrCashback,
    Points,
    Neucoins,
}

impl RewardUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            RewardUnit::InrCashback => "inr_cashback",
            RewardUnit::Points => "points",
            RewardUnit::Neucoins => "neucoins",
        }
    }

    pub fn parse(s: &str) -> Option<RewardUnit> {
        [RewardUnit::InrCashback, RewardUnit::Points, RewardUnit::Neucoins].into_iter().find(|u| u.as_str() == s)
    }

    /// `42 points`, `₹1,184.00 cashback`, `20 NeuCoins`.
    pub fn describe(self, amount: i64) -> String {
        match self {
            RewardUnit::InrCashback => format!("{} cashback", format_inr(amount)),
            RewardUnit::Points => format!("{amount} points"),
            RewardUnit::Neucoins => format!("{amount} NeuCoins"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Debit,
    Credit,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Debit => "debit",
            Direction::Credit => "credit",
        }
    }

    pub fn parse(s: &str) -> Option<Direction> {
        [Direction::Debit, Direction::Credit].into_iter().find(|d| d.as_str() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TxnKind {
    Purchase,
    Payment,
    Refund,
    Cashback,
    Fee,
    Interest,
    Tax,
    Emi,
}

impl TxnKind {
    pub const ALL: [TxnKind; 8] = [
        TxnKind::Purchase,
        TxnKind::Payment,
        TxnKind::Refund,
        TxnKind::Cashback,
        TxnKind::Fee,
        TxnKind::Interest,
        TxnKind::Tax,
        TxnKind::Emi,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TxnKind::Purchase => "purchase",
            TxnKind::Payment => "payment",
            TxnKind::Refund => "refund",
            TxnKind::Cashback => "cashback",
            TxnKind::Fee => "fee",
            TxnKind::Interest => "interest",
            TxnKind::Tax => "tax",
            TxnKind::Emi => "emi",
        }
    }

    pub fn parse(s: &str) -> Option<TxnKind> {
        TxnKind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    pub fn is_charge(self) -> bool {
        matches!(self, TxnKind::Fee | TxnKind::Interest | TxnKind::Tax)
    }
}

/// Smallest unit: paise for inr_cashback, whole points or coins otherwise. Negative for a reversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reward {
    pub amount: i64,
    pub unit: RewardUnit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Txn {
    pub date: NaiveDate,
    pub description: String,
    /// Always positive; `direction` carries the sign.
    pub amount: Paise,
    pub direction: Direction,
    pub kind: TxnKind,
    pub card_last4: String,
    pub reward: Option<Reward>,
}

/// Normalized across banks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub previous_balance: Paise,
    pub payments_and_credits: Paise,
    pub purchases_and_debits: Paise,
    pub finance_charges: Paise,
    pub total_due: Paise,
    pub minimum_due: Paise,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewardSummary {
    pub earned: i64,
    pub unit: RewardUnit,
    pub stated_by_bank: bool,
    /// Earned outside any single transaction (bonus programs), stated separately.
    pub bonus: i64,
}

/// The credit limit a statement or alert states. `available` may already deduct unbilled charges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub total: Paise,
    pub available: Paise,
}

/// What a parser reads off one statement PDF. The caller keys it by the PDF's sha256.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Statement {
    pub bank: Bank,
    pub product: String,
    pub card_last4s: Vec<String>,
    pub statement_date: NaiveDate,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub due_date: NaiveDate,
    pub summary: Summary,
    pub txns: Vec<Txn>,
    pub rewards: Option<RewardSummary>,
    /// None when the statement does not state its limit in a form the parser knows.
    pub limits: Option<Limits>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub bank: Bank,
    pub field: &'static str,
    pub detail: String,
}

impl ParseError {
    pub fn new(bank: Bank, field: &'static str) -> Self {
        ParseError { bank, field, detail: "not found".into() }
    }

    pub fn with(bank: Bank, field: &'static str, detail: impl Into<String>) -> Self {
        ParseError { bank, field, detail: detail.into() }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: cannot parse {}: {}", self.bank, self.field, self.detail)
    }
}

impl std::error::Error for ParseError {}

static AMOUNT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(-?)(\d+)(?:\.(\d{2}))?$").unwrap());

/// Parse `1,23,456.78`, `123,456.78` or `4,000` to paise.
pub fn paise(text: &str) -> Option<Paise> {
    let cleaned = text.replace(',', "");
    let m = AMOUNT.captures(cleaned.trim())?;
    let rupees: i64 = m[2].parse().ok()?;
    let frac: i64 = m.get(3).map_or(Some(0), |f| f.as_str().parse().ok())?;
    let value = rupees * 100 + frac;
    Some(if &m[1] == "-" { -value } else { value })
}

/// Render paise in Indian grouping, e.g. 12345678 -> `₹1,23,456.78`.
pub fn format_inr(amount: i64) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    let abs = amount.unsigned_abs();
    let (rupees, p) = (abs / 100, abs % 100);
    format!("{sign}₹{}.{p:02}", group_indian(rupees))
}

/// `₹1,184` style, for whole-rupee display.
pub fn format_inr_whole(amount: i64) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    format!("{sign}₹{}", group_indian(amount.unsigned_abs() / 100))
}

fn group_indian(rupees: u64) -> String {
    let digits = rupees.to_string();
    let split = digits.len().saturating_sub(3);
    let (mut head, tail) = (&digits[..split], &digits[split..]);
    let mut groups = Vec::new();
    while head.len() > 2 {
        groups.insert(0, &head[head.len() - 2..]);
        head = &head[..head.len() - 2];
    }
    if !head.is_empty() {
        groups.insert(0, head);
    }
    groups.push(tail);
    groups.join(",")
}

/// Ordered: the first matching rule wins. A rule with a direction applies only to it.
static KIND_RULES: LazyLock<Vec<(Regex, Option<Direction>, TxnKind)>> = LazyLock::new(|| {
    let rule = |p: &str, d, k| (Regex::new(&format!("(?i){p}")).unwrap(), d, k);
    vec![
        rule(r"PAYMENT RECEIVED|BPPY PYMT|\bPYMT\b|AUTOPAY|PAYMENT.*THANK", Some(Direction::Credit), TxnKind::Payment),
        rule("CASHBACK", None, TxnKind::Cashback),
        rule("INTEREST|FINANCE CHARGE", None, TxnKind::Interest),
        rule(r"\b[ICS]?GST\b", None, TxnKind::Tax),
        rule(r"\bFEES?\b|MARK-?UP|SURCHARGE|PENALTY|LATE PAYMENT", None, TxnKind::Fee),
        rule(r"\bEMI\b", Some(Direction::Debit), TxnKind::Emi),
        rule("", Some(Direction::Credit), TxnKind::Refund),
    ]
});

pub fn classify(description: &str, direction: Direction) -> TxnKind {
    KIND_RULES
        .iter()
        .find(|(re, d, _)| d.is_none_or(|d| d == direction) && re.is_match(description))
        .map_or(TxnKind::Purchase, |(_, _, k)| *k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paise_parses_indian_and_western_grouping() {
        assert_eq!(paise("1,23,456.78"), Some(12345678));
        assert_eq!(paise("123,456.78"), Some(12345678));
        assert_eq!(paise("4,00,000"), Some(40000000));
        assert_eq!(paise("abc"), None);
        assert_eq!(format_inr(12345678), "₹1,23,456.78");
        assert_eq!(format_inr(-25075), "-₹250.75");
        assert_eq!(format_inr(5), "₹0.05");
        assert_eq!(format_inr_whole(118400), "₹1,184");
    }

    #[test]
    fn classify_uses_rule_order() {
        use Direction::*;
        assert_eq!(classify("BPPY PYMT DP123", Credit), TxnKind::Payment);
        assert_eq!(classify("CASHBACK CREDIT NOV26", Credit), TxnKind::Cashback);
        assert_eq!(classify("FLIPKART,BENGALURU", Credit), TxnKind::Refund);
        assert_eq!(classify("IGST-VPS1234", Debit), TxnKind::Tax);
        assert_eq!(classify("LATE FEE", Debit), TxnKind::Fee);
        assert_eq!(classify("FINANCE CHARGES", Debit), TxnKind::Interest);
        assert_eq!(classify("BLUE TOKAI COFFEE", Debit), TxnKind::Purchase);
    }
}
