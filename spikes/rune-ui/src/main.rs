//! Standalone Linux UI experiment. The engine and browser sources are read-only.
//! Only the browser modules without a GUI dependency are reused.
#[allow(dead_code)]
#[path = "../../../crates/browser/src/blocker.rs"]
mod blocker;
#[allow(dead_code)]
#[path = "../../../crates/browser/src/extensions.rs"]
mod extensions;
#[allow(dead_code)]
#[path = "../../../crates/browser/src/ipc.rs"]
mod ipc;
#[allow(dead_code)]
#[path = "../../../crates/browser/src/loader.rs"]
mod loader;
#[allow(dead_code)]
#[path = "../../../crates/browser/src/memory.rs"]
mod memory;
#[allow(dead_code)]
#[path = "../../../crates/browser/src/profile.rs"]
mod profile;
mod window;
mod worker;

use anyhow::{Result, ensure};
use loader::{HOME, Loader};
use rune::{App, AppSpec, Pixels, TextEdit, Tx, Waker};
use std::{collections::VecDeque, sync::Arc, time::Instant};
use tarnish_engine::{Action, PageInfo, QueryControl, QueryForm, View};
use url::Url;
use worker::{Request, Worker};

struct Tab {
    history: Vec<Url>,
    position: usize,
    title: String,
}
impl Tab {
    fn new(url: Url) -> Self {
        Self {
            history: vec![url],
            position: 0,
            title: String::new(),
        }
    }
    fn url(&self) -> &Url {
        &self.history[self.position]
    }
}

