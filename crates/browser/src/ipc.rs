//! Single-document child process. Length-prefixed metadata and raw bytes
//! travel over inherited pipes. The parent owns all resource decisions.
use crate::loader::{Loader, Network, Source};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io::{self, Read, Write},
    process::{ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};
use tarnish_engine::{DataRequest, Engine, PageInfo, PageSeed, ParseOptions, Resources, View};
use url::Url;

fn write_bytes(w: &mut impl Write, b: &[u8]) -> Result<()> {
    w.write_all(&u32::try_from(b.len())?.to_le_bytes())?;
    w.write_all(b)?;
    Ok(())
}
fn read_bytes(r: &mut impl Read, max: usize) -> Result<Vec<u8>> {
    let mut prefix = [0; 4];
    r.read_exact(&mut prefix)?;
    let len = u32::from_le_bytes(prefix) as usize;
    ensure!(len <= max, "Renderer message exceeds its limit");
    let mut buf = vec![0; len];
    r.read_exact(&mut buf)?;
    Ok(buf)
}
fn send(w: &mut impl Write, msg: &impl Serialize) -> Result<()> {
    write_bytes(w, &serde_json::to_vec(msg)?)
}
fn recv<T: DeserializeOwned>(r: &mut impl Read) -> Result<T> {
    Ok(serde_json::from_slice(&read_bytes(r, 8 * 1024 * 1024)?)?)
}

#[derive(Serialize, Deserialize)]
pub struct Draw {
    pub view: View,
    pub click: Option<usize>,
}
pub struct Frame {
    pub view: View,
    pub info: Arc<PageInfo>,
    pub rgba: Vec<u8>,
    pub network: Network,
}

