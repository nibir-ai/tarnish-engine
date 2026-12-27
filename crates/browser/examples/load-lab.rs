//! Reproducible loopback latency test. Each sample uses an empty browser process.
//! Usage is cargo run --example load-lab -- target/release/tarnish [previous-binary]
use anyhow::{Context, Result, ensure};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
fn serve(mut stream: TcpStream) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut request = [0; 8192];
    let n = stream.read(&mut request)?;
    let req = String::from_utf8_lossy(&request[..n]);
    let path = req.split_whitespace().nth(1).context("Empty request")?;
    let (body,mime,delay)=match path {
        "/"=> {
            let mut doc="<title>Load test</title><link rel=stylesheet href=/late.css><p>Read this before the last image arrives</p>".to_owned();
            for i in 0..32{doc.push_str(&format!("<img src='/item-{i}.svg'>"));}
            (doc,"text/html",0)
        }
        "/late.css"=>("p{color:#1155aa}".into(),"text/css",600),
        _=>(r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="blue"/></svg>"#.into(),"image/svg+xml",65),
    };
    thread::sleep(Duration::from_millis(delay));
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    Ok(())
}
fn main() -> Result<()> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("http://{}/", server.local_addr()?);
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    thread::spawn(move || {
        for socket in server.incoming().flatten() {
            counter.fetch_add(1, Ordering::Relaxed);
            thread::spawn(move || {
                let _ = serve(socket);
            });
        }
    });
    let paths: Vec<_> = std::env::args().skip(1).collect();
    ensure!(!paths.is_empty(), "Expected a Tarnish executable path");
    for (i, path) in paths.iter().enumerate() {
        let mut times = vec![];
        let mut first = vec![];
        let mut requests = vec![];
        for _ in 0..5 {
            let mut cmd = Command::new(path);
            cmd.args(["--dump", "--size", "1024x700", &origin]);
            if i == 0 {
                cmd.arg("--network");
            }
            hits.store(0, Ordering::Relaxed);
            let started = Instant::now();
            let output = cmd.output()?;
            times.push(started.elapsed().as_millis());
            requests.push(hits.load(Ordering::Relaxed));
            let stderr = String::from_utf8_lossy(&output.stderr);
            ensure!(output.status.success(), "{stderr}");
            let page: serde_json::Value = serde_json::from_slice(&output.stdout)?;
            ensure!(
                page["elements"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e["style"].as_str().is_some_and(|s| s.ends_with("#1155aa"))),
                "Late style missing"
            );
            if i == 0 {
                let log: serde_json::Value =
                    serde_json::from_str(&stderr[stderr.find('{').context("Missing trace")?..])?;
                ensure!(
                    log["complete"] == true && log["failed"] == 0 && requests.last() == Some(&34),
                    "Missing resources"
                );
                first.push(
                    log["first_paint_ms"]
                        .as_u64()
                        .context("Missing first paint")?,
                );
            }
        }
        times.sort_unstable();
        requests.sort_unstable();
        first.sort_unstable();
        println!(
            "{path} · median of five cold processes · {} requests · first frame {} · process wall time {} ms",
            requests[2],
            first
                .get(2)
                .map_or_else(|| "unmeasured".to_owned(), |v| format!("{v} ms")),
            times[2]
        );
    }
    Ok(())
}
