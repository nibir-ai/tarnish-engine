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
fn scripts_only_request_eligible_classic_sources_and_honor_meta() {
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
    assert_eq!(page.script_requests().len(), 1);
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
