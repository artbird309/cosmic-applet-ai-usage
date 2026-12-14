// SPDX-License-Identifier: MIT
//
// Deserialization of `ai-usagebar usage --json`.
//
// Every field is optional-by-default and unknown section types degrade to
// `Unknown` rather than failing the parse: ai-usagebar documents `severity` and
// `reset_at` as additive, so an older or newer binary must never leave the
// applet blank.
//
// `sections` is the authoritative list. ai-usagebar's own report.rs says:
//
//   "`metrics` remains available in JSON as a convenience view over only the
//    gauge rows; callers that need every reported value should consume this
//    ordered list."
//
// Reading only `metrics` silently drops `text` and `block` rows, which is where
// balance-based vendors (OpenRouter's dollar balance, credit blocks) report
// everything they have.

use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Report {
    #[serde(default)]
    pub entries: Vec<Entry>,
    /// Configured `[ui] primary` vendor id; null when the user never set one.
    #[serde(default)]
    pub primary: Option<String>,
}

impl Report {
    /// The entry shown on the panel: the configured primary if it has data,
    /// else the first vendor that returned anything.
    pub fn panel_entry(&self) -> Option<&Entry> {
        self.primary
            .as_deref()
            .and_then(|id| self.entries.iter().find(|e| e.id == id && e.is_ready()))
            .or_else(|| self.entries.iter().find(|e| e.is_ready()))
    }

    /// One panel chip per vendor id in `vendors`, in that order. A vendor that
    /// is ready shows its usual summary; one that is set up but failing shows
    /// "!" in the critical color so an expired login is visible on the panel.
    /// Unknown ids and vendors that were never set up are skipped.
    pub fn chips(&self, vendors: &[String], show_reset: bool) -> Vec<Chip> {
        vendors
            .iter()
            .filter_map(|id| self.entries.iter().find(|e| &e.id == id))
            .filter_map(|entry| {
                let brand = entry.brand().to_string();
                let label = entry.short_label();
                if entry.is_ready() {
                    let (text, severity) = if show_reset {
                        entry.panel_summary()?
                    } else {
                        entry.panel_value()?
                    };
                    Some(Chip {
                        brand,
                        label,
                        text,
                        severity,
                    })
                } else if let Failure::Broken(_) = entry.failure() {
                    Some(Chip {
                        brand,
                        label,
                        text: "!".into(),
                        severity: Severity::Critical,
                    })
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn ready(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.is_ready())
    }

    pub fn failed(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.is_ready())
    }
}

/// A vendor's compact panel item, e.g. brand "anthropic", text "14% · 4h 53m".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    /// ai-usagebar's `brand` slug, e.g. "anthropic"; picks the icon.
    pub brand: String,
    /// Shown instead of an icon when there is none, e.g. "cld".
    pub label: String,
    pub text: String,
    pub severity: Severity,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub display_name: String,
    /// Icon slug, e.g. "anthropic"; names a file in resources/vendors.
    #[serde(default)]
    pub brand: Option<String>,
    /// ai-usagebar's short label, e.g. "cld".
    #[serde(default)]
    pub short_name: Option<String>,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub stale: bool,
    #[serde(default)]
    pub error: Option<String>,
    /// Convenience view over gauge rows only.
    #[serde(default)]
    pub metrics: Vec<Metric>,
    /// Every reported value, in display order. Preferred.
    #[serde(default)]
    pub sections: Vec<Section>,
}

impl Entry {
    pub fn is_ready(&self) -> bool {
        self.status == "ready" && self.has_content()
    }

    /// A vendor can be "ready" with no gauge at all: OpenRouter reports a
    /// balance as a `text` row. Keying readiness off `metrics` alone would
    /// misreport those as failures.
    fn has_content(&self) -> bool {
        !self.metrics.is_empty()
            || self
                .sections
                .iter()
                .any(|s| !matches!(s, Section::Spacer | Section::Unknown))
    }

    pub fn title(&self) -> &str {
        if self.display_name.is_empty() {
            &self.id
        } else {
            &self.display_name
        }
    }

    /// The icon slug, falling back to the vendor id for an older CLI.
    pub fn brand(&self) -> &str {
        self.brand
            .as_deref()
            .filter(|b| !b.is_empty())
            .unwrap_or(&self.id)
    }