struct Field {
    index: usize,
    edit: TextEdit,
}
struct Frame {
    view: View,
    info: Arc<PageInfo>,
    pixels: Pixels,
}
struct Browser {
    loader: Loader,
    _assets: tempfile::TempDir,
    home: Url,
    tabs: Vec<Tab>,
    active: usize,
    location: TextEdit,
    worker: Option<Worker>,
    wake: Option<Waker>,
    frame: Option<Frame>,
    view: View,
    field: Option<Field>,
    error: Option<String>,
    // At most one viewport request is in flight. Scroll updates coalesce;
    // discrete clicks keep their document order.
    pending: bool,
    clicks: VecDeque<usize>,
    dirty: Option<(&'static str, Instant)>,
    trace: bool,
    drawn: std::cell::Cell<Option<(&'static str, Instant)>>,
}
impl Browser {
    fn new() -> Result<Self> {
        let assets = tempfile::tempdir()?;
        let start = assets.path().join("index.html");
        std::fs::write(&start, include_str!("start.html"))?;
        std::fs::write(
            assets.path().join("landscape.jpg"),
            include_bytes!("../../../assets/landscape.jpg"),
        )?;
        let home =
            Url::from_file_path(start).map_err(|_| anyhow::anyhow!("Invalid temporary folder"))?;
        let initial = loader::address(&std::env::var("TARNISHED_URL").unwrap_or_default())?;
        Ok(Self {
            loader: Loader::new()?,
            _assets: assets,
            home,
            tabs: vec![Tab::new(initial)],
            active: 0,
            location: TextEdit::new(""),
            worker: None,
            wake: None,
            frame: None,
            field: None,
            error: None,
            view: View::new(1100, 676),
            pending: false,
            clicks: VecDeque::new(),
            dirty: None,
            trace: std::env::var_os("TARNISHED_TIMINGS").is_some(),
            drawn: Default::default(),
        })
    }
    fn url(&self) -> &Url {
        self.tabs[self.active].url()
    }
    fn reload(&mut self) {
        self.worker = None;
        self.frame = None;
        self.error = None;
        self.field = None;
        self.clicks.clear();
        self.dirty = None;
        self.pending = false;
        self.view.scroll = 0;
        let mut url = self.url().clone();
        self.location = TextEdit::new(if url.as_str() == HOME {
            url = self.home.clone();
            String::new()
        } else {
            url.to_string()
        });
        self.worker = Some(Worker::new(&self.loader, url, self.wake.clone().unwrap()));
        self.request("open");
    }
    fn navigate(&mut self, url: Url) {
        let tab = &mut self.tabs[self.active];
        tab.position += 1;
        tab.history.truncate(tab.position);
        tab.history.push(url);
        tab.title.clear();
        self.reload();
    }
    fn go(&mut self, delta: isize) {
        let tab = &mut self.tabs[self.active];
        let n = tab.position.saturating_add_signed(delta);
        if n != tab.position && n < tab.history.len() {
            tab.position = n;
            self.reload();
        }
    }
    fn switch(&mut self, n: usize) {
        if n < self.tabs.len() && self.active != n {
            self.active = n;
            self.reload();
        }
    }
    fn close(&mut self, n: usize) {
        if self.tabs.len() == 1 {
            return;
        }
        self.tabs.remove(n);
        if n < self.active {
            self.active -= 1;
        } else if n == self.active {
            self.active = n.min(self.tabs.len() - 1);
            self.reload();
        }
    }
    fn request(&mut self, kind: &'static str) {
        self.dirty.get_or_insert((kind, Instant::now()));
        self.dispatch();
    }
    fn dispatch(&mut self) {
        if self.pending {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let (kind, start) = if !self.clicks.is_empty() {
            ("click", Instant::now())
        } else if let Some(t) = self.dirty.take() {
            t
        } else {
            return;
        };
        self.pending = worker
            .send
            .send(Request {
                view: self.view,
                click: self.clicks.pop_front(),
                start,
                kind,
            })
            .is_ok();
    }
    fn poll(&mut self, _: f64, _: &mut Tx) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        let result = match worker.receive.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(anyhow::anyhow!("Renderer disconnected")),
        };
        match result {
            Err(e) => {
                self.error = Some(e.to_string());
                self.worker = None;
            }
            Ok(reply) => {
                let f = reply.frame;
                if let Some((start, kind)) = reply.timing {
                    self.pending = false;
                    if self.trace {
                        eprintln!("frame {kind} {:.3}", start.elapsed().as_secs_f64() * 1000.);
                        self.drawn.set(Some((kind, start)));
                    }
                }
                let tab = &mut self.tabs[self.active];
                if reply.url != self.home && *tab.url() != reply.url {
                    tab.history[tab.position] = reply.url;
                    self.location = TextEdit::new(tab.url().to_string());
                }
                tab.title = if f.info.title.is_empty() {
                    tab.url().host_str().unwrap_or("Page").into()
                } else {
                    f.info.title.clone()
                };
                let [w, h] = f.view.pixels().unwrap();
                let pixels = self
                    .frame
                    .take()
                    .map(|old| old.pixels)
                    .unwrap_or_else(Pixels::new);
                pixels.replace(w, h, f.rgba);
                self.frame = Some(Frame {
                    pixels,
                    info: f.info,
                    view: f.view,
                });
                self.dispatch();
            }
        }
        true
    }
    fn scroll(&mut self, delta: f32) {
        let Some(f) = &self.frame else { return };
        let max = f.info.content_height.saturating_sub(self.view.height);
        let y = (self.view.scroll as f32 + delta)
            .clamp(0., max as f32)
            .round() as u32;
        if self.view.scroll != y {
            self.view.scroll = y;
            self.request("scroll");
        }
    }
    fn click(&mut self, tx: &mut Tx) {
        let (Some(p), Some(f)) = (tx.press_point(), &self.frame) else {
            return;
        };
        let x = p.x * f.view.width as f32 / p.w;
        let y = p.y * f.view.height as f32 / p.h + f.view.scroll as f32;
        match f.info.hit(x, y).cloned() {
            Some(Action::Follow(url)) if loader::allow_link(self.url(), &url) => {
                if url.fragment().is_some()
                    && url.as_str().split('#').next() == self.url().as_str().split('#').next()
                    && let Some(pos) = f.info.anchors.get(url.fragment().unwrap())
                {
                    self.scroll(*pos as f32 - self.view.scroll as f32);
                } else {
                    self.navigate(url);
                }
            }
            Some(Action::Click(key)) => {
                self.clicks.push_back(key);
                self.dispatch();
            }
            Some(Action::Search(index)) => {
                if let Some(spec) = f.info.searches.get(index)
                    && valid(self.url(), spec)
                {
                    if self.field.as_ref().is_none_or(|a| a.index != index) {
                        self.field = Some(Field {
                            index,
                            edit: TextEdit::new(&spec.initial),
                        });
                    }
                    tx.focus("page-field", false);
                }
            }
            Some(Action::Submit(i, b)) => self.submit(i, Some(b)),
            _ => tx.blur(),
        }
    }
    fn submit(&mut self, i: usize, button: Option<usize>) {
        let Some(form) = self.frame.as_ref().and_then(|f| f.info.searches.get(i)) else {
            return;
        };
        let value = self
            .field
            .as_ref()
            .filter(|a| a.index == i)
            .map(|a| a.edit.text.as_str())
            .unwrap_or(&form.initial);
        if let Ok(url) = form_url(self.url(), form, value, button) {
            self.navigate(url);
        }
    }
}

fn valid(origin: &Url, form: &QueryForm) -> bool {
    form.action.origin() == origin.origin()
        && loader::validate_web(&form.action).is_ok()
        && !form.key.is_empty()
        && form.key.len() <= 128
        && form.initial.len() <= 1024
        && form.controls.len() <= 40
        && form.max_length <= 2048
}
fn form_url(origin: &Url, form: &QueryForm, value: &str, button: Option<usize>) -> Result<Url> {
    ensure!(
        valid(origin, form) && value.chars().count() <= form.max_length as usize,
        "Invalid search"
    );
    let mut url = form.action.clone();
    url.set_query(None);
    let mut field = false;
    let mut submitted = false;
    {
        let mut query = url.query_pairs_mut();
        for (n, control) in form.controls.iter().enumerate() {
            match control {
                QueryControl::Field => {
                    ensure!(!field, "Multiple fields");
                    field = true;
                    query.append_pair(&form.key, value);
                }
                QueryControl::Hidden(k, v) => {
                    query.append_pair(k, v);
                }
                QueryControl::Submit(k, v) if !submitted && button.is_none_or(|b| b == n) => {
                    submitted = true;
                    if !k.is_empty() {
                        query.append_pair(k, v);
                    }
                }
                _ => {}
            }
        }
    }
    ensure!(
        field && (submitted || button.is_none()) && url.as_str().len() <= 8192,
        "Invalid controls"
    );
    Ok(url)
}
fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("--renderer") => return ipc::renderer(),
        Some("--help") => {
            println!("Set TARNISHED_URL to an address or local file.");
            return Ok(());
        }
        _ => {}
    }
    let state = Browser::new()?;
    let mut spec = AppSpec::without_init("Tarnished", (1100., 760.), window::view);
    spec.min_size = Some((600., 340.));
    spec.setup = Some(|s, wake| {
        s.wake = Some(wake);
        s.reload();
    });
    spec.poll = Some(Browser::poll);
    spec.on_key = Some(window::key);
    App::new_with(spec, move || state)
        .on_frame_drawn(|rt| {
            if let Some((kind, start)) = rt.state.drawn.take() {
                eprintln!("drawn {kind} {:.3}", start.elapsed().as_secs_f64() * 1000.);
            }
        })
        .run();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_submits_only_to_the_page_origin() {
        let origin = Url::parse("https://example.org/start").unwrap();
        let mut form = QueryForm {
            action: origin.join("/search?old=1").unwrap(),
            key: "q".into(),
            initial: String::new(),
            controls: vec![
                QueryControl::Hidden("lang".into(), "en".into()),
                QueryControl::Field,
                QueryControl::Submit("go".into(), "find".into()),
            ],
            max_length: 30,
        };
        assert_eq!(
            form_url(&origin, &form, "a & b", Some(2)).unwrap().as_str(),
            "https://example.org/search?lang=en&q=a+%26+b&go=find"
        );
        assert!(form_url(&origin, &form, "test", Some(0)).is_err());
        form.action = Url::parse("https://elsewhere.example/").unwrap();
        assert!(form_url(&origin, &form, "test", None).is_err());
    }
}
