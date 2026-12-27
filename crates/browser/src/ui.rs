mod library;
mod passwords;
use crate::{
    downloads::Downloads,
    profile::{Profile, SavedTab},
};
use crate::{
    horizon,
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
            .with_title("Tarnish")
            .with_app_id("tarnish")
            .with_inner_size([1240., 850.])
            .with_min_inner_size([480., 380.]),
        ..Default::default()
    };
    eframe::run_native(
        "Tarnish",
        options,
        Box::new(move |cc| {
            Ok(Box::new(
                Browser::new(&cc.egui_ctx, loader, url, scripts)
                    .with_profile(Profile::open(private), restore),
            ))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Could not open Tarnish: {e}"))
}

#[derive(Clone, Copy, PartialEq)]
enum PopupKind {
    Menu,
    Privacy,
}
struct Browser {
    loader: Loader,
    scripts: bool,
    tabs: Vec<Tab>,
    active: usize,
    wallpaper: TextureHandle,
    profile: Profile,
    passwords: passwords::Passwords,
    downloads: Downloads,
    panel: Option<Panel>,
    library_filter: String,
    closed: Vec<SavedTab>,
    last_save: std::time::Instant,
    confirm_quit: bool,
    quitting: bool,
    inspect: bool,
    focus_bar: bool,
    popup: Option<PopupKind>,
    message: Option<(String, f64)>,
}
const WHITE: Color32 = Color32::WHITE;
const MUTED: Color32 = Color32::from_rgb(73, 94, 104);
const STRIP: Color32 = Color32::from_rgb(229, 236, 237);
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
fn text_field(
    ui: &mut Ui,
    r: Rect,
    id: Id,
    value: &mut String,
    placeholder: &str,
    focus: bool,
    sz: f32,
) -> bool {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(r)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let mut output = TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .margin(0)
        .font(font(sz))
        .text_color(INK)
        .hint_text(RichText::new(placeholder).color(MUTED))
        .desired_width(r.width())
        .show(&mut child);
    if focus || output.response.gained_focus() {
        output.response.request_focus();
        output
            .state
            .cursor
            .set_char_range(Some(text::CCursorRange::select_all(&output.galley)));
        output.state.store(ui.ctx(), id);
    }
    output.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}
impl Browser {
    fn private_window(&mut self, ctx: &Context) {
        let result = std::env::current_exe()
            .and_then(|path| std::process::Command::new(path).arg("--private").spawn());
        if result.is_err() {
            self.notify(ctx, "Could not open a private window");
        }
        self.popup = None;
    }
    fn new(ctx: &Context, loader: Loader, url: Url, scripts: bool) -> Self {
        ctx.set_visuals(Visuals::light());
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "Grenze".into(),
            FontData::from_static(include_bytes!("../../../assets/type/GrenzeGotisch.ttf")).into(),
        );
        fonts
            .families
            .insert(FontFamily::Name("Grenze".into()), vec!["Grenze".into()]);
        ctx.set_fonts(fonts);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let scene = horizon::draw();
        let img = ColorImage::from_rgba_premultiplied(
            [scene.width() as usize, scene.height() as usize],
            scene.data(),
        );
        let wallpaper = ctx.load_texture("Horizon", img, TextureOptions::LINEAR);
        Self {
            loader,
            scripts,
            tabs: vec![Tab::new(url)],
            active: 0,
            wallpaper,
            profile: Profile::private(),
            passwords: Default::default(),
            downloads: Default::default(),
            panel: None,
            library_filter: String::new(),
            closed: vec![],
            last_save: std::time::Instant::now(),
            confirm_quit: false,
            quitting: false,
            inspect: false,
            focus_bar: false,
            popup: None,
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
                self.current().navigate(url);
                self.popup = None;
            }
            Err(e) => self.notify(ctx, e.to_string()),
        }
    }
    fn create(&mut self, url: Url) {
        let mut tab = Tab::new(url);
        tab.zoom = self.profile.state.zoom;
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        self.focus_bar = self.tab().home();
        self.popup = None;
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
    }
    fn toggle_reader(&mut self, ctx: &Context) {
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
        if key(shift, Key::T) {
            if let Some(tab) = self.closed.pop() {
                self.tabs.push(Tab::restore(&tab));
                self.active = self.tabs.len() - 1;
            }
        } else if key(cmd, Key::T) {
            self.create(Url::parse(HOME).unwrap());
        }
        if key(cmd, Key::W) {
            self.close(ctx, self.active);
        }
        if self.tab().page.is_some() && self.popup.is_none() && !ctx.wants_keyboard_input() {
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
        }
        if key(cmd, Key::Comma) {
            self.toggle_panel(Panel::Settings);
        }
        if key(shift, Key::N) {
            self.private_window(ctx);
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
            self.focus_bar = true;
        }
        if key(cmd, Key::R) || key(Modifiers::NONE, Key::F5) {
            self.current().reload();
        }
        if key(Modifiers::ALT, Key::ArrowLeft) {
            self.current().go(-1);
        }
        if key(Modifiers::ALT, Key::ArrowRight) {
            self.current().go(1);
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
            let next = !self.inspect;
            self.panel(None);
            self.inspect = next;
        }
        if key(cmd, Key::Plus) || key(cmd, Key::Equals) {
            self.current().zoom = (self.tab().zoom + 0.1).min(2.5);
        }
        if key(cmd, Key::Minus) {
            self.current().zoom = (self.tab().zoom - 0.1).max(0.5);
        }
        if key(cmd, Key::Num0) {
            self.current().zoom = 1.;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.popup = None;
            self.current().reading.open = false;
            self.current().form = None;
            if self.panel.is_some() {
                self.panel(None);
            }
            self.current().focus = None;
            self.current().reset_edit();
            ctx.memory_mut(|m| m.surrender_focus(Id::new("address")));
        }
        if ctx.input(|i| i.pointer.button_clicked(PointerButton::Extra1)) {
            self.current().go(-1);
        }
        if ctx.input(|i| i.pointer.button_clicked(PointerButton::Extra2)) {
            self.current().go(1);
        }
    }
    fn strip(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0, STRIP);
        let count = self.tabs.len();
        let reserved = if self.profile.persistent() {
            60.
        } else {
            let area = centered(pos2(r.right() - 48., r.center().y + 1.), 78., 24.);
            p.rect_filled(area, 12, INK);
            p.text(
                area.center(),
                Align2::CENTER_CENTER,
                "Private",
                font(13.),
                WHITE,
            );
            152.
        };
        let visible = (((r.width() - reserved) / 105.) as usize).max(1);
        let start = (self.active + 1).saturating_sub(visible);
        let width = ((r.width() - reserved) / count.min(visible) as f32).min(234.);
        let mut x = r.left() + 8.;
        let mut close = None;
        for i in start..count.min(start + visible) {
            let rect =
                Rect::from_min_size(pos2(x, r.top() + 6.), vec2(width - 3., r.height() - 6.));
            let c = rect.center();
            let hit = ui.interact(rect, Id::new(("tab", i)), Sense::click());
            let selected = i == self.active;
            if selected || hit.hovered() {
                p.rect_filled(
                    rect,
                    CornerRadius {
                        nw: 10,
                        ne: 10,
                        sw: 0,
                        se: 0,
                    },
                    if selected {
                        WHITE
                    } else {
                        Color32::from_white_alpha(105)
                    },
                );
            }
            let tab = &self.tabs[i];
            let badge = pos2(x + 21., c.y);
            if tab.loading() {
                ui.place(
                    centered(badge, 16., 16.),
                    Spinner::new().size(14.).color(TEAL),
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
        let blank = Rect::from_min_max(pos2(x + 38., r.top()), r.right_bottom());
        if ui
            .interact(blank, Id::new("drag-window"), Sense::drag())
            .drag_started()
        {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }
    fn toolbar(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0, WHITE);
        p.line_segment(
            [r.left_bottom(), r.right_bottom()],
            Stroke::new(1_f32, STRIP),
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
            self.current().go(-1);
        }
        if button(
            ui,
            at(59.),
            Icon::Forward,
            self.tab().can_go(1),
            "Forward   Alt+Right",
        ) {
            self.current().go(1);
        }
        if self.tab().loading() {
            if button(ui, at(94.), Icon::Close, true, "Stop loading") {
                self.current().stop();
            }
        } else if button(ui, at(94.), Icon::Refresh, true, "Reload   Ctrl+R") {
            self.current().reload();
        }
        if button(ui, at(129.), Icon::Home, true, "New tab page") {
            self.open(ui.ctx(), HOME);
        }
        let bar = Rect::from_min_max(
            at(155.) - vec2(0., 18.),
            pos2(
                r.right() - if r.width() >= 765. { 228. } else { 83. },
                y + 18.,
            ),
        );
        let id = Id::new("address");
        let focus = std::mem::take(&mut self.focus_bar);
        let active = focus || ui.memory(|m| m.has_focus(id));
        p.rect_filled(
            bar,
            18,
            if active {
                WHITE
            } else {
                Color32::from_rgb(241, 244, 245)
            },
        );
        if active {
            p.rect_stroke(bar, 18, Stroke::new(1.7_f32, TEAL), StrokeKind::Inside);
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
        if (self.tab().zoom - 1.).abs() > 0.01 && !self.tab().home() {
            let badge = centered(pos2(field.right() - 21., y), 45., 22.);
            p.rect_filled(badge, 8, HOVER);
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                format!("{:.0}%", 100. * self.tab().zoom),
                font(12.),
                TEAL,
            );
            if ui
                .interact(badge, Id::new("reset-zoom"), Sense::click())
                .clicked()
            {
                self.current().zoom = 1.;
            }
            field.max.x -= 50.;
        }
        if text_field(
            ui,
            field,
            id,
            &mut self.current().edit,
            "Search or enter address",
            focus,
            14.5,
        ) {
            self.open(ui.ctx(), &self.tab().edit.clone());
        }
        let right = |d| pos2(r.right() - d, y);
        if r.width() >= 765. {
            if button(
                ui,
                right(205.),
                Icon::Shield,
                self.tab().url().scheme() != "file",
                "Site protection",
            ) {
                self.toggle_panel(Panel::Protection);
            }
            if let Some(page) = &self.tab().page {
                let count = page.network.blocked + page.info.hidden_by_filter;
                if count > 0 {
                    let c = right(205.) + vec2(9., -8.);
                    p.circle_filled(c, 8., TEAL);
                    p.text(
                        c,
                        Align2::CENTER_CENTER,
                        count.min(99).to_string(),
                        font(10.),
                        WHITE,
                    );
                }
                if !page.network.complete {
                    p.rect_filled(
                        Rect::from_min_size(
                            r.left_bottom() - vec2(0., 2.),
                            vec2(r.width() * 0.7, 2.),
                        ),
                        1,
                        TEAL,
                    );
                }
            }
            if button(
                ui,
                right(169.),
                Icon::Bookmarks,
                true,
                "Bookmarks   Ctrl+Shift+B",
            ) {
                self.toggle_panel(Panel::Bookmarks);
            }
            if button(ui, right(133.), Icon::Key, true, "Passwords   Ctrl+Shift+P") {
                self.toggle_panel(Panel::Passwords);
            }
            if button(ui, right(97.), Icon::Code, true, "Toggle inspector   F12") {
                let next = !self.inspect;
                self.panel(None);
                self.inspect = next;
            }
        }
        if button(ui, right(61.), Icon::Download, true, "Downloads   Ctrl+J") {
            self.toggle_panel(Panel::Downloads);
        }
        if self.downloads.active() {
            p.circle_filled(right(61.) + vec2(9., -8.), 3.5, CORAL);
        }
        if button(ui, right(24.), Icon::Menu, true, "Tarnish menu") {
            self.toggle(PopupKind::Menu);
        }
    }
    fn home(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let w = r.width();
        let h = r.height();
        let x = r.center().x;
        let y = r.top() + (h * 0.364).clamp(90., 490.);
        horizon::paint(&p, r, self.wallpaper.id());
        let compact = h < 515.;
        let size = if compact { 54. } else { 82. };
        let brand = pos2(x, y - if compact { 61. } else { 92. });
        let parchment = Color32::from_rgb(239, 226, 201);
        let word = p.layout_no_wrap(
            "Tarnish".into(),
            FontId::new(size, FontFamily::Name("Grenze".into())),
            parchment,
        );
        let dx = (word.size().x + size * 0.98) / 2.;
        icon(
            &p,
            brand + vec2(-dx + size * 0.41, 0.),
            size * 0.86,
            Icon::Logo,
            TEAL,
        );
        p.galley(
            brand + vec2(dx - word.size().x, -word.size().y * 0.56),
            word,
            parchment,
        );
        let bar = centered(
            pos2(x, y),
            (w - 64.).clamp(200., 606.),
            if compact { 48. } else { 58. },
        );
        p.add(
            epaint::Shadow {
                offset: [0, 5],
                blur: 22,
                spread: 1,
                color: Color32::from_black_alpha(35),
            }
            .as_shape(bar, 36),
        );
        p.rect_filled(bar, 36, WHITE);
        let search_id = Id::new("home_search");
        if ui.memory(|m| m.has_focus(search_id)) {
            p.rect_stroke(bar, 36, Stroke::new(1.5_f32, TEAL), StrokeKind::Outside);
        }
        icon(&p, pos2(bar.left() + 30., y), 22., Icon::Search, MUTED);
        let go = pos2(bar.right() - bar.height() / 2., y);
        let action = ui
            .interact(centered(go, 39., 39.), Id::new("search-go"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        p.circle_filled(
            go,
            bar.height() / 2. - 9.,
            if action.hovered() {
                INK
            } else {
                Color32::from_rgb(132, 62, 24)
            },
        );
        icon(&p, go, 19., Icon::Go, WHITE);
        let placeholder = if self.profile.state.provider == crate::profile::Provider::Off {
            "Enter address".to_owned()
        } else {
            format!(
                "Search {} or enter address",
                self.profile.state.provider.name()
            )
        };
        if text_field(
            ui,
            bar.shrink2(vec2(55., 0.)),
            search_id,
            &mut self.current().search,
            &placeholder,
            false,
            16.5,
        ) || action.clicked()
        {
            let raw = self.tab().search.clone();
            if !raw.trim().is_empty() {
                self.open(ui.ctx(), &raw);
            }
            return;
        }
        if !self.profile.state.show_shortcuts || w < 445. {
            return;
        }
        let links = [
            ("Inside Tarnish", TOUR, Icon::Logo),
            ("Example", "https://example.com/", Icon::Globe),
            ("Hacker News", "https://news.ycombinator.com/", Icon::Info),
            (
                "Wikipedia",
                "https://en.wikipedia.org/wiki/Main_Page",
                Icon::Info,
            ),
            ("Bookmarks", "", Icon::Bookmarks),
        ];
        let stride = ((w - 18.) / 5.).min(105.);
        let row = y + if compact { 68. } else { 94. };
        for (i, (title, url, icon_kind)) in links.into_iter().enumerate() {
            let c = pos2(x + (i as f32 - 2.) * stride, row);
            let response = ui
                .interact(
                    centered(c + vec2(0., 12.), stride - 3., 79.),
                    Id::new(("site", i)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            let d = if response.hovered() { 26. } else { 24. };
            p.circle_filled(c + vec2(0., 2.), d + 1., Color32::from_black_alpha(9));
            p.circle_filled(
                c,
                d,
                Color32::from_white_alpha(if response.hovered() { 255 } else { 225 }),
            );
            match i {
                2 => {
                    p.rect_filled(centered(c, 24., 24.), 5, Color32::from_rgb(238, 98, 34));
                    p.text(c, Align2::CENTER_CENTER, "Y", font(18.), WHITE);
                }
                3 => {
                    p.text(c, Align2::CENTER_CENTER, "W", font(25.), INK);
                }
                _ => icon(&p, c, 24., icon_kind, if i == 1 { TEAL } else { INK }),
            }
            p.text(
                c + vec2(0., 42.),
                Align2::CENTER_CENTER,
                title,
                font(13.),
                Color32::from_black_alpha(170),
            );
            p.text(
                c + vec2(0., 41.),
                Align2::CENTER_CENTER,
                title,
                font(13.),
                WHITE,
            );
            if response.clicked() {
                if url.is_empty() {
                    self.toggle_panel(Panel::Bookmarks);
                } else {
                    self.open(ui.ctx(), url);
                }
            }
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
            tab.navigate(url);
            tab.submitted_query = query;
            ctx.request_repaint();
        } else {
            self.notify(
                ctx,
                "Couldn’t submit this search. Check the address or shorten your query.",
            );
        }
    }
    fn script_fallback(&mut self, ctx: &Context) {
        let tab = self.tab();
        if tab.fallback_dismissed {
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
        TopBottomPanel::top("script-fallback")
            .frame(
                Frame::NONE
                    .fill(Color32::from_rgb(252, 243, 222))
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
                        self.current().navigate(dest);
                    }
                    if let Some(url) = retry
                        && ui
                            .button(format!("Search {} instead", provider.name()))
                            .on_hover_text("Send only the terms you typed to this search provider.")
                            .clicked()
                    {
                        self.current().navigate(url);
                    }
                    if ui.button("Dismiss").clicked() {
                        self.current().fallback_dismissed = true;
                    }
                });
            });
    }
    fn content(&mut self, ui: &mut Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        if self.tab().home() {
            self.home(ui, r);
            return;
        }
        if let Some(error) = self.tab().error.clone() {
            let card = centered(r.center(), (r.width() - 40.).clamp(200., 560.), 200.);
            let mut child = ui.new_child(UiBuilder::new().max_rect(card));
            child.heading("This page couldn’t open");
            child.add_space(12.);
            child.label(error);
            child.add_space(12.);
            if matches!(self.tab().url().scheme(), "http" | "https") {
                if child.button("View site protection").clicked() {
                    self.panel(Some(Panel::Protection));
                }
                if child.button("Download file instead…").clicked() {
                    self.prepare_download(&self.tab().url().clone());
                }
            }
            if child.button("Try again").clicked() {
                self.current().reload();
            }
            return;
        }
        if let Some(view) = self.document_ui(ui, r) {
            self.tabs[self.active].request(&ctx, &self.loader, self.scripts, view);
        }
    }
    fn document_ui(&mut self, ui: &mut Ui, r: Rect) -> Option<View> {
        let ctx = ui.ctx().clone();
        let response = ui.interact(r, Id::new("page"), Sense::click_and_drag());
        if response.clicked() {
            self.current().focus = None;
        }
        let zoom = self.tab().zoom;
        let width = (r.width() / zoom).round().max(1.) as u32;
        let height = (r.height() / zoom).round().max(1.) as u32;
        let mut scroll = self.tab().offset();
        let p = ui.painter().with_clip_rect(r);
        let popup_closed = self.popup.is_none();
        let tab = self.current();
        if let Some(page) = &tab.page {
            let total = page.info.content_height as f32;
            let max = (total - height as f32).max(0.);
            if response.hovered() {
                scroll -= ctx.input(|i| i.smooth_scroll_delta.y) / zoom;
            }
            if !ctx.wants_keyboard_input() {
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
                .interact(&page.info, &response, &p, zoom, scroll);
            if max > 0. {
                let track = Rect::from_min_max(r.right_top() - vec2(12., 0.), r.right_bottom());
                let handle = (track.height() * (height as f32 / total))
                    .max(28.)
                    .min(track.height());
                let range = (track.height() - handle).max(1.);
                let bar = ui.interact(track, Id::new("scrollbar"), Sense::click_and_drag());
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
                    Color32::from_black_alpha(90),
                );
            }
            if let Some(query) = &mut tab.form {
                if page.info.searches.get(query.index).is_none() {
                    tab.form = None;
                } else if query.show(ui, &page.info, r, zoom, scroll) {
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
                    Stroke::new(2_f32, TEAL),
                    StrokeKind::Outside,
                );
            }
            let activate = focused.is_some()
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
                        Action::Click(key) => self.current().click(key),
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
                                self.current().navigate(url);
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
                    self.current().reload();
                    ui.close();
                }
                if ui.button("Site protection").clicked() {
                    self.panel(Some(Panel::Protection));
                    ui.close();
                }
            });
            self.current().scroll(if pending && desired > max {
                desired
            } else {
                scroll
            });
        } else {
            ui.place(
                centered(r.center(), 32., 32.),
                Spinner::new().color(TEAL).size(28.),
            );
        }
        let view = View {
            reader: self.tab().reader,
            width,
            height,
            scroll: scroll.round() as u32,
            scale: (zoom * ctx.pixels_per_point()).clamp(0.25, 6.),
        };
        Some(view)
    }
    fn inspector(&mut self, ctx: &Context) {
        SidePanel::right("inspector")
            .default_width(315.)
            .width_range(220.0..=560.0)
            .show(ctx, |ui| {
                ui.add_space(6.);
                ui.horizontal(|ui| {
                    ui.heading("Inspector");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            self.inspect = false;
                        }
                    });
                });
                ui.separator();
                let Some(page) = &self.tab().page else {
                    ui.label("Open a document to inspect it.");
                    if ui.button("Open Inside Tarnish").clicked() {
                        self.open(ctx, TOUR);
                    }
                    return;
                };
                ui.label(format!(
                    "{} × {} CSS pixels",
                    page.view.width, page.view.height
                ));
                ui.label(RichText::new("Console").strong());
                ScrollArea::vertical()
                    .id_salt("log")
                    .max_height(126.)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if page.info.console.is_empty() {
                            ui.weak("No messages");
                        }
                        for line in &page.info.console {
                            ui.monospace(line);
                        }
                    });
                ui.separator();
                ui.label(RichText::new("Elements").strong());
                ScrollArea::vertical().id_salt("tree").show(ui, |ui| {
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
                        CollapsingHeader::new(RichText::new(title).monospace().color(TEAL))
                            .id_salt(i)
                            .show(ui, |ui| {
                                ui.label(&el.style);
                                ui.weak(format!("Role  {}", el.role));
                                if !el.label.is_empty() {
                                    ui.label(&el.label);
                                }
                            });
                    }
                });
            });
    }
    fn menu(&mut self, ctx: &Context) {
        let Some(kind) = self.popup else { return };
        let screen = ctx.content_rect();
        let x = if kind == PopupKind::Privacy {
            screen.left() + 145.
        } else {
            screen.right() - 282.
        };
        let region = Area::new(Id::new("menu"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, 88.))
            .show(ctx, |ui| {
                egui_frame(ui, |ui| {
                    ui.set_width(246.);
                    ui.spacing_mut().button_padding = vec2(8., 7.);
                    let item = |ui: &mut Ui, name: &str| {
                        ui.add_sized([246., 31.], Button::new(name).frame(false))
                            .clicked()
                    };
                    match kind {
                        PopupKind::Menu => {
                            if item(ui, "New tab     Ctrl+T") {
                                self.create(Url::parse(HOME).unwrap());
                            }
                            if item(ui, "New private window     Ctrl+Shift+N") {
                                self.private_window(ctx);
                            }
                            for (action, kind) in [
                                ("History     Ctrl+H", Panel::History),
                                ("Bookmarks     Ctrl+Shift+B", Panel::Bookmarks),
                                ("Downloads     Ctrl+J", Panel::Downloads),
                                ("Passwords     Ctrl+Shift+P", Panel::Passwords),
                                ("Site protection", Panel::Protection),
                                ("Settings     Ctrl+,", Panel::Settings),
                            ] {
                                if item(ui, action) {
                                    self.panel(Some(kind));
                                }
                            }
                            if self.tab().page.is_some() {
                                if item(ui, "Find in page     Ctrl+F") {
                                    self.popup = None;
                                    self.current().reading.open = true;
                                    self.current().reading.focus = true;
                                }
                                if item(
                                    ui,
                                    if self.tab().reader {
                                        "Exit reader view     F9"
                                    } else {
                                        "Reader view     F9"
                                    },
                                ) {
                                    self.toggle_reader(ctx);
                                }
                            }
                            if item(ui, "Inspector     F12") {
                                let next = !self.inspect;
                                self.panel(None);
                                self.inspect = next;
                                self.popup = None;
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("Zoom");
                                if ui.button(" − ").clicked() {
                                    self.current().zoom = (self.tab().zoom - 0.1).max(0.5);
                                }
                                if ui
                                    .button(format!("{:.0}%", self.tab().zoom * 100.))
                                    .clicked()
                                {
                                    self.current().zoom = 1.;
                                }
                                if ui.button(" + ").clicked() {
                                    self.current().zoom = (self.tab().zoom + 0.1).min(2.5);
                                }
                            });
                            ui.separator();
                            if item(ui, "Inside Tarnish     ·     Engine preview") {
                                self.open(ctx, TOUR);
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
                                _ => "Built into Tarnish",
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
                    }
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
        .fill(WHITE)
        .corner_radius(10)
        .inner_margin(12)
        .show(ui, f);
}
impl eframe::App for Browser {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        #[cfg(feature = "capture-ui")]
        if ctx.cumulative_pass_nr() == 0 && std::env::var("TARNISH_CAPTURE").is_ok() {
            self.panel(match std::env::var("TARNISH_PANEL").as_deref() {
                Ok("downloads") => Some(Panel::Downloads),
                Ok("protection") => Some(Panel::Protection),
                Ok("settings") => Some(Panel::Settings),
                _ => None,
            });
        }
        self.tick(ctx);
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.downloads.active()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm_quit = true;
        }
        if !self.confirm_quit {
            self.shortcuts(ctx);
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
        self.library(ctx);
        if self.inspect {
            self.inspector(ctx);
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(WHITE))
            .show(ctx, |ui| self.content(ui, ui.max_rect()));
        self.menu(ctx);
        if self.confirm_quit {
            let popup = Modal::new(Id::new("quit-active")).show(ctx, |ui| {
                ui.set_max_width(360.);
                ui.heading("Downloads are in progress");
                ui.label("Closing Tarnish cancels unfinished transfers. Retries start over.");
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
                        .corner_radius(12)
                        .show(ui, |ui| {
                            ui.colored_label(WHITE, text);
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
            } else if !self.tab().loading() && ctx.cumulative_pass_nr() > 3 {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint();
        }
        ctx.send_viewport_cmd(ViewportCommand::Title(format!(
            "{} — Tarnish{}",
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
                texture: app.wallpaper.clone(),
                info: info.clone(),
                network: Default::default(),
            });
            app.tabs[0] = tab;
            input(&ctx, &mut app, vec![]);
            click(&ctx, &mut app, position(Action::Search(0)));
            input(&ctx, &mut app, vec![]);
            assert!(app.tab().form.is_some());
            input(&ctx, &mut app, vec![Event::Text("a & b 123".into())]);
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
        click(&ctx, &mut app, pos2(660., 409.));
        assert!(app.panel == Some(Panel::Bookmarks));
    }
}
