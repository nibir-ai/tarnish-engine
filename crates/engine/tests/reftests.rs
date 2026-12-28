//! Pixel comparisons for self-contained HTML reftests with a single
//! relative <link rel=match>. Only load trusted fixtures in-process.
use scraper::{Html, Selector};
use std::{fs, path::Path};
use tarnish_engine::{Engine, Resources, View};
use url::Url;

fn pixels(path: &Path) -> Vec<u8> {
    let source = fs::read_to_string(path).unwrap();
    let mut engine = Engine::parse(
        Url::from_file_path(path.canonicalize().unwrap()).unwrap(),
        &source,
    );
    assert!(
        engine.requests().is_empty(),
        "Only self-contained tests are supported"
    );
    engine.load(Resources::new(), false);
    engine.render(View::new(800, 600)).unwrap().1
}
fn compare(path: &Path) {
    let source = fs::read_to_string(path).unwrap();
    let document = Html::parse_document(&source);
    let selector = Selector::parse("link[rel~=match][href]").unwrap();
    let mut links = document.select(&selector);
    let href = links
        .next()
        .expect("Missing match reference")
        .attr("href")
        .unwrap();
    assert!(links.next().is_none(), "Expected a single match reference");
    assert!(
        Path::new(href).is_relative(),
        "Expected a relative reference"
    );
    let reference = path.parent().unwrap().join(href);
    let actual = pixels(path);
    let expected = pixels(&reference);
    let different = actual
        .as_chunks::<4>()
        .0
        .iter()
        .zip(expected.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        different,
        0,
        "{} differs from {} in {different} pixels",
        path.display(),
        reference.display()
    );
}
#[test]
fn flex_row() {
    compare(Path::new("tests/ref/flex.html"));
}
#[test]
fn grid_tracks() {
    compare(Path::new("tests/ref/grid.html"));
}
#[test]
fn specificity_and_box_sizing() {
    compare(Path::new("tests/ref/cascade.html"));
}
#[test]
#[ignore = "pass a trusted self-contained test path as TARNISH_REFTEST"]
fn local_reftest() {
    compare(Path::new(&std::env::var_os("TARNISH_REFTEST").unwrap()));
}

#[test]
fn absolute_inset_and_overflow() {
    compare(Path::new("tests/ref/overflow.html"));
}
