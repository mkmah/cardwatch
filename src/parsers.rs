//! Pure text -> Statement parsers, one per bank.

use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::{Captures, Regex};

use crate::model::{
    Bank, Direction, Limits, Paise, ParseError, Reward, RewardSummary, RewardUnit, Statement, Summary, Txn, classify,
    paise,
};

const AMT: &str = r"\d[\d,]*\.\d{2}";

type Result<T> = std::result::Result<T, ParseError>;

pub fn parse(bank: Bank, text: &str) -> Result<Statement> {
    match bank {
        Bank::Hdfc => parse_hdfc(text),
        Bank::Icici => parse_icici(text),
        Bank::Axis => parse_axis(text),
    }
}

fn re(pattern: &str) -> Regex {
    Regex::new(&format!("(?m){pattern}")).expect("valid pattern")
}

fn find<'t>(bank: Bank, field: &'static str, pattern: &str, text: &'t str) -> Result<Captures<'t>> {
    re(pattern).captures(text).ok_or(ParseError::new(bank, field))
}

fn date(bank: Bank, field: &'static str, s: &str, fmt: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(s, fmt).map_err(|e| ParseError::with(bank, field, format!("{s:?}: {e}")))
}

fn amount(bank: Bank, field: &'static str, s: &str) -> Result<Paise> {
    paise(s).ok_or_else(|| ParseError::with(bank, field, format!("not an amount: {s:?}")))
}

fn count(bank: Bank, field: &'static str, s: &str) -> Result<i64> {
    s.replace(',', "").parse().map_err(|_| ParseError::with(bank, field, format!("not a number: {s:?}")))
}

fn txn(day: NaiveDate, description: &str, amount: Paise, credit: bool, last4: &str, reward: Option<Reward>) -> Txn {
    let direction = if credit { Direction::Credit } else { Direction::Debit };
    Txn {
        date: day,
        description: description.to_string(),
        amount,
        direction,
        kind: classify(description, direction),
        card_last4: last4.to_string(),
        reward,
    }
}

/// The credit limit and available limit from the first two groups of `pattern`. A statement
/// without them still parses.
fn limits(pattern: &str, text: &str) -> Option<Limits> {
    let m = re(pattern).captures(text)?;
    Some(Limits { total: paise(&m[1])?, available: paise(&m[2])? })
}

/// A statement with no rows is real only when nothing moved on the account.
fn require_txns(bank: Bank, txns: Vec<Txn>, summary: &Summary) -> Result<Vec<Txn>> {
    if txns.is_empty() && (summary.purchases_and_debits != 0 || summary.payments_and_credits != 0) {
        return Err(ParseError::with(bank, "transactions", "no transaction rows"));
    }
    Ok(txns)
}

// HDFC writes the rupee sign as "C" and dates as "13 Dec, 2026".
const HDFC_DATE: &str = r"\d{1,2} \w{3}, \d{4}";
const HDFC_FMT: &str = "%d %b, %Y";
/// Under the header: minimum due and due date, then the total, available and cash limits.
const HDFC_LIMITS: &str =
    r"AVAILABLE CREDIT LIMIT AVAILABLE CASH LIMIT.*\n.*\nC(\d[\d,]*(?:\.\d{2})?) C(\d[\d,]*(?:\.\d{2})?) C";
static HDFC_TXN: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^(\d{{2}}/\d{{2}}/\d{{4}})\| \d{{2}}:\d{{2}} (.+?)(?: ([+-]) (\d[\d,]*))?( \+)? C ({AMT})(?: l)?$"))
});

