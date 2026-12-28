//! Inline decorations share the paragraph's shaping and break opportunities.
//! Reserve the two outer edges before breaking, then slice the box at wraps.
use super::*;
use cosmic_text::{LayoutLine, LayoutRun};
use std::rc::Rc;

pub(super) struct Decoration {
    background: Color,
    color: Color,
    font: Font,
    border: Rect<LengthPercentage>,
    padding: Rect<LengthPercentage>,
    margin: Rect<LengthPercentageAuto>,
    action: Option<Action>,
}

#[derive(Clone)]
pub(super) struct Layer {
    decoration: Rc<Decoration>,
    pub(super) first: bool,
    last: bool,
}

impl Flow {
    pub(super) fn open_inline(&mut self, style: &Computed, action: &Option<Action>) -> bool {
        let s = &style.layout;
        if style.background[3] == 0
            && s.padding == zero()
            && s.border == zero()
            && s.margin.left == zero()
            && s.margin.right == zero()
        {
            return false;
        }
        self.layers.push(Layer {
            decoration: Rc::new(Decoration {
                background: style.background,
                color: style.border_color.unwrap_or(style.font.color),
                font: style.font,
                border: s.border,
                padding: s.padding,
                margin: s.margin,
                action: action.clone(),
            }),
            first: true,
            last: false,
        });
        true
    }

    pub(super) fn close_inline(&mut self) {
        let layer = self.layers.pop().unwrap();
        if let Some(last) = self
            .spans
            .last_mut()
            .and_then(|s| s.layers.get_mut(self.layers.len()))
            && Rc::ptr_eq(&last.decoration, &layer.decoration)
        {
            last.last = true;
        }
    }
}

fn resolve(v: LengthPercentage, width: f32) -> f32 {
    let raw = v.into_raw();
    if raw.uses_percentage() {
        raw.value() * width
    } else {
        raw.value()
    }
}
fn margin(v: LengthPercentageAuto, width: f32) -> f32 {
    if v.is_auto() {
        return 0.;
    }
    let raw = v.into_raw();
    if raw.uses_percentage() {
        raw.value() * width
    } else {
        raw.value()
    }
}

impl Decoration {
    fn edges(&self, width: f32) -> [f32; 2] {
        [
            margin(self.margin.left, width)
                + resolve(self.padding.left, width)
                + resolve(self.border.left, width),
            margin(self.margin.right, width)
                + resolve(self.padding.right, width)
                + resolve(self.border.right, width),
        ]
    }
}

#[derive(Clone)]
struct Line {
    index: usize,
    rtl: bool,
    line: LayoutLine,
    top: f32,
    height: f32,
    baseline: f32,
}

#[derive(Clone)]
pub(crate) struct Paragraph {
    buffer: Buffer,
    strut: Metrics,
    continuation: bool,
    gap_action: Option<Action>,
    lines: Vec<Line>,
    width: Option<Option<f32>>,
}

fn inline_metrics(f: Font) -> Metrics {
    Metrics::new(f.size, f.fixed_line_height.unwrap_or(f.size * f.leading))
}

// CSS 2.2 §10.8.1. Half the leading goes on each side of the font.
// Include the block's zero-width strut even when all the text is shifted.
fn line_metrics(line: &LayoutLine, spans: &[Span], strut: Metrics, metrics: Metrics) -> (f32, f32) {
    if !line
        .glyphs
        .iter()
        .any(|g| spans[g.metadata].font.baseline_shift != 0.)
    {
        let height = line.line_height_opt.unwrap_or(metrics.line_height);
        return ((height + line.max_ascent - line.max_descent) / 2., height);
    }
    let bounds = |m: Metrics, shift: f32, s: &Span| {
        let above = (m.line_height + m.font_size * (s.ascent - s.descent)) / 2. - shift;
        (above, m.line_height - above)
    };
    let mut extents = bounds(strut, 0., &spans[line.glyphs[0].metadata]);
    for g in &line.glyphs {
        let span = &spans[g.metadata];
        let (above, below) = bounds(inline_metrics(span.font), span.font.baseline_shift, span);
        extents.0 = extents.0.max(above);
        extents.1 = extents.1.max(below);
    }
    (extents.0, extents.0 + extents.1)
}

impl Paragraph {
    pub(super) fn new(
        buffer: Buffer,
        parent: Font,
        continuation: bool,
        gap_action: Option<Action>,
    ) -> Self {
        Self {
            buffer,
            strut: inline_metrics(parent),
            continuation,
            gap_action,
            lines: vec![],
            width: None,
        }
    }

