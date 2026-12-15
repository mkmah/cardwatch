//! The unlock boundary: PDF bytes in, (bank, pdfplumber-equivalent text) out.

use std::collections::HashMap;
use std::fmt;

use mupdf::TextPageFlags;
use mupdf::pdf::{PdfDocument, PdfObject};
use sha2::{Digest, Sha256};

use crate::keychain;
use crate::layout::{Ch, page_text};
use crate::model::Bank;

/// A bank's statement text contains its marker; markers are checked in this order.
const BANK_MARKERS: [(Bank, &str); 4] = [
    (Bank::Hdfc, "HDFC Bank Credit Cards GSTIN"),
    (Bank::Icici, "ICICI Bank Credit Card GST Number"),
    (Bank::Axis, "Axis Bank VISA Credit Card Statement"),
    // Axis Select statements name no card network in their heading.
    (Bank::Axis, "Your cheque should be payable to Axis Bank"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdfError {
    Unreadable(String),
    Locked,
    UnknownBank,
}

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PdfError::Unreadable(e) => write!(f, "not a readable PDF: {e}"),
            PdfError::Locked => write!(
                f,
                "no stored password unlocks it (Keychain service {:?}, accounts hdfc, icici, axis)",
                keychain::PDF_PASSWORD
            ),
            PdfError::UnknownBank => write!(f, "unlocked the PDF but it matches no known bank"),
        }
    }
}

impl std::error::Error for PdfError {}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn detect_bank(text: &str) -> Option<Bank> {
    BANK_MARKERS.iter().find(|(_, m)| text.contains(m)).map(|(b, _)| *b)
}

/// Each bank's PDF password from the Keychain, skipping banks without one.
pub fn keychain_passwords() -> Vec<String> {
    Bank::ALL.iter().filter_map(|b| keychain::read(keychain::PDF_PASSWORD, Some(b.as_str()))).collect()
}

/// Unlock in memory and return (bank, text). Pages are separated by form feeds.
pub fn pdf_text(bytes: &[u8], passwords: &[String]) -> Result<(Bank, String), PdfError> {
    let text = extract_text(bytes, passwords)?;
    let bank = detect_bank(&text).ok_or(PdfError::UnknownBank)?;
    Ok((bank, text))
}

pub fn extract_text(bytes: &[u8], passwords: &[String]) -> Result<String, PdfError> {
    let unreadable = |e: mupdf::Error| PdfError::Unreadable(e.to_string());
    let mut doc = PdfDocument::from_bytes(bytes).map_err(unreadable)?;
    if doc.needs_password().map_err(unreadable)? {
        let mut unlocked = false;
        for pw in passwords {
            if doc.authenticate(pw).unwrap_or(false) {
                unlocked = true;
                break;
            }
        }
        if !unlocked {
            return Err(PdfError::Locked);
        }
    }
    let descents = font_descents(&doc);
    let mut pages = Vec::new();
    for page in doc.pages().map_err(unreadable)? {
        let page = page.map_err(unreadable)?;
        let tp = page
            .to_text_page(TextPageFlags::PRESERVE_WHITESPACE | TextPageFlags::INHIBIT_SPACES)
            .map_err(unreadable)?;
        let mut chars = Vec::new();
        for block in tp.blocks() {
            for line in block.lines() {
                for c in line.chars() {
                    let Some(ch) = c.char() else { continue };
                    let q = c.quad();
                    let upright = (q.ur.y - q.ul.y).abs() < 0.01 && q.ur.x > q.ul.x;
                    let xs = [q.ul.x, q.ur.x, q.ll.x, q.lr.x];
                    let ys = [q.ul.y, q.ur.y, q.ll.y, q.lr.y];
                    let min = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min);
                    let max = |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max);
                    let (top, bottom) = if upright {
                        let font = c.font().map(|f| f.name().to_string()).unwrap_or_default();
                        let desc = descents.get(&font).copied().unwrap_or(0.0) * c.size();
                        (c.origin().y - desc - c.size(), c.origin().y - desc)
                    } else {
                        (min(ys), max(ys))
                    };
                    chars.push(Ch { x0: min(xs), x1: max(xs), top, bottom, upright, c: ch });
                }
            }
        }
        pages.push(page_text(&chars));
    }
    Ok(pages.join("\x0c"))
}

fn name(o: &PdfObject) -> Option<String> {
    o.as_name().ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// pdfminer sizes a char box with the top-level font dict's /FontDescriptor /Descent, which is 0
/// for Type0 fonts. MuPDF exposes neither, so read it from the font objects, keyed by the name
/// MuPDF reports (BaseFont capped at 31 chars).
fn font_descents(doc: &PdfDocument) -> HashMap<String, f32> {
    let mut m = HashMap::new();
    for num in 1..doc.count_objects().unwrap_or(0) as i32 {
        let Ok(Some(o)) = doc.new_indirect(num, 0).and_then(|r| r.resolve()) else { continue };
        if !o.is_dict().unwrap_or(false) {
            continue;
        }
        let get = |k: &str| o.get_dict(k).ok().flatten();
        if get("Type").and_then(|t| name(&t)).as_deref() != Some("Font") {
            continue;
        }
        let sub = get("Subtype").and_then(|t| name(&t)).unwrap_or_default();
        if sub.starts_with("CIDFontType") {
            continue;
        }
        let Some(base) = get("BaseFont").and_then(|t| name(&t)) else { continue };
        let descent = if sub == "Type0" {
            0.0
        } else {
            get("FontDescriptor")
                .and_then(|fd| fd.get_dict("Descent").ok().flatten())
                .and_then(|v| v.as_float().ok())
                .unwrap_or(0.0)
                / 1000.0
        };
        m.insert(base.chars().take(31).collect(), descent);
    }
    m
}
