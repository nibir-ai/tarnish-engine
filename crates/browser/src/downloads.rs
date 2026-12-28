//! Explicit HTTP downloads. No executing, automatic opening or silent replacement.
use crate::{
    blocker::Blocker,
    loader::{redirect, validate_web},
};
use anyhow::{Result, bail, ensure};
use percent_encoding::percent_decode_str;
use reqwest::{
    blocking::{Client, Response},
    header::{ACCEPT_ENCODING, CONTENT_DISPOSITION},
    redirect::Policy,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use url::Url;
const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;
fn hex(value: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in value {
        write!(out, "{b:02x}").unwrap();
    }
    out
}
const MAX: u64 = 8 * 1024 * 1024 * 1024;

fn suggested(url: &Url, header: Option<&str>) -> String {
    let mut filename = None;
    for part in header.unwrap_or_default().split(';').skip(1) {
        let Some((key, v)) = part.trim().split_once('=') else {
            continue;
        };
        if key.eq_ignore_ascii_case("filename*")
            && let Some((encoding, encoded)) = v.split_once("''")
            && encoding.eq_ignore_ascii_case("utf-8")
        {
            filename = Some(encoded);
            break;
        }
        if key.eq_ignore_ascii_case("filename") {
            filename = Some(v.trim_matches('"'))
        }
    }
    let name = filename
        .or_else(|| url.path_segments()?.next_back())
        .unwrap_or("download");
    let decoded = percent_decode_str(name).decode_utf8_lossy();
    let raw = decoded.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut clean = String::new();
    for c in raw.trim_matches(['.', ' ']).chars() {
        if clean.len() >= 160 {
            break;
        }
        if c.is_alphanumeric() || "._- ()".contains(c) {
            clean.push(c);
        } else {
            clean.push('_');
        }
    }
    if clean.starts_with('-') {
        clean.insert(0, '_');
    }
    if clean.is_empty() {
        clean = "download".into();
    }
    let head = clean
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if matches!(head.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (head.len() == 4 && (head.starts_with("COM") || head.starts_with("LPT")))
    {
        clean.insert(0, '_');
    }
    let extension = clean
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        extension.as_str(),
        "exe"
            | "com"
            | "cmd"
            | "bat"
            | "appimage"
            | "msi"
            | "reg"
            | "scr"
            | "desktop"
            | "lnk"
            | "url"
            | "js"
            | "sh"
            | "ps1"
            | "vbs"
            | "jar"
            | "hta"
            | "pif"
    ) {
        clean.push_str(".download")
    }
    clean
}
fn publish(mut tmp: tempfile::NamedTempFile, dir: &Path, name: &str) -> Result<PathBuf> {
    let (stem, ext) = name
        .rfind('.')
        .map(|i| name.split_at(i))
        .unwrap_or((name, ""));
    for n in 0..1000 {
        let final_path = dir.join(if n == 0 {
            name.into()
        } else {
            format!("{stem} ({n}){ext}")
        });
        match tmp.persist_noclobber(&final_path) {
            Ok(_) => return Ok(final_path),
            Err(err) if err.error.kind() == std::io::ErrorKind::AlreadyExists => tmp = err.file,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("Too many files with this name")
}
#[derive(Clone, Debug)]
pub enum Status {
    Queued,
    Connecting,
    Transferring,
    Paused,
    Cancelled,
    Failed(String),
    Done(PathBuf, String),
}
impl Status {
    pub fn finished(&self) -> bool {
        matches!(self, Self::Failed(_) | Self::Cancelled | Self::Done(..))
    }
}
#[derive(Clone)]
pub struct Progress {
    pub name: String,
    pub bytes: u64,
    pub total: Option<u64>,
    pub rate: u64,
    pub status: Status,
}
#[derive(Clone)]
pub struct Transfer {
    pub url: Url,
    pub expected: String,
    state: Arc<Mutex<Progress>>,
    control: Arc<AtomicU8>,
}
impl Transfer {
    fn new(url: Url, expected: String) -> Self {
        Self {
            state: Arc::new(Mutex::new(Progress {
                name: suggested(&url, None),
                bytes: 0,
                total: None,
                rate: 0,
                status: Status::Queued,
            })),
            control: Default::default(),
            url,
            expected,
        }
    }
    pub fn progress(&self) -> Progress {
        self.state.lock().unwrap().clone()
    }
    pub fn pause(&self) {
        self.control.store(PAUSE, Ordering::Release);
    }
    pub fn resume(&self) {
        self.control.store(RUN, Ordering::Release);
    }
    pub fn cancel(&self) {
        self.control.store(CANCEL, Ordering::Release);
    }
    fn checkpoint(&self) -> Result<()> {
        loop {
            match self.control.load(Ordering::Acquire) {
                PAUSE => {
                    self.state.lock().unwrap().status = Status::Paused;
                    thread::sleep(Duration::from_millis(100));
                }
                CANCEL => bail!("Cancelled"),
                _ => return Ok(()),
            }
        }
    }
    fn request(&self, client: &Client, blocker: &Blocker) -> Result<(Url, Response)> {
        let mut url = self.url.clone();
        for _ in 0..=6 {
            self.checkpoint()?;
            validate_web(&url)?;
            ensure!(
                !blocker.blocks(&url, &url, "document"),
                "Download blocked by content filters"
            );
            let response = client
                .get(url.clone())
                .header(ACCEPT_ENCODING, "identity")
                .send()?;
            if response.status().is_redirection() {
                url = redirect(&url, &response)?;
                continue;
            }
            ensure!(
                response.status().as_u16() == 200,
                "Download failed ({})",
                response.status()
            );
            return Ok((url, response));
        }
        bail!("Too many redirects")
    }
    fn fetch(&self, dir: &Path, client: &Client, blocker: &Blocker) -> Result<Status> {
        let (url, mut response) = self.request(client, blocker)?;
        let name = suggested(
            &url,
            response
                .headers()
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok()),
        );
        let total = response.content_length();
        ensure!(
            total.is_none_or(|v| v <= MAX),
            "Transfer exceeds the 8 GiB limit"
        );
        {
            let mut p = self.state.lock().unwrap();
            p.total = total;
            p.name = name.clone();
            p.status = Status::Transferring;
        }
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::Builder::new()
            .prefix(".tarnish-")
            .suffix(".part")
            .tempfile_in(dir)?;
        let mut hash = Sha256::new();
        let mut buf = [0u8; 65536];
        let mut downloaded = 0;
        let mut last = Instant::now();
        let mut last_bytes = 0;
        loop {
            self.checkpoint()?;
            let n = response.read(&mut buf)?;
            if n == 0 {
                break;
            }
            downloaded += n as u64;
            ensure!(downloaded <= MAX, "Transfer exceeds the 8 GiB limit");
            tmp.write_all(&buf[..n])?;
            hash.update(&buf[..n]);
            let mut p = self.state.lock().unwrap();
            p.status = Status::Transferring;
            p.bytes = downloaded;
            if last.elapsed() >= Duration::from_millis(350) {
                p.rate = ((downloaded - last_bytes) as f64 / last.elapsed().as_secs_f64()) as u64;
                last = Instant::now();
                last_bytes = downloaded;
            }
        }
        ensure!(total.is_none_or(|n| n == downloaded), "Incomplete response");
        let digest = hex(&hash.finalize());
        ensure!(
            self.expected.is_empty() || self.expected.eq_ignore_ascii_case(&digest),
            "SHA-256 mismatch. File discarded."
        );
        tmp.as_file().sync_all()?;
        self.checkpoint()?;
        let path = publish(tmp, dir, &name)?;
        Ok(Status::Done(path, digest))
    }
}
#[derive(Default)]
pub struct Downloads {
    pub items: Vec<Transfer>,
    pub url: String,
    pub checksum: String,
    pub verify: bool,
    pub error: String,
}
impl Downloads {
    pub fn active(&self) -> bool {
        self.items
            .iter()
            .any(|item| !item.progress().status.finished())
    }
    pub fn enqueue(&mut self) -> Result<()> {
        ensure!(self.url.len() <= 8192, "Address too long");
        let url = Url::parse(self.url.trim())?;
        validate_web(&url)?;
        let expected = self.checksum.trim().to_owned();
        ensure!(
            (!self.verify && expected.is_empty())
                || expected.len() == 64 && expected.bytes().all(|b| b.is_ascii_hexdigit()),
            "Expected 64 hexadecimal digits"
        );
        ensure!(
            self.items.len() < 100,
            "Clear completed downloads to add more"
        );
        self.items.insert(0, Transfer::new(url, expected));
        self.url.clear();
        self.checksum.clear();
        self.error.clear();
        Ok(())
    }
    pub fn tick(&mut self, ctx: &eframe::egui::Context, filters: &Blocker) {
        let mut active = self
            .items
            .iter()
            .filter(|i| {
                let p = i.progress();
                !matches!(p.status, Status::Queued) && !p.status.finished()
            })
            .count();
        for item in self.items.iter().rev() {
            if !matches!(item.progress().status, Status::Queued) {
                continue;
            }
            if item.control.load(Ordering::Relaxed) == CANCEL {
                item.state.lock().unwrap().status = Status::Cancelled;
                continue;
            }
            if active >= 3 {
                continue;
            }
            active += 1;
            item.state.lock().unwrap().status = Status::Connecting;
            let item = item.clone();
            let ctx = ctx.clone();
            let filters = filters.clone();
            thread::spawn(move || {
                let run = || -> Result<Status> {
                    let dir = dirs::download_dir()
                        .or_else(|| dirs::home_dir().map(|p| p.join("Downloads")))
                        .ok_or_else(|| anyhow::anyhow!("Downloads directory unavailable"))?;
                    item.fetch(&dir, &client()?, &filters)
                };
                let result = match run() {
                    Ok(status) => status,
                    Err(_) if item.control.load(Ordering::Relaxed) == CANCEL => Status::Cancelled,
                    Err(e) => Status::Failed(e.to_string()),
                };
                item.state.lock().unwrap().status = result;
                ctx.request_repaint();
            });
        }
        if active > 0 {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(1800))
        .connect_timeout(Duration::from_secs(10))
        .no_gzip()
        .no_deflate()
        .no_brotli()
        .build()?)
}
impl Drop for Downloads {
    fn drop(&mut self) {
        for item in &self.items {
            item.cancel();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn server() -> Url {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/file", listener.local_addr().unwrap())).unwrap();
        thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0; 2048];
            let _ = s.read(&mut buf).unwrap();
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nContent-Disposition: attachment; filename*=UTF-8''..%2Ffile.txt\r\n\r\nabc").unwrap();
        });
        url
    }
    #[test]
    fn collision_integrity_and_traversal() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("file.txt"), "existing").unwrap();
        let client = client().unwrap();
        let blocker = Blocker::default();
        let item = Transfer::new(server(), hex(&Sha256::digest(b"abc")));
        let Status::Done(path, _) = item.fetch(dir.path(), &client, &blocker).unwrap() else {
            panic!()
        };
        assert_eq!(path, dir.path().join("file (1).txt"));
        assert_eq!(fs::read(path).unwrap(), b"abc");
        assert_eq!(fs::read(dir.path().join("file.txt")).unwrap(), b"existing");
        assert!(
            Transfer::new(server(), "0".repeat(64))
                .fetch(dir.path(), &client, &blocker)
                .is_err()
        );
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);
        assert_eq!(
            suggested(&item.url, Some("attachment; filename=../../bad.EXE")),
            "bad.EXE.download"
        );
    }
    #[test]
    fn verification_requires_an_expected_digest() {
        let mut d = Downloads::default();
        d.url = "https://example.org/file".into();
        d.verify = true;
        assert!(d.enqueue().is_err());
        assert!(d.items.is_empty());
        d.verify = false;
        d.enqueue().unwrap();
        assert_eq!(d.items.len(), 1);
    }
    #[test]
    fn pause_and_cancel() {
        let job = Transfer::new(
            Url::parse("https://example.test/file").unwrap(),
            String::new(),
        );
        job.pause();
        let other = job.clone();
        let worker = thread::spawn(move || other.checkpoint());
        for _ in 0..50 {
            if matches!(job.progress().status, Status::Paused) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(job.progress().status, Status::Paused));
        job.resume();
        worker.join().unwrap().unwrap();
        job.cancel();
        assert!(job.checkpoint().is_err());
    }
}
