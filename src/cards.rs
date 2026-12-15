//! The card registry from cards.toml. Statements map to cards by (bank, last4).

use std::path::Path;

use anyhow::{Context, bail};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::model::{Bank, Paise, RewardUnit};

/// cards.toml, or cards.sample.toml when the clone has no cards.toml (see build.rs).
pub const BUILTIN: &str = include_str!(env!("CARDWATCH_CARDS_TOML"));
/// The made-up card list the tests use, so they pass the same on every machine.
#[cfg(test)]
pub const SAMPLE: &str = include_str!("../cards.sample.toml");

/// An alert of at least this many rupees is a large purchase, unless cards.toml sets `large_purchase`.
const DEFAULT_LARGE_PURCHASE_RUPEES: i64 = 10_000;

/// Stable, distinguishable colors; a card without an explicit color gets one by hashing its id.
const PALETTE: [&str; 8] = ["#3B82F6", "#E5484D", "#30A46C", "#F5A524", "#8E4EC6", "#12A594", "#D6409F", "#E2814F"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Card {
    pub id: String,
    pub bank: Bank,
    pub product: String,
    pub last4: Option<String>,
    pub reward_unit: RewardUnit,
    pub active: bool,
    pub color: String,
    #[serde(skip)]
    pub point_value_paise: i64,
    #[serde(skip)]
    pub former_last4s: Vec<String>,
    #[serde(skip)]
    pub fee: Option<FeeRule>,
}

/// The renewal fee and the spend in one card year that waives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeeRule {
    /// Before GST.
    pub amount: Paise,
    pub waived_at: Paise,
    /// The start of any card year. Later and earlier years are whole years from it.
    pub year_starts: NaiveDate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    large_purchase: Option<i64>,
    card: Vec<Entry>,
}

/// `[card.fee]`, in rupees.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeeEntry {
    amount: i64,
    waived_at: i64,
    year_starts: NaiveDate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    bank: String,
    product: String,
    last4: Option<String>,
    reward_unit: String,
    active: Option<bool>,
    color: Option<String>,
    point_value_paise: Option<i64>,
    #[serde(default)]
    former_last4s: Vec<String>,
    fee: Option<FeeEntry>,
}

#[derive(Clone, Debug)]
pub struct Registry {
    pub cards: Vec<Card>,
    /// An alert of at least this much is reported as a large purchase.
    pub large_purchase: Paise,
}

/// Colors go by position in cards.toml, so cards never share one until there are more cards than colors.
fn palette_color(index: usize) -> String {
    PALETTE[index % PALETTE.len()].to_string()
}

impl Registry {
    pub fn parse(text: &str) -> anyhow::Result<Registry> {
        let file: File = toml::from_str(text).context("cards.toml")?;
        let mut cards = Vec::new();
        for e in file.card {
            let Some(bank) = Bank::parse(&e.bank) else { bail!("card {} has unknown bank {:?}", e.id, e.bank) };
            let Some(reward_unit) = RewardUnit::parse(&e.reward_unit) else {
                bail!("card {} has unknown reward_unit {:?}", e.id, e.reward_unit)
            };
            if cards.iter().any(|c: &Card| c.id == e.id || (c.last4.is_some() && c.bank == bank && c.last4 == e.last4))
            {
                bail!("card {} repeats an id or (bank, last4)", e.id);
            }
            let point_value_paise = e.point_value_paise.unwrap_or(match reward_unit {
                RewardUnit::InrCashback => 1,
                RewardUnit::Neucoins => 100,
                RewardUnit::Points => 25,
            });
            cards.push(Card {
                color: e.color.unwrap_or_else(|| palette_color(cards.len())),
                id: e.id,
                bank,
                product: e.product,
                last4: e.last4,
                reward_unit,
                active: e.active.unwrap_or(true),
                point_value_paise,
                former_last4s: e.former_last4s,
                fee: e.fee.map(|f| FeeRule {
                    amount: f.amount * 100,
                    waived_at: f.waived_at * 100,
                    year_starts: f.year_starts,
                }),
            });
        }
        Ok(Registry { cards, large_purchase: file.large_purchase.unwrap_or(DEFAULT_LARGE_PURCHASE_RUPEES) * 100 })
    }