// Apply before reading the first byte of a document. Landlock facilities
// vary by kernel. These restrictions are only one layer of isolation.
#[cfg(target_os = "linux")]
fn restrict_renderer() -> Result<()> {
    use landlock::{
        ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
        path_beneath_rules,
    };
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let cap = Some(
        getrlimit(Resource::As)
            .maximum
            .unwrap_or(u64::MAX)
            .min(2_147_483_648),
    );
    setrlimit(
        Resource::As,
        Rlimit {
            current: cap,
            maximum: cap,
        },
    )?;
    let abi = ABI::V10;
    let fonts = [
        "/usr/share/fonts",
        "/usr/local/share/fonts",
        "/etc/fonts",
        "/usr/share/fontconfig",
    ];
    let status = Ruleset::default()
        .handle_access(AccessFs::from_all(abi))?
        .handle_access(AccessNet::from_all(abi))?
        .create()?
        .add_rules(path_beneath_rules(
            fonts,
            AccessFs::ReadDir | AccessFs::ReadFile,
        ))?
        .restrict_self()?;
    if status.ruleset != RulesetStatus::FullyEnforced {
        eprintln!(
            "Tarnished renderer restrictions are limited on this kernel ({:?})",
            status.ruleset
        );
    }
    Ok(())
}
// Network scripts require a private user, network, PID and mount namespace.
// Never silently fall back to a less isolated process for scripted websites.
fn renderer_command(scripted_web: bool) -> Result<Command> {
    let exe = std::env::current_exe()?;
    #[cfg(target_os = "linux")]
    {
        use std::sync::OnceLock;
        static AVAILABLE: OnceLock<bool> = OnceLock::new();
        let isolated = || {
            let mut command = Command::new("/usr/bin/bwrap");
            command.env_clear().args([
                "--unshare-all",
                "--unshare-user",
                "--disable-userns",
                "--new-session",
                "--die-with-parent",
                "--clearenv",
            ]);
            for path in [
                "/usr/lib",
                "/usr/lib64",
                "/lib",
                "/lib64",
                "/usr/share/fonts",
                "/usr/local/share/fonts",
                "/usr/share/fontconfig",
                "/etc/fonts",
            ] {
                command.args(["--ro-bind-try", path, path]);
            }
            command
                .arg("--ro-bind")
                .arg(&exe)
                .args(["/tarnish", "--", "/tarnish"]);
            command
        };
        if *AVAILABLE.get_or_init(|| {
            isolated()
                .arg("--help")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        }) {
            return Ok(isolated());
        }
    }
    ensure!(
        !scripted_web,
        "Web scripts need Linux namespace isolation with bubblewrap"
    );
    Ok(Command::new(exe))
}
pub fn renderer() -> Result<()> {
    #[cfg(target_os = "linux")]
    restrict_renderer()?;
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let (url, options): (Url, ParseOptions) = recv(&mut input)?;
    let scripts = options.scripts;
    let source = String::from_utf8(read_bytes(&mut input, 24 * 1024 * 1024)?)?;
    let url_is_web = matches!(url.scheme(), "https" | "http");
    let mut engine = Engine::parse_with_options(url, &source, options);
    let web = scripts && url_is_web && engine.permits_scripts();
    let mut seed = engine.seed();
    let mut programs = Resources::new();
    let mut modules = tarnish_engine::ModuleGraph::default();
    let mut script_urls = std::collections::HashSet::new();
    if web {
        let requests = engine.script_requests();
        script_urls.extend(requests.iter().map(|r| r.url.clone()));
        seed.requests.retain(|req| !script_urls.contains(&req.url));
        seed.requests.splice(0..0, requests);
    }
    send(&mut out, &seed)?;
    out.flush()?;
    let hide: Vec<String> = recv(&mut input)?;
    let injection: crate::extensions::Injection = recv(&mut input)?;
    engine.set_user_css(injection.css);
    engine.hide(hide.clone());
    engine.load(Resources::new(), scripts && !url_is_web);
    let mut last_layout = None;
    while let Ok(message) = recv::<Message>(&mut input) {
        let Draw { view, click } = match message {
            Message::Draw(draw) => draw,
            Message::Response(id, status, url) => {
                let data = read_bytes(&mut input, 1024 * 1024)?;
                if web {
                    engine.data_response(id, status, &url, &data);
                    engine.hide(hide.clone());
                    last_layout = None;
                }
                continue;
            }
            Message::Tick => {
                if engine.run_due_tasks() {
                    engine.hide(hide.clone());
                    last_layout = None;
                }
                continue;
            }
            Message::Imports => {
                let requests = if web {
                    modules.discover(&engine, &programs)
                } else {
                    Vec::new()
                };
                script_urls.extend(requests.iter().cloned());
                send(&mut out, &requests)?;
                out.flush()?;
                continue;
            }
            Message::Finish => {
                if web {
                    engine.execute_with_content_scripts(&programs, &injection.worlds);
                    programs.clear();
                    engine.hide(hide.clone());
                    last_layout = None;
                }
                continue;
            }
            Message::Assets(urls) => {
                let mut assets = Resources::new();
                for url in urls {
                    if script_urls.contains(&url) {
                        programs.insert(url, read_bytes(&mut input, 512 * 1024)?);
                    } else {
                        assets.insert(url, read_bytes(&mut input, 5 * 1024 * 1024)?);
                    }
                }
                engine.add_resources(assets);
                last_layout = None;
                continue;
            }
        };
        if let Some(id) = click {
            engine.click(id);
        }
        let wake = engine.next_wake_ms();
        let requests = engine.take_data_requests();
        let (info, pixels) = engine.render(view).context("Viewport too large")?;
        let size = (view.width, view.height, view.reader, view.theme);
        // Scrolling reuses hit regions and the inspector tree on both sides.
        let changed = last_layout != Some(size) || click.is_some();
        send(&mut out, &(changed.then_some(info), wake, requests))?;
        last_layout = Some(size);
        write_bytes(&mut out, &pixels)?;
        out.flush()?;
    }
    Ok(())
}
#[derive(Serialize, Deserialize)]
enum Message {
    Response(u32, u16, String),
    Tick,
    Imports,
    Finish,
    Assets(Vec<Url>),
    Draw(Draw),
}
struct DataReply {
    id: u32,
    status: u16,
    url: String,
    body: Vec<u8>,
}
pub struct Session {
    loader: Loader,
    incoming: Option<mpsc::Receiver<(Url, Vec<u8>)>>,
    started: std::time::Instant,
    first: Option<u64>,
    finished: Option<u64>,
    seen: std::collections::HashSet<Url>,
    waves: u8,
    initialized: bool,
    allow_data: bool,
    module_rounds: u8,
    imports_left: usize,
    request_count: usize,
    pending_data: std::collections::VecDeque<DataRequest>,
    data: Option<mpsc::Receiver<DataReply>>,
    pub url: Url,
    input: ChildStdin,
    output: ChildStdout,
    watch: mpsc::Sender<bool>,
    metadata: Option<Arc<PageInfo>>,
    wake: Option<std::time::Instant>,
}
impl Session {
    pub fn begin(loader: Loader, url: Url, scripts: bool) -> Result<Self> {
        let started = std::time::Instant::now();
        let Source {
            url,
            html,
            scripts,
            image,
        } = loader.open(url, scripts)?;
        let mut command = renderer_command(scripts && url.scheme() == "https")?;
        #[cfg(target_os = "linux")]
        command
            .env_clear()
            .env("LANG", std::env::var_os("LANG").unwrap_or_default())
            .current_dir("/");
        let mut process = command
            .arg("--renderer")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = process.stdin.take().unwrap();
        let output = process.stdout.take().unwrap();
        let (watch, rx) = mpsc::channel();
        // Kill and reap on timeout or when a tab drops its session. Idle
        // documents are allowed to wait indefinitely for the next command.
        thread::spawn(move || {
            let mut busy = false;
            loop {
                let event = if busy {
                    rx.recv_timeout(Duration::from_secs(15)).ok()
                } else {
                    rx.recv().ok()
                };
                let Some(next) = event else { break };
                busy = next;
            }
            let _ = process.kill();
            let _ = process.wait();
        });
        let allow_data = scripts
            && url.scheme() == "https"
            && loader
                .script_origins
                .contains(&url.origin().ascii_serialization());
        let mut session = Self {
            url,
            input,
            output,
            watch,
            metadata: None,
            wake: None,
            loader,
            incoming: None,
            started,
            first: None,
            finished: None,
            seen: Default::default(),
            waves: 0,
            initialized: false,
            allow_data,
            module_rounds: 0,
            imports_left: 16,
            request_count: 0,
            pending_data: Default::default(),
            data: None,
        };
        session.watch.send(true)?;
        let options = ParseOptions {
            scripts,
            site_workarounds: session.loader.site_workarounds,
            css_report: session.loader.css_report,
        };
        send(&mut session.input, &(&session.url, options))?;
        write_bytes(&mut session.input, html.as_bytes())?;
        let mut seed: PageSeed =
            recv(&mut session.output).context("Renderer stopped during parsing")?;
        session
            .seen
            .extend(seed.requests.iter().map(|r| r.url.clone()));
        // Network checks depend on the URL, so resource transfers can begin
        // while we match cosmetic rules against the document's classes.
        let requests = std::mem::take(&mut seed.requests);
        if image.is_none() {
            session.incoming = Some(session.loader.resource_stream(&session.url, requests));
        }
        let hide = session.loader.blocker.cosmetic(&session.url, &seed);
        send(&mut session.input, &hide)?;
        let injection = crate::extensions::Injection::for_page(
            &session.loader.extensions,
            &session.url,
            scripts,
        );
        send(&mut session.input, &injection)?;
        session.watch.send(false)?;
        if let Some(data) = image {
            let (tx, rx) = mpsc::channel();
            tx.send((session.url.clone(), data))
                .map_err(|_| anyhow::anyhow!("Image unavailable"))?;
            session.incoming = Some(rx);
        }
        Ok(session)
    }
    pub fn loading(&self) -> bool {
        self.incoming.is_some() || self.data.is_some()
    }
    fn start_data(&mut self) {
        if self.data.is_some()
            || self
                .loader
                .cancelled
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        let Some(req) = self.pending_data.pop_front() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.data = Some(rx);
        let loader = self.loader.clone();
        let base = self.url.clone();
        thread::spawn(move || {
            let (status, url, body) = loader
                .page_data(&base, req.url)
                .map(|(status, url, body)| (status, url.to_string(), body))
                .unwrap_or_default();
            let _ = tx.send(DataReply {
                id: req.id,
                status,
                url,
                body,
            });
        });
    }
    /// Consume a bounded window of incoming resources. Keep the JS realm intact.
    pub fn pump(&mut self, wait: Duration) -> Result<bool> {
        if self
            .loader
            .cancelled
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            self.incoming = None;
            self.pending_data.clear();
            self.data = None;
            return Ok(true);
        }
        if let Some(rx) = &self.data {
            let reply = match rx.recv_timeout(wait) {
                Ok(reply) => reply,
                Err(mpsc::RecvTimeoutError::Timeout) => return Ok(false),
                Err(_) => anyhow::bail!("Page data worker stopped"),
            };
            self.data = None;
            self.watch.send(true)?;
            send(
                &mut self.input,
                &Message::Response(reply.id, reply.status, reply.url),
            )?;
            write_bytes(&mut self.input, &reply.body)?;
            self.start_data();
            return Ok(true);
        }
        let Some(rx) = &self.incoming else {
            return Ok(false);
        };
        let until = std::time::Instant::now() + wait;
        let mut assets = vec![];
        loop {
            match rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now())) {
                Ok(asset) => assets.push(asset),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.incoming = None;
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
        }
        if !assets.is_empty() {
            self.watch.send(true)?;
            send(
                &mut self.input,
                &Message::Assets(assets.iter().map(|a| a.0.clone()).collect()),
            )?;
            for (_, data) in &assets {
                write_bytes(&mut self.input, data)?;
            }
        }
        if self.incoming.is_none() && !self.initialized {
            // Imported code passes through the same parent-side permission,
            // type and byte checks as external script tags. The renderer
            // can only request a bounded number of same-origin sources.
            if self.allow_data
                && self.module_rounds < 4
                && self.imports_left > 0
                && self.started.elapsed() < Duration::from_secs(20)
            {
                self.watch.send(true)?;
                send(&mut self.input, &Message::Imports)?;
                let urls: Vec<Url> = recv(&mut self.output)?;
                self.watch.send(false)?;
                self.module_rounds += 1;
                ensure!(urls.len() <= 32, "Too many module requests");
                let requests: Vec<_> = urls
                    .into_iter()
                    .filter(|url| {
                        url.as_str().len() <= 8192
                            && url.origin() == self.url.origin()
                            && crate::loader::validate_web(url).is_ok()
                            && self.seen.insert(url.clone())
                    })
                    .take(self.imports_left)
                    .map(|url| tarnish_engine::Request {
                        url,
                        kind: tarnish_engine::ResourceKind::Script,
                    })
                    .collect();
                if !requests.is_empty() {
                    self.imports_left -= requests.len();
                    self.incoming = Some(self.loader.resource_stream(&self.url, requests));
                    return Ok(true);
                }
            }
            self.initialized = true;
            self.watch.send(true)?;
            if !self
                .loader
                .cancelled
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                send(&mut self.input, &Message::Finish)?;
            }
        }
        Ok(!assets.is_empty() || self.incoming.is_none())
    }
    // Rendering print pages must never start a new wave of network requests.
    pub fn rasterize(&mut self, cmd: Draw) -> Result<(Arc<PageInfo>, Vec<u8>)> {
        let view = cmd.view;
        let [w, h] = view.pixels().context("Viewport too large")?;
        self.watch.send(true)?;
        send(&mut self.input, &Message::Draw(cmd))?;
        let (metadata, delay, requests): (Option<PageInfo>, Option<u32>, Vec<DataRequest>) =
            recv(&mut self.output).context("Renderer stopped or timed out")?;
        if !requests.is_empty() {
            ensure!(
                self.allow_data && self.initialized && self.request_count + requests.len() <= 16,
                "Unexpected page data request"
            );
            self.request_count += requests.len();
            self.pending_data.extend(requests);
        }
        self.wake = delay.map(|ms| std::time::Instant::now() + Duration::from_millis(ms.into()));
        if let Some(info) = metadata {
            self.metadata = Some(Arc::new(info));
        }
        let info = self
            .metadata
            .clone()
            .context("Renderer did not send page metadata")?;
        let count = (w * h * 4) as usize;
        let rgba = read_bytes(&mut self.output, count)?;
        ensure!(rgba.len() == count, "Invalid frame length");
        self.watch.send(false)?;
        Ok((info, rgba))
    }
    pub fn next_wake(&self) -> Option<Duration> {
        self.wake
            .map(|at| at.saturating_duration_since(std::time::Instant::now()))
    }
    pub fn draw(&mut self, cmd: Draw) -> Result<Frame> {
        if self.next_wake() == Some(Duration::ZERO) {
            self.watch.send(true)?;
            send(&mut self.input, &Message::Tick)?;
        }
        let view = cmd.view;
        let (info, rgba) = self.rasterize(cmd)?;
        self.start_data();
        if !self.loading()
            && self.waves < 4
            && !info.scripts_running
            && self.started.elapsed() < Duration::from_secs(20)
            && !self
                .loader
                .cancelled
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            let next: Vec<_> = info
                .pending
                .iter()
                .filter(|r| {
                    r.kind != tarnish_engine::ResourceKind::Script
                        && r.url.as_str().len() <= 8192
                        && self.seen.insert(r.url.clone())
                })
                .take(64)
                .cloned()
                .collect();
            if !next.is_empty() {
                self.incoming = Some(self.loader.resource_stream(&self.url, next));
                self.waves += 1;
            }
        }
        let mut network = self.loader.report.lock().unwrap().clone();
        network.elapsed_ms = self.started.elapsed().as_millis() as u64;
        network.complete = !self.loading();
        if network.complete {
            network.elapsed_ms = *self.finished.get_or_insert(network.elapsed_ms);
        }
        network.first_paint_ms = *self.first.get_or_insert(network.elapsed_ms);
        Ok(Frame {
            view,
            info,
            rgba,
            network,
        })
    }
}
