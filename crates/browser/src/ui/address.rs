use super::*;

#[derive(Default)]
pub(super) struct Suggestions {
    pub(super) matches: Vec<(Url, String, Icon)>,
    selected: Option<usize>,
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
    pub(super) fn address(&mut self, ui: &mut Ui, bar: Rect, field: Rect, hint: &str, focus: bool) {
        let id = Id::new("address");
        let ctx = ui.ctx().clone();
        let results = &mut self.suggestions;
        if focus || results.tab != self.active || self.popup.is_some() {
            results.dismiss();
        }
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
            .font(font(14.5))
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
        if !results.matches.is_empty() && !enter {
            let region = Area::new(Id::new("address-matches"))
                .order(Order::Foreground)
                .fixed_pos(bar.left_bottom() + vec2(0., 4.))
                .show(&ctx, |ui| {
                    egui_frame(ui, |ui| {
                        ui.set_width(bar.width().max(290.) - 26.);
                        for (i, (url, title, icon_kind)) in results.matches.iter().enumerate() {
                            let (rect, hit) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 46.),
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
            if !output.response.has_focus() && !selecting && chosen.is_none() {
                results.dismiss();
            }
        }
        if let Some(index) = chosen {
            let url = results.matches[index].0.clone();
            results.dismiss();
            ctx.memory_mut(|m| m.surrender_focus(id));
            if self.navigate(url) && compact_panel(&ctx) {
                self.panel(None);
            }
        } else if enter {
            results.dismiss();
            let raw = edit.clone();
            self.open(&ctx, &raw);
        }
    }
}
