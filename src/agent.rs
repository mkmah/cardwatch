//! launchd LaunchAgent: run `cardwatch serve` at login, logging to ~/Library/Logs/cardwatch.

use std::path::{Path, PathBuf};
use std::process::Command;

pub const LABEL: &str = "local.cardwatch";

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn plist(exe: &Path, log_dir: &Path, extra_args: &[String]) -> String {
    let mut args = vec![exe.display().to_string(), "serve".to_string()];
    args.extend(extra_args.iter().cloned());
    let args: String = args.iter().map(|a| format!("\n        <string>{}</string>", xml_escape(a))).collect();
    let log = xml_escape(&log_dir.join("cardwatch.log").display().to_string());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>{args}
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>ProcessType</key>
    <string>Background</string>
    <key>StandardOutPath</key>
    <string>{log}</string>
    <key>StandardErrorPath</key>
    <string>{log}</string>
</dict>
</plist>
"#
    )
}

pub struct Installed {
    pub plist_path: PathBuf,
    pub loaded: bool,
}

/// Write the plist, then (re)load it with launchctl unless `load` is false.
pub fn install(extra_args: &[String], load: bool) -> anyhow::Result<Installed> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("HOME is not set"))?);
    let log_dir = home.join("Library/Logs/cardwatch");
    let agents = home.join("Library/LaunchAgents");
    std::fs::create_dir_all(&log_dir)?;
    std::fs::create_dir_all(&agents)?;
    let plist_path = agents.join(format!("{LABEL}.plist"));
    let exe = std::env::current_exe()?.canonicalize()?;
    let tmp = plist_path.with_extension("plist.tmp");
    std::fs::write(&tmp, plist(&exe, &log_dir, extra_args))?;
    std::fs::rename(&tmp, &plist_path)?;
    if !load {
        return Ok(Installed { plist_path, loaded: false });
    }
    let uid = String::from_utf8(Command::new("id").arg("-u").output()?.stdout)?.trim().to_string();
    let domain = format!("gui/{uid}");
    // Not loaded yet is fine; bootstrap below loads the new plist either way.
    let _ = Command::new("launchctl").args(["bootout", &format!("{domain}/{LABEL}")]).status();
    let status = Command::new("launchctl").args(["bootstrap", &domain]).arg(&plist_path).status()?;
    anyhow::ensure!(status.success(), "launchctl bootstrap failed ({status})");
    Ok(Installed { plist_path, loaded: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_runs_serve_at_login_and_logs_to_library_logs() {
        let p = plist(Path::new("/opt/cardwatch & co/cardwatch"), Path::new("/Users/x/Library/Logs/cardwatch"), &[]);
        assert!(p.contains("<string>/opt/cardwatch &amp; co/cardwatch</string>\n        <string>serve</string>"));
        assert!(p.contains("<key>RunAtLoad</key>\n    <true/>"));
        assert!(p.contains("<string>/Users/x/Library/Logs/cardwatch/cardwatch.log</string>"));
        assert!(p.contains(&format!("<string>{LABEL}</string>")));
    }
}
