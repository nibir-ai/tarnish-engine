//! Opt-in diagnostics. Keep bounded counts, never page text or full declaration strings.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Counts = BTreeMap<String, usize>;

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct CssReport {
    pub ignored_at_rules: Counts,
    pub partial_at_rules: Counts,
    pub ignored_properties: Counts,
    pub ignored_values: Counts,
    pub partial_values: Counts,
    pub unresolved_variables: Counts,
}

fn record(counts: &mut Counts, name: &str) {
    let key: String = name.chars().take(96).collect();
    if let Some(n) = counts.get_mut(&key) {
        *n += 1;
    } else if counts.len() < 512 {
        counts.insert(key, 1);
    } else {
        *counts.entry("[additional entries]".into()).or_default() += 1;
    }
}

pub(super) enum Outcome {
    Handled,
    Property,
    Value,
    Partial,
}

impl CssReport {
    pub(crate) fn begin_layout(&mut self) {
        self.ignored_properties.clear();
        self.ignored_values.clear();
        self.partial_values.clear();
        self.unresolved_variables.clear();
    }

    pub(super) fn at_rule(&mut self, name: &str, partial: bool) {
        let counts = if partial {
            &mut self.partial_at_rules
        } else {
            &mut self.ignored_at_rules
        };
        record(counts, &format!("@{}", name.to_ascii_lowercase()));
    }

    pub(super) fn unresolved(&mut self, property: &str) {
        record(&mut self.unresolved_variables, property);
    }

    pub(super) fn declaration(&mut self, name: &str, value: &str, outcome: Outcome) {
        match outcome {
            Outcome::Handled => {}
            Outcome::Property => record(&mut self.ignored_properties, name),
            Outcome::Value | Outcome::Partial => {
                let sample = if value.contains("url(") || value.contains(['"', '\'']) {
                    "[redacted]"
                } else {
                    value
                };
                let entries = if matches!(outcome, Outcome::Partial) {
                    &mut self.partial_values
                } else {
                    &mut self.ignored_values
                };
                record(entries, &format!("{name}: {sample}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, ParseOptions, View};
    use url::Url;

    #[test]
    fn diagnostic_counts_follow_the_active_cascade_and_reset_on_resize() {
        let html = r#"<style>
            @supports (display:grid) { div { hidden-prop:1 } }
            @layer base { div { opacity:0; position:sticky } }
            @media (min-width:500px) { div { display:contents } }
            .unmatched { unused: 0 }
            </style><div style="color:var(--missing); width:url(secret)">Test</div>"#;
        let mut page = Engine::parse_with_options(
            Url::parse("https://example.org").unwrap(),
            html,
            ParseOptions {
                css_report: true,
                ..Default::default()
            },
        );
        page.load(Default::default(), false);
        for width in [400, 600, 400] {
            let info = page.layout(View::new(width, 300));
            let report = info.ignored_css.as_ref().unwrap();
            assert_eq!(report.ignored_at_rules["@supports"], 1);
            assert_eq!(report.partial_at_rules["@layer"], 1);
            assert_eq!(report.ignored_properties.len(), 1);
            assert_eq!(report.ignored_properties["opacity"], 1);
            assert_eq!(report.ignored_values["position: sticky"], 1);
            assert_eq!(
                report.ignored_values.contains_key("display: contents"),
                width >= 500
            );
            assert_eq!(report.ignored_values["width: [redacted]"], 1);
            assert_eq!(report.unresolved_variables["color"], 1);
        }
    }
}
