// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use super::*;

#[derive(Default)]
pub(super) struct Suggestions {
    pub(super) matches: Vec<(Url, String, Icon)>,
    selected: Option<usize>,
    floating: bool,
    tab: usize,
}
impl Suggestions {
    pub(super) fn dismiss(&mut self) -> bool {
        let visible = !self.matches.is_empty();
        self.matches.clear();
        self.selected = None;
        visible
    }
    fn update(&mut self, profile: &Profile, tab: usize, edit: &str) {
        self.dismiss();
        self.tab = tab;
        let query = edit.trim().to_lowercase();
        if query.is_empty() {
            return;
        }
        let state = &profile.state;
        let saved = state
            .bookmarks
            .iter()
            .rev()
            .map(|(url, title)| (url, title, Icon::Bookmarks));
        let recent = state
            .history
            .iter()
            .filter(|_| state.save_history && profile.persistent())
            .map(|v| (&v.url, &v.title, Icon::Clock));
        for (url, title, symbol) in saved.chain(recent) {
            if (title.to_lowercase().contains(&query)
                || url.as_str().to_lowercase().contains(&query))
                && !self.matches.iter().any(|(other, _, _)| other == url)
            {
                self.matches.push((url.clone(), title.clone(), symbol));
                if self.matches.len() == 5 {
                    break;
                }
            }
        }
    }
}