    // Preserve a single searchable/selectable line when separate flex
    // items from the same text run land next to each other.
    pub(super) fn record_line(&self, info: &mut PageInfo, line: crate::TextLine) {
        let lines = &mut info.lines;
        if self.continuation
            && let Some(prev) = lines.last_mut()
            && prev.rect[1] == line.rect[1]
            && prev.rect[3] == line.rect[3]
            && line.rect[0] >= prev.rect[0] + prev.rect[2]
        {
            let right = prev.rect[0] + prev.rect[2];
            if let Some(action) = &self.gap_action {
                info.regions.push(Region {
                    rect: [right, line.rect[1], line.rect[0] - right, line.rect[3]],
                    action: action.clone(),
                });
            }
            prev.text.push(' ');
            let offset = prev.text.len();
            prev.text.push_str(&line.text);
            prev.stops
                .extend(line.stops.into_iter().map(|(i, x)| (offset + i, x)));
            prev.rect[2] = line.rect[0] + line.rect[2] - prev.rect[0];
        } else {
            lines.push(line);
        }
    }

    pub(super) fn measure(
        &mut self,
        fonts: &mut FontSystem,
        spans: &mut [Span],
        width: Option<f32>,
    ) -> Size<f32> {
        if !spans.iter().any(|s| {
            !s.layers.is_empty() || s.font.baseline_shift != 0. || s.font.word_spacing != 0.
        }) {
            return measure_text(&mut self.buffer, fonts, width);
        }
        let width = width.map(|v| v.max(1.));
        if self.width != Some(width) {
            self.width = Some(width);
            self.lines.clear();
            let metrics = self.buffer.metrics();
            let wrap = self.buffer.wrap();
            let hint = self.buffer.hinting();
            let mut top = 0.;
            for (index, source) in self.buffer.lines.iter_mut().enumerate() {
                let mut shape = source.shape(fonts, 8).clone();
                for part in &mut shape.spans {
                    for glyph in part.words.iter_mut().flat_map(|w| &mut w.glyphs) {
                        let span = &mut spans[glyph.metadata];
                        // CSS Text 3 §7.1 applies to surviving word separators,
                        // including non-breaking spaces, before line breaking.
                        if span.font.word_spacing != 0.
                            && glyph.x_advance > 0.
                            && matches!(
                                source.text().get(glyph.start..glyph.end),
                                Some(
                                    " " | "\u{a0}"
                                        | "\u{1361}"
                                        | "\u{10100}"
                                        | "\u{10101}"
                                        | "\u{1039f}"
                                        | "\u{1091f}"
                                )
                            )
                        {
                            glyph.x_advance =
                                (glyph.x_advance + span.font.word_spacing / span.font.size).max(0.);
                        }
                        span.ascent = glyph.ascent;
                        span.descent = glyph.descent;
                        let [left, right] =
                            span.insets(glyph.start, glyph.end, width.unwrap_or_default());
                        glyph.x_advance += (left + right) / span.font.size;
                    }
                }
                for mut line in
                    shape.layout(metrics.font_size, width, wrap, source.align(), None, hint)
                {
                    // Leave actual glyph coordinates for paint, selection and link hits.
                    for g in &mut line.glyphs {
                        let [left, right] =
                            spans[g.metadata].insets(g.start, g.end, width.unwrap_or_default());
                        g.y += spans[g.metadata].font.baseline_shift;
                        g.x += left;
                        g.w -= left + right;
                    }
                    let (above, height) = line_metrics(&line, spans, self.strut, metrics);
                    let baseline = top + above;
                    self.lines.push(Line {
                        index,
                        rtl: shape.rtl,
                        line,
                        top,
                        height,
                        baseline,
                    });
                    top += height;
                }
            }
        }
        Size {
            width: self
                .lines
                .iter()
                .map(|l| l.line.w.ceil())
                .fold(0., f32::max),
            height: self.lines.last().map_or(0., |l| l.top + l.height),
        }
    }

    pub(crate) fn layout_runs(&self) -> impl Iterator<Item = LayoutRun<'_>> {
        let plain = self
            .width
            .is_none()
            .then(|| self.buffer.layout_runs())
            .into_iter()
            .flatten();
        plain.chain(self.lines.iter().map(|l| LayoutRun {
            line_i: l.index,
            text: self.buffer.lines[l.index].text(),
            rtl: l.rtl,
            glyphs: &l.line.glyphs,
            decorations: &l.line.decorations,
            line_y: l.baseline,
            line_top: l.top,
            line_height: l.height,
            line_w: l.line.w,
        }))
    }
}

impl Span {
    pub(super) fn has_box_target(&self, action: &Action) -> bool {
        self.layers
            .iter()
            .any(|l| l.decoration.action.as_ref() == Some(action))
    }

    fn insets(&self, start: usize, end: usize, width: f32) -> [f32; 2] {
        let mut inset = [0.; 2];
        for layer in &self.layers {
            let edges = layer.decoration.edges(width);
            if layer.first && start == self.start {
                inset[0] += edges[0];
            }
            if layer.last && end == self.end {
                inset[1] += edges[1];
            }
        }
        inset
    }
}

