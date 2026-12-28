//! Only the browser process resolves navigations or opens page resources.
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    blocking::Client,
    header::{CONTENT_TYPE, LOCATION},
    redirect::Policy,
};
use std::{fs::File, io::Read, path::Path, time::Duration};
use tarnish_engine::{Request, ResourceKind};
use url::Url;

pub const HOME: &str = "about:home";
pub const TOUR: &str = "about:tarnish";
const MAX_BODY: usize = 5 * 1024 * 1024;

pub fn address(input: &str) -> Result<Url> {
    address_using(input, Provider::default())
}
pub fn address_using(input: &str, provider: Provider) -> Result<Url> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(Url::parse(HOME)?);
    }
    let path = Path::new(input);
    if path.is_absolute() || input.starts_with("./") || input.starts_with("../") || path.is_file() {
        return Url::from_file_path(path.canonicalize()?)
            .map_err(|_| anyhow::anyhow!("Invalid path"));
    }
    // Never forward a pasted file path or full URL containing spaces as a search.
    if input.contains("://") || input.starts_with("about:") || input.starts_with("file:") {
        let url = Url::parse(input)?;
        ensure!(
            matches!(url.scheme(), "http" | "https" | "about" | "file"),
            "Unsupported address scheme"
        );
        return Ok(url);
    }
    if !input.contains(char::is_whitespace) {
        let host = input.split('/').next().unwrap_or_default();
        if input.starts_with("localhost:")
            || input == "localhost"
            || input.starts_with("localhost/")
            || input.starts_with("127.")
            || input.starts_with("[::1]")
        {
            return Ok(Url::parse(&format!("http://{input}"))?);
        }
        if host.contains('.') {
            return Ok(Url::parse(&format!("https://{input}"))?);
        }
        ensure!(!input.contains(':'), "Unsupported address scheme");
    }
    provider.search(input)
}
pub fn allow_link(from: &Url, to: &Url) -> bool {
    matches!(to.scheme(), "http" | "https")
        || (from.scheme() == "file" && to.scheme() == "file")
        || (from.scheme() == "about" && matches!(to.as_str(), HOME | TOUR | "about:blank"))
}
fn permitted(base: &Url, target: &Url) -> bool {
    match base.scheme() {
        "http" | "https" => base.origin() == target.origin(),
        "file" => {
            let Ok(path) = base.to_file_path() else {
                return false;
            };
            let Ok(file) = target.to_file_path() else {
                return false;
            };
            let Some(folder) = path.parent().and_then(|p| p.canonicalize().ok()) else {
                return false;
            };
            file.canonicalize().is_ok_and(|p| p.starts_with(folder))
        }
        _ => false,
    }
}
fn read(reader: impl Read, max: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(max as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= max,
        "Resource exceeds the {} KiB limit",
        max / 1024
    );
    Ok(bytes)
}
fn local(url: &Url, max: usize) -> Result<Vec<u8>> {
    let path = url
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("Invalid file address"))?;
    ensure!(path.is_file(), "Expected a regular file");
    read(File::open(path)?, max)
}
struct HttpBody {
    url: Url,
    bytes: Vec<u8>,
    mime: String,
    scripts: bool,
    status: u16,
}

pub struct Source {
    pub url: Url,
    pub html: String,
    pub image: Option<Vec<u8>>,
    pub scripts: bool,
}
use crate::{blocker::Blocker, profile::Provider};
use reqwest::{
    blocking::Response,
    cookie::{CookieStore, Jar},
    dns::{Addrs, Name, Resolve, Resolving},
    header::{CACHE_CONTROL, COOKIE, SET_COOKIE},
};
use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, ToSocketAddrs},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::Instant,
};

