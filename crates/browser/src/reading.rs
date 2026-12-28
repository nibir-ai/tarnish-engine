//! Find and selection use the text actually shaped by the renderer. A new
//! document never inherits the previous page's match locations or selection.
use eframe::egui::*;
use tarnish_engine::{PageInfo, TextLine};

type Point = (usize, usize);
#[derive(Default)]
pub struct Reading {
    pub open: bool,
    pub focus: bool,
    pub query: String,
    pub current: usize,
    pub matches: Vec<(usize, usize, usize)>,
    selection: Option<(Point, Point)>,
}
impl Reading {
    pub fn refresh(&mut self, info: &PageInfo) {
        self.selection = None;
        self.matches.clear();
        if self.query.is_empty() {
            return;
        }
        let Ok(needle) = regex::RegexBuilder::new(&regex::escape(&self.query))
            .case_insensitive(true)
            .build()
        else {
            return;
        };
        for (idx, line) in info.lines.iter().enumerate() {
            for found in needle.find_iter(&line.text) {
                self.matches.push((idx, found.start(), found.end()));
                if self.matches.len() >= 10000 {
                    break;
                }
            }
            if self.matches.len() >= 10000 {
                break;
            }
        }
        self.current = self.current.min(self.matches.len().saturating_sub(1));
    }
    pub fn find_bar(&mut self, ctx: &Context, info: &PageInfo) -> Option<f32> {
        if !self.open {
            return None;
        }
        let mut jump = false;
        TopBottomPanel::top("find")
            .frame(
                Frame::NONE
                    .inner_margin(Margin::symmetric(12, 6))
                    .fill(crate::icons::SURFACE),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Find");
                    let field = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .id_salt("find_query")
                            .char_limit(256)
                            .desired_width((ui.available_width() - 235.).clamp(90., 230.))
                            .hint_text("Search this page"),
                    );
                    if self.focus {
                        field.request_focus();
                        self.focus = false;
                    }
                    if field.changed() {
                        self.current = 0;
                        self.refresh(info);
                        jump = true;
                    }
                    let n = self.matches.len();
                    let count = if n == 0 { 0 } else { self.current + 1 };
                    ui.label(format!("{count} / {n}"));
                    let enter = (field.has_focus() || field.lost_focus())
                        && ctx.input(|i| i.key_pressed(Key::Enter));
                    let backward = ctx.input(|i| i.modifiers.shift);
                    let prev = ui.small_button("Previous").clicked() || enter && backward;
                    let next = ui.small_button("Next").clicked() || enter && !backward;
                    if prev || next {
                        if n > 0 {
                            self.current = (self.current + if prev { n - 1 } else { 1 }) % n;
                        }
                        field.request_focus();
                        jump = true;
                    }
                    if ui.small_button("Close").clicked() {
                        self.open = false;
                    }
                });
            });
        if !jump {
            return None;
        }
        let (i, _, _) = *self.matches.get(self.current)?;
        Some((info.lines.get(i)?.rect[1] - 64.).max(0.))
    }
    fn nearest(info: &PageInfo, point: Vec2) -> Option<Point> {
        let (index, line) = info.lines.iter().enumerate().min_by_key(|(_, line)| {
            let [x, y, w, h] = line.rect;
            let dx = (x - point.x).max(point.x - x - w).max(0.);
            let dy = (y - point.y).max(point.y - y - h).max(0.);
            (dx * dx + dy * dy * 4.) as u64
        })?;
        let offset = line
            .stops
            .iter()
            .min_by_key(|(_, x)| ((point.x - *x as f32 / 4.).abs() * 4.) as u64)?
            .0;
        line.text
            .is_char_boundary(offset)
            .then_some((index, offset))
    }
    fn ranges(&self, info: &PageInfo) -> Vec<(usize, usize, usize)> {
        let Some((a, b)) = self.selection else {
            return vec![];
        };
        let (start, end) = (a.min(b), a.max(b));
        if end.0 >= info.lines.len() {
            return vec![];
        }
        (start.0..=end.0)
            .map(|i| {
                (
                    i,
                    if i == start.0 { start.1 } else { 0 },
                    if i == end.0 {
                        end.1
                    } else {
                        info.lines[i].text.len()
                    },
                )
            })
            .collect()
    }
    pub fn selected(&self, info: &PageInfo) -> String {
        self.ranges(info)
            .into_iter()
            .filter_map(|(i, a, b)| info.lines[i].text.get(a..b))
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn interact(
        &mut self,
        info: &PageInfo,
        resp: &Response,
        p: &Painter,
        zoom: f32,
        scroll: f32,
        focused: bool,
    ) {
        let ctx = p.ctx();
        let origin = resp.rect.min - vec2(0., scroll * zoom);
        if resp.clicked() {
            self.selection = None;
        }
        if resp.dragged_by(PointerButton::Primary)
            && let Some(at) = resp.interact_pointer_pos()
        {
            if resp.drag_started()
                && let Some(point) = ctx
                    .input(|i| i.pointer.press_origin())
                    .and_then(|pos| Self::nearest(info, (pos - origin) / zoom))
            {
                self.selection = Some((point, point));
            }
            if let Some((_, end)) = &mut self.selection
                && let Some(point) = Self::nearest(info, (at - origin) / zoom)
            {
                *end = point;
            }
        }
        if resp.hovered()
            && let Some(pos) = resp.hover_pos()
        {
            let at = (pos - origin) / zoom;
            if info.lines.iter().any(|l| {
                let [x, y, w, h] = l.rect;
                at.x >= x && at.x <= x + w && at.y >= y && at.y <= y + h
            }) {
                ctx.set_cursor_icon(CursorIcon::Text);
            }
        }
        if focused && !ctx.wants_keyboard_input() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A))
                && let Some(last) = info.lines.last()
            {
                self.selection = Some(((0, 0), (info.lines.len() - 1, last.text.len())));
            }
            if self.selection.is_some()
                && ctx.input(|i| {
                    i.events.contains(&Event::Copy) || i.modifiers.command && i.key_pressed(Key::C)
                })
            {
                let s = self.selected(info);
                if !s.is_empty() {
                    ctx.copy_text(s);
                }
            }
        }
        let mark = |line: &TextLine, a: usize, b: usize, color| {
            let top = origin.y + line.rect[1] * zoom;
            let height = line.rect[3] * zoom;
            if a == b || top > resp.rect.bottom() || top + height < resp.rect.top() {
                return;
            }
            let x = |offset| {
                line.stops
                    .iter()
                    .min_by_key(|(byte, _)| byte.abs_diff(offset))
                    .map_or(0., |(_, x)| *x as f32 / 4.)
            };
            let (left, right) = (x(a), x(b));
            p.rect_filled(
                Rect::from_min_size(
                    pos2(origin.x + left.min(right) * zoom, top),
                    vec2((left - right).abs() * zoom, height),
                ),
                2,
                color,
            );
        };
        if self.open {
            for (k, &(i, a, b)) in self.matches.iter().enumerate() {
                if let Some(line) = info.lines.get(i) {
                    mark(
                        line,
                        a,
                        b,
                        if k == self.current {
                            Color32::from_rgba_unmultiplied(255, 130, 20, 134)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 208, 10, 96)
                        },
                    );
                }
            }
        }
        for (i, a, b) in self.ranges(info) {
            mark(
                &info.lines[i],
                a,
                b,
                Color32::from_rgba_unmultiplied(213, 171, 86, 108),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_and_selection_follow_utf8_offsets() {
        let mut e = tarnish_engine::Engine::parse(
            url::Url::parse("about:blank").unwrap(),
            "<p>Café Tarnish</p><p>Tarnish Café</p>",
        );
        e.load(Default::default(), false);
        let info = e.layout(tarnish_engine::View::new(300, 200));
        let mut r = Reading {
            query: "CAFÉ".into(),
            ..Default::default()
        };
        r.refresh(info);
        assert_eq!(r.matches.len(), 2);
        r.selection = Some(((1, 7), (0, 6)));
        assert_eq!(r.selected(info), "Tarnish\nTarnish");
        let rect = info.lines[0].rect;
        assert_eq!(Reading::nearest(info, vec2(rect[0], rect[1])), Some((0, 0)));
    }
}
