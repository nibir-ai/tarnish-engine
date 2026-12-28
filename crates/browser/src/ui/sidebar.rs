// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

// Native port of Zen's vertical-tabs.css and sidebar footer. See assets/zen.
use super::*;
use zen::*;

#[derive(Default)]
pub(super) struct Sidebar {
    collapsed: bool,
    pub(super) width: f32,
    last_selection: Option<(usize, usize, bool)>,
    pub(super) popup_origin: Pos2,
}

const DEFAULT_WIDTH: f32 = 248.;
const RAIL: f32 = TAB_MIN_WIDTH + 2. * TOOLBOX_PADDING;
const GAP: f32 = ELEMENT_SEPARATION;

impl Sidebar {
    pub(super) fn expanded(&self) -> bool {
        self.width > RAIL
    }
}

impl Browser {
    pub(super) fn toggle_sidebar(&mut self) {
        self.sidebar.collapsed = !self.sidebar.collapsed;
        self.popup = None;
    }

    pub(super) fn navigation(&mut self, ctx: &Context) {
        let width = ctx.content_rect().width();
        let narrow = width < 720.;
        let rail = self.sidebar.collapsed || narrow;
        let panel = if rail {
            SidePanel::left("rail").exact_width(RAIL).resizable(false)
        } else {
            // Our six native buttons impose a wider minimum than a stock toolbox.
            SidePanel::left("sidebar")
                .default_width(DEFAULT_WIDTH)
                .width_range(
                    TOOLBOX_MIN_WIDTH.max(6. * 32. + GAP * 2.)
                        ..=TOOLBOX_MAX_WIDTH.min(width - 380.),
                )
        };
        panel
            .show_separator_line(false)
            .frame(Frame::NONE.fill(STRIP))
            .show(ctx, |ui| {
                let r = ui.max_rect();
                ui.set_min_width(r.width());
                self.sidebar.width = r.width();
                // Two color stops, using ZenGradientGenerator's -30° angle.
                // Keep the tint local to the toolbox, independent of page colors.
                let top = STRIP.lerp_to_gamma(ACCENT, 0.14);
                let bottom = STRIP;
                let slope = r.width() / 3_f32.sqrt();
                let t = slope / (slope + r.height());
                let mut shade = Mesh::default();
                shade.colored_vertex(r.left_top(), top);
                shade.colored_vertex(r.right_top(), top.lerp_to_gamma(bottom, t));
                shade.colored_vertex(r.right_bottom(), bottom);
                shade.colored_vertex(r.left_bottom(), bottom.lerp_to_gamma(top, t));
                shade.add_triangle(0, 1, 2);
                shade.add_triangle(2, 3, 0);
                ui.painter().add(shade);
                let pad = if rail { TOOLBOX_PADDING } else { GAP };
                let mut body = r.shrink2(vec2(pad, MIN_TOOLBOX_PADDING));
                if !rail {
                    let controls = body.split_top_bottom_at_y(body.top() + TOOLBAR_HEIGHT).0;
                    self.controls(ui, controls, false);
                    let bar = controls.translate(vec2(0., TOOLBAR_HEIGHT + 3.));
                    self.location(ui, bar);
                    body.min.y = bar.bottom() + 10.;
                    self.essentials(ui, body);
                    body.min.y += TAB_MIN_HEIGHT + 4.;
                }
                let footer = body.split_top_bottom_at_y(body.bottom() - TOOLBAR_HEIGHT).1;
                if !narrow
                    && button(
                        ui,
                        footer.left_center()
                            + vec2(if rail { footer.width() / 2. } else { 16. }, 0.),
                        Icon::Sidebar,
                        true,
                        if rail {
                            "Expand sidebar   Ctrl+B"
                        } else {
                            "Collapse sidebar   Ctrl+B"
                        },
                    )
                {
                    self.toggle_sidebar();
                }
                if !rail {
                    let right = |n: f32| footer.right_center() - vec2(16. + n * 34., 0.);
                    if button(ui, right(2.), Icon::Folder, true, "Open file   Ctrl+O") {
                        self.toggle_panel(Panel::Files);
                    }
                    if button(ui, right(1.), Icon::Inspector, true, "Inspector   F12") {
                        self.toggle_inspector();
                    }
                    if button(ui, right(0.), Icon::Settings, true, "Settings   Ctrl+,") {
                        self.toggle_panel(Panel::Settings);
                    }
                } else if narrow
                    && button(
                        ui,
                        footer.center(),
                        Icon::Settings,
                        true,
                        "Settings   Ctrl+,",
                    )
                {
                    self.toggle_panel(Panel::Settings);
                }
                body.max.y = footer.top() - MIN_TOOLBOX_PADDING;
                self.vertical_tabs(ui, body, rail);
            });
        if rail {
            TopBottomPanel::top("rail-toolbar")
                .exact_height(TOOLBAR_HEIGHT + GAP)
                .show_separator_line(false)
                .frame(Frame::NONE.fill(STRIP))
                .show(ctx, |ui| {
                    let r = ui.max_rect().shrink2(vec2(GAP, GAP / 2.));
                    self.controls(ui, r, true);
                    self.location(
                        ui,
                        Rect::from_min_max(r.min + vec2(103., 0.), r.max - vec2(104., 0.)),
                    );
                });
        }
    }

