use tarnish_engine::{Action, Engine, Resources, View};
use url::Url;
fn document(source: &str, scripts: bool) -> Engine {
    let mut engine = Engine::parse(Url::parse("https://example.org/path/test").unwrap(), source);
    engine.load(Resources::new(), scripts);
    engine
}
#[test]
fn cascade_and_pixel_coordinates() {
    let mut page = document(
        r#"<style>
        body{margin:0} #swatch{background:blue} body div{background:rgb(0, 255, 0) !important}
        div{width:100px;height:50px;background:red}
        </style><div id=swatch style="background:black"></div>"#,
        false,
    );
    let (_, pixels) = page.render(View::new(200, 200)).unwrap();
    assert_eq!(pixels[..4], [0, 255, 0, 255]);
    assert_eq!(pixels[400..404], [255; 4]);
    assert_eq!(pixels[40000..40004], [255; 4]);
}
#[test]
fn links_wrap_and_resolve() {
    let mut page = document(
        "<title>A &amp; B</title><p>See <a href='../dest?q=a&amp;b=c'>a long link with <b>bold text</b> that wraps</a>",
        false,
    );
    let info = page.layout(View::new(100, 300));
    assert_eq!(info.title, "A & B");
    assert!(info.regions.len() >= 2);
    for hit in &info.regions {
        let [x, y, w, h] = hit.rect;
        let Some(Action::Follow(url)) = info.hit(x + w / 2., y + h / 2.) else {
            panic!()
        };
        assert_eq!(url.as_str(), "https://example.org/dest?q=a&b=c");
    }
}
#[test]
fn script_click_invalidates_layout() {
    let source = r#"<button id=go>Click</button><p id=status>ready</p>
    <script>
    let count = 0;
    document.getElementById('go').addEventListener('click', () => {
      document.querySelector('#status').textContent = 'Clicked ' + ++count;
      console.log('click', count);
    });
    </script>"#;
    let view = View::new(300, 120);
    assert!(document(source, false).layout(view).regions.is_empty());
    let mut page = document(source, true);
    let Action::Click(id) = page.layout(view).regions[0].action else {
        panic!()
    };
    for count in 1..=2 {
        page.click(id);
        let info = page.layout(view);
        assert_eq!(info.console.last().unwrap(), &format!("click {count}"));
        assert!(
            info.elements
                .iter()
                .any(|e| e.text == format!("Clicked {count}"))
        );
    }
}

#[test]
fn media_query_recomputes_on_resize() {
    let mut page = document(
        r#"<style>
        body{margin:0;background:red}
        @media print{body{background:yellow}}
        @media screen and (max-width: 600px) {
            body{background:blue}
            @media (min-width: 300px){ body{background:lime} }
        }</style>"#,
        false,
    );
    for (width, color) in [(601, [255, 0, 0]), (600, [0, 255, 0]), (200, [0, 0, 255])] {
        assert_eq!(page.render(View::new(width, 50)).unwrap().1[..3], color);
    }
}
#[test]
fn scroll_and_device_scale() {
    let mut page = document(
        r#"<style>body{margin:0}div{height:80px;background:blue}#end{background:red}</style>
        <div></div><div id=end></div>"#,
        false,
    );
    let mut view = View::new(40, 40);
    view.scroll = 70;
    view.scale = 2.;
    let (info, pixels) = page.render(view).unwrap();
    assert_eq!(info.anchors["end"], 80);
    assert_eq!(pixels.len(), 80 * 80 * 4);
    assert_eq!(pixels[..4], [0, 0, 255, 255]);
    assert_eq!(pixels[6400..6404], [255, 0, 0, 255]);
    assert!(View::new(u32::MAX, u32::MAX).pixels().is_none());
}

#[test]
fn stylesheet_order_images_and_base_url() {
    let mut page = Engine::parse(
        Url::parse("https://example.org/").unwrap(),
        r#"
        <base href="/dir/"><link rel=stylesheet href="red.css">
        <style>body{background:blue;margin:0}</style>
        <img src="pixel.png" width="10" height="10" alt="Lime square">"#,
    );
    let requests = page.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].url.path(), "/dir/red.css");
    let mut resources = Resources::new();
    resources.insert(requests[0].url.clone(), b"body{background:red}".to_vec());
    let mut pixmap = tiny_skia::Pixmap::new(1, 1).unwrap();
    pixmap.fill(tiny_skia::Color::from_rgba8(0, 255, 0, 255));
    resources.insert(requests[1].url.clone(), pixmap.encode_png().unwrap());
    page.load(resources, false);
    let (info, pixels) = page.render(View::new(50, 50)).unwrap();
    assert!(
        info.elements
            .iter()
            .any(|e| e.role == "img" && e.label == "Lime square")
    );
    assert_eq!(pixels[1020..1024], [0, 255, 0, 255]);
    assert_eq!(pixels[1060..1064], [0, 0, 255, 255]);
}

#[test]
fn script_budget_reports_failure() {
    let mut page = document("<script>while (true) {}</script><p>still visible</p>", true);
    let info = page.layout(View::new(180, 100));
    assert!(!info.console.is_empty());
    assert!(info.elements.iter().any(|e| e.text == "still visible"));
}