pub fn parse_hdfc(text: &str) -> Result<Statement> {
    let b = Bank::Hdfc;
    let first_line = text.split('\n').next().unwrap_or("");
    let product = first_line.strip_suffix(" Credit Card Statement").unwrap_or(first_line);
    let product = product.strip_suffix(" HDFC Bank").unwrap_or(product).trim().to_string();
    let last4 = find(b, "card number", r"Credit Card No\. \d{6}X+(\d{4})", text)?[1].to_string();
    let stmt_date = find(b, "statement date", &format!("Statement Date ({HDFC_DATE})"), text)?;
    let period = find(b, "billing period", &format!("Billing Period ({HDFC_DATE}) - ({HDFC_DATE})"), text)?;
    let formula = find(b, "summary", &format!(r"^C({AMT}) C({AMT}) \+ C({AMT}) \+ C({AMT}) =$"), text)?;
    let total = find(b, "total due", &format!("^_ C({AMT})$"), text)?;
    let minimum = find(b, "minimum due and due date", &format!("^C({AMT}) ({HDFC_DATE})$"), text)?;

    let summary = Summary {
        previous_balance: amount(b, "summary", &formula[1])?,
        payments_and_credits: amount(b, "summary", &formula[2])?,
        purchases_and_debits: amount(b, "summary", &formula[3])?,
        finance_charges: amount(b, "summary", &formula[4])?,
        total_due: amount(b, "total due", &total[1])?,
        minimum_due: amount(b, "minimum due", &minimum[1])?,
    };

    let unit = if text.contains("NeuCoins") { RewardUnit::Neucoins } else { RewardUnit::Points };
    let mut txns = Vec::new();
    for m in HDFC_TXN.captures_iter(text) {
        // A leading "EMI" marks the row as eligible for EMI conversion, not an EMI.
        let desc = m[2].strip_prefix("EMI ").unwrap_or(&m[2]);
        let reward = match m.get(4) {
            Some(r) => {
                let n = count(b, "reward", r.as_str())?;
                Some(Reward { amount: if m.get(3).is_some_and(|s| s.as_str() == "-") { -n } else { n }, unit })
            }
            None => None,
        };
        let day = date(b, "transaction date", &m[1], "%d/%m/%Y")?;
        txns.push(txn(day, desc, amount(b, "transaction amount", &m[6])?, m.get(5).is_some(), &last4, reward));
    }

    Ok(Statement {
        bank: b,
        product,
        card_last4s: vec![last4.clone()],
        statement_date: date(b, "statement date", &stmt_date[1], HDFC_FMT)?,
        period_start: date(b, "billing period", &period[1], HDFC_FMT)?,
        period_end: date(b, "billing period", &period[2], HDFC_FMT)?,
        due_date: date(b, "due date", &minimum[2], HDFC_FMT)?,
        txns: require_txns(b, txns, &summary)?,
        summary,
        rewards: hdfc_rewards(text, unit)?,
        limits: limits(HDFC_LIMITS, text),
    })
}

fn hdfc_rewards(text: &str, unit: RewardUnit) -> Result<Option<RewardSummary>> {
    let b = Bank::Hdfc;
    let (m, bonus) = if unit == RewardUnit::Neucoins {
        // Columns: with bank (closing), opening, earned, transferred to Tata Neu, lapsed.
        (
            re(r"to Tata Neu\n(\d[\d,]*) (\d[\d,]*) (\d[\d,]*) (\d[\d,]*) (\d[\d,]*)$").captures(text),
            re(r"Bonus NeuCoins Summary\n(?:.*\n)*?Total (\d[\d,]*)$").captures(text),
        )
    } else {
        // Line 1: closing balance; line 2: opening, earned, disbursed, lapsed.
        (
            re(r"^(\d[\d,]*) Points Earned\n(\d[\d,]*) (\d[\d,]*) (\d[\d,]*) (\d[\d,]*)$").captures(text),
            re(r"Points Summary\n(?:.*\n)*?Total (\d[\d,]*) pts$").captures(text),
        )
    };
    let Some(m) = m else { return Ok(None) };
    Ok(Some(RewardSummary {
        earned: count(b, "rewards", &m[3])?,
        unit,
        stated_by_bank: true,
        bonus: bonus.map(|c| count(b, "bonus rewards", &c[1])).transpose()?.unwrap_or(0),
    }))
}

