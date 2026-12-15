//! Per-transaction alert emails. One table entry per bank email format, read from the message's
//! subject and its body text (HTML stripped, whitespace collapsed).

use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;
use serde::Serialize;

use crate::model::{Bank, Paise, paise};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Card,
    Upi,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Card => "card",
            Channel::Upi => "upi",
        }
    }

    pub fn parse(s: &str) -> Option<Channel> {
        [Channel::Card, Channel::Upi].into_iter().find(|c| c.as_str() == s)
    }
}

/// One debit as an alert email reports it. Rough: it never counts toward any total.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    /// The Gmail message id.
    pub id: String,
    pub bank: Bank,
    pub card_last4: String,
    pub date: NaiveDate,
    /// `HH:MM:SS` when the email gives one.
    pub time: Option<String>,
    /// Always positive: every alert is a debit.
    pub amount: Paise,
    /// As the email gives it. UPI alerts may only have a masked payee VPA.
    pub merchant: String,
    pub channel: Channel,
    /// The available credit limit after this debit, when the email states it.
    pub available: Option<Paise>,
}

struct Format {
    bank: Bank,
    channel: Channel,
    /// Lowercase text the subject contains.
    subject: &'static str,
    /// Named groups: amount, last4, merchant, date, and time and available (the credit limit
    /// left) when the email has them.
    body: &'static str,
    /// chrono format of the `date` group.
    date: &'static str,
}

const FORMATS: [Format; 5] = [
    Format {
        bank: Bank::Hdfc,
        channel: Channel::Card,
        subject: "payment was made using your credit card",
        body: r"Rs\.?\s*(?P<amount>AMOUNT)\s+has been debited from your HDFC Bank Credit Card ending\s+(?P<last4>\d{4})\s+towards\s+(?P<merchant>.+?)\s+on\s+(?P<date>\d{1,2} [a-z]{3}, \d{4})\s+at\s+(?P<time>\d{2}:\d{2}:\d{2})",
        date: "%d %b, %Y",
    },
    Format {
        bank: Bank::Hdfc,
        channel: Channel::Upi,
        subject: "upi txn",
        body: r"Rs\.?\s*(?P<amount>AMOUNT)\s+has been debited from your RuPay Credit Card\s*\(\s*ending\s+(?P<last4>\d{4})\s*\)\s*Paid to\s+(?P<merchant>.+?)\s+Date:\s*(?P<date>\d{2}-\d{2}-\d{2})\b",
        date: "%d-%m-%y",
    },
    Format {
        bank: Bank::Icici,
        channel: Channel::Card,
        subject: "transaction alert for your icici bank credit card",
        body: r"ICICI Bank Credit Card\s+XX\s*(?P<last4>\d{4})\s+has been used for a transaction of\s+INR\s*(?P<amount>AMOUNT)\s+on\s+(?P<date>[a-z]{3} \d{1,2}, \d{4})\s+at\s+(?P<time>\d{2}:\d{2}:\d{2})\s*\.\s*Info:\s*(?P<merchant>.+?)\s*\.(?:\s|$)(?:\s*The Available Credit Limit on your card is\s+INR\s*(?P<available>AMOUNT))?",
        date: "%b %d, %Y",
    },
    Format {
        bank: Bank::Axis,
        channel: Channel::Card,
        subject: "spent on credit card",
        body: r"Transaction Amount:\s*INR\s*(?P<amount>AMOUNT)\s+Merchant Name:\s*(?P<merchant>.+?)\s+Axis Bank Credit Card No\.\s*XX\s*(?P<last4>\d{4})\s+Date\s*&\s*Time:\s*(?P<date>\d{2}-\d{2}-\d{4}),?\s*(?P<time>\d{2}:\d{2}:\d{2})(?:\s*IST)?(?:\s*Available Limit\*?:\s*INR\s*(?P<available>AMOUNT))?",
        date: "%d-%m-%Y",
    },
    Format {
        bank: Bank::Axis,
        channel: Channel::Card,
        subject: "transaction alert on axis bank credit card",
        body: r"Transaction amount\s*\(INR\):\s*INR\s*(?P<amount>AMOUNT)\s+Merchant name:\s*(?P<merchant>.+?)\s+Axis Bank Credit Card No\.:\s*XX\s*(?P<last4>\d{4})\s+Date and time:\s*(?P<date>\d{2}-\d{2}-\d{4}),?\s*(?P<time>\d{2}:\d{2}:\d{2})",
        date: "%d-%m-%Y",
    },
];

