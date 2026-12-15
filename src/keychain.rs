//! macOS Keychain access through `security`. Secrets never reach logs or error messages.

use std::process::{Command, Stdio};

pub const PDF_PASSWORD: &str = "cardwatch-pdf-password";
pub const DISCORD_WEBHOOK: &str = "cardwatch-discord-webhook";
pub const GOOGLE_CLIENT: &str = "cardwatch-google-client";
pub const GOOGLE_TOKEN: &str = "cardwatch-google-token";
pub const GOOGLE_TOKEN_ACCOUNT: &str = "gmail";

pub fn read(service: &str, account: Option<&str>) -> Option<String> {
    let mut cmd = Command::new("security");
    cmd.args(["find-generic-password", "-s", service, "-w"]);
    if let Some(a) = account {
        cmd.args(["-a", a]);
    }
    let out = cmd.stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?;
    let s = s.strip_suffix('\n').unwrap_or(&s);
    (!s.is_empty()).then(|| s.to_string())
}

/// Store or replace a secret. The value goes through `-w` as an argument, as the Python version did.
pub fn write(service: &str, account: &str, secret: &str) -> anyhow::Result<()> {
    let status = Command::new("security")
        .args(["add-generic-password", "-U", "-a", account, "-s", service, "-w", secret])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    anyhow::ensure!(status.success(), "could not write Keychain item {service}");
    Ok(())
}
