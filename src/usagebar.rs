// SPDX-License-Identifier: MIT
//
// Locating and invoking the `ai-usagebar` CLI.

use std::path::PathBuf;

use crate::model::Report;

/// cosmic-panel launches applets from a session that does not necessarily have
/// the user's shell PATH, so `~/.local/bin` (the default `cargo install` and
/// release-tarball location) is frequently missing. Resolve explicitly instead
/// of trusting PATH alone.
fn resolve(binary: &str) -> PathBuf {
    let mut candidates = Vec::new();

    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        candidates.push(home.join(".local/bin").join(binary));
        candidates.push(home.join(".cargo/bin").join(binary));
    }
    candidates.push(PathBuf::from("/usr/local/bin").join(binary));
    candidates.push(PathBuf::from("/usr/bin").join(binary));

    candidates
        .into_iter()
        .find(|p| p.is_file())
        // Fall back to a bare name so PATH still gets a chance.
        .unwrap_or_else(|| PathBuf::from(binary))
}

/// Run `ai-usagebar usage --json` and parse the result.
pub async fn fetch() -> Result<Report, String> {
    let bin = resolve("ai-usagebar");

    let output = tokio::process::Command::new(&bin)
        .args(["usage", "--json"])
        .output()
        .await
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                "ai-usagebar not found. Install it to ~/.local/bin.".to_string()
            }
            _ => format!("failed to run {}: {e}", bin.display()),
        })?;

    // A non-zero exit still often carries a usable report (individual vendors
    // failing is normal), so only treat it as fatal if stdout will not parse.
    let parsed = serde_json::from_slice::<Report>(&output.stdout);

    match parsed {
        Ok(report) => Ok(report),
        Err(e) if output.status.success() => {
            Err(format!("could not parse ai-usagebar output: {e}"))
        }
        Err(_) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let msg = stderr.trim();
            Err(if msg.is_empty() {
                format!("ai-usagebar exited with {}", output.status)
            } else {
                msg.lines().next().unwrap_or(msg).to_string()
            })
        }
    }
}

/// Open the interactive TUI in a terminal.
pub fn open_tui() {
    let tui = resolve("ai-usagebar-tui");

    // Ghostty first, then cosmic-term (the COSMIC default) and other common
    // terminals.
    let terminals: [(&str, &[&str]); 5] = [
        ("ghostty", &["-e"]),
        ("cosmic-term", &["-e"]),
        ("alacritty", &["-e"]),
        ("foot", &["-e"]),
        ("xterm", &["-e"]),
    ];

    for (term, args) in terminals {
        let spawned = std::process::Command::new(term)
            .args(args)
            .arg(&tui)
            .spawn();

        if spawned.is_ok() {
            return;
        }
    }

    eprintln!("cosmic-applet-ai-usage: no usable terminal found to launch {tui:?}");
}
