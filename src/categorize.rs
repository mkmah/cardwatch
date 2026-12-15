//! Merchant normalization and the default category rule table.

use std::sync::LazyLock;

use regex::Regex;

use crate::model::TxnKind;

static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    // Payment-gateway prefixes and trailing reference numbers carry no merchant identity.
    Regex::new(r"^(?:PYU\*|PAYU\*|RAZ\*|RAZORPAY\*|CCA\*|PAYTM\*|SI\s+|UPI-|POS\s+)+").unwrap()
});
static NON_LETTERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^A-Z&' ]+").unwrap());

/// `SWIGGY*ORDER 12345,BANGALORE` -> `SWIGGY ORDER`. Up to three words, letters only, no city.
pub fn merchant(description: &str) -> String {
    let upper = description.to_uppercase();
    let head = upper.split(',').next().unwrap_or("");
    let head = NOISE.replace(head.trim(), "");
    let letters = NON_LETTERS.replace_all(&head, " ");
    let words: Vec<&str> = letters.split_whitespace().filter(|w| w.len() > 1 || *w == "&").take(3).collect();
    if words.is_empty() { upper.trim().to_string() } else { words.join(" ") }
}

/// Ordered: the first rule with a keyword at the start of a merchant word wins.
const RULES: &[(&str, &[&str])] = &[
    ("Groceries", &["BLINKIT", "ZEPTO", "BIGBASKET", "INSTAMART", "DMART", "GROCER", "SUPERMARKET", "JIOMART"]),
    (
        "Food & dining",
        &[
            "SWIGGY",
            "ZOMATO",
            "RESTAURANT",
            "CAFE",
            "COFFEE",
            "KITCHEN",
            "PIZZA",
            "BURGER",
            "STARBUCKS",
            "EATS",
            "FOOD",
        ],
    ),
    (
        "Travel",
        &[
            "MAKEMYTRIP",
            "MMT",
            "IRCTC",
            "INDIGO",
            "AIRLINE",
            "AIR INDIA",
            "AIRWAYS",
            "AIRPORT",
            "HOTEL",
            "UBER",
            "OLA",
            "RAPIDO",
            "CLEARTRIP",
            "IXIGO",
        ],
    ),
    ("Fuel", &["PETROL", "FUEL", "HPCL", "BPCL", "IOCL", "SHELL", "INDIAN OIL"]),
    ("Bills & utilities", &["AIRTEL", "JIO", "VODAFONE", "ELECTRICITY", "BESCOM", "BROADBAND", "GAS", "WATER", "BILL"]),
    (
        "Subscriptions",
        &["NETFLIX", "SPOTIFY", "YOUTUBE", "PRIME", "HOTSTAR", "APPLE", "GOOGLE", "OPENAI", "ANTHROPIC", "CLAUDE"],
    ),
    ("Shopping", &["FLIPKART", "AMAZON", "MYNTRA", "AJIO", "NYKAA", "TATA CLIQ", "MEESHO", "CROMA", "IKEA"]),
    ("Health", &["PHARMACY", "APOLLO", "HOSPITAL", "MEDPLUS", "CLINIC", "HEALTH", "TATA MG"]),
];

pub fn category(merchant: &str, kind: TxnKind) -> String {
    match kind {
        TxnKind::Payment => return "Payments".into(),
        TxnKind::Cashback => return "Cashback".into(),
        TxnKind::Fee | TxnKind::Interest | TxnKind::Tax => return "Fees & charges".into(),
        TxnKind::Emi => return "EMI".into(),
        TxnKind::Purchase | TxnKind::Refund => {}
    }
    let padded = format!(" {merchant}");
    RULES
        .iter()
        .find(|(_, keys)| keys.iter().any(|k| padded.contains(&format!(" {k}"))))
        .map_or("Other", |(name, _)| name)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merchant_drops_city_gateway_and_reference_numbers() {
        assert_eq!(merchant("FLIPKART,BENGALURU"), "FLIPKART");
        assert_eq!(merchant("PYU*Swiggy Food 123456"), "SWIGGY FOOD");
        assert_eq!(merchant("NETFLIX.COM MUMBAI"), "NETFLIX COM MUMBAI");
        assert_eq!(merchant("12345"), "12345");
    }

    #[test]
    fn category_uses_kind_then_rule_order() {
        assert_eq!(category("SWIGGY INSTAMART", TxnKind::Purchase), "Groceries");
        assert_eq!(category("SWIGGY", TxnKind::Purchase), "Food & dining");
        assert_eq!(category("FLIPKART", TxnKind::Refund), "Shopping");
        assert_eq!(category("BPPY PYMT", TxnKind::Payment), "Payments");
        assert_eq!(category("IGST", TxnKind::Tax), "Fees & charges");
        assert_eq!(category("CORNER STORE", TxnKind::Purchase), "Other");
        assert_eq!(category("AIRTEL PAYMENTS", TxnKind::Purchase), "Bills & utilities");
        assert_eq!(category("COCA COLA", TxnKind::Purchase), "Other");
    }
}
