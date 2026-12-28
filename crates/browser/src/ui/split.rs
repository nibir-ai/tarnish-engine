// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! A split group owns a small tree of tab indices. Tabs keep their own
//! history, renderer, scroll offset, selection and zoom when panes move.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Arrangement {
    Horizontal,
    Vertical,
    Grid,
}

#[derive(Clone, Debug)]
pub(super) enum Tree {
    Tab(usize),
    Pair {
        across: bool,
        fraction: f32,
        children: Box<[Tree; 2]>,
    },
}
impl Tree {
    fn pair(across: bool, first: Tree, second: Tree, fraction: f32) -> Self {
        Self::Pair {
            across,
            fraction,
            children: Box::new([first, second]),
        }
    }
    fn arranged(tabs: &[usize], how: Arrangement) -> Self {
        if tabs.len() == 1 {
            return Self::Tab(tabs[0]);
        }
        if how == Arrangement::Grid && tabs.len() > 2 {
            let (a, b) = tabs.split_at(2);
            return Self::pair(
                false,
                Self::arranged(a, Arrangement::Horizontal),
                Self::arranged(b, Arrangement::Horizontal),
                0.5,
            );
        }
        Self::pair(
            how != Arrangement::Vertical,
            Self::Tab(tabs[0]),
            Self::arranged(&tabs[1..], how),
            1. / tabs.len() as f32,
        )
    }
    pub(super) fn members(&self) -> Vec<usize> {
        match self {
            Self::Tab(i) => vec![*i],
            Self::Pair { children, .. } => children.iter().flat_map(Tree::members).collect(),
        }
    }
    fn remove(self, tab: usize) -> Option<Self> {
        match self {
            Self::Tab(i) => (i != tab).then_some(self),
            Self::Pair {
                children,
                across,
                fraction,
            } => {
                let [a, b] = *children;
                match (a.remove(tab), b.remove(tab)) {
                    (Some(a), Some(b)) => Some(Self::pair(across, a, b, fraction)),
                    (a, b) => a.or(b),
                }
            }
        }
    }
    fn insert(&mut self, tab: usize, target: usize, across: bool, before: bool) {
        match self {
            Self::Tab(id) if *id == target => {
                let (a, b) = if before { (tab, target) } else { (target, tab) };
                *self = Self::pair(across, Self::Tab(a), Self::Tab(b), 0.5);
            }
            Self::Tab(_) => {}
            Self::Pair { children, .. } => {
                for child in children.iter_mut() {
                    child.insert(tab, target, across, before);
                }
            }
        }
    }
    pub(super) fn remap(&mut self, map: &impl Fn(usize) -> usize) {
        match self {
            Self::Tab(id) => *id = map(*id),
            Self::Pair { children, .. } => {
                for child in children.iter_mut() {
                    child.remap(map);
                }
            }
        }
    }
    fn panes(&mut self, ui: &mut Ui, rect: Rect, id: Id, out: &mut Vec<(usize, Rect)>) {
        match self {
            Self::Tab(tab) => out.push((*tab, rect)),
            Self::Pair {
                across,
                fraction,
                children,
            } => {
                let axis = usize::from(!*across);
                let length = rect.size()[axis].max(1.);
                let bound = ((if *across { 120. } else { 94. }) / length).min(0.45);
                let mut a = rect;
                let mut b = rect;
                let mut line = rect;
                let divider = rect.min[axis] + length * fraction.clamp(bound, 1. - bound);
                // zen-split-view.css uses one extra pixel between columns.
                let gap = zen::ELEMENT_SEPARATION + f32::from(*across);
                let margin = (gap / 2.).min(length * 0.04);
                a.max[axis] = divider - margin;
                b.min[axis] = divider + margin;
                line.min[axis] = a.max[axis];
                line.max[axis] = b.min[axis];
                let response = ui
                    .interact(line, id, Sense::click_and_drag())
                    .on_hover_cursor(if *across {
                        CursorIcon::ResizeHorizontal
                    } else {
                        CursorIcon::ResizeVertical
                    });
                if response.double_clicked() {
                    *fraction = 0.5;
                }
                if response.dragged()
                    && let Some(pt) = response.interact_pointer_pos()
                {
                    *fraction = ((pt[axis] - rect.min[axis]) / length).clamp(bound, 1. - bound);
                }
                ui.painter().rect_filled(
                    line,
                    0,
                    if response.hovered() || response.dragged() {
                        ACCENT
                    } else {
                        STRIP
                    },
                );
                children[0].panes(ui, a, id.with(0), out);
                children[1].panes(ui, b, id.with(1), out);
            }
        }
    }
}