    /// ai-usagebar's `short_name` (e.g. "cld"), else the name's first letter.
    pub fn short_label(&self) -> String {
        match self.short_name.as_deref() {
            Some(short) if !short.is_empty() => short.to_string(),
            _ => self
                .title()
                .chars()
                .next()
                .map(|c| c.to_uppercase().collect())
                .unwrap_or_default(),
        }
    }

    /// Renderable rows, preferring the lossless list and falling back to the
    /// gauge-only view if an older CLI omitted `sections`.
    pub fn rows(&self) -> Vec<Section> {
        if self.sections.is_empty() {
            self.metrics
                .iter()
                .cloned()
                .map(|metric| Section::Metric { metric })
                .collect()
        } else {
            self.sections.clone()
        }
    }

    fn first_metric(&self) -> Option<&Metric> {
        self.metrics.first().or_else(|| {
            self.sections.iter().find_map(|s| match s {
                Section::Metric { metric } => Some(metric),
                _ => None,
            })
        })
    }

    /// The compact panel string plus the color to draw it in: the first gauge
    /// when there is one, otherwise the first plain value.
    pub fn panel_summary(&self) -> Option<(String, Severity)> {
        let (value, severity) = self.panel_value()?;
        match self.first_metric().and_then(Metric::reset_short) {
            Some(reset) => Some((format!("{value} · {reset}"), severity)),
            None => Some((value, severity)),
        }
    }

    /// Like `panel_summary` but without the reset time, e.g. "14%".
    pub fn panel_value(&self) -> Option<(String, Severity)> {
        if let Some(metric) = self.first_metric() {
            let value = if metric.value.is_empty() {
                format!("{}%", metric.percent.round())
            } else {
                metric.value.clone()
            };
            return Some((value, metric.severity()));
        }

        self.sections.iter().find_map(|section| match section {
            Section::Text { value, .. } if !value.is_empty() => {
                Some((value.clone(), Severity::Low))
            }
            _ => None,
        })
    }

    /// Distinguishes "you never set this vendor up" from "this vendor is set up
    /// and broke". Collapsing both into one message would hide an expired token
    /// or a network outage behind a line that reads as harmless.
    pub fn failure(&self) -> Failure<'_> {
        let Some(error) = self.error.as_deref() else {
            return Failure::NotConfigured;
        };

        // ai-usagebar's own wording for absent credentials.
        let unconfigured = error.contains("credentials error")
            || error.contains("no API key")
            || (error.contains("No such file") && error.contains("auth.json"));

        if unconfigured {
            Failure::NotConfigured
        } else {
            Failure::Broken(error)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure<'a> {
    /// No credentials supplied: the normal state for vendors you do not use.
    NotConfigured,
    /// Configured but failing: expired token, network error, API change.
    Broken(&'a str),
}

/// Mirrors ai-usagebar's `ReportSection`.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Section {
    Metric {
        #[serde(flatten)]
        metric: Metric,
    },
    Text {
        #[serde(default)]
        label: String,
        #[serde(default)]
        value: String,
    },
    Block {
        #[serde(default)]
        label: String,
        #[serde(default)]
        body: Vec<String>,
    },
    Spacer,
    /// A section type added by a newer ai-usagebar. Skipped, not fatal.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Metric {
    #[serde(default)]
    pub label: String,
    /// Preformatted display string, e.g. "14%".
    #[serde(default)]
    pub value: String,
    /// Accepts both ints and floats from the JSON.
    #[serde(default)]
    pub percent: f32,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
}

impl Metric {
    /// "Resets in 4h 53m · 2% elapsed · 12pts ahead" -> "4h 53m"
    ///
    /// `detail` is a human string, not a contract, so this is best-effort and
    /// returns None rather than guessing when the shape is unfamiliar.
    pub fn reset_short(&self) -> Option<&str> {
        let head = self.detail.as_deref()?.split('·').next()?.trim();
        let rest = head.strip_prefix("Resets in ")?.trim();
        (!rest.is_empty()).then_some(rest)
    }