#[test]
fn custom_properties_inherit_are_case_sensitive_and_have_bounded_cycles() {
    let mut engine = document(
        r#"<style>
    :root { --shade:red; --Shade:#0088aa; --loop:var(--loop); }
    body {margin:0}
    aside.x, .parent > #box {width:var(--width,40px);height:10px;background:var(--loop,var(--Shade))}
    .parent {--width:12px;}
    </style><div class=parent><div id=box></div></div>"#,
        false,
    );
    let (_, bytes) = engine.render(View::new(50, 50)).unwrap();
    assert_eq!(bytes[..4], [0, 136, 170, 255]);
    assert_eq!(bytes[48..52], [255; 4]);
}
#[test]
fn embedded_svg_noscript_and_data_images() {
    let mut engine = document(
        r#"<style>body{margin:0}</style>
        <svg width="10" height="10"><rect width="10" height="10" fill="red"/></svg>
        <img src="data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='10'%20height='10'%3E%3Crect%20width='10'%20height='10'%20fill='blue'/%3E%3C/svg%3E">
        <noscript><p id=backup>Usable fallback</p></noscript>"#,
        false,
    );
    assert!(engine.requests().is_empty());
    let (info, bytes) = engine.render(View::new(50, 100)).unwrap();
    assert!(info.anchors.contains_key("backup"));
    assert_eq!(bytes[..4], [255, 0, 0, 255]);
    // The two adjacent replaced elements share a line.
    assert_eq!(bytes[60..64], [0, 0, 255, 255]);
    assert_eq!(bytes[2000..2004], [255; 4]);
}

#[test]
fn scripted_markup_and_ready_event_preserve_live_nodes() {
    let mut engine = document(
        r##"<title>Before</title><style>.done{color:red}</style>
    <main id="root"><p>Old</p></main>
    <script>
    const root=document.querySelector('main');
    root.innerHTML='<p id="old">New</p><p>Second</p>';
    root.children[0].insertAdjacentHTML('afterend','<b>Inserted</b>');
    const p=root.querySelectorAll('p');
    document.title='After';
    document.addEventListener('DOMContentLoaded',()=>{
        root.prepend(p[1]);
        document.getElementById('old').setAttribute('class','done');
        console.log(root.children.length,root.querySelector('b').innerText);
    });
    </script>"##,
        true,
    );
    let info = engine.layout(View::new(300, 200));
    assert_eq!(info.console, ["3 Inserted"]);
    assert_eq!(info.title, "After");
    assert_eq!(info.lines[0].text, "Second");
    assert!(
        info.elements
            .iter()
            .any(|e| e.text == "New" && e.style.ends_with("#ff0000"))
    );
    assert!(!info.elements.iter().any(|e| e.text == "Old"));
}
#[test]
fn scripts_only_request_eligible_classic_and_module_sources_and_honor_meta() {
    let page = document(
        r#"
        <meta http-equiv=Content-Security-Policy content="script-src 'none'">
        <script src=/lib.js></script><script src=/lib.js></script>
        <script integrity=bogus src=/signed.js></script><script src=/mod.js type=module></script>
        <script type=application/json src=/data.json></script>
    "#,
        false,
    );
    assert!(!page.permits_scripts());
    assert_eq!(page.script_requests().len(), 2);
    assert_eq!(
        page.script_requests()[1].url.as_str(),
        "https://example.org/mod.js"
    );
    assert_eq!(
        page.script_requests()[0].url.as_str(),
        "https://example.org/lib.js"
    );
    assert!(page.requests().is_empty());
}
#[test]
fn reader_reflows_without_losing_original_page() {
    let content = "Read a longer article here. ".repeat(14);
    let mut e = document(
        &format!(
            "<style>@layer base{{body{{margin:0;background:light-dark(#eaf,#000)}} p{{font:bold 24px/1.5 sans-serif;color:hsl(120,100%,50%)}}}}</style><nav>Menu</nav><main><p>{content}</p><p style='display:none'>Extra</p></main><footer>End</footer>"
        ),
        false,
    );
    let mut view = View::new(500, 400);
    let (page, pixels) = e.render(view).unwrap();
    assert_eq!(&pixels[..4], &[238, 170, 255, 255]);
    assert!(
        page.elements
            .iter()
            .any(|e| e.tag == "p" && e.style.contains("24px · #00ff00"))
    );
    assert!(page.lines.iter().any(|l| l.text == "Menu"));
    view.reader = true;
    let page = e.layout(view);
    assert!(
        !page
            .lines
            .iter()
            .any(|l| l.text == "Menu" || l.text == "End")
    );
    assert!(page.lines.iter().any(|l| l.text.contains("longer article")));
    view.reader = false;
    assert!(e.layout(view).lines.iter().any(|l| l.text == "Menu"));
}
#[test]
fn disclosures_work_on_static_pages() {
    let mut e = document(
        r#"<details><summary>More</summary><p>Details</p></details><button aria-controls=menu aria-expanded=false>Menu</button><div id=menu>Choices</div>"#,
        false,
    );
    let view = View::new(300, 200);
    let info = e.layout(view);
    assert!(
        !info
            .lines
            .iter()
            .any(|l| matches!(l.text.as_str(), "Details" | "Choices"))
    );
    let mut actions = info
        .regions
        .iter()
        .filter_map(|r| {
            if let Action::Click(id) = r.action {
                Some(id)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    actions.dedup();
    assert_eq!(actions.len(), 2);
    for action in actions {
        e.click(action);
    }
    let info = e.layout(view);
    assert!(info.lines.iter().any(|l| l.text == "Details"));
    assert!(info.lines.iter().any(|l| l.text == "Choices"));
}
#[test]
fn explicit_download_links_are_scoped_to_the_document() {
    let mut e = document(
        "<a download href=/file>Save</a><a download href=https://other.org/file>Visit</a>",
        false,
    );
    let p = e.layout(View::new(300, 200));
    assert!(matches!(p.regions[0].action, Action::Download(_)));
    assert!(matches!(p.regions[1].action, Action::Follow(_)));
}

#[test]
fn image_padding_is_outside_the_centered_bitmap() {
    let mut page = document(
        r#"<style>body{margin:0}svg{padding:8px 4px 6px}</style>
        <center><svg width="20" height="10"><rect width="20" height="10" fill="red"/></svg></center>"#,
        false,
    );
    let (_, pixels) = page.render(View::new(100, 50)).unwrap();
    let pixel = |x: usize, y: usize| &pixels[(y * 100 + x) * 4..][..4];
    assert_eq!(pixel(39, 9), [255; 4]);
    assert_eq!(pixel(40, 8), [255, 0, 0, 255]);
    assert_eq!(pixel(59, 17), [255, 0, 0, 255]);
    assert_eq!(pixel(60, 12), [255; 4]);
    assert_eq!(pixel(45, 7), [255; 4]);
    assert_eq!(pixel(45, 18), [255; 4]);
}

#[test]
fn object_fit_cover_crops_top_and_bottom_in_a_wide_box() {
    check_object_fit(80, 40, "object-fit:cover", [20, 20], [80, 40]);
}

#[test]
fn object_fit_cover_crops_sides_in_a_tall_box() {
    check_object_fit(40, 80, "object-fit:cover", [20, 20], [40, 80]);
}

#[test]
fn object_fit_contain_and_fill_keep_their_sizing() {
    check_object_fit(80, 40, "object-fit:contain", [10, 10], [40, 40]);
    check_object_fit(80, 40, "", [20, 10], [80, 40]);
    check_object_fit(
        80,
        40,
        "object-fit:cover;object-fit:fill",
        [20, 10],
        [80, 40],
    );
}

// A 40px blue square with a centered 10px red square. Check both axes of
// the marker, the visible image edges and the padding just outside them.
fn check_object_fit(w: usize, h: usize, css: &str, marker: [usize; 2], visible: [usize; 2]) {
    let mut page = Engine::parse(
        Url::parse("https://example.org/").unwrap(),
        &format!(
            "<style>body{{margin:0}} img{{display:block;box-sizing:content-box;
             width:{w}px;height:{h}px;padding:6px;border:2px solid black;
             background:yellow;{css}}}</style><img src='square.png'>"
        ),
    );
    let mut image = tiny_skia::Pixmap::new(40, 40).unwrap();
    image.fill(tiny_skia::Color::from_rgba8(0, 0, 255, 255));
    for y in 15..25 {
        for x in 15..25 {
            let start = (y * 40 + x) * 4;
            image.data_mut()[start..start + 4].copy_from_slice(&[255, 0, 0, 255]);
        }
    }
    let url = page.requests()[0].url.clone();
    page.load(Resources::from([(url, image.encode_png().unwrap())]), false);
    let (_, pixels) = page.render(View::new(100, 100)).unwrap();
    for axis in 0..2 {
        let sample = |offset: isize| {
            let mut xy = [8 + w / 2, 8 + h / 2];
            xy[axis] = xy[axis].checked_add_signed(offset).unwrap();
            &pixels[(xy[1] * 100 + xy[0]) * 4..][..4]
        };
        let red = marker[axis] as isize / 2;
        let blue = visible[axis] as isize / 2;
        // Stay clear of the bilinear transition on either side of the marker.
        for offset in [-red + 1, red - 2] {
            assert_eq!(sample(offset), [255, 0, 0, 255], "{css} axis {axis}");
        }
        for offset in [-blue, -red - 2, red + 1, blue - 1] {
            assert_eq!(sample(offset), [0, 0, 255, 255], "{css} axis {axis}");
        }
        for offset in [-blue - 1, blue] {
            assert_eq!(sample(offset), [255, 255, 0, 255], "{css} axis {axis}");
        }
    }
}

#[test]
fn background_sprite_offsets_repeat_only_along_requested_axis() {
    let mut page = document(
        r#"
      <style>body{margin:0} div{background:url('/sheet.png') 0 -2px repeat-x; width:24px;height:8px}</style>
      <div></div>"#,
        false,
    );
    let mut view = View::new(40, 30);
    let url = page.layout(view).pending[0].url.clone();
    let mut pm = tiny_skia::Pixmap::new(3, 4).unwrap();
    for (index, pixel) in pm.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        pixel.copy_from_slice(if index < 6 {
            &[255, 0, 0, 255]
        } else {
            &[0, 0, 255, 255]
        });
    }
    page.add_resources(Resources::from([(url, pm.encode_png().unwrap())]));
    for scale in [1., 2.] {
        view.scale = scale;
        let (_, pixels) = page.render(view).unwrap();
        let w = view.pixels().unwrap()[0] as usize;
        let pixel = |x: usize, y: usize| &pixels[(y * w + x) * 4..][..4];
        assert_eq!(pixel(18, 1), [0, 0, 255, 255]);
        assert_eq!(pixel(14, 2 * scale as usize), [255; 4]);
        assert_eq!(pixel(24 * scale as usize, 1), [255; 4]);
    }
}

#[test]
fn centered_form_wraps_without_losing_the_button_target() {
    let mut page = document(
        r#"<style>
        body{margin:0} .box{display:inline-block;margin:4px 0} .box input[name=q]{width:496px}
        </style><form><table><tr><td width="25%">&nbsp;</td><td align=center>
        <div class=box><input name=q></div><br>
        <span class=box><input type=submit value=Go></span>
        <span class=box><input type=submit value=Next></span>
        </td><td width="25%"><a href=details>Details</a></td></tr></table></form>"#,
        false,
    );
    for w in [440, 760, 1200] {
        let info = page.layout(View::new(w, 420));
        let bounds = |action: Action| {
            info.regions
                .iter()
                .find(|r| r.action == action)
                .unwrap()
                .rect
        };
        let [x, y, width, height] = bounds(Action::Search(0));
        assert!((x * 2. + width - w as f32).abs() <= 2.);
        assert!(x >= 0. && x + width <= w as f32);
        let [x1, y1, w1, _] = bounds(Action::Submit(0, 1));
        let [x2, y2, w2, h2] = bounds(Action::Submit(0, 2));
        assert!(y1 >= y + height && y1 == y2 && x1 + w1 <= x2);
        assert_eq!(
            info.hit(x2 + w2 / 2., y2 + h2 / 2.),
            Some(&Action::Submit(0, 2))
        );
    }
}

#[test]
fn script_fallback_is_a_same_origin_suggestion() {
    let source = |value: &str| {
        format!("<body><noscript><meta http-equiv=Refresh content='0; URL={value}'></noscript>")
    };
    for value in [
        "https://other.example/",
        "javascript:void(0)",
        "https://user@example.org/",
        "/path/test",
    ] {
        assert!(
            document(&source(value), false)
                .layout(View::new(400, 300))
                .noscript_redirect
                .is_none()
        );
    }
    let mut page = document(&source("/help"), false);
    let info = page.layout(View::new(400, 300));
    assert!(info.pending.is_empty());
    assert_eq!(
        info.noscript_redirect.as_ref().unwrap().as_str(),
        "https://example.org/help"
    );
}

#[test]
fn nested_overflow_clips_paint_hits_and_text_at_scroll_and_zoom() {
    let mut page = document(
        r#"
        <style>
        body {margin:0}
        header {height:30px}
        section {width:60px; height:40px; overflow:hidden; border:2px solid blue}
        article {width:30px; height:80px; margin-left:10px; overflow-x:clip}
        a {display:block; background:lime; width:100px; height:70px; white-space:nowrap}
        </style>
        <header></header><section><article><a href="/test">ABCDEFGHIJKLMNOPQRSTUVWXYZ<br><br>Secret</a></article></section>
    "#,
        false,
    );
    for scale in [1., 1.5, 2.] {
        let mut view = View::new(100, 80);
        view.scroll = 20;
        view.scale = scale;
        let (info, pixels) = page.render(view).unwrap();
        assert_eq!(info.content_height, 74);
        assert!(info.hit(41., 71.).is_some());
        assert!(info.hit(42., 71.).is_none());
        assert!(info.hit(30., 72.).is_none());
        assert_eq!(info.lines.len(), 1);
        let line = &info.lines[0];
        assert!(line.text.starts_with('A') && !line.text.ends_with('Z'));
        assert!(
            line.stops
                .iter()
                .all(|&(byte, x)| line.text.is_char_boundary(byte) && (48..=168).contains(&x))
        );
        let width = view.pixels().unwrap()[0] as usize;
        let pixel = |x: f32, y: f32| {
            &pixels[(((y * scale) as usize * width) + (x * scale) as usize) * 4..][..4]
        };
        assert_eq!(pixel(40., 48.), [0, 255, 0, 255]);
        assert_eq!(pixel(42., 48.), [255; 4]);
        assert_eq!(pixel(30., 52.), [0, 0, 255, 255]);
        assert_eq!(pixel(30., 56.), [255; 4]);
    }
}

#[test]
fn overflow_crops_bitmap_without_rescaling_it() {
    let mut page = document(
        r#"<style>body{margin:0}div{overflow:hidden;width:20px;height:12px}svg{max-width:none;flex-shrink:0}</style>
        <div><svg width="40" height="24"><rect width="40" height="24" fill="red"/><rect width="20" height="24" fill="blue"/></svg></div>"#,
        false,
    );
    let (_, pixels) = page.render(View::new(60, 40)).unwrap();
    let pixel = |x: usize, y: usize| &pixels[(y * 60 + x) * 4..][..4];
    assert_eq!(pixel(18, 10), [0, 0, 255, 255]);
    assert_eq!(pixel(20, 10), [255; 4]);
    assert_eq!(pixel(18, 12), [255; 4]);
}

#[test]
fn positioned_boxes_use_the_containing_block_and_paint_order() {
    let mut page = document(
        r#"
        <style>
        body{margin:0} section{position:relative; left:20px; top:10px; width:120px; height:60px}
        aside{margin-left:30px} a{position:absolute; width:30px; height:20px; right:10px; bottom:5px; background:red}
        #top{z-index:2; background:lime} footer{top:60px; height:10px}
        </style>
        <section><aside><a id=top href="/top"></a><a href="/other"></a></aside></section>
        <footer id=end></footer>"#,
        false,
    );
    let (info, pixels) = page.render(View::new(180, 120)).unwrap();
    assert_eq!(info.anchors["end"], 60);
    assert_eq!(info.anchors["top"], 45);
    assert!(matches!(info.hit(101.,46.),Some(Action::Follow(url)) if url.path()=="/top"));
    assert_eq!(pixels[(46 * 180 + 101) * 4..][..4], [0, 255, 0, 255]);
}

#[test]
fn wrapping_preserves_explicit_breaks_and_respects_nowrap() {
    let mut page = document(
        r#"<style>body{margin:0;overflow-wrap:anywhere;line-height:20px}div{white-space:pre-line}</style><div>  A   B
       C</div><br><br><section>longunbrokentext</section><aside style="white-space:nowrap">longunbrokentext</aside>"#,
        false,
    );
    let info = page.layout(View::new(48, 400));
    assert_eq!(info.lines[0].text, "A B");
    assert_eq!(info.lines[1].text, "C");
    assert_eq!(info.lines[2].rect[1], 80.);
    let (last, wrapped) = info.lines[2..].split_last().unwrap();
    assert!(wrapped.len() > 1);
    assert!(wrapped.iter().all(|line| line.rect[2] <= 49.));
    assert_eq!(
        wrapped
            .iter()
            .map(|line| line.text.as_str())
            .collect::<String>(),
        last.text
    );
    assert_eq!(last.text, "longunbrokentext");
}

#[test]
fn table_tracks_align_across_groups_and_reserve_spanning_cells() {
    let mut page = document(
        r#"
        <style>
        body{margin:0}table{width:100%;line-height:20px}
        td,th{height:20px}tbody{background:lime}tr#highlight{background:red}
        </style>
        <table>
        <thead><tr><th width="25%">Name</th><th width="30%">Day</th><th>Hours</th></tr></thead>
        <tbody>
        <tr><th scope=row rowspan=0>Al</th><td colspan=2>Off</td></tr>
        <tr id=highlight><td>Friday</td><td><a href="/edit">Six</a></td></tr>
        </tbody>
        <tfoot><tr><td>All</td><td colspan=2>Done</td></tr></tfoot>
        </table>
    "#,
        false,
    );
    for width in [320, 500] {
        let (info, pixels) = page.render(View::new(width, 140)).unwrap();
        let pos = |name| info.lines.iter().find(|l| l.text == name).unwrap().rect;
        assert_eq!(pos("Name")[0], pos("Al")[0]);
        assert_eq!(pos("Day")[0], width as f32 * 0.25);
        assert_eq!(pos("Day")[0], pos("Friday")[0]);
        assert_eq!(pos("Hours")[0], pos("Six")[0]);
        assert_eq!(pos("Off")[0], pos("Done")[0]);
        assert_eq!(pos("All")[0], 0.);
        assert!(
            info.elements
                .iter()
                .any(|e| e.role == "rowheader" && e.text == "Al")
        );
        let [x, y, ..] = pos("Six");
        assert_eq!(info.anchors["highlight"], y as u32);
        assert!(matches!(info.hit(x+1.,y+1.),Some(Action::Follow(url)) if url.path()=="/edit"));
        let pixel = |y: usize| &pixels[((y + 1) * width as usize - 2) * 4..][..4];
        assert_eq!(pixel(pos("Off")[1] as usize), [0, 255, 0, 255]);
        assert_eq!(pixel(y as usize), [255, 0, 0, 255]);
    }
}

#[test]
fn intrinsic_table_widths_share_a_column_even_with_uneven_text() {
    let mut page = document(
        "<table><tr><td>Long first column</td><td>A</td></tr><tr><td>B</td><td>Long second column</td></tr></table>",
        false,
    );
    let info = page.layout(View::new(600, 120));
    assert_eq!(info.lines.len(), 4);
    assert_eq!(info.lines[1].rect[0], info.lines[3].rect[0]);
    assert!(info.lines[1].rect[0] >= info.lines[0].rect[0] + info.lines[0].rect[2]);
}

#[test]
fn inline_images_sit_on_the_text_baseline_or_use_vertical_align() {
    let mut page = document(
        r#"<style>body{margin:0;font-size:16px;line-height:24px}svg{width:16px;height:32px}</style>
        <div>Text<svg id=on width="16" height="32"><rect width="16" height="32"/></svg></div>
        <div id=next>Next<svg style="vertical-align:bottom" id=bottom width="16" height="32"><rect width="16" height="32"/></svg></div>"#,
        false,
    );
    let info = page.layout(View::new(300, 180));
    let end = |i: usize| info.lines[i].rect[1] + info.lines[i].rect[3];
    assert!(end(0) > info.anchors["on"] as f32 + 32.);
    assert!(info.anchors["next"] as f32 >= end(0));
    assert_eq!(end(1), info.anchors["bottom"] as f32 + 32.);
}

#[test]
fn click_dispatch_uses_a_stable_path_and_distinct_listener_phases() {
    let mut page = document(
        r#"
        <section id="parent"><button id="btn"><span id="child">Run</span></button></section>
        <script>
        const section = document.getElementById('parent');
        const button = document.getElementById('btn');
        const child = document.getElementById('child');
        document.addEventListener('DOMContentLoaded', e => console.log(e.type, e.target === document));
        document.addEventListener('DOMContentLoaded', () => console.log('ready too'));
        window.addEventListener('click', e => console.log('capture', e.eventPhase), true);
        section.addEventListener('click', e => console.log('parent', e.target.id, e.eventPhase));
        button.addEventListener('click', function (e) { console.log(this.id, e.currentTarget === this); });
        child.addEventListener('click', e => {
            console.log('child', e.type, e.eventPhase);
            section.appendChild(child);
        }, {once:true});
        child.onclick = () => console.log('property');
        document.addEventListener('click', e => console.log('document', e.currentTarget === document));
        </script>"#,
        true,
    );
    let view = View::new(300, 120);
    let info = page.layout(view);
    let [x, y, w, h] = info.lines[0].rect;
    let Some(Action::Click(id)) = info.hit(x + w / 2., y + h / 2.).cloned() else {
        panic!()
    };
    page.click(id);
    assert_eq!(
        page.layout(view).console,
        [
            "DOMContentLoaded true",
            "ready too",
            "capture 1",
            "child click 2",
            "property",
            "btn true",
            "parent child 3",
            "document true"
        ]
    );
    page.click(id);
    assert_eq!(
        page.layout(view).console[8..],
        ["capture 1", "property", "parent child 3", "document true"]
    );
}

#[test]
fn removing_listeners_and_stopping_a_click_can_cancel_summary_activation() {
    let mut page = document(
        r#"<details><summary>More</summary><p>Visible</p></details>
        <script>
        const s = document.querySelector('summary');
        function skip(){ console.log('removed'); }
        function handler(e){
            s.removeEventListener('click',skip);
            e.preventDefault();
            e.stopPropagation();
            console.log('cancel',e.defaultPrevented);
        }
        s.addEventListener('click',handler,{once:true});
        s.addEventListener('click',handler);
        s.addEventListener('click',skip);
        s.addEventListener('click',e=>{console.log('last');e.stopImmediatePropagation()});
        s.addEventListener('click',()=>console.log('skipped'));
        document.addEventListener('click',()=>console.log('bubble'));
        </script>"#,
        true,
    );
    let view = View::new(300, 120);
    let Action::Click(id) = page.layout(view).regions[0].action else {
        panic!()
    };
    page.click(id);
    assert_eq!(page.layout(view).console, ["cancel true", "last"]);
    assert!(!page.layout(view).lines.iter().any(|l| l.text == "Visible"));
    page.click(id);
    assert_eq!(page.layout(view).console, ["cancel true", "last", "last"]);
    assert!(page.layout(view).lines.iter().any(|l| l.text == "Visible"));
}

#[test]
fn ordinary_click_listener_expires_after_one_activation() {
    let mut page = document(
        r#"<div id=control>Press</div><script>
        const control = document.getElementById('control');
        control.addEventListener('click', function(e) {
            this.textContent = 'Done';
            console.log(e.target === control);
        }, {once:true});
    </script>"#,
        true,
    );
    let view = View::new(300, 120);
    let Action::Click(id) = page.layout(view).regions[0].action else {
        panic!()
    };
    page.click(id);
    let info = page.layout(view);
    assert_eq!(info.console, ["true"]);
    assert_eq!(info.lines[0].text, "Done");
    assert!(info.regions.is_empty());
}

#[test]
fn viewport_positioned_box_tracks_resize_and_preserves_flow() {
    let mut page = document(
        r#"
        <style>
        body{margin:0} header{height:30px}
        a{position:absolute;bottom:10px;right:10%;height:16px;width:40px}
        </style>
        <header></header><a href="/bottom"></a><footer id="after">After</footer>
    "#,
        false,
    );
    for (w, h) in [(300, 200), (500, 300)] {
        let info = page.layout(View::new(w, h));
        assert_eq!(info.anchors["after"], 30);
        assert_eq!(
            info.regions[0].rect,
            [w as f32 * 0.9 - 40., h as f32 - 26., 40., 16.]
        );
    }
}

#[test]
fn page_themes_change_authored_colors_but_preserve_images_layout_and_scripts() {
    use tarnish_engine::PageTheme;
    let mut page = document(
        r#"<style>body{margin:0;background:white;color:black}</style>
        <svg width="20" height="20"><rect width="20" height="20" fill="red"/></svg>
        <p id=status>Text</p><button>Test</button>
        <script>console.log("started");</script>"#,
        true,
    );
    let mut view = View::new(320, 180);
    let (info, original) = page.render(view).unwrap();
    let y = info.anchors["status"];
    for theme in [PageTheme::Dark, PageTheme::Light, PageTheme::Original] {
        view.theme = theme;
        let (info, pixels) = page.render(view).unwrap();
        assert_eq!(info.anchors["status"], y);
        assert_eq!(info.console, ["started"]);
        assert_eq!(pixels[..4], [255, 0, 0, 255]);
        let text = &info
            .elements
            .iter()
            .find(|e| e.id == "status")
            .unwrap()
            .style;
        let red = u8::from_str_radix(&text[text.len() - 6..text.len() - 4], 16).unwrap();
        if theme == PageTheme::Dark {
            assert!(pixels[300 * 4] < 60 && red > 175);
        } else {
            assert!(pixels[300 * 4] > 210 && red < 65);
        }
        if theme == PageTheme::Original {
            assert_eq!(pixels, original);
        }
    }
}

#[test]
fn isolated_extension_worlds_share_dom_but_not_javascript_globals() {
    let mut page = document(
        r#"
        <title>Page</title><div id=target>Initial</div>
        <script>
        const secret = 'page';
        document.querySelector('div').addEventListener('click',()=>console.log(secret,typeof localValue,document.title));
        </script>"#,
        false,
    );
    page.set_user_css(vec!["#target{color:blue!important}".into()]);
    page.execute_with_content_scripts(
        &Resources::new(),
        &[
            vec![
                r#"console.log(typeof secret);
            const localValue = 'extension';
            document.body.style.backgroundColor = 'lime';
            document.documentElement.style.setProperty('font-size', '18px');
            document.title = 'Changed';
            document.querySelector('div').textContent = 'Updated';
            document.querySelector('div').addEventListener('click',()=>console.log(localValue));"#
                    .into(),
            ],
            vec!["console.log(typeof localValue,document.querySelector('div').textContent)".into()],
        ],
    );
    let view = View::new(300, 200);
    let (info, bytes) = page.render(view).unwrap();
    assert_eq!(bytes[..4], [0, 255, 0, 255]);
    assert!(
        info.elements
            .iter()
            .any(|el| el.tag == "html" && el.style.contains("18px"))
    );
    assert_eq!(info.console, ["undefined", "undefined Updated"]);
    assert_eq!(info.title, "Changed");
    assert!(
        info.elements
            .iter()
            .any(|el| el.text == "Updated" && el.style.ends_with("#0000ff"))
    );
    let Action::Click(id) = info.regions[0].action else {
        panic!()
    };
    page.click(id);
    assert_eq!(
        page.layout(view).console[2..],
        ["page undefined Changed", "extension"]
    );
}

#[test]
fn page_data_promises_update_live_dom_and_reject_other_origins() {
    let mut page = document(
        r#"<body><div id="out">Wait</div><script>
        fetch('https://other.test/a').catch(() => console.log('denied'));
        fetch('/data').then(response => response.json()).then(row => {
            const item = document.createElement('strong');
            item.id = 'answer';
            item.textContent = row.name;
            document.querySelector('#out').replaceChildren(item);
            console.log(item.closest('div').id, item.isConnected);
        });
    </script>"#,
        true,
    );
    let requests = page.take_data_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url.as_str(), "https://example.org/data");
    page.data_response(
        requests[0].id,
        200,
        requests[0].url.as_str(),
        br#"{"name":"<b>literal</b>"}"#,
    );
    let info = page.layout(View::new(340, 200));
    assert_eq!(info.console, ["denied", "out true"]);
    assert!(
        info.elements
            .iter()
            .any(|e| e.id == "answer" && e.text == "<b>literal</b>")
    );
    assert!(!info.elements.iter().any(|e| e.tag == "b"));
}

