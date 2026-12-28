//! End-to-end tests use the production loader, IPC and child binary.
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use tarnish_engine::{Action, PageInfo};
const TARNISH: &str = env!("CARGO_BIN_EXE_tarnish");
fn dump(args: &[&str]) -> PageInfo {
    let output = Command::new(TARNISH)
        .arg("--dump")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
#[test]
fn bundled_tour_receives_two_clicks() {
    let page = dump(&["about:tarnish"]);
    let hit = page
        .regions
        .iter()
        .find(|r| matches!(r.action, Action::Click(_)))
        .unwrap();
    let [x, y, w, h] = hit.rect;
    let coords = format!("{},{}", x + 0.5 * w, y + 0.5 * h);
    let after = dump(&["about:tarnish", "--click", &coords, "--click", &coords]);
    assert!(
        after
            .elements
            .iter()
            .any(|el| el.id == "line-2" && el.text.contains("Paragraph 2"))
    );
    let reset = page
        .regions
        .iter()
        .find(|region| matches!(region.action, Action::Click(_)) && region.action != hit.action)
        .unwrap();
    let [x, y, w, h] = reset.rect;
    let reset_at = format!("{},{}", x + w / 2., y + h / 2.);
    let cleared = dump(&["about:tarnish", "--click", &coords, "--click", &reset_at]);
    assert!(!cleared.elements.iter().any(|el| el.id.starts_with("line-")));
    assert_eq!(cleared.console.last().unwrap(), "Document reset");
    assert_eq!(after.console, ["Added p#line-1", "Added p#line-2"]);
    assert!(
        after
            .elements
            .iter()
            .any(|e| e.id == "status" && e.text == "2 paragraphs added.")
    );
}

#[test]
fn local_file_requires_explicit_opt_in() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixture.html");
    assert!(dump(&[path]).console.is_empty());
    assert_eq!(dump(&[path, "--scripts"]).console, ["local fixture"]);
}

#[test]
fn redirects_css_and_origin_policy() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let foreign = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    foreign.set_nonblocking(true).unwrap();
    let root = format!("http://{}", server.local_addr().unwrap());
    let other = foreign.local_addr().unwrap();
    let worker = thread::spawn(move || {
        let start = Instant::now();
        let mut received = Vec::new();
        while received.len() < 4 && start.elapsed() < Duration::from_secs(8) {
            let Ok((mut socket, _)) = server.accept() else {
                thread::sleep(Duration::from_millis(2));
                continue;
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = vec![];
            let mut block = [0; 1024];
            while !request.windows(4).any(|s| s == b"\r\n\r\n") {
                let n = socket.read(&mut block).unwrap();
                assert_ne!(n, 0);
                request.extend_from_slice(&block[..n]);
            }
            let path = std::str::from_utf8(&request)
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap();
            let response = match path {
                "/" => "302 Found\r\nLocation: /site/page\r\n\r\n".to_owned(),
                "/site/page" => format!("200 OK\r\nContent-Type: text/html\r\n\r\n<title>Local test</title>
                  <link rel=stylesheet href='style.css'><img src='/away'><img src='http://{other}/blocked'>
                  <script>console.log('should never run')</script><p>Hello</p>"),
                "/site/style.css" => "200 OK\r\nContent-Type: text/css\r\n\r\np { color:#005588 }".to_owned(),
                "/away" => format!("302 Found\r\nLocation: http://{other}/blocked-redirect\r\n\r\n"),
                _ => panic!("Unexpected request {path}"),
            };
            write!(socket, "HTTP/1.1 {response}").unwrap();
            received.push(path.to_owned());
        }
        received
    });
    let page = dump(&[&root, "--scripts"]);
    assert_eq!(worker.join().unwrap().len(), 4);
    assert_eq!(page.title, "Local test");
    assert!(page.console.is_empty());
    assert!(
        page.elements
            .iter()
            .any(|e| e.tag == "p" && e.style.ends_with("#005588"))
    );
    assert!(foreign.accept().is_err());
}

#[test]
fn invalid_frame_rejected() {
    let output = Command::new(TARNISH)
        .args(["--size", "0x100", "--dump"])
        .output()
        .unwrap();
    assert!(!output.status.success());
}

#[test]
fn shows_first_frame_before_slow_sheet_and_blocks_ads() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}", server.local_addr().unwrap());
    let worker = thread::spawn(move || {
        server.set_nonblocking(true).unwrap();
        let start = Instant::now();
        let mut hits = 0;
        while hits < 2 && start.elapsed() < Duration::from_secs(8) {
            let Ok((mut socket, _)) = server.accept() else {
                thread::sleep(Duration::from_millis(2));
                continue;
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = [0u8; 1024];
            let n = socket.read(&mut request).unwrap();
            let text = String::from_utf8_lossy(&request[..n]);
            let (mime, body) = if text.starts_with("GET /late.css ") {
                thread::sleep(Duration::from_millis(650));
                ("text/css", "p{color:#014b70}")
            } else {
                assert!(text.starts_with("GET / "));
                (
                    "text/html",
                    "<link rel=stylesheet href='/late.css'><p>Early</p><div class=ad-banner-container>Advert</div><img src='https://ad.doubleclick.net/ad/banner.gif'>",
                )
            };
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nConnection: close\r\n\r\n{body}"
            )
            .unwrap();
            hits += 1;
        }
        assert_eq!(hits, 2);
    });
    let out = Command::new(TARNISH)
        .args(["--network", "--dump", &root])
        .output()
        .unwrap();
    worker.join().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    let net: serde_json::Value =
        serde_json::from_str(&stderr[stderr.find('{').unwrap()..]).unwrap();
    assert_eq!(net["blocked"], 1);
    assert_eq!(net["complete"], true);
    assert!(
        net["first_paint_ms"].as_u64().unwrap() + 200 < net["elapsed_ms"].as_u64().unwrap(),
        "{stderr}"
    );
    let info: PageInfo = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        info.elements
            .iter()
            .any(|e| e.text == "Early" && e.style.ends_with("#014b70"))
    );
    // EasyList exempts 127.0.0.1 from generic hiding.
    assert_eq!(info.hidden_by_filter, 0);
    assert!(info.elements.iter().any(|e| e.text == "Advert"));
}