static COMPILED: LazyLock<Vec<(&'static Format, Regex)>> = LazyLock::new(|| {
    FORMATS
        .iter()
        .map(|f| (f, Regex::new(&format!("(?i){}", f.body.replace("AMOUNT", r"\d[\d,]*(?:\.\d{1,2})?"))).unwrap()))
        .collect()
});

/// `209`, `640.5`, `1,234.00` to paise.
fn rupees(text: &str) -> Option<Paise> {
    let (rupees, frac) = text.split_once('.').unwrap_or((text, ""));
    paise(&format!("{rupees}.{frac:0<2}"))
}

/// Whether any of the bank's alert formats states the available limit.
pub fn states_limit(bank: Bank) -> bool {
    FORMATS.iter().any(|f| f.bank == bank && f.body.contains("(?P<available>"))
}

/// The alert in one email, or None when it matches no known format.
pub fn parse(id: &str, subject: &str, body: &str) -> Option<Alert> {
    let subject = subject.to_lowercase();
    COMPILED.iter().filter(|(f, _)| subject.contains(f.subject)).find_map(|(f, re)| {
        let m = re.captures(body)?;
        Some(Alert {
            id: id.to_string(),
            bank: f.bank,
            card_last4: m["last4"].to_string(),
            date: NaiveDate::parse_from_str(&m["date"], f.date).ok()?,
            time: m.name("time").map(|t| t.as_str().to_string()),
            amount: rupees(&m["amount"]).filter(|p| *p > 0)?,
            merchant: m["merchant"].trim().to_string(),
            channel: f.channel,
            available: m.name("available").and_then(|a| rupees(a.as_str())),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::fixtures::d;

    fn one(subject: &str, body: &str) -> Alert {
        parse("m1", subject, body).unwrap_or_else(|| panic!("no alert in {subject:?}"))
    }

    #[test]
    fn hdfc_card() {
        let a = one(
            "A payment was made using your Credit Card",
            "Dear Customer, Rs. 512.00 has been debited from your HDFC Bank Credit Card ending 1111 towards \
             SWIGGY GROCERY on 12 Dec, 2026 at 11:40:10 . Not you?",
        );
        assert_eq!(
            a,
            Alert {
                id: "m1".into(),
                bank: Bank::Hdfc,
                card_last4: "1111".into(),
                date: d(2026, 12, 12),
                time: Some("11:40:10".into()),
                amount: 51200,
                merchant: "SWIGGY GROCERY".into(),
                channel: Channel::Card,
                available: None,
            }
        );
    }

    #[test]
    fn hdfc_rupay_upi() {
        let a = one(
            "❗ You have done a UPI txn. Check details!",
            "Dear Customer, Rs.700.00 has been debited from your RuPay Credit Card (ending 2222) Paid to \
             ***************1234@hdfcbank Date: 01-12-26 UPI Transaction Reference Number: 123456789012",
        );
        assert_eq!(
            (a.bank, a.card_last4.as_str(), a.date, a.time, a.amount, a.merchant.as_str(), a.channel),
            (Bank::Hdfc, "2222", d(2026, 12, 1), None, 70000, "***************1234@hdfcbank", Channel::Upi)
        );
    }

    #[test]
    fn icici_card() {
        let a = one(
            "Transaction alert for your ICICI Bank Credit Card",
            "Dear Customer, Your ICICI Bank Credit Card XX3333 has been used for a transaction of INR 2,150.00 on \
             Dec 12, 2026 at 14:05:00. Info: MYNTRA. The Available Credit Limit on your card is INR 1,00,000.00",
        );
        assert_eq!(
            (a.bank, a.card_last4.as_str(), a.date, a.time.as_deref(), a.amount, a.merchant.as_str()),
            (Bank::Icici, "3333", d(2026, 12, 12), Some("14:05:00"), 215000, "MYNTRA")
        );
        assert_eq!(a.available, Some(10000000));
        let without = one(
            "Transaction alert for your ICICI Bank Credit Card",
            "Your ICICI Bank Credit Card XX3333 has been used for a transaction of INR 5.00 on Dec 12, 2026 at \
             14:05:00. Info: SHOP.",
        );
        assert_eq!(without.available, None);
    }

    #[test]
    fn axis_current_with_every_amount_shape() {
        let body = |amount: &str| {
            format!(
                "13-12-2026 Dear Customer, Here's the summary of your Axis Bank Credit Card Transaction: \
                 Transaction Amount: INR {amount} Merchant Name: Meesho In Axis Bank Credit Card No. XX5555 \
                 Date & Time: 13-12-2026, 09:30:00 IST Available Limit*: INR 185000"
            )
        };
        let a = one("INR 209 spent on credit card no. XX5555", &body("209"));
        assert_eq!(
            (a.bank, a.card_last4.as_str(), a.date, a.time.as_deref(), a.amount, a.merchant.as_str()),
            (Bank::Axis, "5555", d(2026, 12, 13), Some("09:30:00"), 20900, "Meesho In")
        );
        assert_eq!(a.available, Some(18500000));
        for (text, paise) in [("640.5", 64050), ("54321.2", 5432120), ("1,234.00", 123400)] {
            assert_eq!(one("INR x spent on credit card no. XX5555", &body(text)).amount, paise, "{text}");
        }
    }

    #[test]
    fn axis_older() {
        let a = one(
            "Transaction alert on Axis Bank Credit Card",
            "Transaction amount (INR): INR 24500 Merchant name: ACME HOMES Axis Bank Credit Card No.: XX5555 \
             Date and time: 20-11-2026 18:20:00 IST",
        );
        assert_eq!(
            (a.bank, a.card_last4.as_str(), a.date, a.time.as_deref(), a.amount, a.merchant.as_str()),
            (Bank::Axis, "5555", d(2026, 11, 20), Some("18:20:00"), 2450000, "ACME HOMES")
        );
        assert_eq!(a.available, None);
    }

    #[test]
    fn only_axis_and_icici_alerts_state_the_limit() {
        assert!(states_limit(Bank::Axis) && states_limit(Bank::Icici));
        assert!(!states_limit(Bank::Hdfc));
    }

    #[test]
    fn non_transactions_do_not_parse() {
        for (subject, body) in [
            (
                "❗ You have done a UPI txn. Check details!",
                "Dear Customer, Rs.5000.00 is debited from your account ending 9999 towards VPA someone@okbank \
                 on 01-12-26.",
            ),
            (
                "A payment was declined on your HDFC Bank Credit Card",
                "Rs. 512.00 payment on your HDFC Bank Credit Card ending 1111 at SWIGGY GROCERY was declined.",
            ),
            (
                "Online usage is turned off for your HDFC Bank Credit Card",
                "Online usage is turned off for your Credit Card ending 1111, so a payment of Rs. 99.00 was \
                 declined at SOME STORE on 12 Dec, 2026.",
            ),
            (
                "Your Axis Bank Credit Card is ready for Apple Pay",
                "Add your Axis Bank Credit Card No. XX5555 to Wallet.",
            ),
            ("Claim your Meesho voucher now", "Spend INR 209 on your Axis Bank Credit Card No. XX5555 to claim."),
        ] {
            assert_eq!(parse("m1", subject, body), None, "{subject}");
        }
    }

    #[test]
    fn a_known_body_under_a_foreign_subject_does_not_parse() {
        let body = "Rs. 512.00 has been debited from your HDFC Bank Credit Card ending 1111 towards SHOP on \
                    12 Dec, 2026 at 11:40:10 .";
        assert_eq!(parse("m1", "Your statement is ready", body), None);
    }
}