// ICICI writes the rupee sign as a backtick and a credit balance as "` CR". Only page 1 holds
// account data; the MITC pages after it carry illustrative example amounts. Statements before
// 2024 overprint their headings for bold, which doubles every letter of the text.
const ICICI_DATE: &str = r"[A-Z][a-z]+ \d{1,2}, \d{4}";
const ICICI_FMT: &str = "%B %d, %Y";
static ICICI_CARD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}X{8}(\d{4})$").unwrap());
static ICICI_PLAIN_TXN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?:^|\s)(\d{{2}}/\d{{2}}/\d{{4}}) \d{{6,}} (.+?) ({AMT})( CR)?$")).unwrap());
// An international row puts the foreign amount and currency between the points and the INR amount.
// A row can share its line with side text printed beside the table, so it need not start the line.
static ICICI_TXN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?:^|\s)(\d{{2}}/\d{{2}}/\d{{4}}) \d{{6,}} (.+?) (-?\d+)(?: \d[\d,]*(?:\.\d+)? [A-Z]{{3}})? ({AMT})( CR)?$"
    ))
    .unwrap()
});

pub fn parse_icici(text: &str) -> Result<Statement> {
    let b = Bank::Icici;
    let page = text.split('\x0c').next().unwrap_or("");
    let stmt_date =
        find(b, "statement date", &format!(r"(?:STATEMENT DATE|SSTTAATTEEMMEENNTT DDAATTEE)\n({ICICI_DATE})"), page)?;
    let due =
        find(b, "due date", &format!(r"(?:PAYMENT DUE DATE|PPAAYYMMEENNTT DDUUEE DDAATTEE)\n({ICICI_DATE})"), page)?;
    let period = find(b, "statement period", &format!("Statement period : ({ICICI_DATE}) to ({ICICI_DATE})"), page)?;
    let total = find(b, "total due", &format!(r"^Total Amount due\n`({AMT})( CR)?"), page)?;
    let minimum = find(b, "minimum due", &format!(r"^Minimum Amount due.*\n`({AMT})"), page)?;
    let summary = find(
        b,
        "summary",
        &format!(
            r"^Previous Balance Purchases / Charges Cash Advances Payments / Credits\n`({AMT})( CR)? `({AMT}) `({AMT}) `({AMT})$"
        ),
        page,
    )?;
    let credit_if =
        |amt: &str, cr: Option<regex::Match>| amount(b, "summary", amt).map(|v| if cr.is_some() { -v } else { v });

    // Cards without a reward program (the older Amazon Pay card) have no Reward column.
    let has_reward_column = page.contains("Transaction Details Reward");
    let mut txns = Vec::new();
    let mut cards: Vec<String> = Vec::new();
    // Long statements continue their rows onto the next pages, up to the MITC pages.
    let account_pages = text.split('\x0c').take_while(|p| !p.contains("on statement dated"));
    for line in account_pages.flat_map(|p| p.split('\n')) {
        if let Some(card) = ICICI_CARD.captures(line) {
            cards.push(card[1].to_string());
            continue;
        }
        let row = if has_reward_column {
            ICICI_TXN.captures(line).map(|m| (m.get(1), m.get(2), Some(m.get(3)), m.get(4), m.get(5)))
        } else {
            ICICI_PLAIN_TXN.captures(line).map(|m| (m.get(1), m.get(2), None, m.get(3), m.get(4)))
        };
        let Some((Some(day), Some(desc), points, Some(amt), credit)) = row else { continue };
        let Some(card) = cards.last() else {
            return Err(ParseError::with(b, "transactions", "row before any card heading"));
        };
        let reward = match points.flatten() {
            Some(p) => Some(Reward { amount: count(b, "reward points", p.as_str())?, unit: RewardUnit::Points }),
            None => None,
        };
        let day = date(b, "transaction date", day.as_str(), "%d/%m/%Y")?;
        let value = amount(b, "transaction amount", amt.as_str())?;
        txns.push(txn(day, desc.as_str(), value, credit.is_some(), card, reward));
    }

    let s = |i: usize| amount(b, "summary", &summary[i]);
    let summary = Summary {
        previous_balance: credit_if(&summary[1], summary.get(2))?,
        payments_and_credits: s(5)?,
        purchases_and_debits: s(3)? + s(4)?,
        finance_charges: 0,
        total_due: credit_if(&total[1], total.get(2))?,
        minimum_due: amount(b, "minimum due", &minimum[1])?,
    };
    let product = if page.contains("Amazon Pay balance") { "Amazon Pay" } else { "MakeMyTrip" };
    Ok(Statement {
        bank: b,
        product: product.into(),
        card_last4s: cards,
        statement_date: date(b, "statement date", &stmt_date[1], ICICI_FMT)?,
        period_start: date(b, "statement period", &period[1], ICICI_FMT)?,
        period_end: date(b, "statement period", &period[2], ICICI_FMT)?,
        due_date: date(b, "due date", &due[1], ICICI_FMT)?,
        txns: require_txns(b, txns, &summary)?,
        summary,
        rewards: icici_rewards(page)?,
        // Page 1 only: the MITC pages carry example "Credit Limit" lines.
        limits: limits(
            &format!(
                r"^Credit Limit \(Including cash\) Available Credit \(Including cash\) Cash Limit Available Cash\n(?:.*\n){{0,3}}?[^`\n]*`({AMT}) `({AMT}) `{AMT} `{AMT}$"
            ),
            page,
        ),
    })
}

