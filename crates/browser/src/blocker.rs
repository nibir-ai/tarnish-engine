//! Native network and cosmetic filtering. The embedded table comes only
//! from the build script. No untrusted serialized filter data is loaded.
use adblock::{Engine, request::Request};
use std::{collections::HashSet, sync::OnceLock};
use tarnish_engine::PageSeed;
use url::Url;

fn rules() -> &'static Engine {
    static RULES: OnceLock<Engine> = OnceLock::new();
    RULES.get_or_init(|| {
        let mut engine = Engine::default();
        engine
            .deserialize(include_bytes!(concat!(env!("OUT_DIR"), "/filters.dat")))
            .expect("incompatible bundled filters");
        engine
    })
}

#[derive(Clone, Default)]
pub struct Blocker {
    pub exceptions: HashSet<String>,
}
impl Blocker {
    pub fn enabled(&self, site: &Url) -> bool {
        matches!(site.scheme(), "https" | "http")
            && !self
                .exceptions
                .contains(&site.origin().ascii_serialization())
    }
    pub fn blocks(&self, url: &Url, site: &Url, kind: &str) -> bool {
        if !self.enabled(site) {
            return false;
        }
        let Ok(request) = Request::new(url.as_str(), site.as_str(), kind, "get") else {
            return true;
        };
        let result = rules().check_network_request(&request);
        if result.should_block() {
            return true;
        }
        // Evaluate generic whole-host rules separately from document-specific
        // rules. Never use arbitrary path matches to deny a navigation.
        if kind == "document" && result.exception.is_none() {
            let root = format!("{}/", url.origin().ascii_serialization());
            if let Ok(req) = Request::new(&root, &root, "other", "get") {
                return rules().check_network_request(&req).should_block();
            }
        }
        false
    }
    pub fn cosmetic(&self, site: &Url, seed: &PageSeed) -> Vec<String> {
        if !self.enabled(site) {
            return vec![];
        }
        let page = rules().url_cosmetic_resources(site.as_str());
        let mut hide: Vec<_> = page.hide_selectors.into_iter().collect();
        if !page.generichide {
            hide.extend(rules().hidden_class_id_selectors(
                &seed.classes,
                &seed.ids,
                &page.exceptions,
            ));
        }
        hide.retain(|s| s.len() <= 512 && !s.contains(['{', '}']));
        hide.sort_unstable();
        hide.dedup();
        hide.truncate(2048);
        hide
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_site_exception() {
        let site = Url::parse("https://www.example.org/").unwrap();
        let ads = Url::parse("https://ad.doubleclick.net/ad/banner.gif").unwrap();
        let mut b = Blocker::default();
        assert!(b.blocks(&ads, &site, "image"));
        assert!(!b.blocks(&site, &site, "document"));
        assert!(b.blocks(
            &Url::parse("https://www.google-analytics.com/collect?v=1").unwrap(),
            &site,
            "image"
        ));
        b.exceptions.insert(site.origin().ascii_serialization());
        assert!(!b.blocks(&ads, &site, "image"));
        assert!(b.blocks(
            &ads,
            &Url::parse("https://www.example.org:9443").unwrap(),
            "image"
        ));
    }
    #[test]
    fn default_cosmetics() {
        let seed = PageSeed {
            classes: vec!["adsbygoogle".into(), "ad-banner".into(), "adsbox".into()],
            ..Default::default()
        };
        let site = Url::parse("https://www.example.org/").unwrap();
        assert!(!Blocker::default().cosmetic(&site, &seed).is_empty());
        let mut document = tarnish_engine::Engine::parse(
            site.clone(),
            "<div class=ad-banner-container>Advert</div><p>Keep</p>",
        );
        document.hide(Blocker::default().cosmetic(&site, &document.seed()));
        document.load(Default::default(), false);
        let page = document.layout(tarnish_engine::View::new(100, 100));
        assert!(page.hidden_by_filter > 0);
        assert!(page.elements.iter().any(|e| e.text == "Keep"));
        assert!(!page.elements.iter().any(|e| e.text == "Advert"));
    }
}