#[derive(Default)]
struct PublicResolver;
fn public(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, _, _] = ip.octets();
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_documentation()
                && a != 0
                && a < 224
                && !(a == 100 && (64..128).contains(&b))
                && !(a == 198 && matches!(b, 18 | 19))
        }
        IpAddr::V6(ip) => {
            (ip.segments()[0] & 0xe000) == 0x2000
                && ip.segments()[0] != 0x2002
                && !(ip.segments()[0] == 0x2001 && matches!(ip.segments()[1], 0 | 0xdb8))
        }
    }
}
impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let ips = tokio::task::spawn_blocking(move || {
                (name.as_str(), 0)
                    .to_socket_addrs()
                    .map(|ips| ips.filter(|ip| public(ip.ip())).collect::<Vec<_>>())
            })
            .await??;
            Ok(Box::new(ips.into_iter()) as Addrs)
        })
    }
}
fn allowed_asset(base: &Url, url: &Url) -> bool {
    permitted(base, url)
        || (matches!(base.scheme(), "http" | "https")
            && url.scheme() == "https"
            && url.port_or_known_default() == Some(443)
            && match url.host() {
                Some(url::Host::Ipv4(ip)) => public(ip.into()),
                Some(url::Host::Ipv6(ip)) => public(ip.into()),
                Some(url::Host::Domain(name)) => {
                    name.contains('.') && !name.ends_with(".local") && !name.ends_with(".localhost")
                }
                None => false,
            })
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Network {
    pub requests: Vec<Fetch>,
    pub blocked: usize,
    pub failed: usize,
    pub cached: usize,
    pub bytes: usize,
    pub first_paint_ms: u64,
    pub elapsed_ms: u64,
    pub complete: bool,
}
#[derive(Serialize, Clone, Debug)]
pub struct Fetch {
    pub url: String,
    pub kind: String,
    pub result: String,
    pub bytes: usize,
    pub ms: u64,
}
#[derive(Clone)]
struct Cached {
    mime: String,
    site: String,
    kind: String,
    url: Url,
    expires: Instant,
    bytes: Vec<u8>,
}
#[derive(Default)]
struct Cache(VecDeque<Cached>);
impl Cache {
    fn lookup(&mut self, base: &Url, url: &Url, kind: &str) -> Option<Cached> {
        let site = base.origin().ascii_serialization();
        self.0.retain(|e| e.expires > Instant::now());
        self.0
            .iter()
            .rev()
            .find(|e| e.site == site && e.url == *url && e.kind == kind)
            .cloned()
    }
    fn add(&mut self, base: &Url, url: Url, kind: &str, mime: &str, bytes: &[u8], age: u64) {
        let origin = base.origin().ascii_serialization();
        self.0
            .retain(|e| e.url != url || e.site != origin || e.kind != kind);
        self.0.push_back(Cached {
            mime: mime.to_owned(),
            kind: kind.to_owned(),
            site: base.origin().ascii_serialization(),
            url,
            bytes: bytes.to_vec(),
            expires: Instant::now() + Duration::from_secs(age.min(900)),
        });
        while self.0.len() > 300
            || self.0.iter().map(|e| e.bytes.len()).sum::<usize>() > 48 * 1024 * 1024
        {
            self.0.pop_front();
        }
    }
}
fn cache_age(response: &Response) -> Option<u64> {
    let h = response.headers();
    if h.contains_key(SET_COOKIE)
        || h.get_all("vary").iter().any(|v| {
            v.to_str().map_or(true, |line| {
                line.split(',')
                    .any(|item| !item.trim().eq_ignore_ascii_case("accept-encoding"))
            })
        })
    {
        return None;
    }
    let header = h
        .get_all(CACHE_CONTROL)
        .iter()
        .map(|value| value.to_str().ok())
        .collect::<Option<Vec<_>>>()?
        .join(",")
        .to_ascii_lowercase();
    if ["no-store", "no-cache", "private"]
        .iter()
        .any(|v| header.contains(v))
    {
        return None;
    }
    let age: u64 = header
        .split(',')
        .find_map(|p| p.trim().strip_prefix("max-age=")?.parse().ok())?;
    Some(
        age.saturating_sub(
            h.get("age")
                .and_then(|a| a.to_str().ok()?.parse().ok())
                .unwrap_or(0),
        ),
    )
}

#[derive(Clone)]
pub struct Loader {
    pub site_workarounds: bool,
    pub css_report: bool,
    pub extensions: Arc<Vec<crate::extensions::Extension>>,
    client: Client,
    external: Client,
    pub blocker: Blocker,
    pub images: bool,
    pub history_navigation: bool,
    remaining: Arc<AtomicUsize>,
    slots: Arc<AtomicUsize>,
    pub cookies: bool,
    pub script_origins: std::collections::HashSet<String>,
    jars: Arc<Mutex<HashMap<String, Jar>>>,
    cache: Arc<Mutex<Cache>>,
    pub report: Arc<Mutex<Network>>,
    pub cancelled: Arc<AtomicBool>,
}
impl Loader {
    pub fn new() -> Result<Self> {
        let client = || {
            Client::builder()
                .user_agent(concat!(
                    "Mozilla/5.0 (compatible; Tarnished/",
                    env!("CARGO_PKG_VERSION"),
                    ")"
                ))
                .redirect(Policy::none())
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(18))
                .pool_max_idle_per_host(8)
                .tcp_nodelay(true)
        };
        Ok(Self {
            site_workarounds: true,
            css_report: false,
            extensions: Default::default(),
            client: client().build()?,
            external: client()
                .no_proxy()
                .dns_resolver(Arc::new(PublicResolver))
                .build()?,
            blocker: Blocker::default(),
            images: true,
            history_navigation: false,
            cookies: false,
            script_origins: Default::default(),
            jars: Default::default(),
            cache: Default::default(),
            remaining: Arc::new(AtomicUsize::new(40 * 1024 * 1024)),
            slots: Arc::new(AtomicUsize::new(128)),
            report: Default::default(),
            cancelled: Default::default(),
        })
    }
    pub fn navigation(&self) -> Self {
        Self {
            remaining: Arc::new(AtomicUsize::new(40 * 1024 * 1024)),
            slots: Arc::new(AtomicUsize::new(128)),
            report: Default::default(),
            cancelled: Default::default(),
            ..self.clone()
        }
    }
    pub fn clear_cache(&mut self) {
        self.cache = Default::default();
    }
    pub fn clear_data(&mut self) {
        // New stores also isolate subsequent requests from in-flight writes.
        self.jars = Default::default();
        self.cache = Default::default();
    }
    fn record(&self, url: &Url, kind: &str, state: &str, size: usize, start: Instant) {
        let mut url = url.clone();
        url.set_query(None);
        url.set_fragment(None);
        let mut log = self.report.lock().unwrap();
        if state != "cached" {
            log.bytes += size;
        }
        let _ = url.set_password(None);
        let _ = url.set_username("");
        match state {
            "blocked" => log.blocked += 1,
            "error" | "policy" => log.failed += 1,
            "cached" => log.cached += 1,
            _ => {}
        }
        log.requests.push(Fetch {
            url: url.to_string().chars().take(500).collect(),
            kind: kind.to_owned(),
            result: state.to_owned(),
            bytes: size,
            ms: start.elapsed().as_millis() as u64,
        });
    }
    fn http(&self, mut url: Url, base: Option<&Url>, kind: &str, max: usize) -> Result<HttpBody> {
        let start = Instant::now();
        for hop in 0..=6 {
            ensure!(!self.cancelled.load(Ordering::Relaxed), "Cancelled");
            validate_web(&url)?;
            if self.blocker.blocks(&url, base.unwrap_or(&url), kind) {
                self.record(&url, kind, "blocked", 0, start);
                bail!("Blocked by Tarnished’s content filters");
            }
            if let Some(base) = base
                && !allowed_asset(base, &url)
            {
                self.record(&url, kind, "policy", 0, start);
                bail!("Resource outside page permissions");
            }
            let cross = base.is_some_and(|site| site.origin() != url.origin());
            if matches!(kind, "script" | "xmlhttprequest")
                && (cross
                    || base.is_none()
                    || url.scheme() != "https"
                    || !self
                        .script_origins
                        .contains(&url.origin().ascii_serialization()))
            {
                self.record(&url, kind, "policy", 0, start);
                bail!("Script request origin is not allowed");
            }
            let scripted = matches!(kind, "script" | "xmlhttprequest");
            let cookies = self.cookies && !cross && !scripted;
            let can_cache = !cookies
                && !scripted
                && hop == 0
                && (base.is_some()
                    || !self
                        .script_origins
                        .contains(&url.origin().ascii_serialization()));
            if can_cache
                && (base.is_some() || self.history_navigation)
                && let Some(entry) =
                    self.cache
                        .lock()
                        .unwrap()
                        .lookup(base.unwrap_or(&url), &url, kind)
                && entry.bytes.len() <= max
            {
                self.record(&url, kind, "cached", entry.bytes.len(), start);
                return Ok(HttpBody {
                    url,
                    bytes: entry.bytes,
                    mime: entry.mime,
                    scripts: false,
                    status: 200,
                });
            }
            let origin = url.origin().ascii_serialization();
            let client = if cross { &self.external } else { &self.client };
            let mut req = client
                .get(url.clone())
                .header(
                    "Accept",
                    match kind {
                        "document" => "text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.5",
                        "script" => "text/javascript,application/javascript",
                        "xmlhttprequest" => "*/*",
                        "stylesheet" => "text/css,*/*;q=0.1",
                        _ => "image/webp,image/svg+xml,image/*,*/*;q=0.1",
                    },
                )
                .timeout(Duration::from_secs(if base.is_some() { 5 } else { 15 }));
            if cookies
                && let Some(header) = self
                    .jars
                    .lock()
                    .unwrap()
                    .get(&origin)
                    .and_then(|jar| jar.cookies(&url))
            {
                req = req.header(COOKIE, header);
            }
            let result = req.send().context("Request failed");
            if result.is_err() {
                self.record(&url, kind, "error", 0, start);
            }
            let response = result?;
            if cookies && response.headers().contains_key(SET_COOKIE) {
                let mut jars = self.jars.lock().unwrap();
                if jars.len() < 128 || jars.contains_key(&origin) {
                    jars.entry(origin).or_default().set_cookies(
                        &mut response
                            .headers()
                            .get_all(SET_COOKIE)
                            .iter()
                            .take(32)
                            .filter(|v| v.len() <= 4096),
                        &url,
                    );
                }
            }
            if response.status().is_redirection() {
                self.record(&url, kind, "redirect", 0, start);
                url = redirect(&url, &response)?;
                continue;
            }
            let status = response.status();
            let mime = response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();
            if base.is_some()
                && kind != "xmlhttprequest"
                && (!status.is_success()
                    || (cross && kind == "stylesheet" && !mime.starts_with("text/css")))
            {
                self.record(&url, kind, "error", 0, start);
                bail!("Resource unavailable ({status})");
            }
            if base.is_none() {
                let attachment = response
                    .headers()
                    .get(reqwest::header::CONTENT_DISPOSITION)
                    .and_then(|h| h.to_str().ok())
                    .is_some_and(|v| {
                        v.split(';')
                            .next()
                            .unwrap_or_default()
                            .trim()
                            .eq_ignore_ascii_case("attachment")
                    });
                let media = mime.split(';').next().unwrap_or_default().trim();
                ensure!(
                    !attachment
                        && (matches!(
                            media,
                            "" | "text/html"
                                | "application/xhtml+xml"
                                | "text/plain"
                                | "application/json"
                                | "text/css"
                        ) || media.starts_with("image/")),
                    "This address offers a file. Use the download manager to save it."
                );
            }
            if kind == "script"
                && !matches!(
                    mime.split(';').next().unwrap_or_default().trim(),
                    "application/javascript"
                        | "text/javascript"
                        | "application/ecmascript"
                        | "text/ecmascript"
                )
            {
                self.record(&url, kind, "policy", 0, start);
                bail!("Unsupported script type");
            }
            let scripts_allowed = kind == "document"
                && url.scheme() == "https"
                && self
                    .script_origins
                    .contains(&url.origin().ascii_serialization())
                && !response.headers().contains_key("content-security-policy")
                && mime.split(';').next() == Some("text/html");
            let age = cache_age(&response);
            let result = read(response, max);
            if result.is_err() {
                self.record(&url, kind, "error", 0, start);
            }
            let bytes = result?;
            if can_cache
                && status.as_u16() == 200
                && let Some(age) = age
                && age > 0
            {
                self.cache.lock().unwrap().add(
                    base.unwrap_or(&url),
                    url.clone(),
                    kind,
                    &mime,
                    &bytes,
                    age,
                );
            } else if can_cache && base.is_none() {
                self.cache
                    .lock()
                    .unwrap()
                    .0
                    .retain(|entry| entry.kind != "document" || entry.url != url);
            }
            self.record(&url, kind, &status.as_u16().to_string(), bytes.len(), start);
            return Ok(HttpBody {
                url,
                bytes,
                mime,
                scripts: scripts_allowed,
                status: status.as_u16(),
            });
        }
        bail!("Too many redirects")
    }
    pub fn open(&self, url: Url, local_scripts: bool) -> Result<Source> {
        let (url, bytes, kind, web_scripts) = match url.as_str() {
            TOUR => {
                return Ok(Source {
                    image: None,
                    url,
                    html: include_str!("tour.html").into(),
                    scripts: true,
                });
            }
            "about:blank" => {
                return Ok(Source {
                    image: None,
                    url,
                    html: String::new(),
                    scripts: false,
                });
            }
            _ => match url.scheme() {
                "file" => {
                    let bytes = local(&url, MAX_BODY)?;
                    (url, bytes, String::new(), false)
                }
                "http" | "https" => {
                    let response = self.http(url, None, "document", MAX_BODY)?;
                    (
                        response.url,
                        response.bytes,
                        response.mime,
                        response.scripts,
                    )
                }
                _ => bail!("Unsupported page address"),
            },
        };
        let mime = kind.split(';').next().unwrap_or("").trim();
        if mime.starts_with("image/")
            || url.scheme() == "file"
                && matches!(
                    Path::new(url.path())
                        .extension()
                        .and_then(|v| v.to_str())
                        .map(str::to_ascii_lowercase)
                        .as_deref(),
                    Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg")
                )
        {
            let src = url
                .as_str()
                .replace('&', "&amp;")
                .replace('"', "&quot;")
                .replace('<', "&lt;");
            return Ok(Source {
                url,
                html: format!(
                    r#"<title>Image</title><style>body{{background:#202527}}img{{margin:0 auto;color:white}}</style><img src="{src}" alt="Unable to decode this image">"#
                ),
                scripts: false,
                image: Some(bytes),
            });
        }
        let encoding = kind
            .split("charset=")
            .nth(1)
            .and_then(|s| {
                encoding_rs::Encoding::for_label(s.split(';').next()?.trim_matches('"').as_bytes())
            })
            .unwrap_or(encoding_rs::UTF_8);
        let (text, _, _) = encoding.decode(&bytes);
        let html = if matches!(mime, "text/plain" | "application/json" | "text/css") {
            format!(
                "<pre>{}</pre>",
                text.replace('&', "&amp;").replace('<', "&lt;")
            )
        } else {
            text.into_owned()
        };
        Ok(Source {
            image: None,
            scripts: (local_scripts && url.scheme() == "file") || web_scripts,
            url,
            html,
        })
    }
    // Re-check in the parent on every hop. No request headers, body,
    // credentials, filesystem access or arbitrary method come from JS.
    pub fn page_data(&self, base: &Url, url: Url) -> Result<(u16, Url, Vec<u8>)> {
        ensure!(
            base.scheme() == "https" && base.origin() == url.origin() && url.as_str().len() <= 8192,
            "Data request outside document origin"
        );
        self.slots
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .map_err(|_| anyhow::anyhow!("Request budget exhausted"))?;
        let max = (1024 * 1024).min(self.remaining.load(Ordering::Relaxed));
        ensure!(max > 0, "Resource budget exhausted");
        let response = self.http(url, Some(base), "xmlhttprequest", max)?;
        self.remaining
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                n.checked_sub(response.bytes.len())
            })
            .map_err(|_| anyhow::anyhow!("Resource budget exhausted"))?;
        Ok((response.status, response.url, response.bytes))
    }
    pub fn resource_stream(
        &self,
        base: &Url,
        requests: Vec<Request>,
    ) -> mpsc::Receiver<(Url, Vec<u8>)> {
        let (sender, receiver) = mpsc::sync_channel(12);
        let mut selected = VecDeque::new();
        for req in requests {
            let kind = match req.kind {
                ResourceKind::Script => "script",
                ResourceKind::Css => "stylesheet",
                ResourceKind::Image => "image",
            };
            if self.blocker.blocks(&req.url, base, kind) {
                self.record(&req.url, kind, "blocked", 0, Instant::now());
            } else if (req.kind == ResourceKind::Script
                && (base.scheme() != "https"
                    || base.origin() != req.url.origin()
                    || !self
                        .script_origins
                        .contains(&base.origin().ascii_serialization())))
                || !allowed_asset(base, &req.url)
                || (!self.images && req.kind == ResourceKind::Image)
                || self
                    .slots
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                    .is_err()
            {
                self.record(&req.url, kind, "policy", 0, Instant::now());
            } else {
                selected.push_back(req);
            }
        }
        let size = selected.len();
        let queue = Arc::new(Mutex::new(selected));
        let remaining = self.remaining.clone();
        let start = Instant::now();
        for _ in 0..size.min(8) {
            let (queue, remaining, base, loader, sender) = (
                queue.clone(),
                remaining.clone(),
                base.clone(),
                self.clone(),
                sender.clone(),
            );
            std::thread::spawn(move || {
                while !loader.cancelled.load(Ordering::Relaxed)
                    && start.elapsed() < Duration::from_secs(14)
                {
                    let Some(req) = queue.lock().unwrap().pop_front() else {
                        break;
                    };
                    let (kind, max) = match req.kind {
                        ResourceKind::Script => ("script", 512 * 1024),
                        ResourceKind::Css => ("stylesheet", 2 * 1024 * 1024),
                        ResourceKind::Image => ("image", 5 * 1024 * 1024),
                    };
                    let max = max.min(remaining.load(Ordering::Relaxed));
                    if max == 0 {
                        break;
                    }
                    let result = if base.scheme() == "file" {
                        local(&req.url, max)
                    } else {
                        loader
                            .http(req.url.clone(), Some(&base), kind, max)
                            .map(|response| response.bytes)
                    };
                    if let Ok(bytes) = result
                        && remaining
                            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                                n.checked_sub(bytes.len())
                            })
                            .is_ok()
                        && sender.send((req.url, bytes)).is_err()
                    {
                        break;
                    }
                }
            });
        }
        receiver
    }
}
pub fn validate_web(url: &Url) -> Result<()> {
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none(),
        "Blocked address or embedded credentials"
    );
    Ok(())
}
pub fn redirect(url: &Url, response: &Response) -> Result<Url> {
    let dest = url.join(
        response
            .headers()
            .get(LOCATION)
            .context("Missing redirect location")?
            .to_str()?,
    )?;
    validate_web(&dest)?;
    ensure!(
        url.scheme() != "https" || dest.scheme() == "https",
        "Blocked HTTPS downgrade"
    );
    Ok(dest)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_policy() {
        assert_eq!(address("localhost:8000").unwrap().scheme(), "http");
        assert_eq!(address("example.org").unwrap().scheme(), "https");
        assert!(address("a b&c").unwrap().as_str().ends_with("?q=a+b%26c"));
        assert!(address("javascript:alert(1)").is_err());
        assert_eq!(
            address("file:///tmp/local page.html").unwrap().scheme(),
            "file"
        );
        assert_eq!(address("https://example.org/a b").unwrap().path(), "/a%20b");
    }
    #[test]
    fn restrict_page_capabilities() {
        let page = address("https://site.test/a").unwrap();
        assert!(!allow_link(
            &page,
            &Url::parse("file:///etc/hosts").unwrap()
        ));
        assert!(!permitted(
            &page,
            &address("https://site.test:4000/").unwrap()
        ));
        assert!(permitted(&page, &page.join("b").unwrap()));
    }
}