    fn popup_button(
        &mut self,
        ui: &mut Ui,
        center: Pos2,
        kind: PopupKind,
        icon: Icon,
        label: &str,
    ) {
        if button(ui, center, icon, true, label) {
            self.toggle(kind);
            self.sidebar.popup_origin = center + vec2(-16., 19.);
        }
    }

    fn controls(&mut self, ui: &mut Ui, r: Rect, rail: bool) {
        let left = |n: f32| r.left_center() + vec2(16. + n * 32., 0.);
        let right = |n: f32| r.right_center() - vec2(16. + n * 32., 0.);
        if button(
            ui,
            left(0.),
            Icon::Back,
            self.tab().can_go(-1),
            "Back   Alt+Left",
        ) {
            self.go(-1);
        }
        if button(
            ui,
            left(1.),
            Icon::Forward,
            self.tab().can_go(1),
            "Forward   Alt+Right",
        ) {
            self.go(1);
        }
        if self.tab().loading() {
            if button(ui, left(2.), Icon::Close, true, "Stop loading") {
                self.current().stop();
            }
        } else if button(ui, left(2.), Icon::Refresh, true, "Reload   Ctrl+R") {
            self.reload();
        }
        if rail {
            self.download_button(ui, right(2.));
        } else if button(ui, left(3.), Icon::Home, true, "New tab page") {
            self.open(ui.ctx(), HOME);
            self.focus_bar = self.tab().home();
        }
        self.popup_button(ui, right(1.), PopupKind::Split, Icon::Split, "Split view");
        self.popup_button(
            ui,
            right(0.),
            PopupKind::Menu,
            Icon::Menu,
            "Tarnished menu   F10",
        );
    }

    fn download_button(&mut self, ui: &mut Ui, c: Pos2) {
        if button(ui, c, Icon::Download, true, "Downloads   Ctrl+J") {
            self.toggle_panel(Panel::Downloads);
        }
        if self.downloads.active() {
            ui.painter().circle_filled(c + vec2(9., -8.), 3.5, ACCENT);
        }
    }