#[test]
fn responsive_stylesheet_and_grouped_rules_apply_to_real_tracks() {
    let mut page = document(
        r#"<style>
      body {margin:0}
      main {display:grid;grid-template-columns:repeat(2,minmax(0, 1fr));gap:10px 20px}
      article, article:hover {color:red; height:20px}
      @media (width >= 600px){article{padding-inline-start:10px}}
    </style><style media="screen and (max-width: 500px)">main{grid-template-columns:1fr}</style>
    <main><article>First</article><article>Second</article></main>"#,
        false,
    );
    for (width, x, y) in [(640, 340., 0.), (400, 0., 30.)] {
        let info = page.layout(View::new(width, 150));
        let second = info.lines.iter().find(|l| l.text == "Second").unwrap();
        assert_eq!(&second.rect[..2], &[x, y]);
        assert!(
            info.elements
                .iter()
                .any(|e| e.tag == "article" && e.style.contains("#ff0000"))
        );
    }
}

#[test]
fn responsive_math_and_link_selectors_follow_viewport() {
    let mut page = document(
        r#"<style>
    body {margin:0}
    a:link, a:hover {color:green}
    [title=":link"] {color:blue}
    div {height:clamp(40px,calc(5vw + 2 * 10px),max(40px, 4rem))}
    </style><div></div><a id="one" href="/">link</a><span title=":link">label</span>"#,
        false,
    );
    for (width, height) in [(200, 40), (600, 50), (1024, 64)] {
        let info = page.layout(View::new(width, 250));
        assert_eq!(info.anchors["one"], height);
        assert!(
            info.elements
                .iter()
                .any(|e| e.id == "one" && e.style.contains("#008000"))
        );
        assert!(
            info.elements
                .iter()
                .any(|e| e.text == "label" && e.style.contains("#0000ff"))
        );
    }
}

