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

fn ink_top(pixels: &[u8], x: usize) -> usize {
    (0..60)
        .find(|&y| (x..x + 10).any(|i| rgb(pixels, i, y)[0] < 128))
        .unwrap()
}

#[test]
fn sub_and_sup_shift_glyphs_and_expand_only_their_line() {
    let mut engine = page("<div>X<sup>X</sup><sub>X</sub>X</div><div>next</div>");
    let (info, pixels) = engine.render(VIEW).unwrap();
    let normal = ink_top(&pixels, 0);
    assert!(ink_top(&pixels, 12) < normal);
    assert!(ink_top(&pixels, 22) > normal);
    assert_eq!(ink_top(&pixels, 32), normal);
    near(info.lines[0].rect[3], 36. + 20. / 3. + 1. + 5.);
    near(info.lines[1].rect[1], info.lines[0].rect[3]);
    near(info.lines[1].rect[3], 36.);
}

#[test]
fn vertical_align_cascades_and_nested_shifts_are_relative_to_parent() {
    let mut engine = page(
        r#"X<sup style="vertical-align:baseline;font-size:20px">X</sup><span style="vertical-align:super"><b style="font-weight:normal">X</b><span style="vertical-align:super">X</span></span><span style="vertical-align:sub">X</span>"#,
    );
    let (_, pixels) = engine.render(VIEW).unwrap();
    let top = |index: usize| ink_top(&pixels, index * 12);
    assert_eq!(top(0), top(1));
    assert!(top(3) < top(2) && top(2) < top(0) && top(4) > top(0));
}

#[test]
fn isolated_script_keeps_a_parent_strut_and_unitless_leading_scales() {
    let mut fixed = page("<sup>X</sup>");
    let mut relative = page(r#"<div style="line-height:1.8"><sup>X</sup></div>"#);
    let a = fixed.layout(VIEW).lines[0].rect[3];
    let b = relative.layout(VIEW).lines[0].rect[3];
    assert!(a > b && b > 36.);
    near(a - b, (20. - 20. * 0.83) * 1.8 / 2.);
}

#[test]
fn shifted_link_targets_follow_the_ink_on_both_sides_of_the_baseline() {
    let mut engine = page(
        r#"<sup><a href="up">X</a></sup><sub><a style="background:yellow" href="down">X</a></sub>"#,
    );
    let (info, pixels) = engine.render(VIEW).unwrap();
    let up = ink_top(&pixels, 0) as f32;
    let down = ink_top(&pixels, 10) as f32;
    assert!(matches!(info.hit(5., up+1.),Some(Action::Follow(url)) if url.path()=="/up"));
    assert!(matches!(info.hit(15., down+8.),Some(Action::Follow(url)) if url.path()=="/down"));
    assert!(info.hit(5., down + 8.).is_none());
    assert!(info.hit(15., up + 1.).is_none());
    assert_eq!(rgb(&pixels, 10, down as usize + 5), [255, 255, 0]);
}

#[test]
fn word_spacing_only_adjusts_surviving_spaces_between_inline_blocks() {
    // The 20px monospace font has a 12px space. Multiple source spaces
    // collapse to one. Adjacent boxes without whitespace stay adjacent.
    for (spacing, gap, separator) in [
        ("normal", 12, "  \n "),
        ("-4px", 8, "\n"),
        ("-1em", 0, " "),
        ("0.25em", 17, " "),
        ("6px", 0, ""),
    ] {
        let mut engine = page(&format!(
            r#"<style>i{{display:inline-block;width:30px;height:28px;background:red}}i+i{{background:blue}}</style><div style="word-spacing:{spacing}"><div><i></i>{separator}<i></i></div></div>"#
        ));
        let (_, pixels) = engine.render(VIEW).unwrap();
        assert_eq!(rgb(&pixels, 29, 12), [255, 0, 0]);
        for x in 30..30 + gap {
            assert_eq!(rgb(&pixels, x, 12), [255; 3]);
        }
        assert_eq!(rgb(&pixels, 30 + gap, 12), [0, 0, 255], "{spacing}");
    }
}

#[test]
fn inherited_word_spacing_affects_shaping_wrapping_and_can_be_reset() {
    let mut engine = page(
        r#"<div style="word-spacing:0.25em"><div>a   b</div><div>a&nbsp;b</div><div style="word-spacing:normal">a b</div><div style="width:38px">a b</div></div>"#,
    );
    let info = engine.layout(VIEW);
    near(info.lines[0].rect[2], 41.);
    near(info.lines[1].rect[2], 41.);
    near(info.lines[2].rect[2], 36.);
    assert_eq!(info.lines[3].text, "a");
    assert_eq!(info.lines[4].text, "b");
}
