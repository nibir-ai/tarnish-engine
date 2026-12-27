use crate::profile::SavedTab;
use crate::{
    ipc::{Draw, Frame, Session},
    loader::{HOME, Loader, Network},
};
use eframe::egui::{self, TextureHandle};
use std::sync::mpsc::{self, Receiver, Sender};
use tarnish_engine::{PageInfo, View};
use url::Url;

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
type Reply = Result<(Url, Frame, bool), String>;
struct Worker {
    cancel: Arc<AtomicBool>,
    send: Sender<Draw>,
    receive: Receiver<Reply>,
    pending: bool,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Worker {
    fn new(ctx: egui::Context, loader: Loader, url: Url, scripts: bool) -> Self {
        let loader = loader.navigation();
        let cancel = loader.cancelled.clone();
        let (send, inbox) = mpsc::channel::<Draw>();
        let (outbox, receive) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            let run = || -> anyhow::Result<()> {
                let mut session = Session::begin(loader, url, scripts)?;
                let Ok(mut draw) = inbox.recv() else {
                    return Ok(());
                };
                // Give cached styles a short head start, never wait for the slowest image.
                session.pump(Duration::from_millis(38))?;
                let mut ack = true;
                loop {
                    let view = draw.view;
                    let frame = session.draw(draw)?;
                    if outbox.send(Ok((session.url.clone(), frame, ack))).is_err() {
                        return Ok(());
                    }
                    ctx.request_repaint();
                    ack = true;
                    loop {
                        if !session.loading() {
                            match inbox.recv() {
                                Ok(next) => {
                                    draw = next;
                                    break;
                                }
                                Err(_) => return Ok(()),
                            }
                        }
                        let changed = session.pump(Duration::from_millis(70))?;
                        match inbox.try_recv() {
                            Ok(next) => {
                                draw = next;
                                break;
                            }
                            Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                            Err(mpsc::TryRecvError::Empty) if changed => {
                                draw = Draw { view, click: None };
                                ack = false;
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            };
            if let Err(e) = run() {
                let _ = outbox.send(Err(format!("{e:#}")));
                ctx.request_repaint();
            }
        });
        Self {
            cancel,
            send,
            receive,
            pending: false,
        }
    }
}
pub struct Page {
    pub view: View,
    pub texture: TextureHandle,
    pub info: std::sync::Arc<PageInfo>,
    pub network: Network,
}
#[derive(Clone)]
struct Entry {
    url: Url,
    offset: f32,
}
pub struct Tab {
    history: Vec<Entry>,
    index: usize,
    pub edit: String,
    pub search: String,
    pub reading: crate::reading::Reading,
    pub context_link: Option<Url>,
    pub form: Option<crate::form::Search>,
    pub submitted_query: Option<String>,
    pub fallback_dismissed: bool,
    pub zoom: f32,
    pub reader: bool,
    pub page: Option<Page>,
    pub error: Option<String>,
    worker: Option<Worker>,
    clicks: std::collections::VecDeque<usize>,
    anchor: bool,
    history_navigation: bool,
    pub focus: Option<usize>,
}
impl Tab {
    pub fn new(url: Url) -> Self {
        Self {
            history: vec![Entry {
                url: url.clone(),
                offset: 0.,
            }],
            index: 0,
            edit: address_bar(&url),
            search: String::new(),
            reading: Default::default(),
            context_link: None,
            form: None,
            submitted_query: None,
            fallback_dismissed: false,
            zoom: 1.,
            reader: false,
            page: None,
            error: None,
            worker: None,
            clicks: Default::default(),
            anchor: true,
            history_navigation: false,
            focus: None,
        }
    }
    pub fn saved(&self) -> SavedTab {
        SavedTab {
            url: self.url().clone(),
            zoom: self.zoom,
            scroll: self.offset() as u32,
        }
    }
    pub fn restore(state: &SavedTab) -> Self {
        let mut t = Self::new(state.url.clone());
        t.zoom = state.zoom.clamp(0.5, 2.5);
        t.scroll(state.scroll as f32);
        t.anchor = false;
        t
    }
    pub fn url(&self) -> &Url {
        &self.history[self.index].url
    }
    pub fn home(&self) -> bool {
        self.url().as_str() == HOME
    }
    pub fn offset(&self) -> f32 {
        self.history[self.index].offset
    }
    pub fn scroll(&mut self, y: f32) {
        self.history[self.index].offset = y;
    }
    pub fn reset_edit(&mut self) {
        self.edit = address_bar(self.url());
    }
    pub fn title(&self) -> &str {
        if self.home() {
            return "New tab";
        }
        if self.error.is_some() {
            return "Page unavailable";
        }
        if let Some(p) = &self.page
            && !p.info.title.is_empty()
        {
            return &p.info.title;
        }
        self.url().host_str().unwrap_or("Tarnish")
    }
    pub fn navigate(&mut self, url: Url) {
        let fragment = self.page.is_some()
            && self.url().as_str().split('#').next() == url.as_str().split('#').next()
            && url.fragment().is_some();
        self.history.truncate(self.index + 1);
        self.history.push(Entry { url, offset: 0. });
        self.index += 1;
        if fragment {
            let anchor = self.url().fragment().unwrap_or_default();
            let anchor = percent_encoding::percent_decode_str(anchor).decode_utf8_lossy();
            let y = self
                .page
                .as_ref()
                .and_then(|p| p.info.anchors.get(anchor.as_ref()))
                .copied()
                .unwrap_or(0);
            self.scroll(y as f32);
            self.reset_edit();
            self.focus = None;
        } else {
            self.reload();
        }
    }
    pub fn can_go(&self, delta: isize) -> bool {
        self.index
            .checked_add_signed(delta)
            .is_some_and(|index| index < self.history.len())
    }
    pub fn go(&mut self, delta: isize) {
        if self.can_go(delta) {
            let before = self.url().clone();
            self.index = self.index.checked_add_signed(delta).unwrap();
            if self.page.is_some()
                && before.as_str().split('#').next() == self.url().as_str().split('#').next()
            {
                self.focus = None;
                self.reset_edit();
                return;
            }
            self.reload();
            self.history_navigation = true;
            self.anchor = false;
        }
    }
    pub fn stop(&mut self) {
        if let Some(w) = &self.worker {
            w.cancel.store(true, Ordering::Relaxed);
        }
        if self.page.is_none() {
            self.worker = None;
            self.error = Some("Loading stopped.".into());
        }
    }
    pub fn reload(&mut self) {
        self.history_navigation = false;
        self.reading = Default::default();
        self.reader = false;
        self.context_link = None;
        self.form = None;
        self.submitted_query = None;
        self.fallback_dismissed = false;
        self.page = None;
        self.focus = None;
        self.error = None;
        self.worker = None;
        self.clicks.clear();
        self.search.clear();
        self.reset_edit();
        self.anchor = true;
    }
    pub fn cycle_focus(&mut self, backward: bool) {
        let Some(page) = &self.page else { return };
        let regions = &page.info.regions;
        // A wrapped link and a button's text can contribute multiple rectangles.
        let mut targets: Vec<_> = (0..regions.len())
            .filter(|&i| i == 0 || regions[i - 1].action != regions[i].action)
            .collect();
        if backward {
            targets.reverse();
        }
        let Some(first) = targets.first() else {
            self.focus = None;
            return;
        };
        let next = self
            .focus
            .and_then(|current| targets.iter().position(|&i| i == current))
            .map(|i| targets[(i + 1) % targets.len()])
            .unwrap_or(*first);
        self.focus = Some(next);
        let [_, top, _, height] = regions[next].rect;
        if top < self.offset() || top + height > self.offset() + page.view.height as f32 {
            self.scroll((top - 24.).max(0.));
        }
    }
    pub fn click(&mut self, key: usize) {
        self.clicks.push_back(key);
    }
    pub fn loading(&self) -> bool {
        !self.home()
            && self.page.as_ref().is_none_or(|p| !p.network.complete)
            && self.error.is_none()
    }
    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(worker) = &mut self.worker else {
            return;
        };
        let reply = match worker.receive.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("The page renderer exited. Reload the page to try again.".to_owned()),
        };
        match reply {
            Ok((url, frame, ack)) => {
                if ack {
                    worker.pending = false;
                }
                if self.page.is_none() && self.url() != &url {
                    if url.origin() != self.url().origin() {
                        self.submitted_query = None;
                    }
                    let was_editing = self.edit != address_bar(self.url());
                    self.history[self.index].url = url;
                    if !was_editing {
                        self.reset_edit();
                    }
                }
                if self.anchor {
                    if let Some(y) = self
                        .url()
                        .fragment()
                        .and_then(|id| frame.info.anchors.get(id))
                    {
                        self.scroll(*y as f32);
                    }
                    self.anchor = false;
                }
                if self
                    .page
                    .as_ref()
                    .is_none_or(|old| !Arc::ptr_eq(&old.info, &frame.info))
                {
                    self.reading.refresh(&frame.info);
                }
                ctx.request_repaint();
                let [w, h] = frame.view.pixels().unwrap();
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &frame.rgba);
                let texture = if let Some(mut previous) = self.page.take() {
                    previous.texture.set(image, egui::TextureOptions::LINEAR);
                    previous.texture
                } else {
                    ctx.load_texture("document", image, egui::TextureOptions::LINEAR)
                };
                self.page = Some(Page {
                    view: frame.view,
                    info: frame.info,
                    network: frame.network,
                    texture,
                });
            }
            Err(msg) => {
                self.error = Some(msg);
                self.worker = None;
                self.page = None;
            }
        }
    }
    pub fn request(&mut self, ctx: &egui::Context, loader: &Loader, scripts: bool, view: View) {
        if self.error.is_some() || self.home() {
            return;
        }
        if self.worker.is_none() {
            let mut navigation = loader.clone();
            navigation.history_navigation = self.history_navigation;
            self.worker = Some(Worker::new(
                ctx.clone(),
                navigation,
                self.url().clone(),
                scripts,
            ));
        }
        let worker = self.worker.as_mut().unwrap();
        // Keep one frame in flight. Resize and scroll requests coalesce, but
        // discrete events must reach the renderer in their original order.
        if !worker.pending
            && (!self.clicks.is_empty() || self.page.as_ref().is_none_or(|p| p.view != view))
        {
            let draw = Draw {
                view,
                click: self.clicks.pop_front(),
            };
            worker.pending = worker.send.send(draw).is_ok();
        }
    }
}
fn address_bar(url: &Url) -> String {
    if url.as_str() == HOME {
        String::new()
    } else {
        url.to_string()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_branches_and_restores_scroll() {
        let mut tab = Tab::new(Url::parse(HOME).unwrap());
        tab.navigate(Url::parse("https://example.com").unwrap());
        tab.scroll(120.);
        tab.navigate(Url::parse("https://example.com/old").unwrap());
        tab.go(-1);
        assert_eq!(tab.offset(), 120.);
        tab.navigate(Url::parse("https://example.com/new").unwrap());
        assert!(!tab.can_go(1));
        tab.go(-1);
        tab.go(-1);
        assert!(tab.home());
    }

    #[test]
    fn replaced_navigation_drops_old_renderer_channel() {
        let mut tab = Tab::new(Url::parse("https://example.com").unwrap());
        let (send, _inbox) = mpsc::channel();
        let (late, receive) = mpsc::channel();
        tab.worker = Some(Worker {
            send,
            receive,
            pending: true,
            cancel: Default::default(),
        });
        tab.navigate(Url::parse(HOME).unwrap());
        assert!(late.send(Err("late result".into())).is_err());
        assert!(tab.home() && tab.error.is_none());
    }

    #[test]
    fn keyboard_groups_wrapped_links_and_scrolls() {
        use tarnish_engine::{Action, Region};
        let ctx = egui::Context::default();
        let mut tab = Tab::new(Url::parse("about:tarnish").unwrap());
        let image = egui::ColorImage::filled([1, 1], egui::Color32::WHITE);
        let info = PageInfo {
            regions: vec![
                Region {
                    rect: [0., 0., 40., 16.],
                    action: Action::Click(4),
                },
                Region {
                    rect: [0., 16., 40., 16.],
                    action: Action::Click(4),
                },
                Region {
                    rect: [0., 500., 60., 16.],
                    action: Action::Click(6),
                },
            ],
            ..Default::default()
        };
        tab.page = Some(Page {
            view: View::new(100, 100),
            info: info.into(),
            network: Network::default(),
            texture: ctx.load_texture("test", image, Default::default()),
        });
        tab.cycle_focus(false);
        assert_eq!(tab.focus, Some(0));
        tab.cycle_focus(false);
        assert_eq!(tab.focus, Some(2));
        assert_eq!(tab.offset(), 476.);
        tab.cycle_focus(true);
        assert_eq!(tab.focus, Some(0));
        assert_eq!(tab.offset(), 0.);
    }
}