#[test]
fn rem_dimensions_and_text_follow_the_responsive_root() {
    let mut page = document(
        r#"<style>
    html {font-size:62.5%}
    @media(min-width: 60em){html{font-size:75%}}
    body{font-size:1.5rem;margin:0}
    header{height:calc(1rem * 3)}
    </style><header></header><main id="content">Start</main>"#,
        false,
    );
    for (width, size, height) in [(800, 15, 30), (1200, 18, 36)] {
        let info = page.layout(View::new(width, 200));
        assert_eq!(info.anchors["content"], height);
        assert!(
            info.elements
                .iter()
                .any(|e| e.id == "content" && e.style.contains(&format!("{size}px")))
        );
    }
}

#[test]
fn paragraphs_fit_next_to_floats_and_clear_restores_width() {
    let mut page = document(
        r#"<style>
        body{margin:0}aside{float:right;width:150px;height:140px}
        p{margin:0}footer{clear:both}
        </style><aside>Sidebar</aside><p>Text alongside the sidebar must wrap without overlapping the sidebar, even across multiple lines of ordinary text.</p>
        <footer>Footer</footer>"#,
        false,
    );
    let info = page.layout(View::new(400, 340));
    let find = |s| info.lines.iter().find(|l| l.text == s).unwrap().rect;
    assert_eq!(find("Sidebar")[0], 250.);
    assert!(find("Footer")[1] >= 140.);
    assert!(
        info.lines
            .iter()
            .any(|line| line.text.starts_with("Text") && line.rect[1] < 30.)
    );
    for line in &info.lines {
        let [x, y, w, _] = line.rect;
        if y < 140. && line.text != "Sidebar" {
            assert!(x + w <= 251., "{line:?}");
        }
    }
}

