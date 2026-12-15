//! Picks the card list to embed, and builds the web dashboard into web/dist so rust-embed can embed it.
//!
//! Runs `pnpm --dir web install --frozen-lockfile && pnpm --dir web build` when web/dist is
//! missing or older than its sources. Without pnpm, or with CARDWATCH_SKIP_WEB set, the binary
//! serves a placeholder page instead.

use std::path::Path;
use std::process::Command;
use std::time::SystemTime;

const SOURCES: [&str; 7] = [
    "web/src",
    "web/index.html",
    "web/package.json",
    "web/pnpm-lock.yaml",
    "web/pnpm-workspace.yaml",
    "web/vite.config.ts",
    "web/tsconfig.json",
];

fn newest(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_dir() {
        return meta.modified().ok();
    }
    std::fs::read_dir(path).ok()?.flatten().filter_map(|e| newest(&e.path())).max()
}

fn run(args: &[&str]) -> bool {
    Command::new("pnpm").args(args).status().is_ok_and(|s| s.success())
}

/// Embeds cards.toml, or cards.sample.toml in a clone without one.
fn card_list() {
    println!("cargo:rerun-if-changed=cards.toml");
    println!("cargo:rerun-if-changed=cards.sample.toml");
    let file = if Path::new("cards.toml").exists() { "cards.toml" } else { "cards.sample.toml" };
    let dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    println!("cargo:rustc-env=CARDWATCH_CARDS_TOML={dir}/{file}");
}

fn main() {
    card_list();
    for p in SOURCES.iter().chain(&["web/dist"]) {
        println!("cargo:rerun-if-changed={p}");
    }
    println!("cargo:rerun-if-env-changed=CARDWATCH_SKIP_WEB");
    if std::env::var_os("CARDWATCH_SKIP_WEB").is_some() || !Path::new("web/package.json").exists() {
        return;
    }
    let built = newest(Path::new("web/dist/index.html"));
    let sources = SOURCES.iter().filter_map(|p| newest(Path::new(p))).max();
    if built.is_some() && built >= sources {
        return;
    }
    if !(run(&["--dir", "web", "install", "--frozen-lockfile"]) && run(&["--dir", "web", "build"])) {
        println!("cargo:warning=web dashboard not built (pnpm missing or failed); serving the placeholder page");
    }
}
