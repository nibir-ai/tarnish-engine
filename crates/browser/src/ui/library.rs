use super::*;
use crate::{
    downloads::Status,
    profile::{Provider, now},
};
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub(super) enum Panel {
    Bookmarks,
    History,
    Downloads,
    Passwords,
    Settings,
    Protection,
    Extensions,
    Files,
    Print,
}
impl Panel {
    fn title(self) -> &'static str {
        match self {
            Self::Bookmarks => "Bookmarks",
            Self::History => "History",
            Self::Downloads => "Downloads",
            Self::Passwords => "Passwords",
            Self::Settings => "Settings",
            Self::Extensions => "Extensions",
            Self::Files => "Open file",
            Self::Print => "Print to PDF",
            Self::Protection => "Site protection",
        }
    }
}
fn size(bytes: u64) -> String {
    let n = bytes as f64;
    if bytes >= 1_048_576 {
        format!("{:.1} MiB", n / 1048576.)
    } else {
        format!("{:.1} KiB", n / 1024.)
    }
}
fn section(ui: &mut Ui, title: &str) {
    ui.add_space(8.);
    ui.label(RichText::new(title).color(ACCENT).strong().size(14.));
    ui.add_space(2.);
}
fn primary(ui: &mut Ui, label: &str) -> bool {
    ui.add_sized(
        [ui.available_width(), 34.],
        Button::new(RichText::new(label).color(BASE))
            .corner_radius(4)
            .fill(ACCENT),
    )
    .clicked()
}
impl Browser {
    pub(super) fn panel(&mut self, which: Option<Panel>) {
        self.popup = None;
        self.inspect = false;
        if which != Some(Panel::Passwords) {
            self.passwords.lock();
        }
        self.library_filter.clear();
        if which == Some(Panel::Print)
            && let Some(dir) = dirs::download_dir().or_else(dirs::home_dir)
        {
            self.library_filter = dir
                .join(format!("Tarnished-{}.pdf", now()))
                .display()
                .to_string();
        }
        self.panel = which;
    }
    pub(super) fn toggle_panel(&mut self, p: Panel) {
        self.panel(if self.panel == Some(p) { None } else { Some(p) });
    }
    pub(super) fn with_profile(mut self, profile: Profile, restore: bool) -> Self {
        let state = &profile.state;
        self.loader.blocker.exceptions = state.filter_exceptions.clone();
        self.loader.images = state.images;
        self.loader.cookies = state.cookies;
        self.tabs[0].zoom = state.zoom;
        if restore && state.restore && !state.tabs.is_empty() {
            self.tabs = state.tabs.iter().map(Tab::restore).collect();
            self.active = state.selected.min(self.tabs.len() - 1);
        }
        self.focus_bar = self.tab().home();
        self.profile = profile;
        if !self.profile.persistent()
            && let Ok(label) = std::env::var("TARNISH_PRIVATE_RAM")
            && let Some(limit) = crate::memory::Limit::ALL
                .into_iter()
                .find(|item| item.label() == label)
        {
            self.profile.state.ram = limit;
        }
        self.restore_extensions();
        self
    }
    pub(super) fn sync_profile(&mut self) {
        if !self.profile.persistent() {
            return;
        }
        if self.profile.state.restore {
            self.profile
                .save_tabs(self.tabs.iter().map(Tab::saved).collect(), self.active);
        }
        if let Err(e) = self.profile.flush() {
            self.profile.warning = Some(format!("Profile could not be saved. {e}"))
        }
        self.last_save = Instant::now();
    }
    pub(super) fn tick(&mut self, ctx: &Context) {
        self.check_memory(ctx);
        if let Some(job) = &self.printing {
            use std::sync::mpsc::TryRecvError;
            let result = match job.try_recv() {
                Ok(Ok(n)) => Some(format!("PDF saved · {n} page(s)")),
                Ok(Err(error)) => Some(format!("PDF failed · {error}")),
                Err(TryRecvError::Disconnected) => Some("PDF export interrupted".into()),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(message) = result {
                self.printing = None;
                self.notify(ctx, message);
            }
        }
        self.passwords.tick(ctx);
        self.downloads.tick(ctx, &self.loader.blocker);
        for tab in &mut self.tabs {
            let fresh = tab.page.is_none();
            tab.poll(ctx);
            if fresh && tab.page.is_some() {
                self.profile.visit(tab.url().clone(), tab.title());
            }
        }
        if self.profile.persistent() && ctx.viewport_id() == ViewportId::ROOT {
            if self.last_save.elapsed() > Duration::from_secs(1) {
                self.sync_profile();
            }
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
    pub(super) fn library(&mut self, ctx: &Context) {
        let Some(panel) = self.panel else { return };
        let width = ctx.available_rect().width();
        let container = if self.compact_panel(ctx) {
            SidePanel::right("library-full")
                .exact_width(width)
                .resizable(false)
        } else {
            SidePanel::right("library")
                .default_width(355.)
                .width_range(300.0..=(width - 340.).min(490.))
        };
        container.frame(panel_frame()).show(ctx, |ui| {
            ui.style_mut().spacing.item_spacing = vec2(7., 8.);
            ui.style_mut().spacing.button_padding = vec2(8., 6.);
            ui.style_mut().visuals.override_text_color = Some(INK);
            ui.horizontal(|ui| {
                ui.label(RichText::new(panel.title()).size(22.).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        self.panel(None);
                    }
                });
            });
            ui.separator();
            if let Some(warning) = &self.profile.warning {
                ui.colored_label(DANGER, warning);
            }
            ScrollArea::vertical()
                .id_salt(panel.title())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    match panel {
                        Panel::Extensions => self.extension_panel(ui),
                        Panel::Files => self.files(ui),
                        Panel::Print => self.print_panel(ui),
                        Panel::Settings => self.settings(ui),
                        Panel::Passwords => {
                            let site = self.tab().url().clone();
                            if let Some(url) = self.passwords.show(
                                ui,
                                self.profile.vault_path(),
                                &site,
                                &mut self.memory,
                                self.profile.state.ram,
                            ) {
                                self.panel(None);
                                self.navigate(url);
                            }
                        }
                        Panel::Protection => self.protection(ui),
                        Panel::Downloads => self.transfers(ui),
                        _ => self.library_entries(ui, panel),
                    }
                });
        });
    }
    fn print_panel(&mut self, ui: &mut Ui) {
        if self.printing.is_some() {
            ui.spinner();
            ui.label("Saving PDF… Keep this tab open.");
            return;
        }
        if self.tab().page.is_none() || self.tab().loading() {
            ui.label("Open a document and wait for loading to finish.");
            return;
        }
        ui.strong(self.tab().title());
        ui.label("A4 · Current page colors · Up to 50 pages");
        ui.weak("Saves page images. Text cannot be selected and page breaks can split lines. Files remain on disk in private mode.");
        section(ui, "Save location");
        ui.add(TextEdit::singleline(&mut self.library_filter).desired_width(f32::INFINITY));
        let path = std::path::PathBuf::from(self.library_filter.trim());
        if !path.is_absolute()
            || path
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case("pdf"))
        {
            ui.label("Enter the full path including a .pdf filename.");
        } else if path.exists() {
            ui.label("Choose a new name to keep the existing file.");
        } else if primary(ui, "Save PDF") && self.permit(crate::print::ESTIMATE, "Saving a PDF") {
            self.printing = self.tab().print(path);
            if self.printing.is_none() {
                self.notify(
                    ui.ctx(),
                    "Wait for the page to finish drawing and try again",
                );
            }
        }
    }
    fn library_entries(&mut self, ui: &mut Ui, panel: Panel) {
        let history = panel == Panel::History;
        ui.add(
            TextEdit::singleline(&mut self.library_filter)
                .hint_text("Filter by page or address")
                .desired_width(f32::INFINITY)
                .margin(8),
        );
        let query = self.library_filter.to_lowercase();
        let state = &self.profile.state;
        let entries: Vec<_> = if history {
            if !state.save_history {
                ui.label("History recording is off.");
            }
            state
                .history
                .iter()
                .enumerate()
                .map(|(i, v)| (i, &v.url, &v.title, Some(v.at)))
                .collect()
        } else {
            state
                .bookmarks
                .iter()
                .enumerate()
                .map(|(i, (url, title))| (i, url, title, None))
                .collect()
        };
        if entries.is_empty() {
            ui.weak(if history {
                "No pages recorded."
            } else {
                "Press Ctrl+D to add the current page."
            });
        }
        let mut remove = None;
        let mut open = None;
        for (i, url, title, at) in entries {
            if !query.is_empty()
                && !title.to_lowercase().contains(&query)
                && !url.as_str().to_lowercase().contains(&query)
            {
                continue;
            }
            ui.push_id(i, |ui| {
                ui.separator();
                let title = shortened(title, 54);
                if ui.link(RichText::new(title).size(15.)).clicked() {
                    open = Some(url.clone());
                }
                ui.weak(shortened(url.as_str(), 69))
                    .on_hover_text(url.as_str());
                ui.horizontal(|ui| {
                    if let Some(at) = at {
                        let age = now().saturating_sub(at);
                        ui.small(if age < 60 {
                            "Just now".into()
                        } else if age < 3600 {
                            format!("{} min ago", age / 60)
                        } else {
                            format!("{} h ago", age / 3600)
                        });
                    }
                    if ui.small_button("Copy address").clicked() {
                        ui.ctx().copy_text(url.to_string());
                    }
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
            });
        }
        if let Some(i) = remove {
            if history {
                self.profile.change().history.remove(i);
            } else {
                self.profile.change().bookmarks.remove(i);
            }
        }
        if let Some(url) = open {
            self.navigate(url);
            self.panel(None);
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        ui.label(if self.profile.persistent() {
            "Local profile"
        } else {
            "Private window · changes stay in memory"
        });
        section(ui, "RAM budget");
        self.memory_settings(ui);
        section(ui, "Page colors");
        ui.horizontal_wrapped(|ui| {
            use tarnish_engine::PageTheme::*;
            for (theme, label) in [(Original, "Original"), (Light, "Light"), (Dark, "Dark")] {
                if ui
                    .selectable_label(self.profile.state.theme == theme, label)
                    .clicked()
                {
                    self.set_theme(theme);
                }
            }
        });
        ui.collapsing("Split view shortcuts", |ui| {
            for (i, label) in ["Side by side", "Stacked", "Grid", "Unsplit all"]
                .iter()
                .enumerate()
            {
                ui.horizontal(|ui| {
                    ui.label(*label);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let keys = self.profile.state.split_keys;
                        ComboBox::from_id_salt(("split-key", i))
                            .width(52.)
                            .selected_text(keys[i].to_string())
                            .show_ui(ui, |ui| {
                                for c in 'A'..='Z' {
                                    if ui.selectable_label(c == keys[i], c.to_string()).clicked() {
                                        let bindings = &mut self.profile.change().split_keys;
                                        if let Some(j) = keys.iter().position(|k| *k == c) {
                                            bindings.swap(i, j);
                                        } else {
                                            bindings[i] = c;
                                        }
                                    }
                                }
                            });
                        ui.label("Ctrl + Alt +");
                    });
                });
            }
        });
        section(ui, "Address bar");
        let state = &mut self.profile.state;
        let mut changed = false;
        ComboBox::from_id_salt("search_provider")
            .selected_text(state.provider.name())
            .show_ui(ui, |ui| {
                for p in [
                    Provider::DuckDuckGo,
                    Provider::Wikipedia,
                    Provider::Brave,
                    Provider::Off,
                ] {
                    changed |= ui
                        .selectable_value(&mut state.provider, p, p.name())
                        .changed();
                }
            });
        changed |= ui
            .checkbox(&mut state.show_shortcuts, "Show new tab shortcuts")
            .changed();
        changed |= ui
            .add_enabled(
                state.show_shortcuts,
                Checkbox::new(&mut state.show_landscape, "Show landscape on new tabs"),
            )
            .changed();
        changed |= ui
            .add(
                Slider::new(&mut state.zoom, 0.5..=2.5)
                    .step_by(0.1)
                    .text("New tab zoom"),
            )
            .changed();
        section(ui, "Privacy");
        changed |= ui
            .checkbox(&mut state.save_history, "Record browsing history")
            .changed();
        if self.profile.persistent()
            && ui
                .checkbox(&mut self.profile.state.restore, "Restore tabs on startup")
                .changed()
        {
            changed = true;
            if !self.profile.state.restore {
                self.profile.state.tabs.clear();
            }
        }
        if ui
            .checkbox(
                &mut self.profile.state.cookies,
                "Session cookies per origin",
            )
            .changed()
        {
            self.loader.clear_data();
            self.loader.cookies = self.profile.state.cookies;
            changed = true;
        }
        ui.weak(
            "Cookies are optional and never saved to disk. Third-party requests carry no cookies.",
        );
        if ui
            .checkbox(
                &mut self.profile.state.images,
                "Load images on new requests",
            )
            .changed()
        {
            self.loader.images = self.profile.state.images;
            changed = true;
        }
        if changed {
            self.profile.change();
        }
        if ui.button("Clear cookies and memory cache").clicked() {
            self.loader.clear_data();
            self.notify(ui.ctx(), "Cleared network data");
        }
        if ui
            .button("Clear history and recently closed tabs")
            .clicked()
        {
            self.profile.change().history.clear();
            self.closed.clear();
            self.notify(ui.ctx(), "History cleared");
        }
        section(ui, "Filter exceptions");
        if self.loader.blocker.exceptions.is_empty() {
            ui.weak("Protection is on for all sites.");
        }
        let mut remove = None;
        for site in &self.loader.blocker.exceptions {
            if ui.button(format!("Protect {site}")).clicked() {
                remove = Some(site.clone());
            }
        }
        if let Some(site) = remove {
            self.loader.blocker.exceptions.remove(&site);
            self.profile.change().filter_exceptions.remove(&site);
            self.reload();
        }
        ui.separator();
        ui.label(concat!(
            "Tarnished ",
            env!("CARGO_PKG_VERSION"),
            "  ·  Experimental build"
        ));
        ui.weak("Use trusted pages and test credentials. This build has not undergone a security audit.");
    }
    fn protection(&mut self, ui: &mut Ui) {
        let site = self.tab().url().clone();
        if !matches!(site.scheme(), "http" | "https") {
            ui.label("Protection runs on HTTP and HTTPS pages.");
        } else {
            let origin = site.origin().ascii_serialization();
            ui.label(RichText::new(&origin).size(16.));
            #[cfg(target_os = "linux")]
            if site.scheme() == "https" {
                let mut allowed = self.loader.script_origins.contains(&origin);
                if ui
                    .checkbox(&mut allowed, "Allow experimental scripts this session")
                    .changed()
                {
                    if allowed
                        && !self.permit(crate::memory::PAGE, "Enabling scripts and reloading")
                    {
                        return;
                    }
                    if allowed {
                        self.loader.script_origins.insert(origin);
                    } else {
                        self.loader.script_origins.remove(&origin);
                    }
                    // Revocation always tears down the old scripted renderer.
                    self.current().reload();
                    return;
                }
                ui.weak("Trusted sites only. Limited same-origin JavaScript. Content Security Policy can disable scripts.");
                ui.add_space(8.);
            }
            let mut on = self.loader.blocker.enabled(&site);
            if ui
                .checkbox(&mut on, "Block ads and trackers on this site")
                .changed()
            {
                if on {
                    self.loader.blocker.exceptions.remove(&origin);
                } else {
                    self.loader.blocker.exceptions.insert(origin);
                }
                self.profile.change().filter_exceptions = self.loader.blocker.exceptions.clone();
                self.reload();
                return;
            }
        }
        ui.weak("Tarnished uses EasyList, EasyPrivacy and uBlock community filters. Site exceptions apply to the exact origin.");
        if let Some(page) = &self.tab().page {
            let net = &page.network;
            section(ui, "This page");
            ui.label(format!(
                "{} requests blocked  ·  {} elements hidden",
                net.blocked, page.info.hidden_by_filter
            ));
            ui.label(format!(
                "{} cache hits  ·  {} unavailable",
                net.cached, net.failed
            ));
            ui.label(format!(
                "First paint {} ms  ·  {} transferred",
                net.first_paint_ms,
                size(net.bytes as u64)
            ));
            ui.weak(if net.complete {
                format!("Completed in {} ms", net.elapsed_ms)
            } else {
                "Loading resources…".to_owned()
            });
            section(ui, "Request log");
            for fetch in &net.requests {
                ui.separator();
                ui.colored_label(
                    if fetch.result == "blocked" {
                        DANGER
                    } else {
                        ACCENT
                    },
                    format!("{}   {}   {} ms", fetch.result, fetch.kind, fetch.ms),
                );
                ui.weak(shortened(&fetch.url, 95)).on_hover_text(&fetch.url);
            }
        }
    }
    pub(super) fn prepare_download(&mut self, url: &Url) {
        self.downloads.url = url.to_string();
        self.downloads.checksum.clear();
        self.downloads.verify = false;
        self.downloads.error.clear();
        self.panel(Some(Panel::Downloads));
    }
    fn transfers(&mut self, ui: &mut Ui) {
        let d = &mut self.downloads;
        ui.add(
            TextEdit::singleline(&mut d.url)
                .desired_width(f32::INFINITY)
                .hint_text("Paste a file URL")
                .margin(8),
        );
        if ui
            .checkbox(&mut d.verify, "Verify SHA-256 checksum")
            .changed()
            && !d.verify
        {
            d.checksum.clear();
            d.error.clear();
        }
        if d.verify {
            ui.add(
                TextEdit::singleline(&mut d.checksum)
                    .desired_width(f32::INFINITY)
                    .hint_text("Expected SHA-256 (64 hex digits)")
                    .margin(8),
            );
        }
        if ui
            .add_enabled_ui(!d.url.trim().is_empty(), |ui| {
                primary(ui, "Save to Downloads")
            })
            .inner
            && self.memory.permit(
                self.profile.state.ram,
                crate::memory::DOWNLOAD,
                "Starting a download",
            )
            && let Err(e) = d.enqueue()
        {
            d.error = e.to_string();
        }
        if !d.error.is_empty() {
            ui.colored_label(DANGER, &d.error);
        }
        ui.weak(
            "Files are never opened automatically. Verify the source before opening a download.",
        );
        if d.items.is_empty() {
            ui.separator();
            ui.label("No downloads this session.");
        } else if d.items.iter().any(|item| item.progress().status.finished())
            && ui.button("Clear finished entries").clicked()
        {
            d.items.retain(|item| !item.progress().status.finished());
        }
        let mut retry = None;
        for (index, item) in d.items.iter().enumerate() {
            ui.push_id(index, |ui| {
                let p = item.progress();
                ui.separator();
                ui.strong(&p.name);
                ui.weak(item.url.host_str().unwrap_or_default());
                let total = p.total.map(size).unwrap_or_else(|| "unknown size".into());
                match &p.status {
                    Status::Done(path, sha) => {
                        ui.colored_label(ACCENT, format!("Saved  ·  {}", size(p.bytes)));
                        ui.label(path.display().to_string());
                        ui.horizontal(|ui| {
                            if ui.small_button("Copy path").clicked() {
                                ui.ctx().copy_text(path.display().to_string());
                            }
                            if ui.small_button("Copy SHA-256").clicked() {
                                ui.ctx().copy_text(sha.clone());
                            }
                        });
                        if !item.expected.is_empty() {
                            ui.weak("SHA-256 verified");
                        }
                    }
                    Status::Failed(_) | Status::Cancelled => {
                        if let Status::Failed(e) = &p.status {
                            ui.colored_label(DANGER, e);
                        } else {
                            ui.label("Cancelled");
                        }
                        if ui.small_button("Retry").clicked() {
                            retry = Some((item.url.to_string(), item.expected.clone()));
                        }
                    }
                    _ => {
                        if let Some(total) = p.total {
                            ui.add(
                                ProgressBar::new(p.bytes as f32 / total.max(1) as f32).fill(ACCENT),
                            );
                        }
                        ui.label(format!("{:?}  ·  {} of {total}", p.status, size(p.bytes)));
                        if p.rate > 0 && matches!(p.status, Status::Transferring) {
                            let eta = p.total.map(|total| total.saturating_sub(p.bytes) / p.rate);
                            ui.weak(match eta {
                                Some(seconds) => format!(
                                    "{}/s  ·  {}m {:02}s remaining",
                                    size(p.rate),
                                    seconds / 60,
                                    seconds % 60
                                ),
                                None => format!("{}/s", size(p.rate)),
                            });
                        }
                        ui.horizontal(|ui| {
                            if matches!(p.status, Status::Transferring)
                                && ui.small_button("Pause").clicked()
                            {
                                item.pause();
                            }
                            if matches!(p.status, Status::Paused)
                                && ui.small_button("Resume").clicked()
                                && self.memory.permit(
                                    self.profile.state.ram,
                                    crate::memory::DOWNLOAD,
                                    "Resuming this download",
                                )
                            {
                                item.resume();
                            }
                            if ui.small_button("Cancel").clicked() {
                                item.cancel();
                            }
                        });
                    }
                }
            });
        }
        if let Some((url, expected)) = retry
            && self.memory.permit(
                self.profile.state.ram,
                crate::memory::DOWNLOAD,
                "Retrying a download",
            )
        {
            d.url = url;
            d.checksum = expected;
            if let Err(e) = d.enqueue() {
                d.error = e.to_string();
            }
        }
    }
}
impl Drop for Browser {
    fn drop(&mut self) {
        self.passwords.shutdown();
        self.sync_profile();
    }
}