#[test]
fn search_controls_keep_selected_values_and_exclude_unsafe_forms() {
    use tarnish_engine::QueryControl::*;
    let mut page = document(
        r#"
        <form><textarea name=q>initial</textarea><select name=lang><option>de</option><option selected value=en>English</option></select>
        <input type=checkbox name=links checked><input type=radio name=type value=image><button>Find</button></form>
        <form method=post><input name=q></form>
        <form><input name=q><input type=password></form>
        <form><input name=q><select name=names multiple></select></form>"#,
        false,
    );
    let info = page.layout(View::new(600, 400));
    assert_eq!(info.searches.len(), 1);
    assert_eq!(info.searches[0].initial, "initial");
    assert_eq!(
        info.searches[0].controls,
        vec![
            Field,
            Hidden("lang".into(), "en".into()),
            Hidden("links".into(), "on".into()),
            Submit(String::new(), String::new())
        ]
    );
    assert!(info.regions.iter().any(|r| r.action == Action::Search(0)));
}

#[test]
fn basic_video_search_is_origin_bound_and_treats_titles_as_text() {
    let source = r#"<script>var ytInitialData = {"contents":[
       {"videoRenderer":{"videoId":"abcde_f-123","title":{"runs":[{"text":"<img src='https://invalid.org/'>"}]}}},
       {"videoRenderer":{"videoId":"abcde_f-123","title":{"runs":[{"text":"Duplicate"}]}}},
       {"videoRenderer":{"videoId":"bad?/path","title":{"runs":[{"text":"Invalid"}]}}}
    ]};somethingElse();</script>"#;
    for (origin, scripts) in [
        ("https://other.org", false),
        ("https://www.youtube.com", true),
        ("http://www.youtube.com", false),
        ("https://www.youtube.com", false),
    ] {
        let url = Url::parse(&format!("{origin}/results?search_query=a%22%26b")).unwrap();
        let mut engine = Engine::parse_with_scripts(url, source, scripts);
        engine.load(Default::default(), false);
        let view = View::new(900, 600);
        if scripts || origin != "https://www.youtube.com" {
            assert!(engine.layout(view).searches.is_empty());
            continue;
        }
        let requests = engine.requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].url.as_str(),
            "https://i.ytimg.com/vi/abcde_f-123/mqdefault.jpg"
        );
        let info = engine.layout(view);
        assert_eq!(info.searches[0].initial, "a\"&b");
        assert!(info.regions.iter().any(|r| matches!(&r.action,Action::Follow(u) if u.as_str()=="https://www.youtube.com/watch?v=abcde_f-123")));
        assert!(
            !info
                .lines
                .iter()
                .any(|l| l.text.contains("Duplicate") || l.text.contains("Invalid"))
        );
    }
}

