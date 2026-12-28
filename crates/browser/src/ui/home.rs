use super::*;

impl Browser {
    fn panorama(&self, ui: &Ui, area: Rect) {
        let texture = self.landscape.get_or_init(|| {
            let image = image::load_from_memory(include_bytes!("../../../../assets/landscape.jpg"))
                .expect("bundled landscape")
                .into_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            ui.ctx().load_texture(
                "new-tab",
                ColorImage::from_rgba_unmultiplied(size, &image),
                TextureOptions::LINEAR,
            )
        });
        // Keep the traveller in frame when a split pane crops the left edge.
        let ratio = area.aspect_ratio() / texture.aspect_ratio();
        let size = vec2(ratio.min(1.), ratio.recip().min(1.));
        let crop = pos2((1. - size.x) * 0.89, (1. - size.y) * 0.5);
        let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        let radius = zen::BORDER_RADIUS as u8;
        let corners = CornerRadius {
            nw: radius,
            ne: radius,
            sw: 0,
            se: 0,
        };
        p.add(
            epaint::RectShape::filled(area, corners, WHITE)
                .with_texture(texture.id(), Rect::from_min_size(crop, size)),
        );
        if area.width() >= 350. && area.height() >= 106. && ratio >= 0.81 {
            let font = FontId::new(
                (area.width() * 0.069).min(98.),
                FontFamily::Name("Grenze".into()),
            );
            p.text(
                area.left_center() + vec2(area.width() * 0.085, 0.),
                Align2::LEFT_CENTER,
                "Tarnished",
                font,
                Color32::from_rgb(248, 228, 181),
            );
        }
    }

    pub(super) fn home(&mut self, ui: &mut Ui, r: Rect) {
        let state = &self.profile.state;
        if !state.show_shortcuts || r.width() < 135. {
            return;
        }
        let split = r.width() >= 450.;
        let short = r.height() < 400.;
        let inset = if r.width() < 570. {
            12.
        } else {
            (r.width() * 0.08).min(140.)
        };
        let mut body = ui.new_child(UiBuilder::new().max_rect(r));
        let mut panel = None;
        let mut open = None;
        ScrollArea::vertical()
            .id_salt("start")
            .auto_shrink([false, false])
            .show(&mut body, |ui| {
                let w = ui.available_width();
                let h = (w / 2.6).min((r.height() * if short { 0.38 } else { 0.60 }).max(88.));
                if state.show_landscape && h >= 76. {
                    let (area, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                    self.panorama(ui, area);
                }
                ui.add_space((r.height() * 0.038).clamp(8., 34.));
                ui.horizontal_top(|ui| {
                    ui.add_space(inset);
                    ui.vertical(|ui| {
                        ui.set_width(w - 2. * inset - ui.spacing().item_spacing.x);
                        let mut column = |ui: &mut Ui, bookmarks: bool| {
                            let (name, key, icon, dest) = if bookmarks {
                                (
                                    "Bookmarks",
                                    "Ctrl+Shift+B",
                                    Icon::Bookmarks,
                                    Panel::Bookmarks,
                                )
                            } else {
                                ("History", "Ctrl+H", Icon::Clock, Panel::History)
                            };
                            if command(ui, name, key, Some(icon)) {
                                panel = Some(dest);
                            }
                            ui.separator();
                            let mut count = 0;
                            let limit = if split { 4 } else { 3 };
                            let mut page = |title: &str, url: &Url| {
                                count += 1;
                                let host = url.host_str().unwrap_or(if url.scheme() == "file" {
                                    "Local file"
                                } else {
                                    "Built-in page"
                                });
                                let name = if title.trim().is_empty() {
                                    url.as_str()
                                } else {
                                    title
                                };
                                if command(
                                    ui,
                                    &shortened(name, (ui.available_width() / 8.) as usize),
                                    if host == name { "" } else { host },
                                    None,
                                ) {
                                    open = Some(url.clone());
                                }
                            };
                            if bookmarks {
                                for (url, title) in state.bookmarks.iter().rev().take(limit) {
                                    page(title, url);
                                }
                            } else if state.save_history && self.profile.persistent() {
                                for visit in state.history.iter().take(limit) {
                                    page(&visit.title, &visit.url);
                                }
                            }
                            if count == 0 {
                                ui.add_space(if short { 0. } else { 6. });
                                ui.horizontal_wrapped(|ui| {
                                    ui.add_space(8.);
                                    ui.weak(if bookmarks {
                                        "Save a page with Ctrl+D."
                                    } else if !self.profile.persistent() {
                                        "Private browsing leaves no saved history."
                                    } else if !state.save_history {
                                        "Browsing history is off."
                                    } else {
                                        "No recent pages."
                                    });
                                });
                            }
                        };
                        if split {
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing.x = (w * 0.06).min(104.);
                                ui.columns(2, |cols| {
                                    for (i, col) in cols.iter_mut().enumerate() {
                                        col.spacing_mut().item_spacing.x = 8.;
                                        column(col, i == 0);
                                    }
                                });
                            });
                        } else {
                            column(ui, true);
                            ui.add_space(16.);
                            column(ui, false);
                        }
                        ui.add_space(if short { 5. } else { 24. });
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            for (name, key, symbol, dest) in [
                                ("Open file", "Ctrl+O", Icon::Folder, Panel::Files),
                                ("Downloads", "Ctrl+J", Icon::Download, Panel::Downloads),
                            ] {
                                ui.allocate_ui_with_layout(
                                    vec2(184_f32.min(ui.available_width()), 38.),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        if command(ui, name, key, Some(symbol)) {
                                            panel = Some(dest);
                                        }
                                    },
                                );
                            }
                        });
                        ui.add_space(if short { 0. } else { 10. });
                    });
                });
            });
        if let Some(panel) = panel {
            self.panel(Some(panel));
        }
        if let Some(url) = open {
            self.navigate(url);
        }
    }
}