    pub fn severity(&self) -> Severity {
        Severity::parse(self.severity.as_deref())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Severity {
    #[default]
    Low,
    Mid,
    High,
    Critical,
}

impl Severity {
    fn parse(raw: Option<&str>) -> Self {
        match raw.unwrap_or_default() {
            "critical" => Self::Critical,
            "high" => Self::High,
            "mid" | "medium" => Self::Mid,
            _ => Self::Low,
        }
    }

    /// Matches ai-usagebar's own default palette so the applet and the TUI
    /// agree on what "getting close to the limit" looks like.
    pub fn color(self) -> cosmic::iced::Color {
        let [r, g, b] = match self {
            Self::Low => [0x98, 0xc3, 0x79],
            Self::Mid => [0xe5, 0xc0, 0x7b],
            Self::High => [0xd1, 0x9a, 0x66],
            Self::Critical => [0xe0, 0x6c, 0x75],
        };
        cosmic::iced::Color::from_rgb8(r, g, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_report() {
        let raw = r#"{
            "entries": [
                {"id":"anthropic","display_name":"Claude","plan":"Claude Pro","status":"ready",
                 "stale":false,"error":null,
                 "metrics":[{"label":"Session (5h)","value":"14%","percent":14,
                             "detail":"Resets in 4h 53m · 2% elapsed","severity":"low"}],
                 "sections":[{"type":"spacer"},
                             {"type":"metric","label":"Session (5h)","value":"14%","percent":14,
                              "detail":"Resets in 4h 53m · 2% elapsed","severity":"low"}]},
                {"id":"openai","display_name":"Codex","status":"error",
                 "error":"io error at ~/.codex/auth.json","metrics":[],"sections":[]}
            ],
            "primary": null
        }"#;
        let report: Report = serde_json::from_str(raw).unwrap();

        assert_eq!(report.ready().count(), 1);
        assert_eq!(report.failed().count(), 1);

        let panel = report.panel_entry().unwrap();
        assert_eq!(panel.id, "anthropic");
        let (text, severity) = panel.panel_summary().unwrap();
        assert_eq!(text, "14% · 4h 53m");
        assert_eq!(severity, Severity::Low);
    }

    /// The regression that motivated consuming `sections`: a vendor whose whole
    /// report is a balance has an empty `metrics` array.
    #[test]
    fn balance_only_vendor_is_ready_and_shows_its_balance() {
        let raw = r#"{"entries":[{
            "id":"openrouter","display_name":"OpenRouter","status":"ready","metrics":[],
            "sections":[{"type":"text","label":"Balance","value":"$12.34"},
                        {"type":"text","label":"Today","value":"$0.56"}]
        }]}"#;
        let report: Report = serde_json::from_str(raw).unwrap();

        let entry = &report.entries[0];
        assert!(
            entry.is_ready(),
            "balance-only vendor must not read as failed"
        );
        assert_eq!(report.ready().count(), 1);
        assert_eq!(entry.panel_summary().unwrap().0, "$12.34");
        assert_eq!(entry.rows().len(), 2);
    }