impl Browser {
    pub(super) fn location(&mut self, ui: &mut Ui, bar: Rect) {
        let p = ui.painter().clone();
        let y = bar.center().y;
        let id = Id::new("address");
        let mut focus = std::mem::take(&mut self.focus_bar);
        let active = focus || ui.memory(|m| m.has_focus(id));
        p.rect_filled(bar, zen::BORDER_RADIUS, Color32::from_black_alpha(64));
        if active {
            p.rect_stroke(
                bar,
                zen::BORDER_RADIUS,
                Stroke::new(1.2_f32, ACCENT),
                StrokeKind::Inside,
            );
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
            self.sidebar.popup_origin = bar.left_bottom() + vec2(0., 4.);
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
        if field.width() > 116. && (self.tab().zoom - 1.).abs() > 0.01 && !self.tab().home() {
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

        // zen.urlbar.show-domain-only-in-sidebar. Only abbreviate a committed
        // web address. A draft and the focused editor always use the full text.
        let url = self.tab().url();
        if !active
            && !self.suggestions.floating
            && self.sidebar.expanded()
            && matches!(url.scheme(), "http" | "https")
            && self.tab().edit == url.as_str()
        {
            if field.width() >= 120. {
                if button(
                    ui,
                    field.right_center() - vec2(12., 0.),
                    Icon::Copy,
                    true,
                    "Copy address",
                ) {
                    ui.ctx().copy_text(url.to_string());
                }
                field.max.x -= 32.;
            }
            let host = &url[url::Position::BeforeHost..url::Position::BeforePath];
            let hit = ui.interact(field, Id::new("address-host"), Sense::click());
            hit.widget_info(|| {
                WidgetInfo::labeled(WidgetType::Button, true, format!("Edit address {url}"))
            });
            focus_ring(ui, &hit);
            if hit
                .on_hover_text(url.as_str())
                .on_hover_cursor(CursorIcon::Text)
                .clicked()
            {
                focus = true;
            } else {
                // Show the end of a long host, including any non-default port.
                let galley = p.layout_no_wrap(host.to_owned(), font(14.), INK);
                let mut start = field.left_center();
                if galley.size().x > field.width() {
                    let dots = p.text(start, Align2::LEFT_CENTER, "…", font(14.), MUTED);
                    field.min.x = dots.right();
                    start.x = field.right() - galley.size().x;
                }
                p.with_clip_rect(field)
                    .galley(start - vec2(0., galley.size().y / 2.), galley, INK);
                return;
            }
        }
        let floating = self.popup.is_none()
            && if focus {
                !self.tab().home()
            } else {
                self.suggestions.floating && self.suggestions.tab == self.active
            };
        if !floating {
            self.address(ui, field, focus, false);
            return;
        }
        // ZenUIManager.updateTabsToolbar reserves space for the results even
        // before typing, so the input stays put as the list changes.
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let width = (screen.width() / 1.5)
            .min(750.)
            .max((screen.width() * 0.9).min(620.));
        let top = (screen.center().y - 333. / 2.).max(screen.top() + 8.);
        let sizing = Area::new(Id::new("floating-address"))
            .order(Order::Foreground)
            .fixed_pos(pos2(screen.center().x - width / 2., top))
            .show(&ctx, |ui| {
                let (outer, _) = ui
                    .allocate_exact_size(vec2(width, zen::URLBAR_CONTAINER_HEIGHT), Sense::hover());
                if ui.is_sizing_pass() {
                    return true;
                }
                let p = ui.painter();
                p.add(
                    epaint::RectShape::filled(
                        outer.translate(vec2(0., 12.)),
                        14,
                        Color32::from_black_alpha(100),
                    )
                    .with_blur_width(42.),
                );
                p.rect_filled(outer, 14, SURFACE);
                p.rect_stroke(
                    outer,
                    14,
                    Stroke::new(1_f32, Color32::from_white_alpha(40)),
                    StrokeKind::Inside,
                );
                let inner = outer.shrink2(vec2(zen::URLBAR_MARGIN_INLINE, 0.));
                icon(
                    p,
                    inner.left_center() + vec2(12., 0.),
                    21.,
                    Icon::Search,
                    MUTED,
                );
                let field = Rect::from_min_max(inner.min + vec2(36., 0.), inner.max);
                self.address(ui, field, focus, true);
                false
            })
            .inner;
        // egui disables input while measuring a new Area. Keep the same
        // editor live in the sidebar through that first frame.
        if sizing {
            self.address(ui, field, focus, false);
        } else {
            let label = if self.tab().home() {
                "New tab"
            } else {
                self.tab().url().as_str()
            };
            p.with_clip_rect(field).text(
                field.left_center(),
                Align2::LEFT_CENTER,
                label,
                font(14.),
                MUTED,
            );
        }
    }

    fn address(&mut self, ui: &mut Ui, field: Rect, focus: bool, floating: bool) {
        let hint = match self.profile.state.provider {
            crate::profile::Provider::Off => "Enter address".to_owned(),
            _ if field.width() < 175. => "Search or URL".to_owned(),
            _ if field.width() < 256. => "Search or enter address".to_owned(),
            provider => format!("Search {} or enter address", provider.name()),
        };
        let id = Id::new("address");
        let ctx = ui.ctx().clone();
        let results = &mut self.suggestions;
        if focus || results.tab != self.active || self.popup.is_some() {
            results.dismiss();
        }
        results.tab = self.active;
        if !results.matches.is_empty() && ctx.memory(|m| m.has_focus(id)) {
            ctx.input_mut(|i| {
                if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    results.selected = Some(
                        results
                            .selected
                            .map_or(0, |n| (n + 1) % results.matches.len()),
                    );
                } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    results.selected = results.selected.and_then(|n| n.checked_sub(1));
                }
            });
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(field)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let edit = &mut self.tabs[self.active].edit;
        let mut output = TextEdit::singleline(edit)
            .id(id)
            .frame(false)
            .margin(0)
            .font(font(if floating { 17. } else { 14. }))
            .text_color(INK)
            .hint_text(RichText::new(hint).color(MUTED))
            .desired_width(field.width())
            .show(&mut child);
        if focus || output.response.gained_focus() {
            output.response.request_focus();
            output
                .state
                .cursor
                .set_char_range(Some(text::CCursorRange::select_all(&output.galley)));
            output.state.store(&ctx, id);
        }
        if output.response.changed() {
            results.update(&self.profile, self.active, edit);
        }
        let enter = output.response.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
        let mut chosen = if enter { results.selected } else { None };
        results.floating = output.response.has_focus()
            && (floating || output.response.changed() || !edit.is_empty())
            && self.popup.is_none();
        if results.floating != floating {
            ctx.request_repaint();
        }
        if floating && !results.matches.is_empty() && !enter {
            let bar = ui.min_rect();
            let region = Area::new(Id::new("address-matches"))
                .order(Order::Foreground)
                .fixed_pos(bar.left_bottom() + vec2(0., 4.))
                .show(&ctx, |ui| {
                    egui_frame(ui, |ui| {
                        ui.set_width(bar.width() - 26.);
                        ui.spacing_mut().item_spacing.y = 3.;
                        for (i, (url, title, icon_kind)) in results.matches.iter().enumerate() {
                            let (rect, hit) = ui.allocate_exact_size(
                                vec2(
                                    ui.available_width(),
                                    (zen::URLBAR_RESULTS_MAX_HEIGHT - 12.) / 5.,
                                ),
                                Sense::click(),
                            );
                            hit.widget_info(|| {
                                WidgetInfo::labeled(
                                    WidgetType::Button,
                                    true,
                                    format!("{title} {url}"),
                                )
                            });
                            let p = ui.painter().with_clip_rect(rect);
                            if hit.hovered() || results.selected == Some(i) {
                                p.rect_filled(rect, 4, HOVER);
                            }
                            icon(
                                &p,
                                rect.left_center() + vec2(15., 0.),
                                17.,
                                *icon_kind,
                                ACCENT,
                            );
                            let pos = rect.left_top() + vec2(34., 4.);
                            let n = ((rect.width() - 40.) / 7.) as usize;
                            p.text(pos, Align2::LEFT_TOP, shortened(title, n), font(14.), INK);
                            p.text(
                                pos + vec2(0., 19.),
                                Align2::LEFT_TOP,
                                shortened(url.as_str(), n),
                                font(13.),
                                MUTED,
                            );
                            if hit
                                .on_hover_text(url.as_str())
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                chosen = Some(i);
                            }
                        }
                    });
                });
            let selecting = ctx.input(|i| {
                i.pointer.primary_down()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| region.response.rect.contains(p))
            });
            results.floating |= selecting;
        }
        if !results.floating && chosen.is_none() {
            results.dismiss();
        }
        if let Some(index) = chosen {
            results.floating = false;
            let url = results.matches[index].0.clone();
            results.dismiss();
            ctx.memory_mut(|m| m.surrender_focus(id));
            if self.navigate(url) && self.compact_panel(&ctx) {
                self.panel(None);
            }
        } else if enter {
            results.dismiss();
            let raw = edit.clone();
            self.open(&ctx, &raw);
        }
    }
}