#[test]
fn picture_skips_unsupported_formats_and_reselects_on_resize() {
    let mut page = document(
        r#"<picture>
        <source type="image/avif" srcset="wrong.avif">
        <source media="(max-width: 480px)" srcset="large.png 900w, phone.png 420w">
        <source type="image/webp" srcset="desktop.webp">
        <img src="fallback.png" alt="Loading"></picture>
        <img data-srcset="lazy.png 1x, huge.png 2x" alt="Lazy">"#,
        false,
    );
    for (size, path) in [(400, "/path/phone.png"), (1000, "/path/desktop.webp")] {
        let info = page.layout(View::new(size, 420));
        assert_eq!(
            info.pending
                .iter()
                .map(|r| r.url.path())
                .collect::<Vec<_>>(),
            [path, "/path/lazy.png"]
        );
    }
}

#[test]
fn html_results_expose_normal_web_links_before_click() {
    let source = r#"
        <a href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.org%2Fdoc%3Fx%3D1%26y%3D2&amp;rut=ignored">Article</a>
        <a href="//duckduckgo.com/l/?uddg=file%3A%2F%2F%2Fetc%2Fhosts">File</a>
        <a href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fuser%40example.org%2F">User</a>
        <a href="//duckduckgo.com/l/?uddg=javascript%3Aexample">Script</a>"#;
    let mut search = Engine::parse(
        Url::parse("https://html.duckduckgo.com/html/?q=doc").unwrap(),
        source,
    );
    search.load(Default::default(), false);
    let page = search.layout(View::new(820, 300));
    assert!(!page.regions.is_empty());
    assert!(page.regions.iter().all(|r|matches!(&r.action,Action::Follow(url) if url.as_str()=="https://example.org/doc?x=1&y=2")));
    let mut other = document(source, false);
    let page = other.layout(View::new(820, 300));
    assert!(page.regions.iter().all(
        |r| matches!(&r.action,Action::Follow(url) if url.host_str()==Some("duckduckgo.com"))
    ));
}

