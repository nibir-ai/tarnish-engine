use super::*;
use crate::memory::{Limit, MIB, PAGE};

impl Browser {
    pub(super) fn pending_cost(&self) -> u64 {
        let loads = self
            .tabs
            .iter()
            .filter(|tab| tab.loading() && tab.started())
            .count() as u64;
        let transfers = self
            .downloads
            .items
            .iter()
            .filter(|item| !item.progress().status.finished())
            .take(3)
            .count() as u64;
        loads * PAGE
            + transfers * crate::memory::DOWNLOAD
            + u64::from(self.printing.is_some()) * crate::print::ESTIMATE
    }
    pub(super) fn permit(&mut self, cost: u64, action: &str) -> bool {
        if self.profile.state.ram == Limit::Unlimited {
            return true;
        }
        self.memory.permit(self.profile.state.ram, cost, action)
    }

    pub(super) fn set_zoom(&mut self, value: f32) {
        if self.tab().home() || self.permit(24 * MIB, "Zooming the page") {
            self.current().zoom = value.clamp(0.5, 2.5);
        }
    }
    pub(super) fn set_theme(&mut self, theme: tarnish_engine::PageTheme) {
        let visible = self
            .group(self.active)
            .map_or(1, |g| self.splits[g].members().len());
        if self.permit(24 * MIB * visible as u64, "Recoloring pages") {
            self.profile.change().theme = theme;
        }
    }
    pub(super) fn check_memory(&mut self, ctx: &Context) {
        let limit = self.profile.state.ram;
        let Some(cap) = limit.bytes() else {
            self.memory.over = false;
            return;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(400));
        self.memory.refresh();
        let over = self.memory.used.is_some_and(|used| used > cap);
        if over {
            // Only interrupt unfinished page loads. Preserve already open
            // documents and form edits so the user can decide what to close.
            for tab in &mut self.tabs {
                if tab.loading() && tab.started() {
                    tab.stop();
                }
            }
            if !self.memory.over {
                self.memory.warning = Some(format!(
                    "RAM usage passed {} while pages were running. Pending page loads have been stopped. Close tabs or raise the budget before retrying.",
                    limit.label()
                ));
            }
        }
        self.memory.over = over;
    }
    pub(super) fn memory_settings(&mut self, ui: &mut Ui) {
        self.memory.refresh();
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
        if let Some(bytes) = self.memory.used {
            ui.label(format!(
                "{} MiB in use · browser and child processes",
                bytes / MIB
            ));
        } else {
            ui.label("RAM measurement unavailable");
        }
        ui.horizontal_wrapped(|ui| {
            for limit in Limit::ALL {
                if ui
                    .selectable_label(self.profile.state.ram == limit, limit.label())
                    .clicked()
                    && self.memory.permit(limit, 0, "Choosing this limit")
                {
                    self.profile.change().ram = limit;
                }
            }
        });
        ui.weak("Estimated budget. Tarnished blocks work predicted to exceed it. Running pages can allocate between checks.");
    }
    pub(super) fn memory_popup(&mut self, ctx: &Context) {
        let Some(reason) = self.memory.warning.clone() else {
            return;
        };
        self.popup = None;
        let popup = Modal::new(Id::new("ram-blocked")).show(ctx, |ui| {
            ui.set_max_width(380.);
            ui.heading("RAM limit");
            ui.label(reason);
            ui.label("Change the limit in Settings and try again, or cancel.");
            ui.add_space(8.);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    self.memory.warning = None;
                }
                if ui.button("Change settings").clicked() {
                    self.memory.warning = None;
                    self.panel(Some(Panel::Settings));
                }
            });
        });
        if popup.should_close() {
            self.memory.warning = None;
        }
    }
    pub(super) fn navigate(&mut self, url: Url) -> bool {
        if url.as_str() != HOME && !self.permit(PAGE, "Opening this page") {
            self.current().reset_edit();
            return false;
        }
        self.current().navigate(url);
        true
    }
    pub(super) fn reload(&mut self) {
        if self.tab().home() || self.permit(PAGE, "Reloading this page") {
            self.current().reload();
        }
    }
    pub(super) fn go(&mut self, delta: isize) {
        if self.tab().can_go(delta) && self.permit(PAGE, "Opening this history entry") {
            self.current().go(delta);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budget_dialog_requires_cancel_or_settings_and_never_replays() {
        let ctx = Context::default();
        let mut app = Browser::new(
            &ctx,
            Loader::new().unwrap(),
            Url::parse(HOME).unwrap(),
            false,
        );
        app.profile.state.ram = Limit::Two;
        for label in ["Cancel", "Change settings"] {
            app.memory.simulate((2 << 30) - MIB / 2);
            app.open(&ctx, TOUR);
            let mut frame = |events| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 700.))),
                        events,
                        ..Default::default()
                    },
                    |ctx| app.memory_popup(ctx),
                )
            };
            // Let the modal establish its size before targeting its button.
            frame(vec![]);
            frame(vec![]);
            let pos = frame(vec![])
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() / 2.)
                    }
                    _ => None,
                })
                .unwrap();
            for pressed in [true, false] {
                frame(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            assert!(app.memory.warning.is_none());
            assert_eq!(
                app.panel == Some(Panel::Settings),
                label == "Change settings"
            );
            assert!(app.tab().home());
        }
    }
    #[test]
    fn blocked_actions_leave_tabs_and_navigation_intact() {
        let ctx = Context::default();
        let mut app = Browser::new(
            &ctx,
            Loader::new().unwrap(),
            Url::parse(HOME).unwrap(),
            false,
        );
        app.profile.state.ram = Limit::Two;
        app.memory.simulate((2 << 30) - MIB / 2);
        let url = Url::parse(TOUR).unwrap();
        app.open(&ctx, TOUR);
        assert!(
            app.memory
                .warning
                .take()
                .unwrap()
                .contains("Opening this page")
        );
        app.split_link(&ctx, url.clone());
        app.duplicate(0);
        app.new_window(url.clone());
        assert!(
            app.tab().home()
                && app.splits.is_empty()
                && app.tabs.len() == 1
                && app.spawn_window.is_none()
        );
        app.memory.warning = None;
        app.profile.state.ram = Limit::Four;
        assert!(app.tab().home());
        assert!(app.navigate(url));
        assert_eq!(app.tab().url().as_str(), TOUR);
    }
}