fn icici_rewards(page: &str) -> Result<Option<RewardSummary>> {
    let Some(m) = re(r"My Cash earned.*\n(?:.*\n)*?(\d[\d,]*) (\d[\d,]*)$").captures(page) else { return Ok(None) };
    Ok(Some(RewardSummary {
        earned: count(Bank::Icici, "rewards", &m[1])?,
        unit: RewardUnit::Points,
        stated_by_bank: true,
        bonus: 0,
    }))
}

// Flipkart rows end in an amount and a cashback column, each Dr/Cr. Axis Select rows end in the
// amount alone. A zero amount carries no Dr/Cr.
static AXIS_CASHBACK_TXN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^(\d{{2}}/\d{{2}}/\d{{4}}) (.+?) ({AMT}) (Dr|Cr) ({AMT}) (Dr|Cr)$")).unwrap()
});
static AXIS_PLAIN_TXN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^(\d{{2}}/\d{{2}}/\d{{4}}) (.+?) ({AMT}) (Dr|Cr)$")).unwrap());

pub fn parse_axis(text: &str) -> Result<Statement> {
    let b = Bank::Axis;
    let dmy = r"\d{2}/\d{2}/\d{4}";
    let fmt = "%d/%m/%Y";
    let drcr = "(?: (Dr|Cr))?";
    let head =
        find(b, "payment summary", &format!(r"^({AMT}){drcr} ({AMT}){drcr} ({dmy}) - ({dmy}) ({dmy}) ({dmy})$"), text)?;
    let last4 = find(b, "card number", r"^\d{6}\*{6}(\d{4}) ", text)?[1].to_string();
    let s = find(
        b,
        "account summary",
        &format!(r"^({AMT}){drcr} ({AMT}) ({AMT}) ({AMT}) ({AMT}) ({AMT}) ({AMT}){drcr}"),
        text,
    )?;
    let signed = |i: usize| {
        amount(b, "account summary", &s[i])
            .map(|v| if s.get(i + 1).is_some_and(|d| d.as_str() == "Cr") { -v } else { v })
    };
    let a = |i: usize| amount(b, "account summary", &s[i]);
    let summary = Summary {
        previous_balance: signed(1)?,
        payments_and_credits: a(3)? + a(4)?,
        purchases_and_debits: a(5)? + a(6)? + a(7)?,
        finance_charges: 0,
        total_due: signed(8)?,
        minimum_due: amount(b, "minimum due", &head[3])?,
    };

    let body = text.split("**** End of Statement ****").next().unwrap_or("");
    let mut txns = Vec::new();
    for line in body.split('\n') {
        if let Some(m) = AXIS_CASHBACK_TXN.captures(line) {
            // Cashback "Cr" is earned; "Dr" reverses cashback on a refund.
            let cb = amount(b, "cashback", &m[5])?;
            let reward = Reward { amount: if &m[6] == "Cr" { cb } else { -cb }, unit: RewardUnit::InrCashback };
            let day = date(b, "transaction date", &m[1], fmt)?;
            txns.push(txn(day, &m[2], amount(b, "transaction amount", &m[3])?, &m[4] == "Cr", &last4, Some(reward)));
        } else if let Some(m) = AXIS_PLAIN_TXN.captures(line) {
            let day = date(b, "transaction date", &m[1], fmt)?;
            txns.push(txn(day, &m[2], amount(b, "transaction amount", &m[3])?, &m[4] == "Cr", &last4, None));
        }
    }

    // A statement whose rows carry cashback must state the cycle's total; one without has none.
    let has_cashback = txns.iter().any(|t| t.reward.is_some());
    let rewards = if has_cashback || text.contains("Cashback Earned Cashback Credited") {
        let earned =
            find(b, "cashback earned", &format!(r"^Cashback Earned Cashback Credited\n({AMT}) ({AMT})$"), text)?;
        Some(RewardSummary {
            earned: amount(b, "cashback earned", &earned[1])?,
            unit: RewardUnit::InrCashback,
            stated_by_bank: true,
            bonus: 0,
        })
    } else {
        None
    };
    let first_line = text.split('\n').next().unwrap_or("");
    let product = match first_line.strip_suffix(" credit card Statement") {
        Some(name) if !name.contains("Axis") => title_case(name),
        _ => "Flipkart".to_string(),
    };
    Ok(Statement {
        bank: b,
        product,
        card_last4s: vec![last4.clone()],
        statement_date: date(b, "statement date", &head[8], fmt)?,
        period_start: date(b, "statement period", &head[5], fmt)?,
        period_end: date(b, "statement period", &head[6], fmt)?,
        due_date: date(b, "due date", &head[7], fmt)?,
        txns: require_txns(b, txns, &summary)?,
        summary,
        rewards,
        // The card number line: credit limit, available credit limit, available cash limit.
        limits: limits(&format!(r"^\d{{6}}\*{{6}}\d{{4}} ({AMT}) ({AMT}) "), text),
    })
}

fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let lower = w.to_lowercase();
            let mut c = lower.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrecognised_text_raises_parse_error_naming_bank() {
        for bank in Bank::ALL {
            let err = parse(bank, "Some unrelated document\nwith no statement fields").unwrap_err();
            assert_eq!(err.bank, bank);
            assert!(!err.field.is_empty());
        }
    }

    #[test]
    fn unknown_bank_text_is_rejected() {
        assert_eq!(crate::pdf::detect_bank("A statement from some other bank"), None);
    }

    const ICICI_OLD: &str = "SSTTAATTEEMMEENNTT DDAATTEE\nSeptember 5, 2021\nPPAAYYMMEENNTT DDUUEE DDAATTEE\n\
September 23, 2021\nTotal Amount due\n`100.00 CR = + + -\nMinimum Amount due CREDIT SUMMARY\n`0.00\n\
Statement period : August 6, 2021 to September 5, 2021\n\
Previous Balance Purchases / Charges Cash Advances Payments / Credits\n`500.00 CR `1,450.00 `0.00 `1,050.00\n\
Date SerNo. Transaction Details Reward Intl.# Amount (in`)\n4000XXXXXXXX1111\n\
05/08/2021 1234567890 SHOP ONE IN 4 400.00\n\
06/08/2021 1234567891 FOREIGN SITE 10 12.50 USD 1,050.00\n\
Side text 18% 07/08/2021 1234567892 PAYMENT RECEIVED 0 1,050.00 CR\n\
\x0c08/08/2021 1234567893 CONTINUED ON PAGE TWO 0 9.00\n\
\x0cTotal Amount Due on statement dated Oct 08, 2023 9,999.00\n09/08/2021 1234567894 EXAMPLE 0 5.00";

    #[test]
    fn hdfc_limits_sit_two_lines_under_their_header() {
        let text = "TOTAL CREDIT LIMIT\n(Including Cash) AVAILABLE CREDIT LIMIT AVAILABLE CASH LIMIT MINIMUM DUE DUE DATE\n\
C200.00 13 Dec, 2026\nC4,00,000 C3,97,250 C1,60,000\nPast Dues OVER LIMIT";
        assert_eq!(limits(HDFC_LIMITS, text), Some(Limits { total: 40000000, available: 39725000 }));
        assert_eq!(limits(HDFC_LIMITS, "TOTAL CREDIT LIMIT\nC4,00,000"), None);
    }

    #[test]
    fn icici_limits_come_from_page_one_not_the_mitc_examples() {
        assert_eq!(parse_icici(ICICI_OLD).unwrap().limits, None);
        let text = ICICI_OLD.replace(
            "Statement period",
            "Credit Limit (Including cash) Available Credit (Including cash) Cash Limit Available Cash\n\
Interest will be charged if your\ntotal amount due is not paid `1,00,000.00 `90,000.50 `10,000.00 `0.00\n\
Statement period",
        ) + "\nCredit Limit 35,000.00";
        assert_eq!(parse_icici(&text).unwrap().limits, Some(Limits { total: 10000000, available: 9000050 }));
    }

    #[test]
    fn icici_reads_doubled_headings_credit_balances_and_international_rows() {
        let s = parse_icici(ICICI_OLD).unwrap();
        assert_eq!(s.statement_date, NaiveDate::from_ymd_opt(2021, 9, 5).unwrap());
        assert_eq!(s.summary.previous_balance, -50000);
        assert_eq!(s.summary.total_due, -10000);
        let rows: Vec<(&str, i64, Direction)> =
            s.txns.iter().map(|t| (t.description.as_str(), t.amount, t.direction)).collect();
        assert_eq!(
            rows,
            [
                ("SHOP ONE IN", 40000, Direction::Debit),
                ("FOREIGN SITE", 105000, Direction::Debit),
                ("PAYMENT RECEIVED", 105000, Direction::Credit),
                ("CONTINUED ON PAGE TWO", 900, Direction::Debit),
            ]
        );
        assert_eq!(s.txns[1].reward.unwrap().amount, 10);
    }

    const AXIS_SELECT: &str = "SELECT credit card Statement\nPAYMENT SUMMARY\n\
Total Payment Due Minimum Payment Due Statement Period Payment Due Date Statement Generation Date\n\
0.00 0.00 19/06/2026 - 18/07/2026 07/08/2026 18/07/2026\n\
999999******6666 100,000.00 100,000.00 20,000.00 Auto-Debit facility\n\
Previous Balance - Payments - Credits + Purchase + Cash Advance + Other Debit&Charges =Total Payment Due\n\
1,000.00 Dr 1,000.00 0.00 0.00 0.00 0.00 0.00 over years\n\
20/06/2026 PAYMENT RECEIVED THANK YOU 1,000.00 Cr\n**** End of Statement ****\nPayable to Axis Bank";

    #[test]
    fn axis_select_reads_single_amount_rows_and_unsigned_zero_balances() {
        let s = parse_axis(AXIS_SELECT).unwrap();
        assert_eq!((s.product.as_str(), s.card_last4s.as_slice()), ("Select", &["6666".to_string()][..]));
        assert_eq!((s.summary.previous_balance, s.summary.total_due), (100000, 0));
        assert_eq!(s.txns.len(), 1);
        assert_eq!((s.txns[0].kind, s.txns[0].reward), (crate::model::TxnKind::Payment, None));
        assert_eq!(s.rewards, None);
        assert_eq!(s.limits, Some(Limits { total: 10000000, available: 10000000 }));
    }

    #[test]
    fn a_statement_without_rows_is_accepted_only_when_nothing_moved() {
        let quiet = AXIS_SELECT
            .replace("1,000.00 Dr 1,000.00 0.00", "0.00 0.00 0.00")
            .replace("20/06/2026 PAYMENT RECEIVED THANK YOU 1,000.00 Cr\n", "");
        assert!(parse_axis(&quiet).unwrap().txns.is_empty());
        let missing = AXIS_SELECT.replace("20/06/2026 PAYMENT RECEIVED THANK YOU 1,000.00 Cr\n", "");
        assert_eq!(parse_axis(&missing).unwrap_err().field, "transactions");
    }
}