pub(super) fn fragments(
    scene: &mut Scene,
    run: &LayoutRun,
    spans: &[Span],
    [x, y, width]: [f32; 3],
    clip: Clip,
) {
    // Walk each nesting level from outside in. A continuation has no side
    // border, padding or margin at the line break (box-decoration-break: slice).
    let depth = run
        .glyphs
        .iter()
        .map(|g| spans[g.metadata].layers.len())
        .max()
        .unwrap_or(0);
    for level in 0..depth {
        for group in run.glyphs.chunk_by(|a, b| {
            let layer = |i: usize| {
                spans[i]
                    .layers
                    .get(level)
                    .map(|l| Rc::as_ptr(&l.decoration))
            };
            layer(a.metadata) == layer(b.metadata)
        }) {
            let a = &group[0];
            let b = group.last().unwrap();
            let first = &spans[a.metadata];
            let last = &spans[b.metadata];
            let Some(layer) = first.layers.get(level) else {
                continue;
            };
            let d = &layer.decoration;
            let opening = layer.first && a.start == first.start;
            let closing = last.layers[level].last && b.end == last.end;
            let mut widths = d.border.map(|v| resolve(v, width));
            let mut left = x + a.x;
            let mut right = x + b.x + b.w;
            if opening {
                left -= first.layers[level..]
                    .iter()
                    .filter(|l| l.first)
                    .map(|l| l.decoration.edges(width)[0])
                    .sum::<f32>()
                    - margin(d.margin.left, width);
            } else {
                widths.left = 0.;
            }
            if closing {
                right += last.layers[level..]
                    .iter()
                    .filter(|l| l.last)
                    .map(|l| l.decoration.edges(width)[1])
                    .sum::<f32>()
                    - margin(d.margin.right, width);
            } else {
                widths.right = 0.;
            }
            let top = y + run.line_y + d.font.baseline_shift
                - (d.font.size * first.ascent).round()
                - resolve(d.padding.top, width)
                - widths.top;
            let bottom = y
                + run.line_y
                + d.font.baseline_shift
                + (d.font.size * first.descent).round()
                + resolve(d.padding.bottom, width)
                + widths.bottom;
            let rect = [left, top, right - left, bottom - top];
            if let Some(action) = &d.action
                && let Some(rect) = clip.intersect(rect)
            {
                scene.info.regions.push(Region {
                    rect,
                    action: action.clone(),
                });
            }
            scene.list.push(Item {
                clip,
                rect,
                content: Content::Box {
                    background: d.background,
                    border: d.color,
                    widths,
                    radius: 0.,
                },
            });
        }
    }
}

impl Flow {
    // Taffy wraps atomic inlines as flex items. Give it breakable text
    // between boxes in word-sized pieces, retaining style changes mid-word.
    pub(super) fn mixed_text(&mut self, b: &mut Builder, spans: Vec<Span>) {
        let mut word = Vec::new();
        for mut span in spans {
            let mut pieces = span.text.split(' ').peekable();
            while let Some(piece) = pieces.next() {
                if !piece.is_empty() {
                    let mut part = Span {
                        ascent: 0.,
                        descent: 0.,
                        text: piece.to_owned(),
                        anchors: std::mem::take(&mut span.anchors),
                        font: span.font,
                        action: span.action.clone(),
                        layers: span.layers.clone(),
                        start: 0,
                        end: 0,
                    };
                    for (original, layer) in span.layers.iter_mut().zip(&mut part.layers) {
                        original.first = false;
                        layer.last &= pieces.peek().is_none();
                    }
                    word.push(part);
                }
                if pieces.peek().is_some() {
                    if !word.is_empty() {
                        self.paragraph(b, std::mem::take(&mut word), true);
                    }
                    self.gap_before = Some(span.font.word_spacing);
                    self.gap_action = span.action.clone();
                }
            }
        }
        if !word.is_empty() {
            self.paragraph(b, word, true);
        }
    }

    pub(super) fn line_spacing(&self, b: &mut Builder) -> f32 {
        let Some(&spacing) = self.gaps.iter().skip(1).flatten().next() else {
            return 0.;
        };
        let f = self.parent_font;
        let mut buffer = Buffer::new(&mut b.engine.fonts, metrics(f));
        buffer.set_rich_text([(" ", attrs(f))], &attrs(f), Shaping::Advanced, None);
        let space: f32 = buffer
            .line_shape(&mut b.engine.fonts, 0)
            .into_iter()
            .flat_map(|l| &l.spans)
            .flat_map(|s| &s.words)
            .map(|w| w.width(f.size))
            .sum();
        // A flex gap disappears automatically when the line wraps.
        if self.gaps.iter().skip(1).all(|v| *v == Some(spacing)) {
            return (space + spacing).max(0.);
        }
        for (&id, &gap) in self.line.iter().zip(&self.gaps).skip(1) {
            if let Some(extra) = gap {
                let mut style = b.tree.style(id).unwrap().clone();
                if !style.margin.left.into_raw().uses_percentage() {
                    style.margin.left =
                        length(margin(style.margin.left, 0.) + (space + extra).max(0.));
                    b.tree.set_style(id, style).unwrap();
                }
            }
        }
        0.
    }
}