#[test]
fn late_css_imports_and_relative_backgrounds_are_brokered() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("css")).unwrap();
    std::fs::write(
        root.join("test.html"),
        "<link rel=stylesheet href=css/main.css><div></div>",
    )
    .unwrap();
    std::fs::write(
        root.join("css/main.css"),
        "@import url('nested.css'); div{width:24px;height:20px}",
    )
    .unwrap();
    std::fs::write(
        root.join("css/nested.css"),
        "body{margin:0}div{background-image:url(../Blue.svg)}",
    )
    .unwrap();
    std::fs::write(root.join("Blue.svg"),r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="blue"/></svg>"#).unwrap();
    let output = Command::new(TARNISH)
        .arg(root.join("test.html"))
        .arg("--screenshot")
        .arg(root.join("out.png"))
        .args(["--size", "50x50"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let image = image::open(root.join("out.png")).unwrap().into_rgba8();
    assert_eq!(image.get_pixel(12, 8).0, [0, 0, 255, 255]);
    assert_eq!(image.get_pixel(30, 40).0, [255; 4]);
}

#[test]
fn unpacked_extension_css_reaches_the_renderer_without_enabling_javascript() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}/", server.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut buf = [0; 1024];
        assert!(socket.read(&mut buf).unwrap() > 0);
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<p>Sample</p>"
        )
        .unwrap();
    });
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/extension");
    let info = dump(&[&origin, "--extension", folder]);
    worker.join().unwrap();
    assert!(info.console.is_empty() && !info.scripts_running);
    assert!(
        info.elements
            .iter()
            .any(|e| e.tag == "p" && e.style.ends_with("#147668"))
    );
}

#[test]
fn print_multiple_pages_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("long.html");
    let output = dir.path().join("out.pdf");
    std::fs::write(&input, "<div style='height:1350px'>Start</div>End").unwrap();
    let print = || {
        Command::new(TARNISH)
            .arg(&input)
            .arg("--pdf")
            .arg(&output)
            .output()
            .unwrap()
    };
    let first = print();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let bytes = std::fs::read(&output).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(
        bytes
            .windows(15)
            .filter(|s| *s == b"/Subtype /Image")
            .count(),
        2
    );
    assert!(!print().status.success());
    assert_eq!(std::fs::read(output).unwrap(), bytes);
}

#[test]
fn scripted_startup_matches_the_chromium_lifecycle_fixture() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/lifecycle/index.html");
    let sequence = "loading / interactive / module / promise / DOM / complete / load";
    let page = dump(&[path, "--scripts"]);
    assert_eq!(page.console, [sequence]);
    let [x, y, w, h] = page
        .regions
        .iter()
        .find(|r| matches!(r.action, Action::Click(_)))
        .unwrap()
        .rect;
    let click = format!("{},{}", x + w / 2., y + h / 2.);
    let updated = dump(&[path, "--scripts", "--click", &click]);
    assert!(
        updated
            .elements
            .iter()
            .any(|e| e.id == "result" && e.text == format!("{sequence} / edited"))
    );
    let static_page = dump(&[path]);
    assert!(!static_page.scripts_running && static_page.regions.is_empty());
}

#[test]
fn site_workaround_switch_reaches_the_renderer_without_persisting() {
    let disabled = dump(&["--no-site-workarounds", "about:blank"]);
    assert!(!disabled.site_workarounds);
    assert!(!disabled.scripts_running);
    assert!(dump(&["about:blank"]).site_workarounds);
}

#[test]
fn css_diagnostics_are_opt_in_and_reach_the_headless_client() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/phase-2/css-diagnosis/pages/ticker.html"
    );
    let plain = dump(&[path, "--no-site-workarounds"]);
    assert!(plain.ignored_css.is_none());
    let debug = dump(&[path, "--no-site-workarounds", "--css-report"]);
    let stats = debug.ignored_css.unwrap();
    assert_eq!(stats.ignored_properties["grid-auto-flow"], 1);
    assert_eq!(stats.partial_values["width: max-content"], 1);
    assert_eq!(stats.ignored_values["grid-template-rows: subgrid"], 9);
    assert_eq!(plain.content_height, debug.content_height);
}
