use tarnish_engine::{Action, Engine, View};
use url::Url;

fn page(body: &str) -> Engine {
    let mut page = Engine::parse(
        Url::parse("https://example.org/").unwrap(),
        &format!(
            r#"<style>body{{margin:0;font:20px/36px "Liberation Mono",monospace}}</style>{body}"#
        ),
    );
    page.load(Default::default(), false);
    page
}

const VIEW: View = View {
    width: 400,
    height: 300,
    scroll: 0,
    scale: 1.,
    reader: false,
    theme: tarnish_engine::PageTheme::Original,
};
fn rgb(image: &[u8], x: usize, y: usize) -> &[u8] {
    &image[(y * 400 + x) * 4..][..3]
}
fn near(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.6, "{actual} != {expected}");
}

#[test]
fn whitespace_collapses_across_nested_and_empty_spans() {
    let mut engine = page(
        r#"<div>one  <span>  two</span></div><div>one <span></span> two</div><div>one <span> <a href="/two">two</a></span></div>"#,
    );
    let info = engine.layout(VIEW);
    assert_eq!(info.lines.len(), 3);
    for line in &info.lines {
        assert_eq!(line.text, "one two");
        near(line.rect[2], 84.);
        assert!(info.hit(42., line.rect[1] + 16.).is_none());
    }
}

#[test]
fn inline_padding_border_and_margin_preserve_line_height() {
    let mut engine = page(
        r#"<div><span style="margin:22px 7px;padding:3px 5px;border:2px solid red;background:yellow">AB</span>C</div><div>Next</div>"#,
    );
    let (info, pixels) = engine.render(VIEW).unwrap();
    let line = &info.lines[0];
    near(line.rect[0], 14.);
    near(
        line.stops.iter().find(|s| s.0 == 2).unwrap().1 as f32 / 4.,
        52.,
    );
    near(info.lines[1].rect[1], 36.);
    assert_eq!(rgb(&pixels, 6, 14), [255; 3]);
    assert_eq!(rgb(&pixels, 7, 14), [255, 0, 0]);
    assert_eq!(rgb(&pixels, 12, 14), [255, 255, 0]);
    assert_eq!(rgb(&pixels, 44, 14), [255, 0, 0]);
    assert_eq!(rgb(&pixels, 46, 14), [255; 3]);
    // Top and bottom padding paint beyond the font's glyph area.
    assert_eq!(rgb(&pixels, 11, 6), [255, 255, 0]);
    assert_eq!(rgb(&pixels, 11, 29), [255, 255, 0]);
}

#[test]
fn nested_spans_reserve_both_boxes_and_paint_outer_background_behind_inner_margins() {
    let mut engine = page(
        r#"<span style="padding:0 10px;background:yellow"><span style="margin:0 4px;padding:0 5px;background:lime;border:1px solid blue">AB</span></span>C"#,
    );
    let (info, pixels) = engine.render(VIEW).unwrap();
    let line = &info.lines[0];
    near(line.rect[0], 20.);
    near(
        line.stops.iter().find(|s| s.0 == 2).unwrap().1 as f32 / 4.,
        64.,
    );
    for x in [0, 12, 52, 62] {
        assert_eq!(rgb(&pixels, x, 17), [255, 255, 0]);
    }
    for x in [14, 49] {
        let color = rgb(&pixels, x, 17);
        assert!(color[2] >= 250 && color[0] <= 5, "{x} {color:?}");
    }
    for x in [16, 47] {
        assert_eq!(rgb(&pixels, x, 17), [0, 255, 0]);
    }
}

#[test]
fn wrapped_link_has_only_two_outer_edges_and_no_hits_on_margins_or_empty_tails() {
    let mut engine = page(
        r#"<div style="width:105px"><a href="ok" style="background:yellow;border:2px solid red;padding:1px 5px;margin:0 7px">one two <span>three four</span> five</a> no</div>"#,
    );
    let (info, pixels) = engine.render(VIEW).unwrap();
    assert_eq!(
        info.lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>(),
        ["one two", "three", "four", "five no"]
    );
    let target = Action::Follow(Url::parse("https://example.org/ok").unwrap());
    for (i, line) in info.lines.iter().enumerate() {
        let y = line.rect[1] + 18.;
        near(line.rect[0], if i == 0 { 14. } else { 0. });
        for &(byte, x) in &line.stops {
            if let Some(c) = line.text[byte..].chars().next()
                && c != ' '
            {
                let hit = info.hit(x as f32 / 4. + 5., y);
                assert_eq!(
                    hit,
                    if i == 3 && byte >= 5 {
                        None
                    } else {
                        Some(&target)
                    }
                );
            }
        }
        assert_eq!(info.hit(104., y), None);
        assert_eq!(
            rgb(&pixels, 0, y as usize - 10),
            if i == 0 { &[255; 3] } else { &[255, 255, 0] }
        );
        assert_eq!(rgb(&pixels, 26, y as usize - 14), [255, 0, 0]);
    }
    assert!(info.hit(6., 18.).is_none());
    assert_eq!(info.hit(9., 18.), Some(&target));
    assert_eq!(info.hit(54., 126.), Some(&target));
    assert!(info.hit(58., 126.).is_none());
    assert_eq!(rgb(&pixels, 54, 126), [255, 0, 0]);
    assert!(rgb(&pixels, 59, 54) != [255, 0, 0]);
}

#[test]
fn inline_edges_participate_in_line_breaking_and_resize() {
    let mut engine =
        page(r#"aa <span style="padding:0 5px;border:2px solid;margin:0 4px">bb</span>"#);
    // Text is 60px wide. Its margins, borders and padding add another 22px.
    for (width, count) in [(85, 1), (79, 2), (85, 1)] {
        let lines = &engine.layout(View::new(width, 200)).lines;
        assert_eq!(lines.len(), count);
        if count == 2 {
            near(lines[1].rect[0], 11.);
        }
    }
}

#[test]
fn words_use_the_space_remaining_next_to_an_inline_block() {
    let mut engine = page(
        r#"<div style="width:205px">one <b style="display:inline-block;width:36px">two</b> <a href="/three">three four five</a></div>"#,
    );
    let info = engine.layout(VIEW);
    let word = |s: &str| info.lines.iter().find(|l| l.text == s).unwrap();
    near(word("one").rect[1], word("three").rect[1]);
    near(word("four five").rect[0], 0.);
    assert!(word("four five").rect[1] > word("three").rect[1]);
    for s in ["three", "four five"] {
        let [x, y, w, h] = word(s).rect;
        assert!(matches!(
            info.hit(x + w / 2., y + h / 2.),
            Some(Action::Follow(_))
        ));
    }
}

#[test]
fn space_between_two_links_is_outside_both_boxes() {
    let mut engine = page(
        r#"<style>a{padding:0 2px;background:yellow}</style><a href="a">X</a> <a href="b">Y</a>"#,
    );
    let (info, pixels) = engine.render(VIEW).unwrap();
    assert!(matches!(info.hit(8.,18.),Some(Action::Follow(url)) if url.path()=="/a"));
    assert!(info.hit(22., 18.).is_none());
    assert_eq!(rgb(&pixels, 22, 18), [255; 3]);
    assert!(matches!(info.hit(36.,18.),Some(Action::Follow(url)) if url.path()=="/b"));
}
