//! Limits apply to one cascade rebuild, including imports and the UA sheet.
//! Measurements and rationale are in tests/phase-2/css-budget/README.md.
use super::Media;

pub(super) const RULES: usize = 32_768;
pub(super) const BLOCK_RULES: usize = 16_384;
pub(super) const BYTES: usize = 6 * 1024 * 1024;
pub(super) const PRELUDE_BYTES: usize = 128 * 1024;
pub(super) const SELECTORS: usize = 65_536;
pub(super) const DECLARATIONS: usize = 98_304;
pub(super) const DEPTH: usize = 8;
const CONDITIONS: usize = 16;

#[derive(Default)]
pub(super) struct Budget {
    pub rules: usize,
    pub bytes: usize,
    pub selectors: usize,
    pub declarations: usize,
    // One entry per limit, even if thousands of sheets exceed it.
    warnings: Vec<(&'static str, usize, usize)>,
}

impl Budget {
    pub fn warn(&mut self, reason: &'static str, limit: usize) {
        if let Some(entry) = self.warnings.iter_mut().find(|w| w.0 == reason) {
            entry.2 += 1;
        } else {
            self.warnings.push((reason, limit, 1));
        }
    }

    pub fn warnings(&self) -> impl Iterator<Item = String> + '_ {
        self.warnings.iter().map(|(reason, limit, hits)| {
            format!("CSS warning: dropped stylesheet content at the {reason} limit ({limit}). Occurrences: {hits}.")
        })
    }

    pub fn conditions(&mut self, text: &str) -> Vec<Media> {
        let lower = text.to_ascii_lowercase();
        let mut queries = lower.split(',').filter_map(Media::parse);
        let group = queries.by_ref().take(CONDITIONS).collect();
        if queries.next().is_some() {
            self.warn("media conditions", CONDITIONS);
        }
        group
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::Cascade;
    use crate::{Engine, View};
    use url::Url;

    fn page_with(css: &str) -> Engine {
        let mut page = Engine::parse(
            Url::parse("https://example.org/").unwrap(),
            &format!("<style>{css}</style><div id=label>Label</div><div>Content</div>"),
        );
        page.load(Default::default(), false);
        page
    }

    #[test]
    fn late_styles_apply_above_both_old_limits() {
        let filler = ".unused{color:red}".repeat(9_000);
        let mut page = page_with(&format!(
            "{filler}</style><style>@media (width >= 500px) {{{filler}#label{{display:none}}}}"
        ));
        let info = page.layout(View::new(600, 300));
        assert!(info.console.is_empty());
        assert_eq!(info.lines.len(), 1);
        assert_eq!(info.lines[0].text, "Content");
    }

    #[test]
    fn document_limit_warns_only_on_overflow_and_resets_on_rebuild() {
        let mut sheet = Cascade::default();
        sheet.extend(&("q{}".repeat(RULES)), true);
        assert_eq!(sheet.rules.len(), RULES);
        assert_eq!(sheet.warnings().count(), 0);
        for _ in 0..3 {
            sheet.extend(".lost{display:none}", true);
        }
        assert_eq!(sheet.rules.len(), RULES);
        let warnings: Vec<_> = sheet.warnings().collect();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("document rules") && warnings[0].contains("Occurrences: 3"));
        let mut page = Engine::parse(Url::parse("https://example.org").unwrap(), "<div>Ok</div>");
        page.set_user_css(vec!["q{}".repeat(RULES)]);
        let view = View::new(600, 300);
        assert!(page.layout(view).console[0].contains("document rules"));
        page.set_user_css(vec![]);
        assert!(page.layout(view).console.is_empty());
    }

    #[test]
    fn nested_groups_share_the_parent_limit_and_preserve_later_rules() {
        let filler = "q{}".repeat(BLOCK_RULES - 1);
        let mut page = page_with(&format!(
            "@media screen {{{filler}@layer inner {{q{{}} div{{display:none}}}}}} #label{{display:none}}"
        ));
        let info = page.layout(View::new(600, 300));
        assert_eq!(info.console.len(), 1);
        assert!(info.console[0].contains("block rules"));
        assert_eq!(info.lines.len(), 1);
        assert_eq!(info.lines[0].text, "Content");
    }

    #[test]
    fn large_selector_list_is_skipped_before_allocation() {
        let mut sheet = Cascade::default();
        let selector = ".x,".repeat(PRELUDE_BYTES / 3 + 1);
        sheet.extend(
            &format!("{selector}q{{color:red}} .after{{display:none}}"),
            true,
        );
        assert_eq!(sheet.rules.len(), 1);
        assert!(sheet.classes.contains_key("after"));
        assert!(
            sheet
                .warnings()
                .next()
                .unwrap()
                .contains("selector list bytes")
        );
    }

    #[test]
    fn independent_limits_warn_and_do_not_partially_install_rules() {
        let mut sheet = Cascade::default();
        sheet.budget.bytes = BYTES - 3;
        sheet.extend("q{color:red}", true);
        sheet.extend("q{}", true);
        sheet.budget.bytes = 0;
        sheet.budget.declarations = DECLARATIONS - 1;
        sheet.extend("q{color:red;display:none}", true);
        sheet.budget.selectors = SELECTORS - 1;
        sheet.extend("a,b{color:red}", true);
        assert_eq!(sheet.rules.len(), 1);
        let warnings = sheet.warnings().collect::<Vec<_>>().join(" ");
        for reason in ["stylesheet bytes", "declarations", "selectors"] {
            assert!(warnings.contains(reason));
        }
    }

    #[test]
    fn nested_media_limits_report_skipped_content() {
        let mut sheet = Cascade::default();
        let nested = "@media all{".repeat(DEPTH + 1);
        let closing = "}".repeat(DEPTH + 1);
        let queries = "all,".repeat(CONDITIONS);
        sheet.extend(
            &format!("{nested}q{{}}{closing}@media {queries}screen{{a{{}}}}"),
            true,
        );
        assert_eq!(sheet.rules.len(), 1);
        let warnings = sheet.warnings().collect::<Vec<_>>().join(" ");
        assert!(warnings.contains("nesting depth"));
        assert!(warnings.contains("media conditions"));
    }

    #[test]
    fn one_large_sheet_cannot_displace_the_next_small_sheet() {
        let mut sheet = Cascade::with_report(false);
        let prior = sheet.rules.len();
        sheet.extend(&"q{}".repeat(BYTES / 3 + 1), true);
        sheet.extend(".after{display:none}", true);
        assert_eq!(sheet.rules.len(), prior + 1);
        assert!(sheet.classes.contains_key("after"));
        assert!(
            sheet
                .warnings()
                .next()
                .unwrap()
                .contains("stylesheet bytes")
        );
    }
}
