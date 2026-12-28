mod address;
mod budget;
mod home;
mod library;
mod local;
mod passwords;
mod split;
mod windows;
use crate::{
    downloads::Downloads,
    profile::{Profile, SavedTab},
};
use crate::{
    icons::*,
    loader::{self, HOME, Loader, TOUR},
    tab::Tab,
};
use eframe::egui::*;
use library::Panel;
use tarnish_engine::{Action, View};
use url::Url;

pub fn run(
    loader: Loader,
    url: Url,
    scripts: bool,
    private: bool,
    restore: bool,
) -> anyhow::Result<()> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Tarnished")
            .with_app_id("tarnish")
            .with_inner_size([1240., 850.])
            .with_min_inner_size([480., 380.]),
        ..Default::default()
    };
    eframe::run_native(
        "Tarnished",
        options,
        Box::new(move |cc| {
            Ok(Box::new(windows::Desktop::new(
                Browser::new(&cc.egui_ctx, loader, url, scripts)
                    .with_profile(Profile::open(private), restore),
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Could not open Tarnished: {e}"))
}

#[derive(Clone, Copy, PartialEq)]
enum PopupKind {
    Menu,
    Split,
    Tabs,
    Privacy,
}
struct Browser {
    loader: Loader,
    memory: crate::memory::Monitor,
    splits: Vec<split::Tree>,
    dragging: Option<usize>,
    spawn_window: Option<Url>,
    pane_focused: bool,
    extension_path: String,
    review: Option<crate::extensions::Extension>,
    extension_error: String,
    folder: std::path::PathBuf,
    printing: Option<crate::print::Progress>,
    scripts: bool,
    tabs: Vec<Tab>,
    active: usize,
    profile: Profile,
    passwords: passwords::Passwords,
    downloads: Downloads,
    panel: Option<Panel>,
    library_filter: String,
    closed: Vec<SavedTab>,
    last_save: std::time::Instant,
    confirm_unload: Option<usize>,
    confirm_quit: bool,
    quitting: bool,
    landscape: std::sync::Arc<std::sync::OnceLock<TextureHandle>>,
    inspect: bool,
    console_view: bool,
    focus_bar: bool,
    suggestions: address::Suggestions,
    popup: Option<PopupKind>,
    focus_menu: bool,
    message: Option<(String, f64)>,
}
const WHITE: Color32 = Color32::WHITE;
fn font(s: f32) -> FontId {
    FontId::proportional(s)
}
fn uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
}
fn centered(c: Pos2, w: f32, h: f32) -> Rect {
    Rect::from_center_size(c, vec2(w, h))
}
fn shortened(text: &str, n: usize) -> String {
    if text.chars().count() > n {
        format!(
            "{}…",
            text.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    } else {
        text.into()
    }
}
fn page_error(scheme: &str, failure: &anyhow::Error, reason: &str) -> (&'static str, &'static str) {
    if reason.starts_with("This tab was unloaded") {
        ("Tab unloaded", "Reload this tab to resume browsing.")
    } else if reason == "Loading stopped." || reason == "Cancelled" {
        ("Loading stopped", "Try again to restart the request.")
    } else if reason.contains("RAM budget") {
        (
            "RAM budget reached",
            "Close unused tabs or change the RAM budget in Settings, then try again.",
        )
    } else if reason.contains("Blocked by Tarnished") {
        (
            "Request blocked",
            "Review the blocked request in Site protection.",
        )
    } else if reason == "Unsupported page address" {
        (
            "Unknown address",
            "Enter a web address or open about:home for a new tab.",
        )
    } else if failure.to_string().contains("renderer") || scheme == "about" {
        (
            "Renderer unavailable",
            "Try again. If the problem continues, restart Tarnished and reopen this page.",
        )
    } else if scheme == "file" {
        (
            "Cannot open this file",
            "Check that the file exists and you have permission to read it, or choose another file.",
        )
    } else if failure.chain().any(|e| {
        e.downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_timeout)
            || e.downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::TimedOut)
    }) {
        (
            "Connection timed out",
            "The site took too long to respond. Try again in a moment. If other sites are slow too, check your connection.",
        )
    } else if failure.chain().any(|e| {
        e.downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_connect)
    }) {
        (
            "Couldn’t connect to this site",
            "Check the site address and port. If the address is correct, the site may be offline.",
        )
    } else if reason.contains("offers a file") {
        (
            "This address offers a file",
            "Download the file to open it in another application.",
        )
    } else if reason.contains("redirect") {
        (
            "Redirect failed",
            "Check the page address and try the original site.",
        )
    } else {
        (
            "Cannot open this page",
            "Check the address and your connection. Site protection shows recent requests.",
        )
    }
}
fn compact_panel(ctx: &Context) -> bool {
    ctx.content_rect().width() < 720.
}
fn panel_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .inner_margin(14)
        .stroke(Stroke::new(1_f32, DIVIDER))
}
fn command(ui: &mut Ui, name: &str, shortcut: &str, symbol: Option<Icon>) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(
        vec2(width, if symbol.is_some() { 38. } else { 28. }),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    if response.hovered() || response.has_focus() {
        p.rect_filled(rect, 4, HOVER);
    }
    let mut left = rect.left_center() + vec2(8., 0.);
    if let Some(kind) = symbol
        && width > 175.
    {
        icon(&p, left + vec2(10., 0.), 19., kind, ACCENT);
        left.x += 32.;
    }
    let label = p.text(
        left,
        Align2::LEFT_CENTER,
        name,
        font(if symbol.is_some() { 15. } else { 14. }),
        INK,
    );
    let hint = p.layout_no_wrap(shortcut.to_owned(), font(13.), MUTED);
    if label.right() + hint.size().x + 24. <= rect.right() {
        p.galley(
            rect.right_center() - vec2(hint.size().x + 9., hint.size().y / 2.),
            hint,
            MUTED,
        );
    }
    focus_ring(ui, &response);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
impl Browser {
    fn private_window(&mut self, ctx: &Context) {
        if !self.permit(crate::memory::WINDOW, "Opening a private window") {
            return;
        }
        let result = std::env::current_exe().and_then(|path| {
            let mut command = std::process::Command::new(path);
            if !self.loader.site_workarounds {
                command.arg("--no-site-workarounds");
            }
            command
                .arg("--private")
                .env("TARNISH_PRIVATE_RAM", self.profile.state.ram.label())
                .spawn()
        });
        if result.is_err() {
            self.notify(ctx, "Could not open a private window");
        }
        self.popup = None;
    }
    fn new(ctx: &Context, loader: Loader, url: Url, scripts: bool) -> Self {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "Grenze".into(),
            FontData::from_static(include_bytes!("../../../assets/type/GrenzeGotisch.ttf")).into(),
        );
        fonts
            .families
            .insert(FontFamily::Name("Grenze".into()), vec!["Grenze".into()]);
        ctx.set_fonts(fonts);
        let mut visuals = Visuals::dark();
        visuals.override_text_color = Some(INK);
        visuals.weak_text_color = Some(MUTED);
        visuals.panel_fill = SURFACE;
        visuals.window_fill = SURFACE;
        visuals.window_stroke = Stroke::new(1_f32, DIVIDER);
        visuals.extreme_bg_color = BASE;
        visuals.faint_bg_color = STRIP;
        visuals.code_bg_color = BASE;
        visuals.hyperlink_color = ACCENT;
        visuals.warn_fg_color = ACCENT;
        visuals.error_fg_color = DANGER;
        visuals.selection.bg_fill = Color32::from_rgb(98, 77, 43);
        visuals.selection.stroke = Stroke::new(1_f32, ACCENT);
        visuals.text_cursor.stroke.color = ACCENT;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, DIVIDER);
        visuals.widgets.noninteractive.fg_stroke.color = INK;
        let widgets = &mut visuals.widgets;
        for (item, fill, stroke) in [
            (
                &mut widgets.inactive,
                Color32::from_rgb(53, 53, 47),
                DIVIDER,
            ),
            (&mut widgets.hovered, HOVER, ACCENT),
            (&mut widgets.active, HOVER, ACCENT),
            (&mut widgets.open, HOVER, ACCENT),
        ] {
            item.weak_bg_fill = fill;
            item.bg_fill = fill;
            item.fg_stroke.color = INK;
            item.bg_stroke = Stroke::new(1_f32, stroke);
        }
        visuals.window_corner_radius = CornerRadius::same(5);
        visuals.menu_corner_radius = CornerRadius::same(5);
        ctx.set_visuals(visuals);
        ctx.style_mut(|style| {
            style.text_styles.insert(TextStyle::Body, font(14.));
            style.text_styles.insert(TextStyle::Button, font(14.));
            style.text_styles.insert(TextStyle::Heading, font(20.));
            style.spacing.interact_size.y = 25.;
            style.spacing.button_padding = vec2(9., 4.);
        });
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        Self::window(loader, url, scripts)
    }
    fn window(loader: Loader, url: Url, scripts: bool) -> Self {
        let focus_bar = url.as_str() == HOME;
        Self {
            loader,
            memory: Default::default(),
            splits: vec![],
            dragging: None,
            spawn_window: None,
            pane_focused: true,
            extension_path: String::new(),
            review: None,
            extension_error: String::new(),
            printing: None,
            folder: dirs::home_dir().unwrap_or_default(),
            scripts,
            tabs: vec![Tab::new(url)],
            active: 0,
            profile: Profile::private(),
            passwords: Default::default(),
            downloads: Default::default(),
            panel: None,
            library_filter: String::new(),
            closed: vec![],
            last_save: std::time::Instant::now(),
            confirm_unload: None,
            confirm_quit: false,
            quitting: false,
            landscape: Default::default(),
            inspect: false,
            console_view: false,
            focus_bar,
            suggestions: Default::default(),
            popup: None,
            focus_menu: false,
            message: None,
        }
    }
    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }
    fn current(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }
    fn notify(&mut self, ctx: &Context, msg: impl Into<String>) {
        self.message = Some((msg.into(), ctx.input(|i| i.time) + 3.));
        ctx.request_repaint_after(std::time::Duration::from_secs(3));
    }
    fn open(&mut self, ctx: &Context, raw: &str) {
        match loader::address_using(raw, self.profile.state.provider) {
            Ok(url) => {
                if self.navigate(url) && compact_panel(ctx) && self.panel.is_some() {
                    self.panel(None);
                }
                self.popup = None;
            }
            Err(e) if e.is::<std::io::Error>() => self.notify(
                ctx,
                "Cannot open that path. Check the file name and permissions.",
            ),
            Err(e) => self.notify(ctx, e.to_string()),
        }
    }
    fn create(&mut self, url: Url) {
        if !self.permit(
            if url.as_str() == HOME {
                crate::memory::MIB
            } else {
                crate::memory::PAGE
            },
            "Opening a tab",
        ) {
            return;
        }
        let mut tab = Tab::new(url);
        tab.zoom = self.profile.state.zoom;
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.focus_bar = self.tab().home();
        if self.focus_bar && self.panel.is_some() {
            self.panel(None);
        }
        self.popup = None;
    }
    fn duplicate(&mut self, index: usize) {
        if self.permit(crate::memory::PAGE, "Duplicating a tab") {
            let mut duplicate = Tab::restore(&self.tabs[index].saved());
            duplicate.pinned = false;
            self.tabs.push(duplicate);
            self.active = self.tabs.len() - 1;
            self.popup = None;
        }
    }
    fn close(&mut self, ctx: &Context, index: usize) {
        if self.tabs.len() == 1 {
            if self.downloads.active() {
                self.confirm_quit = true;
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            return;
        }
        self.closed.push(self.tabs[index].saved());
        if self.closed.len() > 32 {
            self.closed.remove(0);
        }
        let partner = self
            .group(index)
            .and_then(|g| self.splits[g].members().into_iter().find(|i| *i != index));
        if self.active == index
            && let Some(other) = partner
        {
            self.active = other;
        }
        self.detach(index);
        self.dragging = None;
        for tree in &mut self.splits {
            tree.remap(&|i| if i > index { i - 1 } else { i });
        }
        self.tabs.remove(index);
        if self.active > index || self.active >= self.tabs.len() {
            self.active -= 1;
        }
    }
    fn bookmark(&mut self, ctx: &Context) {
        if let Some(i) = self
            .profile
            .state
            .bookmarks
            .iter()
            .position(|(url, _)| url == self.tab().url())
        {
            self.profile.change().bookmarks.remove(i);
            self.notify(ctx, "Bookmark removed");
        } else {
            let site = self.tab().url().clone();
            if !site.username().is_empty()
                || site.password().is_some()
                || site.as_str().len() > 8192
            {
                self.notify(ctx, "That address cannot be saved");
                return;
            }
            let title = shortened(self.tab().title(), 256);
            self.profile.change().bookmarks.push((site, title));
            self.notify(
                ctx,
                if self.profile.persistent() {
                    "Bookmark saved"
                } else {
                    "Bookmarked for this session"
                },
            );
        }
    }
    fn toggle(&mut self, kind: PopupKind) {
        self.popup = (self.popup != Some(kind)).then_some(kind);
        self.focus_menu = false;
    }
    fn toggle_reader(&mut self, ctx: &Context) {
        if !self.permit(32 * crate::memory::MIB, "Changing reader view") {
            return;
        }
        let tab = self.current();
        tab.reader = !tab.reader;
        tab.focus = None;
        tab.scroll(0.);
        self.popup = None;
        self.notify(
            ctx,
            if self.tab().reader {
                "Reader view  ·  F9 to exit"
            } else {
                "Original page"
            },
        );
    }
    fn shortcuts(&mut self, ctx: &Context) {
        let key = |modifier, k| ctx.input_mut(|i| i.consume_key(modifier, k));
        let cmd = Modifiers::COMMAND;
        let shift = cmd | Modifiers::SHIFT;
        let split = cmd | Modifiers::ALT;
        let [horizontal, vertical, grid, unsplit] = self
            .profile
            .state
            .split_keys
            .map(|c| Key::from_name(&c.to_string()).unwrap_or(Key::H));
        for (k, how) in [
            (horizontal, split::Arrangement::Horizontal),
            (vertical, split::Arrangement::Vertical),
            (grid, split::Arrangement::Grid),
        ] {
            if key(split, k) {
                self.arrange(ctx, how);
                return;
            }
        }
        if key(split, unsplit) {
            self.unsplit_all();
            return;
        }
        if key(Modifiers::NONE, Key::F10) {
            self.toggle(PopupKind::Menu);
            self.focus_menu = self.popup.is_some();
        }
        if key(Modifiers::NONE, Key::F11) {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(
                !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
            ));
        }
        if key(shift, Key::A) {
            self.toggle(PopupKind::Tabs);
        }
        if key(shift, Key::D) {
            self.duplicate(self.active);
        }
        if key(cmd, Key::O) {
            self.toggle_panel(Panel::Files);
        }
        for (index, k) in [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ]
        .into_iter()
        .enumerate()
        {
            if key(cmd, k) && (index == 8 || index < self.tabs.len()) {
                self.active = if index == 8 {
                    self.tabs.len() - 1
                } else {
                    index
                };
            }
        }
        if key(shift, Key::T) {
            if !self.closed.is_empty()
                && self.permit(crate::memory::PAGE, "Restoring a tab")
                && let Some(tab) = self.closed.pop()
            {
                let index = if tab.pinned {
                    self.tabs.iter().take_while(|t| t.pinned).count()
                } else {
                    self.tabs.len()
                };
                self.tabs.insert(index, Tab::restore(&tab));
                for group in &mut self.splits {
                    group.remap(&|i| if i >= index { i + 1 } else { i });
                }
                self.active = index;
            }
        } else if key(cmd, Key::T) {
            self.create(Url::parse(HOME).unwrap());
        }
        if key(cmd, Key::W) {
            self.close(ctx, self.active);
        }
        if self.tab().page.is_some()
            && self.panel.is_none()
            && !self.inspect
            && self.popup.is_none()
            && !ctx.wants_keyboard_input()
        {
            if key(Modifiers::SHIFT, Key::Tab) {
                self.current().cycle_focus(true);
            } else if key(Modifiers::NONE, Key::Tab) {
                self.current().cycle_focus(false);
            }
        }
        if key(cmd, Key::F) && self.tab().page.is_some() {
            self.current().reading.open = true;
            self.current().reading.focus = true;
        }
        if key(cmd, Key::J) {
            self.toggle_panel(Panel::Downloads);
        }
        if key(cmd, Key::H) {
            self.toggle_panel(Panel::History);
        }
        if key(shift, Key::P) {
            self.toggle_panel(Panel::Passwords);
        } else if key(cmd, Key::P) {
            self.toggle_panel(Panel::Print);
        }
        if key(cmd, Key::Comma) {
            self.toggle_panel(Panel::Settings);
        }
        if key(shift, Key::N) {
            self.private_window(ctx);
        } else if key(cmd, Key::N) {
            self.new_window(Url::parse(HOME).unwrap());
        }
        if key(cmd, Key::S) {
            self.prepare_download(&self.tab().url().clone());
        }
        if key(shift, Key::Tab) {
            self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
        } else if key(cmd, Key::Tab) {
            self.active = (self.active + 1) % self.tabs.len();
        }
        if key(cmd, Key::L) {
            if compact_panel(ctx) && self.panel.is_some() {
                self.panel(None);
            }
            self.focus_bar = true;
        }
        if key(shift, Key::R) || key(cmd, Key::F5) {
            if self.permit(crate::memory::PAGE, "Reloading without cache") {
                self.loader.clear_cache();
                self.current().reload();
            }
        } else if key(cmd, Key::R) || key(Modifiers::NONE, Key::F5) {
            self.reload();
        }
        if key(Modifiers::ALT, Key::ArrowLeft) {
            self.go(-1);
        }
        if key(Modifiers::ALT, Key::ArrowRight) {
            self.go(1);
        }
        if key(cmd, Key::D) {
            self.bookmark(ctx);
        }
        if key(cmd | Modifiers::SHIFT, Key::B) {
            self.toggle_panel(Panel::Bookmarks);
        }
        if key(Modifiers::NONE, Key::F9) && self.tab().page.is_some() {
            self.toggle_reader(ctx);
        }
        if key(Modifiers::NONE, Key::F12) {
            self.toggle_inspector();
        }
        if key(cmd, Key::Plus) || key(cmd, Key::Equals) {
            self.set_zoom(self.tab().zoom + 0.1);
        }
        if key(cmd, Key::Minus) {
            self.set_zoom(self.tab().zoom - 0.1);
        }
        if key(cmd, Key::Num0) {
            self.set_zoom(1.);
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.suggestions.dismiss() {
                ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                ctx.memory_mut(|m| m.request_focus(Id::new("address")));
                return;
            }
            if self.popup.take().is_some() {
                return;
            }
            if self.panel.is_some() {
                self.panel(None);
                return;
            }
            self.current().reading.open = false;
            self.current().form = None;
            if self.tab().loading() && !ctx.wants_keyboard_input() && self.panel.is_none() {
                self.current().stop();
            }
            self.current().focus = None;
            self.current().reset_edit();
            ctx.memory_mut(|m| m.surrender_focus(Id::new("address")));
        }
        if ctx.input(|i| i.pointer.button_clicked(PointerButton::Extra1)) {
            self.go(-1);
        }
        if ctx.input(|i| i.pointer.button_clicked(PointerButton::Extra2)) {
            self.go(1);
        }
    }
    fn strip(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0, STRIP);
        let count = self.tabs.len();
        let reserved = if self.profile.persistent() {
            96.
        } else {
            let area = centered(pos2(r.right() - 48., r.center().y + 1.), 78., 24.);
            p.rect_filled(area, 4, INK);
            p.text(
                area.center(),
                Align2::CENTER_CENTER,
                "Private",
                font(13.),
                BASE,
            );
            186.
        };
        let visible = (((r.width() - reserved) / 105.) as usize).max(1);
        let start = (self.active + 1).saturating_sub(visible);
        let width = ((r.width() - reserved) / count.min(visible) as f32).min(234.);
        let mut x = r.left() + 8.;
        let mut close = None;
        let mut reorder = None;
        for i in start..count.min(start + visible) {
            let rect =
                Rect::from_min_size(pos2(x, r.top() + 6.), vec2(width - 3., r.height() - 6.));
            let c = rect.center();
            let hit = ui.interact(rect, Id::new(("tab", i)), Sense::click_and_drag());
            if hit.drag_started() {
                self.dragging = Some(i);
            }
            hit.context_menu(|ui| self.tab_menu(ui, i));
            if let Some(from) = self.dragging
                && from != i
                && self.tabs[from].pinned == self.tabs[i].pinned
                && ui.input(|input| {
                    input
                        .pointer
                        .interact_pos()
                        .is_some_and(|p| rect.contains(p))
                })
            {
                p.line_segment(
                    [rect.left_top(), rect.left_bottom()],
                    Stroke::new(2_f32, ACCENT),
                );
                if ui.input(|input| input.pointer.any_released()) {
                    reorder = Some((from, i));
                }
            }
            let selected = i == self.active;
            if selected || hit.hovered() {
                p.rect_filled(
                    rect,
                    CornerRadius {
                        nw: 5,
                        ne: 5,
                        sw: 0,
                        se: 0,
                    },
                    if selected { SURFACE } else { HOVER },
                );
            }
            if self.group(i).is_some() {
                p.line_segment(
                    [
                        rect.left_top() + vec2(7., 1.),
                        rect.right_top() - vec2(7., -1.),
                    ],
                    Stroke::new(2_f32, ACCENT),
                );
            }
            let tab = &self.tabs[i];
            hit.widget_info(|| {
                WidgetInfo::labeled(
                    WidgetType::Button,
                    true,
                    format!("Select tab {}", tab.title()),
                )
            });
            focus_ring(ui, &hit);
            let badge = pos2(x + 21., c.y);
            if tab.loading() {
                ui.place(
                    centered(badge, 16., 16.),
                    Spinner::new().size(14.).color(ACCENT),
                );
            } else {
                icon(
                    &p,
                    badge,
                    18.,
                    if tab.url().scheme() == "about" {
                        Icon::Logo
                    } else {
                        Icon::Globe
                    },
                    MUTED,
                );
            }
            let title = shortened(tab.title(), ((width - 76.) / 7.5) as usize);
            p.with_clip_rect(rect.shrink2(vec2(31., 0.))).text(
                pos2(x + 37., c.y),
                Align2::LEFT_CENTER,
                title,
                font(13.5),
                if selected { INK } else { MUTED },
            );
            let center = pos2(rect.right() - 18., c.y);
            let cross = ui.interact(
                centered(center, 23., 23.),
                Id::new(("close", i)),
                Sense::click(),
            );
            cross.widget_info(|| {
                WidgetInfo::labeled(
                    WidgetType::Button,
                    true,
                    format!(
                        "{} {}",
                        if tab.pinned {
                            "Pinned tab"
                        } else {
                            "Close tab"
                        },
                        tab.title()
                    ),
                )
            });
            focus_ring(ui, &cross);
            if tab.pinned {
                p.circle_filled(center, 3., ACCENT);
                if hit.middle_clicked() {
                    close = Some(i);
                } else if hit.clicked() || cross.clicked() {
                    self.active = i;
                }
                x += width;
                continue;
            }
            if cross.hovered() {
                p.circle_filled(center, 10., HOVER);
            }
            icon(&p, center, 14., Icon::Close, MUTED);
            if cross.clicked() || hit.middle_clicked() {
                close = Some(i);
            } else if hit.clicked() {
                self.active = i;
            }
            x += width;
        }
        if let Some((from, to)) = reorder {
            self.move_tab(from, to);
            self.dragging = None;
        }
        if let Some(i) = close {
            self.close(ui.ctx(), i);
        }
        if button(
            ui,
            pos2(x + 17., r.center().y + 2.),
            Icon::Plus,
            true,
            "New tab   Ctrl+T",
        ) {
            self.create(Url::parse(HOME).unwrap());
        }
        if button(
            ui,
            pos2(x + 51., r.center().y + 2.),
            Icon::Tabs,
            true,
            "All tabs   Ctrl+Shift+A",
        ) {
            self.toggle(PopupKind::Tabs);
        }
        let blank = Rect::from_min_max(pos2(x + 70., r.top()), r.right_bottom());
        if ui
            .interact(blank, Id::new("drag-window"), Sense::drag())
            .drag_started()
        {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }
    fn toggle_inspector(&mut self) {
        let next = !self.inspect;
        self.panel(None);
        self.inspect = next;
    }
    fn toggle_theme(&mut self) {
        use tarnish_engine::PageTheme;
        self.set_theme(if self.profile.state.theme == PageTheme::Dark {
            PageTheme::Light
        } else {
            PageTheme::Dark
        });
    }
    fn toolbar(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0, SURFACE);
        p.line_segment(
            [r.left_bottom(), r.right_bottom()],
            Stroke::new(1_f32, DIVIDER),
        );
        let y = r.center().y;
        let at = |x| pos2(r.left() + x, y);
        if button(
            ui,
            at(24.),
            Icon::Back,
            self.tab().can_go(-1),
            "Back   Alt+Left",
        ) {
            self.go(-1);
        }
        if button(
            ui,
            at(59.),
            Icon::Forward,
            self.tab().can_go(1),
            "Forward   Alt+Right",
        ) {
            self.go(1);
        }
        if self.tab().loading() {
            if button(ui, at(94.), Icon::Close, true, "Stop loading") {
                self.current().stop();
            }
        } else if button(ui, at(94.), Icon::Refresh, true, "Reload   Ctrl+R") {
            self.reload();
        }
        if button(ui, at(129.), Icon::Home, true, "New tab page") {
            self.open(ui.ctx(), HOME);
            self.focus_bar = self.tab().home();
        }
        let bar = Rect::from_min_max(
            at(149.) - vec2(0., 17.),
            pos2(
                r.right() - if r.width() >= 705. { 190. } else { 118. },
                y + 17.,
            ),
        );
        let id = Id::new("address");
        let focus = std::mem::take(&mut self.focus_bar);
        let active = focus || ui.memory(|m| m.has_focus(id));
        p.rect_filled(bar, 5, BASE);
        if active {
            p.rect_stroke(bar, 5, Stroke::new(1.7_f32, ACCENT), StrokeKind::Inside);
        }
        let site = match self.tab().url().scheme() {
            "https" if self.tab().page.is_some() => Icon::Lock,
            "about" => Icon::Logo,
            _ => Icon::Info,
        };
        if button(
            ui,
            pos2(bar.left() + 20., y),
            site,
            true,
            "Page information",
        ) {
            self.toggle(PopupKind::Privacy);
        }
        let saved = self
            .profile
            .state
            .bookmarks
            .iter()
            .any(|(url, _)| url == self.tab().url());
        if button(
            ui,
            pos2(bar.right() - 20., y),
            Icon::Star(saved),
            true,
            "Bookmark this page   Ctrl+D",
        ) {
            self.bookmark(ui.ctx());
        }
        let mut field = bar.shrink2(vec2(40., 0.));
        if field.width() > 210. && (self.tab().zoom - 1.).abs() > 0.01 && !self.tab().home() {
            let badge = centered(pos2(field.right() - 21., y), 45., 22.);
            p.rect_filled(badge, 8, HOVER);
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                format!("{:.0}%", 100. * self.tab().zoom),
                font(12.),
                ACCENT,
            );
            let reset = ui.interact(badge, Id::new("reset-zoom"), Sense::click());
            reset.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Reset zoom"));
            focus_ring(ui, &reset);
            if reset.on_hover_text("Reset zoom").clicked() {
                self.set_zoom(1.);
            }
            field.max.x -= 50.;
        }
        let hint = match self.profile.state.provider {
            crate::profile::Provider::Off => "Enter address".to_owned(),
            _ if field.width() < 175. => "Search or URL".to_owned(),
            _ if field.width() < 256. => "Search or enter address".to_owned(),
            provider => format!("Search {} or enter address", provider.name()),
        };
        self.address(ui, bar, field, &hint, focus);
        let right = |d| pos2(r.right() - d, y);
        if r.width() >= 705. {
            let dark = self.profile.state.theme == tarnish_engine::PageTheme::Dark;
            if button(
                ui,
                right(169.),
                Icon::Theme(dark),
                true,
                if dark {
                    "Use light pages"
                } else {
                    "Use dark pages"
                },
            ) {
                self.toggle_theme();
            }
            if button(
                ui,
                right(133.),
                Icon::Bookmarks,
                true,
                "Bookmarks   Ctrl+Shift+B",
            ) {
                self.toggle_panel(Panel::Bookmarks);
            }
        }
        if button(ui, right(97.), Icon::Split, true, "Split view") {
            self.toggle(PopupKind::Split);
        }
        if let Some(page) = &self.tab().page {
            let count = page.network.blocked + page.info.hidden_by_filter;
            if count > 0 {
                let c = pos2(bar.left() + 29., y - 8.);
                p.circle_filled(c, 8., ACCENT);
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    count.min(99).to_string(),
                    font(10.),
                    BASE,
                );
            }
        }
        if button(ui, right(61.), Icon::Download, true, "Downloads   Ctrl+J") {
            self.toggle_panel(Panel::Downloads);
        }
        if self.downloads.active() {
            p.circle_filled(right(61.) + vec2(9., -8.), 3.5, ACCENT);
        }
        if button(ui, right(24.), Icon::Menu, true, "Tarnished menu   F10") {
            self.toggle(PopupKind::Menu);
        }
    }
    fn submit_query(&mut self, ctx: &Context, index: usize, button: Option<usize>) {
        let tab = self.current();
        let Some(spec) = tab.page.as_ref().and_then(|p| p.info.searches.get(index)) else {
            return;
        };
        if tab.form.as_ref().is_none_or(|form| form.index != index) {
            tab.form = crate::form::Search::new(tab.url(), index, spec.clone());
        }
        if let Some(url) = tab.form.as_ref().and_then(|form| form.address(button))
            && url.origin() == tab.url().origin()
        {
            let query = tab.form.as_ref().and_then(crate::form::Search::typed_query);
            if self.navigate(url) {
                self.current().submitted_query = query;
            }
            ctx.request_repaint();
        } else {
            self.notify(
                ctx,
                "Couldn’t submit this search. Check the address or shorten your query.",
            );
        }
    }
    fn fallback_search(&mut self, ui: &mut Ui) {
        let provider = self.profile.state.provider;
        if provider == crate::profile::Provider::Off {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let name = format!("Search {}", provider.name());
            let id = ui
                .id()
                .with(("fallback-search", self.active, self.tab().url().as_str()));
            let field = ui.add(
                TextEdit::singleline(&mut self.current().fallback_search)
                    .id(id)
                    .char_limit(1024)
                    .hint_text("Start a new search")
                    .desired_width(290.),
            );
            let submit = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (ui.button(name).clicked() || submit)
                && !self.tab().fallback_search.trim().is_empty()
                && let Ok(dest) = provider.search(self.tab().fallback_search.trim())
                && loader::validate_web(&dest).is_ok()
            {
                self.navigate(dest);
            }
        });
    }
    fn script_fallback(&mut self, ctx: &Context) {
        let tab = self.tab();
        if tab.fallback_dismissed {
            return;
        }
        if let Some(page) = &tab.page
            && page.network.complete
            && page.info.noscript_redirect.is_none()
            && page.info.has_scripts
            && page.info.lines.is_empty()
            && page.info.regions.is_empty()
            && matches!(tab.url().scheme(), "https" | "http")
        {
            let opted_in = self
                .loader
                .script_origins
                .contains(&tab.url().origin().ascii_serialization());
            let message = if page.info.verification_form {
                "This site sent a JavaScript verification check. Tarnished could not complete it."
            } else if page.info.scripts_running {
                "No readable content appeared. This app may need unsupported web features."
            } else if opted_in {
                "This page did not run scripts. Site policy or the document type may prevent execution."
            } else {
                "No readable content appeared. This page may need JavaScript, which is off."
            };
            TopBottomPanel::top("empty-script-page")
                .frame(Frame::NONE.fill(STRIP).inner_margin(8))
                .show(ctx, |ui| {
                    ui.heading("The site returned no readable content");
                    ui.label(message);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Reload").clicked() {
                            self.reload();
                        }
                        if ui.button("Site protection").clicked() {
                            self.panel(Some(Panel::Protection));
                        }
                        if ui.button("Dismiss").clicked() {
                            self.current().fallback_dismissed = true;
                        }
                    });
                    self.fallback_search(ui);
                });
            return;
        }
        let Some(dest) = tab
            .page
            .as_ref()
            .and_then(|p| p.info.noscript_redirect.clone())
            .filter(|u| u.origin() == tab.url().origin() && loader::validate_web(u).is_ok())
        else {
            return;
        };
        let provider = self.profile.state.provider;
        let retry = tab
            .submitted_query
            .as_deref()
            .and_then(|s| provider.search(s).ok())
            .filter(|url| url.origin() != tab.url().origin() && url.as_str().len() <= 8192);
        let offer_search =
            retry.is_none() && tab.page.as_ref().is_some_and(|p| p.info.lines.len() <= 3);
        TopBottomPanel::top("script-fallback")
            .frame(
                Frame::NONE
                    .fill(HOVER)
                    .inner_margin(Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Scripts are off. This site offers an alternate page.");
                    if ui
                        .button("Follow site redirect")
                        .on_hover_text(dest.as_str())
                        .clicked()
                    {
                        self.navigate(dest);
                    }
                    if let Some(url) = retry
                        && ui
                            .button(format!("Search {} instead", provider.name()))
                            .on_hover_text("Send only the terms you typed to this search provider.")
                            .clicked()
                    {
                        self.navigate(url);
                    }
                    if ui.button("Dismiss").clicked() {
                        self.current().fallback_dismissed = true;
                    }
                });
                if offer_search {
                    self.fallback_search(ui);
                }
            });
    }
    fn content(&mut self, ui: &mut Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        if self.tab().home() {
            self.home(ui, r);
            return;
        }
        if let Some(failure) = &self.tab().error {
            let error = format!("{failure:#}");
            let scheme = self.tab().url().scheme();
            let file = scheme == "file";
            let web = matches!(scheme, "http" | "https");
            let (title, help) = page_error(scheme, failure, &error);
            let width = (r.width() - 32.).clamp(48., 510.);
            let origin = pos2(
                r.center().x - width / 2.,
                r.top() + ((r.height() - 240.) * 0.35).max(8.),
            );
            let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
                origin,
                pos2(origin.x + width, r.bottom()),
            )));
            ScrollArea::vertical().show(&mut child, |ui| {
                ui.heading(title);
                ui.add_space(8.);
                ui.label(help);
                ui.add_space(12.);
                ui.horizontal_wrapped(|ui| {
                    let retry = if error.starts_with("This tab was unloaded") {
                        "Reload"
                    } else {
                        "Try again"
                    };
                    if ui.button(retry).clicked() {
                        self.reload();
                    }
                    if file && ui.button("Open another file").clicked() {
                        self.panel(Some(Panel::Files));
                    }
                    if web && ui.button("Site protection").clicked() {
                        self.panel(Some(Panel::Protection));
                    }
                    if web && ui.button("Edit address").clicked() {
                        self.focus_bar = true;
                    }
                    if web
                        && (error.contains("offers a file"))
                        && ui.button("Download file instead…").clicked()
                    {
                        self.prepare_download(&self.tab().url().clone());
                    }
                    if error.contains("RAM budget") && ui.button("Settings").clicked() {
                        self.panel(Some(Panel::Settings));
                    }
                });
                if !error.starts_with("This tab was unloaded") && error != "Loading stopped." {
                    ui.add_space(8.);
                    ui.collapsing("Technical details", |ui| {
                        ui.label(&error);
                    });
                }
            });
            return;
        }
        if !self.tab().started() && !self.permit(crate::memory::PAGE, "Starting a renderer") {
            self.current().error = Some(anyhow::anyhow!(
                "Loading cancelled by the RAM budget. Change Settings or free memory and try again."
            ));
            return;
        }
        if let Some(view) = self.document_ui(ui, r) {
            let starting = !self.tab().started();
            self.tabs[self.active].request(&ctx, &self.loader, self.scripts, view);
            if starting && self.tab().started() {
                self.memory.reserved += crate::memory::PAGE;
            }
        }
    }
    fn document_ui(&mut self, ui: &mut Ui, r: Rect) -> Option<View> {
        let ctx = ui.ctx().clone();
        let response = ui.interact(r, ui.id().with("page"), Sense::click_and_drag());
        if response.clicked() {
            self.current().focus = None;
        }
        if response.hovered() && ui.input(|i| i.modifiers.command) {
            let delta = ui.input(|i| i.raw_scroll_delta.y);
            if delta != 0. {
                self.set_zoom(self.tab().zoom + delta.signum() * 0.1);
            }
        }
        let zoom = self.tab().zoom;
        let width = (r.width() / zoom).round().max(1.) as u32;
        let height = (r.height() / zoom).round().max(1.) as u32;
        let mut scroll = self.tab().offset();
        let p = ui.painter().with_clip_rect(r);
        let popup_closed = self.popup.is_none();
        let pane_focused = self.pane_focused && self.memory.warning.is_none();
        let tab = self.current();
        if let Some(page) = &tab.page {
            let total = page.info.content_height as f32;
            let max = (total - height as f32).max(0.);
            if response.hovered() && !ctx.input(|i| i.modifiers.command) {
                scroll -= ctx.input(|i| i.smooth_scroll_delta.y) / zoom;
            }
            if pane_focused && !ctx.wants_keyboard_input() {
                ctx.input(|i| {
                    for (key, delta) in [
                        (Key::PageDown, 0.87 * height as f32),
                        (Key::PageUp, -0.87 * height as f32),
                        (Key::ArrowDown, 48.),
                        (Key::ArrowUp, -48.),
                        (Key::Space, 0.87 * height as f32),
                    ] {
                        if i.key_pressed(key) {
                            scroll += delta;
                        }
                    }
                    if i.key_pressed(Key::Home) {
                        scroll = 0.;
                    }
                    if i.key_pressed(Key::End) {
                        scroll = max;
                    }
                });
            }
            let desired = scroll;
            let pending = !page.network.complete;
            scroll = scroll.clamp(0., max);
            let displayed = Rect::from_min_size(
                r.min + vec2(0., (page.view.scroll as f32 - scroll) * zoom),
                vec2(page.view.width as f32, page.view.height as f32) * zoom,
            );
            p.image(page.texture.id(), displayed, uv(), WHITE);
            tab.reading
                .interact(&page.info, &response, &p, zoom, scroll, pane_focused);
            if max > 0. {
                let track = Rect::from_min_max(r.right_top() - vec2(12., 0.), r.right_bottom());
                let handle = (track.height() * (height as f32 / total))
                    .max(28.)
                    .min(track.height());
                let range = (track.height() - handle).max(1.);
                let bar = ui.interact(track, ui.id().with("scrollbar"), Sense::click_and_drag());
                if (bar.dragged() || bar.clicked())
                    && let Some(pos) = bar.interact_pointer_pos()
                {
                    scroll = ((pos.y - track.top() - handle * 0.5) / range).clamp(0., 1.) * max;
                }
                let size = if bar.hovered() || bar.dragged() {
                    9.
                } else {
                    6.
                };
                p.rect_filled(
                    Rect::from_min_size(
                        pos2(
                            track.right() - size - 2.,
                            track.top() + range * scroll / max,
                        ),
                        vec2(size, handle),
                    ),
                    6,
                    if page.view.theme == tarnish_engine::PageTheme::Dark {
                        Color32::from_white_alpha(125)
                    } else {
                        Color32::from_black_alpha(90)
                    },
                );
            }
            if let Some(query) = &mut tab.form {
                if page.info.searches.get(query.index).is_none() {
                    tab.form = None;
                } else if query.show(
                    ui,
                    &page.info,
                    r,
                    zoom,
                    scroll,
                    page.view.theme == tarnish_engine::PageTheme::Dark,
                ) {
                    let index = query.index;
                    self.submit_query(&ctx, index, None);
                    return None;
                }
            }
            let focused = tab.focus.and_then(|index| page.info.regions.get(index));
            if let Some(region) = focused {
                let [left, top, width, height] = region.rect;
                let bounds = Rect::from_min_size(
                    r.min + vec2(left, top - scroll) * zoom,
                    vec2(width, height) * zoom,
                );
                p.rect_stroke(
                    bounds.expand(2.),
                    3,
                    Stroke::new(2_f32, ACCENT),
                    StrokeKind::Outside,
                );
            }
            let activate = pane_focused
                && focused.is_some()
                && popup_closed
                && !ctx.wants_keyboard_input()
                && ctx.input(|i| i.key_pressed(Key::Enter));
            let hit = response.hover_pos().and_then(|pt| {
                let point = (pt - r.min) / zoom;
                page.info.hit(point.x, point.y + scroll).cloned()
            });
            if hit.is_some() {
                ctx.set_cursor_icon(if matches!(hit, Some(Action::Search(_))) {
                    CursorIcon::Text
                } else {
                    CursorIcon::PointingHand
                });
            }
            let target = if activate {
                focused.map(|r| r.action.clone())
            } else {
                hit
            };
            if response.secondary_clicked() {
                tab.context_link = match &target {
                    Some(Action::Follow(url) | Action::Download(url)) => Some(url.clone()),
                    _ => None,
                };
            }
            let menu_target = tab.context_link.clone();
            if let Some(action) = target {
                if let Action::Follow(url) | Action::Download(url) = &action {
                    let msg = shortened(url.as_str(), (r.width() / 8.) as usize);
                    let galley = p.layout_no_wrap(msg, font(12.5), INK);
                    let rect = Rect::from_min_size(
                        r.left_bottom() - vec2(0., 26.),
                        vec2(galley.size().x + 20., 26.),
                    );
                    p.rect_filled(rect, 3, STRIP);
                    p.galley(rect.min + vec2(10., 5.), galley, INK);
                }
                if activate || response.clicked() || response.middle_clicked() {
                    match action {
                        Action::Click(key) => {
                            if self.permit(16 * crate::memory::MIB, "Running a page action") {
                                self.current().click(key);
                            }
                        }
                        Action::Download(url) => {
                            if url.origin() == self.tab().url().origin()
                                && loader::validate_web(&url).is_ok()
                            {
                                self.prepare_download(&url);
                            }
                        }
                        Action::Search(index) => {
                            if let Some(form) = self
                                .tab()
                                .page
                                .as_ref()
                                .and_then(|p| p.info.searches.get(index))
                                .cloned()
                            {
                                self.current().form =
                                    crate::form::Search::new(self.tab().url(), index, form);
                                self.current().focus = None;
                                ctx.request_repaint();
                            }
                        }
                        Action::Submit(index, button) => {
                            self.submit_query(&ctx, index, Some(button));
                            return None;
                        }
                        Action::Follow(url) if loader::allow_link(self.tab().url(), &url) => {
                            if response.middle_clicked() || ctx.input(|i| i.modifiers.command) {
                                self.create(url);
                            } else {
                                self.navigate(url);
                            }
                            ctx.request_repaint();
                            return None;
                        }
                        Action::Follow(_) => self.notify(&ctx, "This page can’t open that address"),
                    }
                }
            }
            let target = menu_target;
            let address = self.tab().url().clone();
            let current_index = self.active;
            response.context_menu(|ui| {
                if let Some(page) = &self.tab().page {
                    let selection = self.tab().reading.selected(&page.info);
                    if !selection.is_empty() && ui.button("Copy selection").clicked() {
                        ctx.copy_text(selection);
                        ui.close();
                    }
                }
                if let Some(url) = &target
                    && loader::allow_link(&address, url)
                {
                    if ui.button("Open in new tab").clicked() {
                        self.create(url.clone());
                        ui.close();
                    }
                    if ui.button("Open in new window").clicked() {
                        self.new_window(url.clone());
                        ui.close();
                    }
                    if ui.button("Split link in new tab").clicked() {
                        self.split_link(&ctx, url.clone());
                        ui.close();
                    }
                    if ui.button("Copy link address").clicked() {
                        ctx.copy_text(url.to_string());
                        ui.close();
                    }
                    if matches!(url.scheme(), "http" | "https")
                        && ui.button("Download link…").clicked()
                    {
                        self.prepare_download(url);
                        ui.close();
                    }
                    ui.separator();
                }
                if ui.button("Copy page address").clicked() {
                    ctx.copy_text(address.to_string());
                    ui.close();
                }
                if ui.button("Reload").clicked() {
                    self.reload();
                    ui.close();
                }
                if ui.button("Site protection").clicked() {
                    self.panel(Some(Panel::Protection));
                    ui.close();
                }
            });
            if self.active != current_index || self.tab().page.is_none() {
                return None;
            }
            self.current().scroll(if pending && desired > max {
                desired
            } else {
                scroll
            });
        } else {
            ui.place(
                centered(r.center(), 32., 32.),
                Spinner::new().color(ACCENT).size(28.),
            );
        }
        let view = View {
            reader: self.tab().reader,
            theme: self.profile.state.theme,
            width,
            height,
            scroll: scroll.round() as u32,
            scale: (zoom * ctx.pixels_per_point()).clamp(0.25, 6.),
        };
        Some(view)
    }
    fn inspector(&mut self, ctx: &Context) {
        let content = |ui: &mut Ui| {
            let short = compact_panel(ctx) || ui.available_height() < 390.;
            let latest = self.tab().page.as_ref().and_then(|page| {
                (self.tab().url().as_str() == TOUR)
                    .then(|| {
                        page.info
                            .elements
                            .iter()
                            .rposition(|el| el.id.starts_with("line-"))
                    })
                    .flatten()
            });
            let mut jump = false;
            ui.horizontal_wrapped(|ui| {
                if short {
                    ui.selectable_value(&mut self.console_view, false, "Elements");
                    ui.selectable_value(&mut self.console_view, true, "Console");
                } else {
                    ui.heading("Inspector");
                }
                if latest.is_some()
                    && ui
                        .button("Latest")
                        .on_hover_text("Show the last paragraph added")
                        .clicked()
                {
                    self.console_view = false;
                    jump = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        self.inspect = false;
                    }
                });
            });
            ui.separator();
            let Some(page) = &self.tab().page else {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Open a page to inspect it.");
                    if ui.button("Open sample page").clicked() {
                        self.open(ctx, TOUR);
                    }
                });
                return;
            };
            if !short {
                ui.weak(format!(
                    "{} × {} CSS pixels",
                    page.view.width, page.view.height
                ));
                ui.add_space(6.);
                ui.label(RichText::new("Console").strong());
            }
            if !short || self.console_view {
                ScrollArea::vertical()
                    .id_salt(("log", self.active))
                    .auto_shrink([false, !short])
                    .max_height(if short { ui.available_height() } else { 126. })
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if page.info.console.is_empty() {
                            ui.weak("No messages");
                        }
                        for line in &page.info.console {
                            ui.monospace(line);
                        }
                    });
                if short {
                    return;
                }
                ui.separator();
                ui.label(RichText::new("Elements").strong());
            }
            let key = ui.id().with(("latest", self.active));
            let changed = ui.data_mut(|data| {
                let old = data.get_temp::<Option<usize>>(key);
                data.insert_temp(key, latest);
                old != Some(latest)
            });
            ScrollArea::vertical()
                .id_salt(("elements", self.active))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, el) in page.info.elements.iter().enumerate() {
                        let id = if el.id.is_empty() {
                            String::new()
                        } else {
                            format!("#{}", el.id)
                        };
                        let title = format!(
                            "{}<{}{}> {}",
                            " ".repeat(el.depth.min(10)),
                            el.tag,
                            id,
                            shortened(&el.text, 24)
                        );
                        let mut label = RichText::new(title).monospace().color(INK);
                        if Some(i) == latest {
                            label = label.background_color(HOVER).color(ACCENT).strong();
                        }
                        let row =
                            CollapsingHeader::new(label)
                                .id_salt((self.active, i))
                                .show(ui, |ui| {
                                    ui.label(&el.style);
                                    ui.weak(format!("Role  {}", el.role));
                                    if !el.label.is_empty() {
                                        ui.label(&el.label);
                                    }
                                });
                        if Some(i) == latest && (jump || changed) {
                            row.header_response.scroll_to_me(Some(Align::Center));
                        }
                    }
                });
        };
        if compact_panel(ctx) {
            let limit = (ctx.available_rect().height() * 0.55).max(100.);
            TopBottomPanel::bottom("inspector-bottom")
                .resizable(true)
                .default_height(limit.min(230.))
                .height_range(100.0..=limit)
                .frame(panel_frame())
                .show(ctx, content);
        } else {
            SidePanel::right("inspector")
                .default_width(365.)
                .width_range(270.0..=(ctx.content_rect().width() - 340.).min(600.))
                .frame(panel_frame())
                .show(ctx, content);
        }
    }
    fn menu(&mut self, ctx: &Context) {
        let Some(kind) = self.popup else { return };
        let screen = ctx.content_rect();
        let x = if kind == PopupKind::Privacy {
            screen.left() + 145.
        } else {
            screen.right() - 290.
        };
        let region = Area::new(Id::new(("menu", kind as u8)))
            .default_height(screen.height() - 100.)
            .order(Order::Foreground)
            .fixed_pos(pos2(x, 88.))
            .show(ctx, |ui| {
                egui_frame(ui, |ui| {
                    ui.set_width(254.);
                    ui.set_max_height((screen.height() - 122.).max(80.));
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.spacing_mut().button_padding = vec2(8., 7.);
                    ui.spacing_mut().scroll.floating = false;
                    let item = |ui: &mut Ui, name: &str, key: &str| command(ui, name, key, None);
                    ScrollArea::vertical()
                        .max_height((screen.height() - 120.).max(80.))
                        .scroll_bar_visibility(scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                        .show(ui, |ui| match kind {
                            PopupKind::Split => self.split_menu(ui),
                            PopupKind::Tabs => {
                                ui.strong("All tabs");
                                for i in 0..self.tabs.len() {
                                    if ui
                                        .selectable_label(
                                            self.active == i,
                                            format!(
                                                "{}   {}",
                                                i + 1,
                                                shortened(self.tabs[i].title(), 28)
                                            ),
                                        )
                                        .clicked()
                                    {
                                        self.active = i;
                                        self.popup = None;
                                    }
                                }
                            }
                            PopupKind::Menu => {
                                if !ui.is_sizing_pass() && std::mem::take(&mut self.focus_menu) {
                                    ui.memory_mut(|m| m.request_focus(ui.next_auto_id()));
                                }
                                if item(ui, "New tab", "Ctrl+T") {
                                    self.create(Url::parse(HOME).unwrap());
                                }
                                if item(ui, "New window", "Ctrl+N") {
                                    self.new_window(Url::parse(HOME).unwrap());
                                }
                                if item(ui, "New private window", "Ctrl+Shift+N") {
                                    self.private_window(ctx);
                                }
                                ui.separator();
                                if item(ui, "Open file", "Ctrl+O") {
                                    self.panel(Some(Panel::Files));
                                }
                                if self.tab().page.is_some() {
                                    if item(ui, "Print to PDF", "Ctrl+P") {
                                        self.panel(Some(Panel::Print));
                                    }
                                    if item(ui, "Find in page", "Ctrl+F") {
                                        self.popup = None;
                                        self.current().reading.open = true;
                                        self.current().reading.focus = true;
                                    }
                                    if item(
                                        ui,
                                        if self.tab().reader {
                                            "Exit reader view"
                                        } else {
                                            "Reader view"
                                        },
                                        "F9",
                                    ) {
                                        self.toggle_reader(ctx);
                                    }
                                }
                                ui.horizontal(|ui| {
                                    ui.add_space(6.);
                                    ui.label("Zoom");
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.button("+").clicked() {
                                            self.set_zoom(self.tab().zoom + 0.1);
                                        }
                                        if ui
                                            .button(format!("{:.0}%", self.tab().zoom * 100.))
                                            .on_hover_text("Reset zoom")
                                            .clicked()
                                        {
                                            self.set_zoom(1.);
                                        }
                                        if ui.button("−").clicked() {
                                            self.set_zoom(self.tab().zoom - 0.1);
                                        }
                                    });
                                });
                                if screen.width() < 705.
                                    && item(
                                        ui,
                                        if self.profile.state.theme
                                            == tarnish_engine::PageTheme::Dark
                                        {
                                            "Use light pages"
                                        } else {
                                            "Use dark pages"
                                        },
                                        "",
                                    )
                                {
                                    self.toggle_theme();
                                    self.popup = None;
                                }
                                ui.separator();
                                for (label, shortcut, panel) in [
                                    ("History", "Ctrl+H", Panel::History),
                                    ("Bookmarks", "Ctrl+Shift+B", Panel::Bookmarks),
                                    ("Downloads", "Ctrl+J", Panel::Downloads),
                                    ("Passwords", "Ctrl+Shift+P", Panel::Passwords),
                                    ("Site protection", "", Panel::Protection),
                                    ("Extensions", "", Panel::Extensions),
                                    ("Settings", "Ctrl+,", Panel::Settings),
                                ] {
                                    if panel == Panel::Protection {
                                        ui.separator();
                                    }
                                    if item(ui, label, shortcut) {
                                        self.panel(Some(panel));
                                    }
                                }
                                ui.separator();
                                if item(ui, "Inspector", "F12") {
                                    self.toggle_inspector();
                                }
                            }
                            PopupKind::Privacy => {
                                ui.strong("Page information");
                                ui.separator();
                                ui.label(match self.tab().url().scheme() {
                                    "https" if self.tab().page.is_some() => "Connected over HTTPS",
                                    "https" => "HTTPS page unavailable",
                                    "http" => "Unencrypted HTTP",
                                    "file" => "Local file",
                                    _ => "Built into Tarnished",
                                });
                                ui.label(
                                    if self
                                        .tab()
                                        .page
                                        .as_ref()
                                        .is_some_and(|p| p.info.scripts_running)
                                    {
                                        "Limited JavaScript active"
                                    } else {
                                        "Scripts inactive"
                                    },
                                );
                                ui.label(if self.loader.cookies {
                                    "Session cookies enabled"
                                } else {
                                    "Cookies disabled"
                                });
                                if ui.button("View protection and requests").clicked() {
                                    self.panel(Some(Panel::Protection));
                                }
                                ui.separator();
                                ui.label("Experimental renderer. Only open trusted pages.");
                            }
                        });
                })
            });
        if ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| p.y > 94. && !region.response.rect.contains(p))
        }) {
            self.popup = None;
        }
    }
}
fn egui_frame(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    Frame::popup(ui.style())
        .fill(SURFACE)
        .corner_radius(5)
        .inner_margin(12)
        .show(ui, f);
}
impl Browser {
    fn draw(&mut self, ctx: &Context) {
        #[cfg(feature = "capture-ui")]
        if ctx.cumulative_pass_nr() == 0 && std::env::var("TARNISH_CAPTURE").is_ok() {
            self.panel(match std::env::var("TARNISH_PANEL").as_deref() {
                Ok("downloads") => Some(Panel::Downloads),
                Ok("protection") => Some(Panel::Protection),
                Ok("settings") => Some(Panel::Settings),
                Ok("extensions") => Some(Panel::Extensions),
                _ => None,
            });
        }
        #[cfg(feature = "capture-ui")]
        if ctx.cumulative_pass_nr() == 0
            && !self.profile.persistent()
            && std::env::var("TARNISH_CAPTURE").is_ok()
            && std::env::var("TARNISH_PANEL").as_deref() == Ok("split")
        {
            self.profile.state.theme = tarnish_engine::PageTheme::Dark;
            self.split_link(ctx, Url::parse(TOUR).unwrap());
        }
        self.tick(ctx);
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.downloads.active()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm_quit = true;
        }
        if !self.confirm_quit && self.confirm_unload.is_none() && self.memory.warning.is_none() {
            self.shortcuts(ctx);
            if let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            {
                self.open_file(&path, ctx);
            }
        }
        TopBottomPanel::top("navigation")
            .exact_height(94.)
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let mut r = ui.max_rect();
                r.max.y = r.top() + 42.;
                self.strip(ui, r);
                r.min.y = r.max.y;
                r.max.y += 52.;
                self.toolbar(ui, r);
            });
        let tab = self.current();
        if let Some(page) = &tab.page
            && let Some(scroll) = tab.reading.find_bar(ctx, &page.info)
        {
            tab.scroll(scroll);
        }
        self.script_fallback(ctx);
        let covered = self.panel.is_some() && compact_panel(ctx);
        self.library(ctx);
        if self.inspect {
            self.inspector(ctx);
        }
        if !covered {
            CentralPanel::default()
                .frame(Frame::NONE.fill(BASE))
                .show(ctx, |ui| self.workspace(ui, ui.max_rect()));
        }
        self.menu(ctx);
        self.memory_popup(ctx);
        if let Some(index) = self.confirm_unload {
            let result = Modal::new(Id::new("unload-edits")).show(ctx, |ui| {
                ui.set_width(340.);
                ui.add_space(6.);
                ui.heading("Discard edits and unload?");
                ui.add_space(4.);
                ui.label(format!(
                    "Unloading “{}” will erase your unsaved changes. The tab will stay open.",
                    shortened(self.tabs[index].title(), 50)
                ));
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.confirm_unload = None;
                    }
                    if ui.button("Discard edits and unload").clicked() {
                        self.tabs[index].unload();
                        self.confirm_unload = None;
                    }
                });
            });
            if result.should_close() {
                self.confirm_unload = None;
            }
        }
        if self.confirm_quit {
            let popup = Modal::new(Id::new("quit-active")).show(ctx, |ui| {
                ui.set_max_width(360.);
                ui.heading("Downloads are in progress");
                ui.label("Closing Tarnished cancels unfinished transfers. Retries start over.");
                ui.add_space(8.);
                ui.horizontal(|ui| {
                    if ui.button("Keep downloading").clicked() {
                        self.confirm_quit = false;
                    }
                    if ui.button("Cancel transfers and quit").clicked() {
                        self.quitting = true;
                        for transfer in &self.downloads.items {
                            transfer.cancel();
                        }
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            });
            if popup.should_close() {
                self.confirm_quit = false;
            }
        }
        if let Some((text, until)) = &self.message
            && ctx.input(|i| i.time) < *until
        {
            Area::new(Id::new("message"))
                .anchor(Align2::CENTER_BOTTOM, [0., -28.])
                .order(Order::Tooltip)
                .show(ctx, |ui| {
                    Frame::NONE
                        .fill(INK)
                        .inner_margin(12)
                        .corner_radius(4)
                        .show(ui, |ui| {
                            ui.colored_label(BASE, text);
                        });
                });
        }
        #[cfg(feature = "capture-ui")]
        if self.panel != Some(Panel::Passwords)
            && let Ok(path) = std::env::var("TARNISH_CAPTURE")
        {
            if let Some(image) = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            }) {
                let bytes: Vec<_> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                image::save_buffer(
                    path,
                    &bytes,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else if !self.tabs.iter().any(|t| t.started() && t.loading())
                && !self.tab().loading()
                && ctx.cumulative_pass_nr() > 3
            {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint();
        }
        ctx.send_viewport_cmd(ViewportCommand::Title(format!(
            "{} — Tarnished{}",
            shortened(self.tab().title(), 80),
            if self.profile.persistent() {
                ""
            } else {
                "  ·  Private"
            }
        )));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn input(ctx: &Context, app: &mut Browser, events: Vec<Event>) {
        let input = RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.shortcuts(ctx);
            CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                app.strip(ui, Rect::from_min_size(Pos2::ZERO, vec2(900., 42.)));
                app.toolbar(ui, Rect::from_min_size(pos2(0., 42.), vec2(900., 52.)));
                if app.tab().home() {
                    app.home(ui, Rect::from_min_max(pos2(0., 94.), pos2(900., 700.)));
                } else if app.tab().page.is_some() {
                    app.document_ui(ui, Rect::from_min_max(pos2(0., 94.), pos2(900., 700.)));
                }
            });
            app.menu(ctx);
        });
    }
    fn click(ctx: &Context, app: &mut Browser, pos: Pos2) {
        for pressed in [true, false] {
            input(
                ctx,
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    }
    #[test]
    fn typing_replaces_a_previous_video_query_and_enter_navigates() {
        let ctx = Context::default();
        let origin = Url::parse("https://www.youtube.com/results?search_query=previous").unwrap();
        let mut app = Browser::new(&ctx, Loader::new().unwrap(), origin.clone(), false);
        let mut document =
            tarnish_engine::Engine::parse(origin, "<ytd-app><div id=search-input></div></ytd-app>");
        document.load(Default::default(), false);
        let view = View::new(900, 606);
        let info = document.layout(view);
        let [x, y, w, h] = info
            .regions
            .iter()
            .find(|r| r.action == Action::Search(0))
            .unwrap()
            .rect;
        app.current().page = Some(crate::tab::Page {
            view,
            texture: ctx.load_texture(
                "search",
                ColorImage::filled([1, 1], WHITE),
                TextureOptions::default(),
            ),
            info: std::sync::Arc::new(
                serde_json::from_value(serde_json::to_value(info).unwrap()).unwrap(),
            ),
            network: Default::default(),
        });
        input(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, pos2(x + w / 2., 94. + y + h / 2.));
        input(&ctx, &mut app, vec![]);
        input(&ctx, &mut app, vec![Event::Text("new topic".into())]);
        input(&ctx, &mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(
            app.tab().url().as_str(),
            "https://www.youtube.com/results?search_query=new+topic"
        );
    }
    #[test]
    fn typing_in_page_submits_default_or_clicked_button() {
        let ctx = Context::default();
        let origin = Url::parse("https://example.org/").unwrap();
        let mut app = Browser::new(&ctx, Loader::new().unwrap(), origin.clone(), false);
        let mut document = tarnish_engine::Engine::parse(
            origin.clone(),
            r#"
            <center><form action="/search">
            <input type=hidden name=lang value=en>
            <input name=q maxlength=8><br>
            <input type=submit name=first value="Search">
            <input type=submit name=other value="More results">
            <input type=hidden name=last value=ok>
            </form></center>"#,
        );
        document.load(Default::default(), false);
        let view = View::new(720, 485);
        let info = std::sync::Arc::new(
            serde_json::from_value::<tarnish_engine::PageInfo>(
                serde_json::to_value(document.layout(view)).unwrap(),
            )
            .unwrap(),
        );
        let position = |action: Action| {
            let [x, y, w, h] = info
                .regions
                .iter()
                .find(|region| region.action == action)
                .unwrap()
                .rect;
            pos2((x + w / 2.) * 1.25, 94. + (y + h / 2.) * 1.25)
        };
        for (button, expected) in [
            (None, "first=Search"),
            (Some(2), "first=Search"),
            (Some(3), "other=More+results"),
        ] {
            let mut tab = Tab::new(origin.clone());
            tab.zoom = 1.25;
            tab.page = Some(crate::tab::Page {
                view,
                texture: ctx.load_texture(
                    "fixture",
                    ColorImage::filled([1, 1], WHITE),
                    TextureOptions::default(),
                ),
                info: info.clone(),
                network: Default::default(),
            });
            app.tabs[0] = tab;
            input(&ctx, &mut app, vec![]);
            click(&ctx, &mut app, position(Action::Search(0)));
            input(&ctx, &mut app, vec![]);
            assert!(app.tab().form.is_some());
            assert!(!app.tab().has_edits());
            input(&ctx, &mut app, vec![Event::Text("a & b 123".into())]);
            assert!(app.tab().has_edits());
            app.request_unload(0);
            assert_eq!(app.confirm_unload.take(), Some(0));
            assert!(app.tab().page.is_some());
            if let Some(id) = button {
                click(&ctx, &mut app, position(Action::Submit(0, id)));
            } else {
                input(&ctx, &mut app, vec![key(Key::Enter, Modifiers::NONE)]);
            }
            assert_eq!(
                app.tab().url().as_str(),
                format!("https://example.org/search?lang=en&q=a+%26+b+12&{expected}&last=ok")
            );
            assert!(app.tab().form.is_none());
            assert_eq!(app.tab().submitted_query.as_deref(), Some("a & b 12"));
            app.current().reload();
            assert!(app.tab().submitted_query.is_none());
        }
    }

    #[test]
    fn home_accepts_typing_and_unload_protects_drafts() {
        let ctx = Context::default();
        let mut app = Browser::new(
            &ctx,
            Loader::new().unwrap(),
            Url::parse(HOME).unwrap(),
            false,
        );
        input(&ctx, &mut app, vec![]);
        input(&ctx, &mut app, vec![Event::Text(TOUR.into())]);
        assert_eq!(app.tab().edit, TOUR);
        input(&ctx, &mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(app.tab().url().as_str(), TOUR);
        app.current().edit = "draft".into();
        app.request_unload(0);
        assert_eq!(app.confirm_unload.take(), Some(0));
        assert_eq!(app.tab().edit, "draft");
        app.current().reset_edit();
        app.request_unload(0);
        assert!(app.confirm_unload.is_none());
        assert!(
            app.tab()
                .error
                .as_ref()
                .unwrap()
                .to_string()
                .contains("unloaded")
        );
    }
    #[test]
    fn network_recovery_follows_the_cause_below_request_context() {
        let failure = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::TimedOut))
            .context("Request failed");
        assert_eq!(
            page_error("https", &failure, &format!("{failure:#}")).0,
            "Connection timed out"
        );
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        drop(listener);
        let failure = Loader::new().unwrap().open(url, false).err().unwrap();
        assert_eq!(
            page_error("http", &failure, &format!("{failure:#}")).0,
            "Couldn’t connect to this site"
        );
    }

    #[test]
    fn local_results_preserve_typed_input_and_require_explicit_selection() {
        let ctx = Context::default();
        let mut app = Browser::new(
            &ctx,
            Loader::new().unwrap(),
            Url::parse(HOME).unwrap(),
            false,
        );
        let url = Url::parse("https://example.org/reader").unwrap();
        app.profile
            .state
            .bookmarks
            .push((url.clone(), "Book shelf".into()));
        app.profile
            .visit(Url::parse("https://example.net/book").unwrap(), "Private");
        input(&ctx, &mut app, vec![]);
        input(&ctx, &mut app, vec![Event::Text("book".into())]);
        assert_eq!(app.suggestions.matches.len(), 1);
        input(&ctx, &mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(app.suggestions.matches.is_empty());
        assert_eq!(app.tab().edit, "book");
        input(&ctx, &mut app, vec![Event::Text(" s".into())]);
        input(&ctx, &mut app, vec![key(Key::ArrowDown, Modifiers::NONE)]);
        input(&ctx, &mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(app.tab().url(), &url);
    }

    #[test]
    fn address_entry_tabs_bookmarks_and_navigation() {
        let ctx = Context::default();
        let mut app = Browser::new(
            &ctx,
            Loader::new().unwrap(),
            Url::parse(HOME).unwrap(),
            false,
        );
        input(&ctx, &mut app, vec![]);
        input(&ctx, &mut app, vec![key(Key::L, Modifiers::COMMAND)]);
        input(&ctx, &mut app, vec![Event::Text(TOUR.into())]);
        input(&ctx, &mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(app.tab().url().as_str(), TOUR);
        input(&ctx, &mut app, vec![key(Key::D, Modifiers::COMMAND)]);
        assert_eq!(app.profile.state.bookmarks.len(), 1);
        input(&ctx, &mut app, vec![key(Key::T, Modifiers::COMMAND)]);
        assert!(app.tab().home());
        assert_eq!(app.tabs.len(), 2);
        input(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, pos2(125., 24.));
        assert_eq!(app.tab().url().as_str(), TOUR);
        click(&ctx, &mut app, pos2(24., 68.));
        assert!(app.tab().home());
        input(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, pos2(240., 481.));
        assert!(app.panel == Some(Panel::Bookmarks));
    }
    #[test]
    fn split_shortcuts_and_theme_button_use_real_input() {
        let ctx = Context::default();
        let mut app = Browser::new(
            &ctx,
            Loader::new().unwrap(),
            Url::parse(HOME).unwrap(),
            false,
        );
        input(&ctx, &mut app, vec![]);
        input(&ctx, &mut app, vec![key(Key::T, Modifiers::COMMAND)]);
        let split = Modifiers::COMMAND | Modifiers::ALT;
        input(&ctx, &mut app, vec![key(Key::H, split)]);
        assert_eq!(app.splits.len(), 1);
        assert!(app.panel.is_none());
        input(&ctx, &mut app, vec![key(Key::U, split)]);
        assert!(app.splits.is_empty());
        app.profile.state.split_keys[1] = 'B';
        input(&ctx, &mut app, vec![key(Key::B, split)]);
        assert!(matches!(
            app.splits[0],
            split::Tree::Pair { across: false, .. }
        ));
        assert_eq!(app.profile.state.theme, tarnish_engine::PageTheme::Original);
        click(&ctx, &mut app, pos2(731., 68.));
        assert_eq!(app.profile.state.theme, tarnish_engine::PageTheme::Dark);
        input(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, pos2(731., 68.));
        assert_eq!(app.profile.state.theme, tarnish_engine::PageTheme::Light);
        input(&ctx, &mut app, vec![key(Key::N, Modifiers::COMMAND)]);
        assert_eq!(app.spawn_window.as_ref().unwrap().as_str(), HOME);
    }
    #[test]
    fn drag_tab_into_page_resize_and_detach() {
        let ctx = Context::default();
        let mut app = Browser::new(
            &ctx,
            Loader::new().unwrap(),
            Url::parse(HOME).unwrap(),
            false,
        );
        app.create(Url::parse(HOME).unwrap());
        let frame = |app: &mut Browser, pos: Pos2, pressed: Option<bool>| {
            let mut events = vec![Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            let _ = ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                    ..Default::default()
                },
                |ctx| app.draw(ctx),
            );
        };
        let start = pos2(110., 25.);
        let end = pos2(65., 365.);
        frame(&mut app, start, None);
        frame(&mut app, start, Some(true));
        frame(&mut app, end, None);
        frame(&mut app, end, Some(false));
        assert_eq!(app.splits.len(), 1);
        assert_eq!(app.splits[0].members(), [0, 1]);
        let bar = pos2(450., 400.);
        frame(&mut app, bar, None);
        frame(&mut app, bar, Some(true));
        frame(&mut app, pos2(360., 400.), None);
        frame(&mut app, pos2(360., 400.), Some(false));
        assert!(
            matches!(app.splits[0],split::Tree::Pair{fraction,..} if (fraction-0.4).abs()<0.01)
        );
        let detach = pos2(885., 107.);
        frame(&mut app, detach, None);
        frame(&mut app, detach, Some(true));
        frame(&mut app, detach, Some(false));
        assert!(app.splits.is_empty());
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active, 1);
    }
}
