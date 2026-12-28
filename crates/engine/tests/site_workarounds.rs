//! Same URL and same response in both modes, without accessing the live site.
use tarnish_engine::{Action, Engine, PageInfo, ParseOptions, View};
use url::Url;

fn both(url: &str, html: &str, check: impl Fn(&PageInfo, bool)) {
    let url = Url::parse(url).unwrap();
    let options = ParseOptions {
        site_workarounds: false,
        ..Default::default()
    };
    let mut ordinary = Engine::parse(url.clone(), html);
    let mut disabled = Engine::parse_with_options(url, html, options);
    for (page, enabled) in [(&mut ordinary, true), (&mut disabled, false)] {
        page.load(Default::default(), false);
        let info = page.layout(View::new(1100, 790));
        assert_eq!(info.site_workarounds, enabled);
        assert!(!info.scripts_running);
        check(info, enabled);
    }
}

fn visible(info: &PageInfo, text: &str) -> bool {
    info.lines.iter().any(|line| line.text.contains(text))
}

#[test]
fn github_repository_css() {
    both(
        "https://github.com/rust-lang/rust",
        r#"
        <react-partial partial-name="marketing-header">Marketing</react-partial>
        <div id="repos-split-pane-content"><div class="react-directory-row-name-cell-small-screen">Compact</div>
        <div class="react-directory-row-name-cell-large-screen" style="display:none">Expanded</div></div>"#,
        |info, enabled| {
            assert_eq!(visible(info, "Marketing"), !enabled);
            assert_eq!(visible(info, "Compact"), !enabled);
            assert_eq!(visible(info, "Expanded"), enabled);
        },
    );
}

#[test]
fn wikipedia_search_css() {
    both(
        "https://www.wikipedia.org/",
        r#"
        <form id="search-form"><input type="search" name="q">
        <button type="submit" style="width:40px"><i class="svg-search-icon" style="display:none">Icon</i></button></form>"#,
        |info, enabled| {
            assert_eq!(visible(info, "Icon"), enabled);
            let button = info
                .regions
                .iter()
                .find(|r| matches!(r.action, Action::Submit(..)))
                .unwrap();
            assert_eq!(button.rect[2] >= 100., enabled);
        },
    );
}

#[test]
fn doodles_artwork_slides_and_native_controls() {
    both(
        "https://doodles.google/",
        r#"
        <div class="hero-tag-carousel"><div class="hero-tag-carousel__collage" style="display:none">Artwork</div></div>
        <div class="tout-carousel">
        <button class="glue-carousel__button glue-carousel__button--next">Next</button>
        <div><div class="glue-carousel__item">First</div><div class="glue-carousel__item">Second</div></div></div>"#,
        |info, enabled| {
            assert_eq!(visible(info, "Artwork"), enabled);
            assert!(visible(info, "First"));
            assert_eq!(visible(info, "Second"), !enabled);
            assert_eq!(
                info.regions
                    .iter()
                    .any(|r| matches!(r.action, Action::Click(_))),
                enabled
            );
        },
    );
}

#[test]
fn youtube_document_substitution() {
    both(
        "https://www.youtube.com/",
        r#"
        <title>Original</title><ytd-app><div id="search-input">Shell</div></ytd-app>"#,
        |info, enabled| {
            assert_eq!(visible(info, "Shell"), !enabled);
            assert_eq!(info.title.contains("Basic view"), enabled);
            assert_eq!(info.searches.len(), usize::from(enabled));
        },
    );
}

#[test]
fn duckduckgo_post_search_binding() {
    both(
        "https://html.duckduckgo.com/html/",
        r#"
        <form action="/html/" name="x" method="post">
        <input type="text" name="q" id="search_form_input_homepage">
        <input type="submit" id="search_button_homepage"></form>"#,
        |info, enabled| {
            assert_eq!(info.searches.len(), usize::from(enabled));
            assert_eq!(
                info.regions.iter().any(|r| r.action == Action::Search(0)),
                enabled
            );
            assert_eq!(
                info.regions
                    .iter()
                    .any(|r| r.action == Action::Submit(0, 1)),
                enabled
            );
        },
    );
}

#[test]
fn duckduckgo_result_unwrapping() {
    let wrapper = "https://duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.org%2Fdoc";
    both(
        "https://html.duckduckgo.com/html/?q=doc",
        &format!("<a href='{wrapper}'>Article</a>"),
        |info, enabled| {
            let expected = if enabled {
                "https://example.org/doc"
            } else {
                wrapper
            };
            assert_eq!(
                info.regions[0].action,
                Action::Follow(Url::parse(expected).unwrap())
            );
        },
    );
}