impl Browser {
    pub(super) fn group(&self, tab: usize) -> Option<usize> {
        self.splits.iter().position(|t| t.members().contains(&tab))
    }
    pub(super) fn detach(&mut self, tab: usize) {
        if let Some(index) = self.group(tab) {
            let tree = self.splits.remove(index);
            if let Some(rest @ Tree::Pair { .. }) = tree.remove(tab) {
                self.splits.push(rest);
            }
        }
    }
    fn join(&mut self, ctx: &Context, tab: usize, target: usize, across: bool, before: bool) {
        if tab == target || tab >= self.tabs.len() || target >= self.tabs.len() {
            return;
        }
        let group = self.group(target);
        if let Some(index) = group
            && self.group(tab) != group
            && self.splits[index].members().len() >= 4
        {
            self.notify(ctx, "A split view holds up to four tabs");
            return;
        }
        if !self.tabs[tab].started()
            && !self.tabs[tab].home()
            && !self.permit(crate::memory::PAGE, "Adding a pane")
        {
            return;
        }
        self.detach(tab);
        let mut tree = self
            .group(target)
            .map_or(Tree::Tab(target), |i| self.splits.remove(i));
        tree.insert(tab, target, across, before);
        self.splits.push(tree);
        self.active = tab;
        self.popup = None;
    }
    pub(super) fn split_link(&mut self, ctx: &Context, url: Url) {
        let target = self.active;
        if self
            .group(target)
            .is_some_and(|i| self.splits[i].members().len() >= 4)
        {
            self.notify(ctx, "Unsplit a pane before adding a fifth tab");
            return;
        }
        let count = self.tabs.len();
        self.create(url);
        if self.tabs.len() != count {
            self.join(ctx, count, target, true, false);
        }
    }
    pub(super) fn arrange(&mut self, ctx: &Context, how: Arrangement) {
        let active = self.active;
        if self.group(active).is_none() {
            if self.tabs.len() == 1 {
                self.split_link(ctx, Url::parse(HOME).unwrap());
                if self.tabs.len() == 1 {
                    return;
                }
            } else {
                let next = (active + 1) % self.tabs.len();
                self.join(ctx, next, active, true, false);
                self.active = active;
            }
        }
        if let Some(i) = self.group(active) {
            self.splits[i] = Tree::arranged(&self.splits[i].members(), how);
        }
        self.popup = None;
    }
    pub(super) fn unsplit_all(&mut self) {
        if let Some(i) = self.group(self.active) {
            self.splits.remove(i);
        }
        self.popup = None;
    }
    pub(super) fn split_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.strong("Split view");
        let [h, v, g, u] = self.profile.state.split_keys;
        for (how, label, key) in [
            (Arrangement::Horizontal, "Side by side", h),
            (Arrangement::Vertical, "Stacked", v),
            (Arrangement::Grid, "Grid", g),
        ] {
            if command(ui, label, &format!("Ctrl+Alt+{key}"), None) {
                self.arrange(&ctx, how);
            }
        }
        if self.group(self.active).is_some() {
            if command(ui, "Remove active tab from split", "", None) {
                self.detach(self.active);
                self.popup = None;
            }
            if command(ui, "Unsplit all", &format!("Ctrl+Alt+{u}"), None) {
                self.unsplit_all();
            }
        }
        ui.separator();
        if command(ui, "Add new tab to split", "", None) {
            self.split_link(&ctx, Url::parse(HOME).unwrap());
        }
        let mut add = None;
        for (i, tab) in self.tabs.iter().enumerate() {
            if i != self.active
                && (self.group(i).is_none() || self.group(i) != self.group(self.active))
                && ui
                    .button(format!("Add {} · {}", i + 1, shortened(tab.title(), 22)))
                    .clicked()
            {
                add = Some(i);
            }
        }
        if let Some(i) = add {
            self.join(&ctx, i, self.active, true, false);
        }
    }
    pub(super) fn move_tab(&mut self, from: usize, to: usize) {
        if from == to || from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let remap = |i: usize| {
            if i == from {
                to
            } else if from < i && i <= to {
                i - 1
            } else if to <= i && i < from {
                i + 1
            } else {
                i
            }
        };
        let moved = self.tabs.remove(from);
        self.tabs.insert(to, moved);
        self.active = remap(self.active);
        for group in &mut self.splits {
            group.remap(&remap);
        }
    }
    pub(super) fn pin(&mut self, index: usize) {
        self.tabs[index].pinned = !self.tabs[index].pinned;
        let boundary = self.tabs.iter().filter(|t| t.pinned).count();
        self.move_tab(index, boundary - usize::from(self.tabs[index].pinned));
    }
    pub(super) fn request_unload(&mut self, i: usize) {
        if self.tabs[i].has_edits() {
            self.confirm_unload = Some(i);
        } else {
            self.tabs[i].unload();
        }
    }
    pub(super) fn tab_menu(&mut self, ui: &mut Ui, i: usize) {
        if ui
            .button(if self.tabs[i].pinned {
                "Unpin tab"
            } else {
                "Pin tab"
            })
            .clicked()
        {
            self.pin(i);
            ui.close();
            return;
        }
        if i != self.active && ui.button("Split with active tab").clicked() {
            self.join(ui.ctx(), i, self.active, true, false);
            ui.close();
        }
        if self.group(i).is_some() && ui.button("Remove from split").clicked() {
            self.detach(i);
            self.active = i;
            ui.close();
        }
        if ui.button("Duplicate tab").clicked() {
            self.duplicate(i);
            ui.close();
        }
        if ui.button("Copy address").clicked() {
            ui.ctx().copy_text(self.tabs[i].url().to_string());
            ui.close();
        }
        if !self.tabs[i].home() {
            ui.separator();
            if ui.button("Unload page to free RAM").clicked() {
                self.request_unload(i);
                ui.close();
            }
            if self.tabs[i]
                .page
                .as_ref()
                .is_some_and(|page| page.info.scripts_running)
            {
                ui.weak("Unloading resets changes made by scripts.");
            }
        }
    }
    pub(super) fn workspace(&mut self, ui: &mut Ui, r: Rect) {
        let group = self.group(self.active);
        let mut panes = vec![];
        if let Some(i) = group {
            self.splits[i].panes(ui, r, Id::new(("divider", i)), &mut panes);
        } else {
            panes.push((self.active, r));
        }
        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.pointer.any_pressed())
            && self.popup.is_none()
            && let Some(p) = pointer
            && let Some((i, _)) = panes
                .iter()
                .find(|(_, rect)| rect.contains(p) && ui.rect_contains_pointer(*rect))
        {
            self.active = *i;
        }
        let mut focused = self.active;
        let mut detach = None;
        for &(index, mut rect) in &panes {
            self.active = index;
            self.pane_focused = index == focused;
            let outer = rect;
            let radius = zen::BORDER_RADIUS;
            if self.pane_focused {
                // zen-browser-container.css and --zen-big-shadow
                ui.painter().add(
                    epaint::RectShape::filled(
                        outer.translate(vec2(0., 3.)),
                        radius,
                        Color32::from_black_alpha(61),
                    )
                    .with_blur_width(8.),
                );
            }
            ui.painter().rect_filled(outer, radius, BASE);
            if group.is_some() {
                let bar =
                    Rect::from_min_size(rect.min, vec2(rect.width(), 26_f32.min(rect.height())));
                let p = ui.painter().with_clip_rect(bar);
                let fg = if self.pane_focused { ACCENT } else { MUTED };
                p.rect_filled(outer, radius, SURFACE);
                let handle = ui
                    .interact(bar, Id::new(("handle", index)), Sense::click_and_drag())
                    .on_hover_cursor(CursorIcon::Grab)
                    .on_hover_text("Drag this pane to another edge");
                handle.widget_info(|| {
                    WidgetInfo::labeled(
                        WidgetType::Button,
                        true,
                        format!("Focus pane {}", self.tab().title()),
                    )
                });
                if handle.clicked() {
                    focused = index;
                }
                if handle.has_focus() {
                    p.rect_stroke(
                        bar.shrink(1.),
                        2,
                        Stroke::new(1.5_f32, fg),
                        StrokeKind::Inside,
                    );
                }
                if handle.drag_started() {
                    self.dragging = Some(index);
                }
                for x in [10., 14.] {
                    for y in [-4., 0., 4.] {
                        p.circle_filled(bar.left_center() + vec2(x, y), 1.1, fg);
                    }
                }
                p.text(
                    bar.left_center() + vec2(23., 0.),
                    Align2::LEFT_CENTER,
                    shortened(self.tab().title(), ((bar.width() - 70.) / 7.) as usize),
                    font(12.),
                    fg,
                );
                let center = bar.right_center() - vec2(15., 0.);
                let remove = ui.interact(
                    centered(center, 25., 23.),
                    Id::new(("detach", index)),
                    Sense::click(),
                );
                remove.widget_info(|| {
                    WidgetInfo::labeled(WidgetType::Button, true, "Remove from split")
                });
                icon(&p, center, 16., Icon::Detach, fg);
                if remove.has_focus() || remove.hovered() {
                    p.rect_stroke(remove.rect, 3, Stroke::new(1.5_f32, fg), StrokeKind::Inside);
                }
                if remove.on_hover_text("Remove from split").clicked() {
                    detach = Some(index);
                }
                rect.min.y = bar.max.y;
            }
            if rect.width() > 2. && rect.height() > 2. {
                let mut child =
                    ui.new_child(UiBuilder::new().id_salt(("pane", index)).max_rect(rect));
                child.set_clip_rect(rect);
                self.content(&mut child, rect);
            }
            if group.is_some() && self.pane_focused {
                ui.painter().rect_stroke(
                    outer,
                    radius,
                    Stroke::new(2_f32, ACCENT.gamma_multiply(0.72)),
                    StrokeKind::Inside,
                );
            }
            if self.active != index {
                focused = self.active;
            }
        }
        self.active = focused;
        self.pane_focused = true;
        if let Some(tab) = detach {
            self.detach(tab);
            self.active = tab;
        }
        if let Some(tab) = self.dragging {
            let released = ui.input(|i| i.pointer.any_released());
            if let Some(p) = pointer
                && let Some(&(target, rect)) =
                    panes.iter().find(|(i, r)| *i != tab && r.contains(p))
            {
                let relative = (p - rect.min) / rect.size();
                let across = (relative.x - 0.5).abs() >= (relative.y - 0.5).abs();
                let axis = usize::from(!across);
                let before = relative[axis] < 0.5;
                let mut overlay = rect;
                if before {
                    overlay.max[axis] = rect.center()[axis]
                } else {
                    overlay.min[axis] = rect.center()[axis]
                }
                ui.painter()
                    .rect_filled(overlay, 6, ACCENT.gamma_multiply(0.35));
                ui.painter().rect_stroke(
                    overlay,
                    6,
                    Stroke::new(2_f32, ACCENT),
                    StrokeKind::Inside,
                );
                if released {
                    self.join(ui.ctx(), tab, target, across, before);
                }
            }
            if released || !ui.input(|i| i.pointer.primary_down()) {
                self.dragging = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn browser(ctx: &Context) -> Browser {
        Browser::new(
            ctx,
            Loader::new().unwrap(),
            Url::parse(HOME).unwrap(),
            false,
        )
    }
    #[test]
    fn moving_closing_and_detaching_retain_live_tabs_and_enforce_four_panes() {
        let ctx = Context::default();
        let mut app = browser(&ctx);
        for _ in 0..3 {
            app.split_link(&ctx, Url::parse(HOME).unwrap());
        }
        app.tabs[1].edit = "keep this".into();
        app.arrange(&ctx, Arrangement::Grid);
        assert_eq!(app.splits[0].members(), [0, 1, 2, 3]);
        app.split_link(&ctx, Url::parse(HOME).unwrap());
        assert_eq!(app.tabs.len(), 4);
        app.join(&ctx, 3, 0, false, true);
        assert_eq!(app.splits[0].members(), [3, 0, 1, 2]);
        app.pin(1);
        assert!(app.tabs[0].pinned);
        assert_eq!(app.splits[0].members(), [3, 1, 0, 2]);
        app.close(&ctx, 3);
        assert_eq!(app.splits[0].members(), [1, 0, 2]);
        assert_eq!(app.active, 1);
        app.detach(1);
        assert!(app.group(1).is_none());
        app.active = 0;
        app.unsplit_all();
        assert_eq!(app.tabs[0].edit, "keep this");
        assert_eq!(app.tabs.len(), 3);
        assert!(app.splits.is_empty());
    }
    #[test]
    fn grid_has_four_distinct_rectangles() {
        let ctx = Context::default();
        let mut tree = Tree::arranged(&[0, 1, 2, 3], Arrangement::Grid);
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let mut panes = vec![];
                tree.panes(
                    ui,
                    Rect::from_min_size(Pos2::ZERO, vec2(900., 600.)),
                    Id::new("test"),
                    &mut panes,
                );
                assert_eq!(panes.len(), 4);
                for (tab, rect) in &panes {
                    assert!(rect.is_positive());
                    assert!(
                        panes
                            .iter()
                            .all(|(i, other)| i == tab || !other.intersects(*rect))
                    );
                }
            });
        });
    }
}