    #[test]
    fn block_and_spacer_sections_survive() {
        let raw = r#"{"entries":[{"id":"x","status":"ready","sections":[
            {"type":"block","label":"Notes","body":["line one","line two"]},
            {"type":"spacer"}
        ]}]}"#;
        let report: Report = serde_json::from_str(raw).unwrap();
        let rows = report.entries[0].rows();

        match &rows[0] {
            Section::Block { label, body } => {
                assert_eq!(label, "Notes");
                assert_eq!(body.len(), 2);
            }
            other => panic!("expected block, got {other:?}"),
        }
        assert!(matches!(rows[1], Section::Spacer));
    }

    #[test]
    fn unknown_section_type_does_not_fail_the_parse() {
        let raw = r#"{"entries":[{"id":"x","status":"ready","sections":[
            {"type":"metric","percent":10,"value":"10%"},
            {"type":"some_future_row","whatever":true}
        ]}]}"#;
        let report: Report = serde_json::from_str(raw).unwrap();
        let rows = report.entries[0].rows();
        assert!(matches!(rows[1], Section::Unknown));
        assert!(report.entries[0].is_ready());
    }

    /// An older ai-usagebar that predates `sections` must still render.
    #[test]
    fn falls_back_to_metrics_when_sections_absent() {
        let raw = r#"{"entries":[{"id":"x","status":"ready",
            "metrics":[{"label":"Session","value":"5%","percent":5}]}]}"#;
        let report: Report = serde_json::from_str(raw).unwrap();
        let rows = report.entries[0].rows();
        assert_eq!(rows.len(), 1);
        assert!(matches!(rows[0], Section::Metric { .. }));
    }

    #[test]
    fn primary_wins_when_it_has_data() {
        let raw = r#"{
            "entries": [
                {"id":"anthropic","status":"ready","metrics":[{"percent":10}]},
                {"id":"zai","status":"ready","metrics":[{"percent":20}]}
            ],
            "primary": "zai"
        }"#;
        let report: Report = serde_json::from_str(raw).unwrap();
        assert_eq!(report.panel_entry().unwrap().id, "zai");
    }

    #[test]
    fn primary_that_errored_falls_back_to_a_working_vendor() {
        let raw = r#"{
            "entries": [
                {"id":"openai","status":"error","error":"no creds","metrics":[]},
                {"id":"anthropic","status":"ready","metrics":[{"percent":10}]}
            ],
            "primary": "openai"
        }"#;
        let report: Report = serde_json::from_str(raw).unwrap();
        assert_eq!(report.panel_entry().unwrap().id, "anthropic");
    }

    #[test]
    fn unknown_fields_and_missing_keys_are_tolerated() {
        let raw = r#"{"entries":[{"id":"x","status":"ready",
                       "metrics":[{"percent":1.5,"brand_new_key":true}]}],
                       "some_future_key":42}"#;
        let report: Report = serde_json::from_str(raw).unwrap();
        assert_eq!(report.entries[0].metrics[0].percent, 1.5);
        assert!(report.entries[0].metrics[0].reset_short().is_none());
    }

    #[test]
    fn missing_credentials_are_distinguished_from_real_failures() {
        let unconfigured = [
            "credentials error: Zai: no API key. Either set an API key ...",
            "io error at /home/u/.codex/auth.json: No such file or directory (os error 2)",
        ];
        for error in unconfigured {
            let entry = Entry {
                error: Some(error.into()),
                ..Default::default()
            };
            assert_eq!(entry.failure(), Failure::NotConfigured, "{error}");
        }

        let entry = Entry {
            error: Some("http error: 401 Unauthorized".into()),
            ..Default::default()
        };
        assert_eq!(
            entry.failure(),
            Failure::Broken("http error: 401 Unauthorized")
        );

        // An entry that failed without saying why is not evidence of breakage.
        assert_eq!(Entry::default().failure(), Failure::NotConfigured);
    }

    #[test]
    fn chips_follow_the_configured_order_and_skip_unconfigured() {
        let raw = r#"{"entries":[
            {"id":"anthropic","display_name":"Claude","brand":"anthropic","short_name":"cld",
             "status":"ready",
             "metrics":[{"value":"14%","percent":14,"severity":"low",
                         "detail":"Resets in 4h 53m · 2% elapsed"}]},
            {"id":"openai","display_name":"Codex","status":"error",
             "error":"io error at /h/.codex/auth.json: No such file or directory"},
            {"id":"supergrok","display_name":"SuperGrok","status":"ready",
             "metrics":[{"value":"63%","percent":63,"severity":"mid"}]},
            {"id":"zai","display_name":"Z.AI","status":"error",
             "error":"http error: 401 Unauthorized"}
        ]}"#;
        let report: Report = serde_json::from_str(raw).unwrap();
        let ids = |v: &[&str]| v.iter().map(ToString::to_string).collect::<Vec<_>>();

        let order = ids(&["supergrok", "openai", "nope", "anthropic", "zai"]);
        let got = |show_reset| {
            report
                .chips(&order, show_reset)
                .into_iter()
                .map(|c| (c.brand, c.label, c.text, c.severity))
                .collect::<Vec<_>>()
        };
        let chip = |b: &str, l: &str, t: &str, s| (b.to_string(), l.to_string(), t.to_string(), s);

        // Default: the same text as the single gauge, reset time included.
        assert_eq!(
            got(true),
            [
                chip("supergrok", "S", "63%", Severity::Mid),
                chip("anthropic", "cld", "14% · 4h 53m", Severity::Low),
                chip("zai", "Z", "!", Severity::Critical),
            ]
        );
        // show_reset = false: the value alone.
        assert_eq!(
            got(false)[1],
            chip("anthropic", "cld", "14%", Severity::Low)
        );

        assert!(report.chips(&[], true).is_empty());
    }

    #[test]
    fn malformed_detail_does_not_panic() {
        let m = Metric {
            detail: Some("something else entirely".into()),
            ..Default::default()
        };
        assert_eq!(m.reset_short(), None);

        let m = Metric {
            detail: Some("Resets in ".into()),
            ..Default::default()
        };
        assert_eq!(m.reset_short(), None);
    }
}