    /// The file at `path` if given, else the cards.toml compiled into the binary.
    pub fn load(path: Option<&Path>) -> anyhow::Result<Registry> {
        match path {
            Some(p) => Registry::parse(&std::fs::read_to_string(p).with_context(|| p.display().to_string())?),
            None => Registry::parse(BUILTIN),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    pub fn find(&self, bank: Bank, last4: &str) -> Option<&Card> {
        self.cards.iter().find(|c| {
            c.bank == bank && (c.last4.as_deref() == Some(last4) || c.former_last4s.iter().any(|l| l == last4))
        })
    }

    /// Card ids on a statement, each once, in statement order.
    pub fn ids_for(&self, bank: Bank, last4s: &[String]) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        for c in last4s.iter().filter_map(|l| self.find(bank, l)) {
            if !ids.contains(&c.id) {
                ids.push(c.id.clone());
            }
        }
        ids
    }

    /// `HDFC Aurora ••1111`, or `ICICI Voyager ••3333 ••4444` for a shared statement.
    pub fn label(&self, bank: Bank, last4s: &[String], fallback: &str) -> String {
        let product = last4s
            .iter()
            .find_map(|l| self.find(bank, l))
            .map_or_else(|| format!("{} {fallback}", bank.label()), |c| c.product.clone());
        let digits: Vec<String> = last4s.iter().map(|l| format!("••{l}")).collect();
        format!("{product} {}", digits.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_registry_has_every_card_including_inactive_axis_select() {
        let r = Registry::parse(SAMPLE).unwrap();
        let ids: Vec<&str> = r.cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "hdfc-aurora",
                "hdfc-meadow",
                "hdfc-comet",
                "icici-voyager-3333",
                "icici-voyager-4444",
                "axis-harbor",
                "axis-summit",
                "icici-pebble"
            ]
        );
        assert!(!r.get("axis-summit").unwrap().active);
        assert!(r.get("hdfc-comet").unwrap().last4.is_none());
        assert_eq!(r.find(Bank::Icici, "4444").unwrap().id, "icici-voyager-4444");
        assert_eq!(r.ids_for(Bank::Icici, &["7771".into(), "7770".into()]), ["icici-pebble"]);
        let colors: std::collections::HashSet<_> = r.cards.iter().map(|c| &c.color).collect();
        assert_eq!(colors.len(), r.cards.len(), "every sample card has its own color");
    }

    #[test]
    fn label_lists_every_card_on_a_shared_statement() {
        let r = Registry::parse(SAMPLE).unwrap();
        assert_eq!(r.label(Bank::Icici, &["3333".into(), "4444".into()], "Voyager"), "ICICI Voyager ••3333 ••4444");
        assert_eq!(r.label(Bank::Hdfc, &["1111".into()], "Aurora"), "HDFC Aurora ••1111");
        assert_eq!(r.label(Bank::Axis, &["1234".into()], "Summit"), "Axis Summit ••1234");
        assert_eq!(r.label(Bank::Icici, &["9999".into()], "Voyager"), "ICICI Voyager ••9999");
    }

    #[test]
    fn fee_rules_are_in_paise() {
        let r = Registry::parse(SAMPLE).unwrap();
        assert_eq!(
            r.get("hdfc-aurora").unwrap().fee,
            Some(FeeRule {
                amount: 200000,
                waived_at: 50000000,
                year_starts: NaiveDate::from_ymd_opt(2026, 4, 15).unwrap()
            })
        );
        assert_eq!(r.get("icici-voyager-3333").unwrap().fee, None);
    }

    #[test]
    fn large_purchase_defaults_to_ten_thousand_rupees() {
        assert_eq!(Registry::parse(SAMPLE).unwrap().large_purchase, 1000000);
        let card = "[[card]]\nid='a'\nbank='hdfc'\nproduct='A'\nreward_unit='points'";
        assert_eq!(Registry::parse(card).unwrap().large_purchase, 1000000);
        assert_eq!(Registry::parse(&format!("large_purchase = 5000\n{card}")).unwrap().large_purchase, 500000);
    }

    #[test]
    fn rejects_unknown_bank_and_duplicate_cards() {
        assert!(Registry::parse("[[card]]\nid='x'\nbank='sbi'\nproduct='X'\nreward_unit='points'").is_err());
        let dup = "[[card]]\nid='a'\nbank='hdfc'\nproduct='A'\nlast4='1111'\nreward_unit='points'\n\
                   [[card]]\nid='b'\nbank='hdfc'\nproduct='B'\nlast4='1111'\nreward_unit='points'";
        assert!(Registry::parse(dup).is_err());
    }
}
