// SPDX-License-Identifier: MIT
//
// Applet settings, kept in COSMIC's own config store the way pop-os/cosmic-applets
// does it: one RON file per key under
// `~/.config/cosmic/dev.sieben.CosmicAppletAiUsage/v1/`, read with the
// `CosmicConfigEntry` derive and watched by `Core::watch_config`, so a saved
// change applies at once. Every key is optional; a missing key keeps its
// default, so with no files at all the applet shows upstream's single gauge.

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use serde::{Deserialize, Serialize};

/// How the panel colors its numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextColor {
    /// Green, yellow, orange, red by severity (ai-usagebar's palette).
    #[default]
    Severity,
    /// The panel's own text color while usage is low; yellow, orange and red
    /// still show as usage gets close to the limit.
    Theme,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
pub struct Settings {
    /// `vendors`: ai-usagebar entry ids, e.g. `["anthropic", "supergrok"]`.
    /// One chip per vendor in this order. Empty keeps the single gauge.
    pub vendors: Vec<String>,
    /// `show_reset`: add the time until reset after each chip's value.
    pub show_reset: bool,
    /// `text_color`: `"severity"` (default) or `"theme"`.
    pub text_color: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            vendors: Vec::new(),
            show_reset: true,
            text_color: "severity".into(),
        }
    }
}

impl Settings {
    /// Initial read at startup; later changes arrive through `watch_config`.
    pub fn load(app_id: &str) -> Self {
        match cosmic_config::Config::new(app_id, Self::VERSION) {
            Ok(config) => match Self::get_entry(&config) {
                Ok(settings) => settings,
                Err((errors, settings)) => {
                    report_errors(&errors);
                    settings
                }
            },
            Err(e) => {
                eprintln!("cosmic-applet-ai-usage: settings unavailable: {e}");
                Self::default()
            }
        }
    }

    pub fn text_color(&self) -> TextColor {
        match self.text_color.as_str() {
            "theme" => TextColor::Theme,
            _ => TextColor::Severity,
        }
    }

    /// The configured vendor ids, each once, in the order first listed.
    pub fn vendors(&self) -> Vec<String> {
        let mut seen = Vec::new();
        for id in &self.vendors {
            if !seen.contains(id) {
                seen.push(id.clone());
            }
        }
        seen
    }
}

/// A key that is simply not set is normal; anything else (a file that does
/// not parse, e.g. `theme` without quotes) is logged so it is not silent.
pub fn report_errors(errors: &[cosmic_config::Error]) {
    for e in errors.iter().filter(|e| e.is_err()) {
        eprintln!("cosmic-applet-ai-usage: ignoring a settings file: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_color_parses_and_falls_back_to_severity() {
        let with = |s: &str| Settings {
            text_color: s.into(),
            ..Settings::default()
        };
        assert_eq!(with("theme").text_color(), TextColor::Theme);
        assert_eq!(with("severity").text_color(), TextColor::Severity);
        assert_eq!(with("purple").text_color(), TextColor::Severity);
    }

    #[test]
    fn defaults_match_the_original_applet() {
        let s = Settings::default();
        assert!(s.vendors().is_empty());
        assert!(s.show_reset);
        assert_eq!(s.text_color(), TextColor::Severity);
    }

    #[test]
    fn duplicate_vendors_are_dropped() {
        let s = Settings {
            vendors: vec!["a".into(), "b".into(), "a".into()],
            ..Settings::default()
        };
        assert_eq!(s.vendors(), ["a", "b"]);
    }
}
