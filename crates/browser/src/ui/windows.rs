//! Render normal windows sequentially with one profile lock, network session
//! and memory monitor. Private windows keep the separate-process boundary.
use super::*;

pub(super) struct Desktop {
    primary: Browser,
    windows: Vec<(ViewportId, Browser)>,
    serial: u64,
}

impl Desktop {
    pub(super) fn new(primary: Browser) -> Self {
        Self {
            primary,
            windows: vec![],
            serial: 0,
        }
    }
}

impl Browser {
    pub(super) fn new_window(&mut self, url: Url) {
        if self.permit(crate::memory::WINDOW, "Opening a window") {
            self.spawn_window = Some(url);
            self.popup = None;
        }
    }
    fn swap_session(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.profile, &mut other.profile);
        std::mem::swap(&mut self.loader, &mut other.loader);
        // Dialogs belong to the window that attempted the action.
        std::mem::swap(&mut self.memory.warning, &mut other.memory.warning);
        std::mem::swap(&mut self.memory, &mut other.memory);
    }
    fn closing(&self, ctx: &Context) -> bool {
        ctx.input(|i| i.viewport().close_requested()) && (self.quitting || !self.downloads.active())
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // Reserve pending loads across all normal windows before admitting
        // another tab, even if its renderer has yet to allocate memory.
        self.primary.memory.reserved = self.primary.pending_cost()
            + self
                .windows
                .iter()
                .map(|(_, w)| w.pending_cost())
                .sum::<u64>();
        self.primary.draw(ctx);
        let mut create = self.primary.spawn_window.take();
        self.windows.retain_mut(|(id, window)| {
            self.primary.swap_session(window);
            let keep = ctx.show_viewport_immediate(
                *id,
                ViewportBuilder::default()
                    .with_title("Tarnished")
                    .with_inner_size([1100., 780.])
                    .with_min_inner_size([480., 380.]),
                |ctx, class| {
                    if class == ViewportClass::Embedded {
                        return false;
                    }
                    window.draw(ctx);
                    !window.closing(ctx)
                },
            );
            self.primary.swap_session(window);
            if create.is_none() {
                create = window.spawn_window.take();
            }
            keep
        });
        if let Some(url) = create {
            self.serial += 1;
            let mut window =
                Browser::window(self.primary.loader.clone(), url, self.primary.scripts);
            window.landscape = self.primary.landscape.clone();
            window.current().zoom = self.primary.profile.state.zoom;
            self.windows
                .push((ViewportId::from_hash_of(("window", self.serial)), window));
            ctx.request_repaint();
        }
        if self.primary.closing(ctx)
            && let Some((_, mut next)) = self.windows.pop()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.primary.swap_session(&mut next);
            self.primary = next;
            ctx.request_repaint();
        }
    }
}