#[cfg(test)]
mod privacy_tests {
    use super::*;
    use std::{io::Write, net::TcpListener};

    fn serve(headers: impl Into<String>, body: &'static str) -> Url {
        let headers = headers.into();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target =
            Url::parse(&format!("http://{}/site", listener.local_addr().unwrap())).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req = [0; 2048];
            stream
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            assert!(stream.read(&mut req).unwrap() > 0);
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n\r\n{body}",body.len()).unwrap();
        });
        target
    }
    #[test]
    fn back_forward_cache_and_clear() {
        let mut loader = Loader::new().unwrap();
        let url = serve(
            "Content-Type: text/html\r\nVary: Accept-Encoding\r\nCache-Control: public, max-age=300",
            "<title>Once</title>",
        );
        let first = loader.open(url.clone(), false).unwrap();
        loader.history_navigation = true;
        let back = loader.navigation();
        let next = back.open(url.clone(), false).unwrap();
        assert_eq!(first.html, next.html);
        assert_eq!(back.report.lock().unwrap().cached, 1);
        assert_eq!(back.report.lock().unwrap().bytes, 0);
        let mut cache = loader.cache.lock().unwrap();
        assert!(cache.lookup(&url, &url, "image").is_none());
        assert!(
            cache
                .lookup(&Url::parse("https://other.org/").unwrap(), &url, "document")
                .is_none()
        );
        drop(cache);
        loader.clear_data();
        assert!(loader.cache.lock().unwrap().0.is_empty());
    }
    #[test]
    fn no_store_cookie_vary_and_attachments() {
        let loader = Loader::new().unwrap();
        for policy in [
            "Cache-Control: no-store",
            "Set-Cookie: example=1",
            "Vary: Cookie",
        ] {
            let input = format!("Cache-Control: max-age=60\r\n{policy}");
            loader.open(serve(input, "example"), false).unwrap();
        }
        assert!(loader.cache.lock().unwrap().0.is_empty());
        let url = serve(
            "Content-Type: text/html\r\nContent-Disposition: attachment; filename=some.html",
            "<script>console.log(1)</script>",
        );
        assert!(loader.open(url, false).is_err());
    }
    #[test]
    fn page_data_requires_origin_permission_even_for_renderer_requests() {
        let mut loader = Loader::new().unwrap();
        let site = Url::parse("https://example.org/page").unwrap();
        let data = site.join("/data").unwrap();
        assert!(loader.page_data(&site, data).is_err());
        loader
            .script_origins
            .insert(site.origin().ascii_serialization());
        for raw in [
            "file:///tmp/sample",
            "http://example.org/data",
            "https://other.test/data",
            "https://example.org:444/data",
            "https://user:pass@example.org/data",
        ] {
            assert!(loader.page_data(&site, Url::parse(raw).unwrap()).is_err());
        }
    }
    #[test]
    fn script_policy_and_private_destinations() {
        let loader = Loader::new().unwrap();
        let site = Url::parse("https://example.org/").unwrap();
        for s in [
            "https://127.0.0.1/a",
            "https://[::ffff:127.0.0.1]/a",
            "https://192.168.2.1",
            "https://other.net:444/",
            "http://other.org/resource",
            "https://router.local/",
        ] {
            assert!(!allowed_asset(&site, &Url::parse(s).unwrap()));
        }
        assert!(
            loader
                .http(site.clone(), Some(&site), "script", 1024)
                .is_err()
        );
        let mut allowed = loader.clone();
        allowed
            .script_origins
            .insert(site.origin().ascii_serialization());
        assert!(
            allowed
                .http(
                    Url::parse("https://www.example.org/").unwrap(),
                    Some(&site),
                    "script",
                    1024
                )
                .is_err()
        );
        assert!(
            allowed
                .http(
                    Url::parse("http://example.org/").unwrap(),
                    Some(&site),
                    "script",
                    1024
                )
                .is_err()
        );
    }
}