    fn essentials(&mut self, ui: &mut Ui, r: Rect) {
        let dark = self.profile.state.theme == tarnish_engine::PageTheme::Dark;
        let pitch = (r.width() + MIN_TOOLBOX_PADDING) / 4.;
        for (n, (symbol, panel, label)) in [
            (
                Icon::Bookmarks,
                Some(Panel::Bookmarks),
                "Bookmarks   Ctrl+Shift+B",
            ),
            (Icon::Clock, Some(Panel::History), "History   Ctrl+H"),
            (Icon::Download, Some(Panel::Downloads), "Downloads   Ctrl+J"),
            (
                Icon::Theme(dark),
                None,
                if dark {
                    "Use light pages"
                } else {
                    "Use dark pages"
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::from_min_size(
                r.min + vec2(n as f32 * pitch, 0.),
                vec2(pitch - MIN_TOOLBOX_PADDING, TAB_MIN_HEIGHT),
            );
            let hit = ui.interact(rect, ui.id().with(label), Sense::click());
            hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
            let selected = panel.is_some() && self.panel == panel;
            let p = ui.painter();
            p.rect_filled(
                rect,
                BORDER_RADIUS,
                Color32::from_white_alpha(if selected {
                    38
                } else if hit.hovered() {
                    28
                } else {
                    15
                }),
            );
            icon(
                p,
                rect.center(),
                19.,
                symbol,
                if selected { ACCENT } else { INK },
            );
            if panel == Some(Panel::Downloads) && self.downloads.active() {
                p.circle_filled(rect.center() + vec2(10., -9.), 3.5, ACCENT);
            }
            focus_ring(ui, &hit);
            if hit
                .on_hover_text(label)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                if let Some(panel) = panel {
                    self.toggle_panel(panel)
                } else {
                    self.toggle_theme()
                }
            }
        }
    }

    fn vertical_tabs(&mut self, ui: &mut Ui, mut r: Rect, rail: bool) {
        let header = Rect::from_min_size(r.min, vec2(r.width(), WORKSPACE_INDICATOR_HEIGHT));
        let private = !self.profile.persistent();
        if !rail {
            let label = if private { "Private" } else { "Tabs" };
            let at = header.left_center() + vec2(TOOLBARBUTTON_PADDING_INNER, 0.);
            icon(
                ui.painter(),
                at + vec2(8., 0.),
                16.,
                if private { Icon::Lock } else { Icon::Globe },
                MUTED,
            );
            ui.painter().text(
                at + vec2(25., 0.),
                Align2::LEFT_CENTER,
                label,
                font(13.),
                MUTED,
            );
        }
        self.popup_button(
            ui,
            if rail {
                header.center()
            } else {
                header.right_center() - vec2(16., 0.)
            },
            PopupKind::Tabs,
            if rail && private {
                Icon::Lock
            } else {
                Icon::Tabs
            },
            "All tabs   Ctrl+Shift+A",
        );
        r.min.y = header.bottom();
        let mut list = ui.new_child(UiBuilder::new().max_rect(r));
        list.spacing_mut().item_spacing.y = 3.;
        let count = self.tabs.len();
        let pinned = self.tabs.iter().take_while(|t| t.pinned).count();
        let selection = (self.active, count, rail);
        let reveal = self.sidebar.last_selection.replace(selection) != Some(selection);
        let mut close = None;
        let mut reorder = None;
        let mut new_tab = false;
        let scroll = ScrollArea::vertical()
            .id_salt("vertical-tabs")
            .auto_shrink([false, true])
            .show(&mut list, |ui| {
                for i in 0..=count {
                    if i == pinned {
                        if pinned > 0 {
                            let (line, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 22.),
                                Sense::hover(),
                            );
                            ui.painter().hline(
                                line.shrink(4.).x_range(),
                                line.center().y,
                                Stroke::new(1_f32, Color32::from_white_alpha(26)),
                            );
                        }
                        new_tab = if rail {
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), TOOLBAR_HEIGHT),
                                Sense::hover(),
                            );
                            button(ui, rect.center(), Icon::Plus, true, "New tab   Ctrl+T")
                        } else {
                            command(ui, "New tab", "Ctrl+T", Some(Icon::Plus))
                        };
                    }
                    if i == count {
                        break;
                    }
                    // Keep drag identity stable when the address editor moves
                    // into a floating area or a loading spinner disappears.
                    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), TOOLBAR_HEIGHT));
                    let hit = ui.interact(
                        rect,
                        ui.id().with(("vertical-tab", i)),
                        Sense::click_and_drag(),
                    );
                    if hit.drag_started() {
                        self.dragging = Some(i);
                    }
                    hit.context_menu(|ui| self.tab_menu(ui, i));
                    let selected = i == self.active;
                    if (reveal && selected) || hit.gained_focus() {
                        hit.scroll_to_me(None);
                    }
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let p = ui.painter();
                    if selected || hit.hovered() {
                        p.rect_filled(
                            rect,
                            BORDER_RADIUS,
                            Color32::from_white_alpha(if selected { 36 } else { 17 }),
                        );
                    }
                    if let Some(from) = self.dragging
                        && from != i
                        && self.tabs[from].pinned == self.tabs[i].pinned
                        && ui.rect_contains_pointer(rect)
                    {
                        let y = if from < i { rect.bottom() } else { rect.top() };
                        p.hline(rect.x_range(), y, Stroke::new(2_f32, ACCENT));
                        if ui.input(|s| s.pointer.any_released()) {
                            reorder = Some((from, i));
                        }
                    }
                    if self.tab_row(ui, i, &hit, rail) || hit.middle_clicked() {
                        close = Some(i);
                    } else if hit.clicked() {
                        self.active = i;
                        ui.ctx().request_repaint();
                    }
                    hit.on_hover_text(self.tabs[i].title());
                }
            });
        let blank = Rect::from_min_max(pos2(r.left(), r.top() + scroll.content_size.y), r.max);
        if blank.is_positive()
            && ui
                .interact(blank, ui.id().with("drag-window"), Sense::drag())
                .drag_started()
        {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if let Some((from, to)) = reorder {
            self.move_tab(from, to);
            self.dragging = None;
        }
        if let Some(i) = close {
            self.close(ui.ctx(), i);
        }
        if new_tab {
            self.create(Url::parse(HOME).unwrap());
        }
    }

    /// Returns true when the close control was activated. Mutate the list
    /// only after all rows and any pending drop have been evaluated.
    fn tab_row(&self, ui: &mut Ui, i: usize, hit: &Response, rail: bool) -> bool {
        let rect = hit.rect;
        let p = ui.painter().clone();
        if self.group(i).is_some() {
            p.rect_filled(
                centered(rect.left_center() + vec2(2., 0.), 3., 18.),
                2,
                ACCENT,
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
        focus_ring(ui, hit);
        let badge = if rail {
            rect.center()
        } else {
            rect.left_center() + vec2(18., 0.)
        };
        if tab.loading() {
            ui.place(
                centered(badge, 16., 16.),
                Spinner::new().size(14.).color(ACCENT),
            );
        } else {
            let symbol = match tab.url().scheme() {
                "about" => Icon::Logo,
                "file" => Icon::Folder,
                _ => Icon::Globe,
            };
            icon(&p, badge, 18., symbol, MUTED);
        }
        let end = rect.right_center() - vec2(17., 0.);
        if !rail {
            let title = shortened(tab.title(), ((rect.width() - 66.) / 7.) as usize);
            p.with_clip_rect(rect.shrink2(vec2(31., 0.))).text(
                rect.left_center() + vec2(35., 0.),
                Align2::LEFT_CENTER,
                title,
                font(14.),
                if i == self.active { INK } else { MUTED },
            );
        }
        if tab.pinned {
            p.circle_filled(
                if rail {
                    rect.right_top() + vec2(-7., 7.)
                } else {
                    end
                },
                2.5,
                ACCENT,
            );
        } else if !rail {
            let cross = ui.interact(
                centered(end, 24., 24.),
                ui.id().with(("close", i)),
                Sense::click(),
            );
            cross.widget_info(|| {
                WidgetInfo::labeled(
                    WidgetType::Button,
                    true,
                    format!("Close tab {}", tab.title()),
                )
            });
            focus_ring(ui, &cross);
            if cross.hovered() {
                p.rect_filled(cross.rect, 5, Color32::from_white_alpha(25));
            }
            if i == self.active || hit.hovered() || cross.hovered() || cross.has_focus() {
                icon(&p, end, 15., Icon::Close, MUTED);
            }

            return cross.clicked() || cross.middle_clicked();
        }
        false
    }
}