#[test]
fn nested_module_imports_share_a_single_instance_before_ready() {
    let url = Url::parse("https://example.org/app/index.html").unwrap();
    let mut engine = Engine::parse_with_scripts(
        url.clone(),
        r#"
        <p id="app">Loading</p>
        <script type="module" src="./main.js"></script>
        <script type="module">import {name} from './lib/text.js'; console.log(name);</script>
        <script>document.addEventListener('DOMContentLoaded',()=>console.log('ready'))</script>
    "#,
        true,
    );
    engine.load(Default::default(), false);
    let mut graph = tarnish_engine::ModuleGraph::default();
    let mut programs = Resources::new();
    programs.insert(
        url.join("main.js").unwrap(),
        br#"
        import {name} from './bridge.js';
        const unused = "import './never.js'";
        document.getElementById('app').textContent=name;
    "#
        .to_vec(),
    );
    let found = graph.discover(&engine, &programs);
    assert_eq!(found.len(), 2);
    assert!(found.contains(&url.join("bridge.js").unwrap()));
    assert!(found.contains(&url.join("lib/text.js").unwrap()));
    programs.insert(
        url.join("bridge.js").unwrap(),
        b"export {name} from './lib/text.js';".to_vec(),
    );
    programs.insert(
        url.join("lib/text.js").unwrap(),
        b"export {name} from '../name.js';".to_vec(),
    );
    assert_eq!(
        graph.discover(&engine, &programs),
        [url.join("name.js").unwrap()]
    );
    programs.insert(
        url.join("name.js").unwrap(),
        b"console.log('once'); export const name='Loaded';".to_vec(),
    );
    assert!(graph.discover(&engine, &programs).is_empty());
    engine.execute(&programs);
    let info = engine.layout(View::new(420, 300));
    assert_eq!(info.console, ["once", "Loaded", "ready"]);
    assert!(info.lines.iter().any(|l| l.text == "Loaded"));
}

#[test]
fn module_imports_reject_foreign_local_and_unmapped_sources() {
    let engine = document(
        r#"
        <script type="module">
        import 'https://other.org/foreign.js';
        import 'file:///etc/hosts';
        import 'package';
        import 'https://user@example.org/private.js';
        import '/allowed.js';
        </script><script type="module" integrity="unsupported">import '/signed.js';</script>
    "#,
        false,
    );
    let mut graph = tarnish_engine::ModuleGraph::default();
    assert_eq!(
        graph.discover(&engine, &Resources::new()),
        [Url::parse("https://example.org/allowed.js").unwrap()]
    );
}

#[test]
fn cyclic_modules_link_and_missing_dependencies_do_not_run_the_importer() {
    let base = Url::parse("https://example.org/index.html").unwrap();
    for missing in [false, true] {
        let mut engine = Engine::parse_with_scripts(
            base.clone(),
            r#"
            <script type="module" src="/a.js"></script>
            <script>window.addEventListener("load",()=>console.log("ready"))</script>"#,
            true,
        );
        engine.load(Default::default(), false);
        let mut graph = tarnish_engine::ModuleGraph::default();
        let mut programs = Resources::from([(
            base.join("/a.js").unwrap(),
            br#"
            import {describe} from './b.js';
            export function label() {return 'cycle';}
            console.log(describe());
        "#
            .to_vec(),
        )]);
        let dep = base.join("/b.js").unwrap();
        assert_eq!(
            graph.discover(&engine, &programs),
            std::slice::from_ref(&dep)
        );
        if !missing {
            programs.insert(
                dep,
                b"import {label} from './a.js'; export function describe(){return label();}"
                    .to_vec(),
            );
        }
        assert!(graph.discover(&engine, &programs).is_empty());
        engine.execute(&programs);
        let info = engine.layout(View::new(420, 300));
        if missing {
            assert!(
                info.console.iter().any(|msg| msg.contains("unavailable")),
                "{:?}",
                info.console
            );
            assert!(!info.console.iter().any(|msg| msg == "cycle"));
            assert_eq!(info.console.last().unwrap(), "ready");
        } else {
            assert_eq!(info.console, ["cycle", "ready"]);
        }
    }
}

#[test]
fn clearfix_contains_floated_images_and_preserves_intrinsic_ratio() {
    let mut page = document(
        r#"<style>
    body{margin:0}.group:after,.other::after{content:"";display:block;clear:both;color:red}
    img{float:left;max-width:200px;max-height:100px}
    </style><div class="group"><a href="/"><img src="image.png"></a></div>
    <footer id="next">After the float</footer>"#,
        false,
    );
    let image = tiny_skia::Pixmap::new(300, 300)
        .unwrap()
        .encode_png()
        .unwrap();
    page.add_resources(Resources::from([(page.requests()[0].url.clone(), image)]));
    let info = page.layout(View::new(640, 320));
    let rect = info
        .regions
        .iter()
        .find(|r| matches!(r.action, Action::Follow(_)))
        .unwrap()
        .rect;
    assert_eq!([rect[2], rect[3]], [100., 100.]);
    assert!(info.anchors["next"] >= 100);
}

#[test]
fn translated_boxes_move_anchors_pixels_and_hits_together() {
    let mut page = document(
        r#"<style>body{margin:0}div{position:relative;width:400px;height:200px}
    a{display:block;position:absolute;inset-inline-start:50%;inset-block-start:50%;width:100px;height:40px;
    background:red;transform:translate(-50%, -50%)}</style><div><a id=center href="/play"></a></div>"#,
        false,
    );
    let (info, pixels) = page.render(View::new(400, 200)).unwrap();
    assert_eq!(info.anchors["center"], 80);
    assert!(matches!(info.hit(151., 81.), Some(Action::Follow(_))));
    assert!(info.hit(260., 110.).is_none());
    let start = (81 * 400 + 151) * 4;
    assert_eq!(&pixels[start..start + 4], &[255, 0, 0, 255]);
}

#[test]
fn external_svg_sheet_is_shared_and_fragment_icons_keep_their_proportions() {
    let mut page = document(
        r#"<style>body{margin:0}svg{display:block;width:40px;height:40px;object-fit:contain}</style>
        <svg><use href="/icons.svg#one"></use></svg>
        <svg><use xlink:href="/icons.svg#two"></use></svg>
        <svg><use href="https://elsewhere.example/icons.svg#one"></use></svg>"#,
        false,
    );
    let requests = page.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url.as_str(), "https://example.org/icons.svg");
    let sheet = br#"<svg xmlns="http://www.w3.org/2000/svg">
        <symbol id="one" viewBox="0 0 40 20"><rect width="40" height="20" fill="red"/></symbol>
        <svg id="two" viewBox="0 0 40 40"><rect width="40" height="40" fill="lime"/></svg></svg>"#;
    page.add_resources(Resources::from([(requests[0].url.clone(), sheet.to_vec())]));
    let (_, pixels) = page.render(View::new(80, 130)).unwrap();
    let sample = |y: usize| {
        let i = (y * 80 + 20) * 4;
        &pixels[i..i + 3]
    };
    assert_eq!(sample(20), [255, 0, 0]);
    assert_eq!(sample(3), [255; 3]);
    assert_eq!(sample(60), [0, 255, 0]);
    assert_eq!(sample(100), [255; 3]);
}

#[test]
fn radial_background_tile_repeats_at_the_declared_offset() {
    let mut page = document(
        r#"<style>body{margin:0}div{height:50px;background-position:-2px -2px;
        background-size:20px 20px;background-image:radial-gradient(circle,rgba(255,0,0,1) 3px,transparent 0)}</style><div></div>"#,
        false,
    );
    let (_, pixels) = page.render(View::new(60, 50)).unwrap();
    for (x, y, expected) in [
        (8, 8, [255, 0, 0]),
        (28, 28, [255, 0, 0]),
        (12, 8, [255; 3]),
    ] {
        let i = (y * 60 + x) * 4;
        assert_eq!(pixels[i..i + 3], expected);
    }
}

#[test]
fn mobile_only_switch_does_not_hide_desktop_links_after_resize() {
    let mut page = document(
        r#"<style>@media(min-width:800px){.mobile{display:none}}</style>
    <div class=mobile><button aria-expanded=false aria-controls=drawer>Menu</button></div>
    <nav id=drawer><a href="/library">Library</a></nav>"#,
        false,
    );
    for (width, shown) in [(400, false), (1024, true), (640, false)] {
        assert_eq!(
            page.layout(View::new(width, 300))
                .lines
                .iter()
                .any(|line| line.text.contains("Library")),
            shown
        );
    }
}

#[test]
fn doodles_static_carousel_is_origin_scoped_and_navigable() {
    let html = r#"<div class=hero-tag-carousel><div style="display:none;visibility:hidden" class=hero-tag-carousel__collage>Artwork</div></div>
    <div class=tout-carousel>
    <button class="glue-carousel__button glue-carousel__button--prev">Back</button>
    <button class="glue-carousel__button glue-carousel__button--next">Next</button>
    <div><div class=glue-carousel__item>First</div><div class=glue-carousel__item>Second</div></div></div>"#;
    let view = View::new(928, 915);
    let mut ordinary = document(html, false);
    assert!(
        !ordinary
            .layout(view)
            .lines
            .iter()
            .any(|l| l.text == "Artwork")
    );
    let mut page = Engine::parse(Url::parse("https://doodles.google/").unwrap(), html);
    page.load(Resources::new(), false);
    for (shown, hidden) in [
        ("First", "Second"),
        ("Second", "First"),
        ("First", "Second"),
    ] {
        let info = page.layout(view);
        assert!(info.lines.iter().any(|l| l.text == "Artwork"));
        assert!(info.lines.iter().any(|l| l.text == shown));
        assert!(!info.lines.iter().any(|l| l.text == hidden));
        let id = info
            .regions
            .iter()
            .find_map(|r| {
                if let Action::Click(id) = r.action {
                    Some(id)
                } else {
                    None
                }
            })
            .unwrap();
        page.click(id);
    }
}
