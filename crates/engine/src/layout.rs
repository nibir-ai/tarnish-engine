//! Build anonymous inline formatting contexts between block children. Taffy
//! solves the box tree, calling back into our text and replaced-element sizing.
mod inline;
mod table;
use crate::{
    Action, Element, Engine, PageInfo, Region,
    css::{Color, Computed, Font, ObjectFit, Variables},
};
use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping};
use inline::{Layer, Paragraph};
use scraper::ElementRef;
use taffy::{prelude::*, style::Overflow};
use url::Url;

pub struct Scene {
    pub size: [u32; 2],
    pub canvas: Color,
    pub info: PageInfo,
    pub list: Vec<Item>,
}
/// Document-space padding edges accumulated through nested overflow boxes.
#[derive(Clone, Copy, PartialEq)]
pub struct Clip {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}
impl Clip {
    pub const UNBOUNDED: Self = Self {
        left: f32::NEG_INFINITY,
        top: f32::NEG_INFINITY,
        right: f32::INFINITY,
        bottom: f32::INFINITY,
    };
    pub fn intersect(self, [x, y, w, h]: [f32; 4]) -> Option<[f32; 4]> {
        let left = self.left.max(x);
        let top = self.top.max(y);
        let width = self.right.min(x + w) - left;
        let height = self.bottom.min(y + h) - top;
        (width > 0. && height > 0.).then_some([left, top, width, height])
    }
}
pub struct Item {
    pub clip: Clip,
    pub rect: [f32; 4],
    pub content: Content,
}
pub enum Content {
    Box {
        background: Color,
        border: Color,
        widths: Rect<f32>,
        radius: f32,
    },
    Text(Paragraph, Vec<Span>),
    Image(Url),
    Background(Option<Url>, crate::css::Background),
}
pub struct Span {
    ascent: f32,
    descent: f32,
    anchors: Vec<String>,
    pub text: String,
    pub font: Font,
    pub action: Option<Action>,
    layers: Vec<Layer>,
    start: usize,
    end: usize,
}

fn metrics(f: Font) -> Metrics {
    Metrics::new(f.size, f.size * f.leading)
}
fn attrs(f: Font) -> Attrs<'static> {
    let [r, g, b, a] = f.color;
    Attrs::new()
        .metrics(metrics(f))
        .color(cosmic_text::Color::rgba(r, g, b, a))
        .family(f.family)
        .weight(f.weight)
        .style(if f.italic {
            cosmic_text::Style::Italic
        } else {
            cosmic_text::Style::Normal
        })
}
fn measure_text(buf: &mut Buffer, fonts: &mut FontSystem, width: Option<f32>) -> Size<f32> {
    buf.set_size(width.map(|x| x.max(1.)), None);
    buf.shape_until_scroll(fonts, false);
    let mut size = Size::ZERO;
    for r in buf.layout_runs() {
        size.width = size.width.max(r.line_w.ceil());
        size.height += r.line_height;
    }
    size
}
enum Leaf {
    Paragraph(Paragraph, Vec<Span>),
    Picture(Url, Size<f32>),
}
impl Leaf {
    fn measure(
        &mut self,
        fonts: &mut FontSystem,
        known: Size<Option<f32>>,
        available: Size<AvailableSpace>,
    ) -> Size<f32> {
        match self {
            Self::Paragraph(buf, spans) => {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(w) => Some(w),
                    AvailableSpace::MinContent => Some(1.),
                    AvailableSpace::MaxContent => None,
                });
                let size = buf.measure(fonts, spans, width);
                Size {
                    width: known.width.unwrap_or(size.width),
                    height: known.height.unwrap_or(size.height),
                }
            }
            Self::Picture(_, size) => {
                let width = known
                    .width
                    .or_else(|| known.height.map(|h| h * size.width / size.height))
                    .unwrap_or(size.width);
                Size {
                    width,
                    height: known.height.unwrap_or(width * size.height / size.width),
                }
            }
        }
    }
}
struct BoxData {
    style: Computed,
    action: Option<Action>,
    id: Option<String>,
}
struct Builder<'a> {
    engine: &'a mut Engine,
    scene: Scene,
    text_budget: usize,
    reader_root: Option<usize>,
    disclosures: std::collections::HashSet<usize>,
    collapsed: std::collections::HashSet<String>,
    targets: std::collections::HashMap<usize, Action>,
    absolute: Vec<NodeId>,
    inline_rows: Vec<NodeId>,
    word_budget: usize,
    tree: TaffyTree<Leaf>,
    boxes: std::collections::HashMap<NodeId, BoxData>,
}
#[derive(Default)]
struct Flow {
    pending_anchors: Vec<String>,
    children: Vec<NodeId>,
    spans: Vec<Span>,
    layers: Vec<Layer>,
    line: Vec<NodeId>,
    // None means adjacent boxes. A collapsed space carries its CSS word-spacing.
    gaps: Vec<Option<f32>>,
    gap_before: Option<f32>,
    gap_action: Option<Action>,
    parent_font: Font,
    align: Option<cosmic_text::Align>,
    space: bool,
    separate: bool,
}
impl Flow {
    fn add(&mut self, value: &str, style: &Computed, action: &Option<Action>) {
        let mut text = String::new();
        if style.font.pre {
            text.push_str(value);
        } else {
            for ch in value.chars() {
                if style.font.pre_line && ch == '\n' {
                    text.push(ch);
                    self.space = false;
                } else if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                    if text.is_empty() && self.spans.is_empty() && !self.line.is_empty() {
                        self.gap_before = Some(style.font.word_spacing);
                    }
                    self.space = text
                        .chars()
                        .next_back()
                        .or_else(|| self.spans.last()?.text.chars().next_back())
                        .is_some_and(|last| !matches!(last, '\n' | ' '));
                } else {
                    if self.space {
                        text.push(' ');
                        self.space = false;
                    }
                    text.push(ch);
                }
            }
        }
        if !text.is_empty() {
            self.push_span(text, style.font, action);
        }
    }

    fn push_span(&mut self, text: String, font: Font, action: &Option<Action>) {
        self.spans.push(Span {
            ascent: 0.,
            descent: 0.,
            start: 0,
            end: 0,
            anchors: std::mem::take(&mut self.pending_anchors),
            text,
            font,
            action: action.clone(),
            layers: self.layers.clone(),
        });
        for layer in &mut self.layers {
            layer.first = false;
        }
    }
    // Keep pure text in a single shaped paragraph. When an atomic inline
    // interrupts it, build a wrapping line of text runs and actual boxes.
    fn flush(&mut self, b: &mut Builder) {
        self.text_node(b, !self.line.is_empty());
        if self.line.is_empty() {
            return;
        }
        let gap = self.line_spacing(b);
        let style = Style {
            display: Display::Flex,
            flex_wrap: if self.parent_font.nowrap {
                FlexWrap::NoWrap
            } else {
                FlexWrap::Wrap
            },
            gap: Size {
                width: length(gap),
                height: zero(),
            },
            align_items: AlignItems::END,
            justify_content: match self.align {
                Some(cosmic_text::Align::Center) => JustifyContent::CENTER,
                Some(cosmic_text::Align::Right) => JustifyContent::END,
                _ => Default::default(),
            },
            ..Default::default()
        };
        let row = b.tree.new_with_children(style, &self.line).unwrap();
        if self.line.len() > 1 {
            b.inline_rows.push(row);
        }
        self.children.push(row);
        self.line.clear();
        self.gaps.clear();
        self.gap_before = None;
        self.gap_action = None;
    }
    fn text_node(&mut self, b: &mut Builder, in_line: bool) {
        self.space = false;
        if self.spans.is_empty() {
            return;
        }
        let spans = std::mem::take(&mut self.spans);
        // Bound extra flex items for untrusted, arbitrarily long paragraphs.
        let breaks = || {
            spans
                .iter()
                .map(|s| s.text.matches(' ').count())
                .sum::<usize>()
        };
        if in_line
            && !spans
                .iter()
                .any(|s| s.font.pre || s.font.nowrap || s.text.contains('\n'))
            && let Some(left) = b.word_budget.checked_sub(breaks())
        {
            b.word_budget = left;
            self.mixed_text(b, spans);
        } else {
            self.paragraph(b, spans, in_line);
        }
    }

    fn paragraph(&mut self, b: &mut Builder, mut spans: Vec<Span>, in_line: bool) {
        if in_line {
            self.gaps.push(std::mem::take(&mut self.gap_before));
        }
        let mut offset = 0;
        for span in &mut spans {
            span.start = offset;
            offset = span
                .text
                .rsplit_once('\n')
                .map_or(offset + span.text.len(), |(_, tail)| tail.len());
            span.end = offset;
        }
        let f = spans[0].font;
        let fonts = &mut b.engine.fonts;
        let mut buffer = Buffer::new(fonts, metrics(f));
        buffer.set_wrap(if f.nowrap {
            cosmic_text::Wrap::None
        } else if f.break_all {
            cosmic_text::Wrap::Glyph
        } else if f.break_word {
            cosmic_text::Wrap::WordOrGlyph
        } else {
            cosmic_text::Wrap::Word
        });
        let runs = spans
            .iter()
            .enumerate()
            .map(|(i, s)| (s.text.as_str(), attrs(s.font).metadata(i)));
        buffer.set_rich_text(runs, &attrs(f), Shaping::Advanced, f.align);
        // Measure this paragraph in the space next to preceding floats.
        let style = Style {
            display: Display::FlowRoot,
            ..Default::default()
        };
        let continuation = in_line && self.line.last().is_some_and(|id| !b.boxes.contains_key(id));
        let nodes = if in_line {
            &mut self.line
        } else {
            &mut self.children
        };
        nodes.push(
            b.tree
                .new_leaf_with_context(
                    style,
                    Leaf::Paragraph(
                        Paragraph::new(
                            buffer,
                            self.parent_font,
                            continuation,
                            self.gap_action.take(),
                        ),
                        spans,
                    ),
                )
                .unwrap(),
        );
    }
}
fn visible_line(
    run: &cosmic_text::LayoutRun<'_>,
    x: f32,
    top: f32,
    clip: Clip,
    budget: usize,
) -> Option<crate::TextLine> {
    let visible = run
        .glyphs
        .iter()
        .filter(|g| x + g.x < clip.right && x + g.x + g.w > clip.left);
    let lo = visible.clone().map(|g| g.start).min()?;
    let hi = visible.clone().map(|g| g.end).max()?;
    let text = run.text.get(lo..hi)?;
    if text.len() > budget {
        return None;
    }
    let mut stops = Vec::with_capacity(run.glyphs.len() + 1);
    let mut left = f32::MAX;
    let mut right = f32::MIN;
    for glyph in visible {
        let start = (x + glyph.x).max(clip.left);
        let end = (x + glyph.x + glyph.w).min(clip.right);
        left = left.min(start);
        right = right.max(end);
        let (a, b) = if glyph.level.is_rtl() {
            (end, start)
        } else {
            (start, end)
        };
        stops.push((glyph.start - lo, (a * 4.).round() as i32));
        if glyph.end == hi {
            stops.push((hi - lo, (b * 4.).round() as i32));
        }
    }
    Some(crate::TextLine {
        text: text.to_owned(),
        rect: clip.intersect([left, top, right - left, run.line_height])?,
        stops,
    })
}
fn role(tag: &str) -> &str {
    match tag {
        "a" => "link",
        "button" => "button",
        "img" => "img",
        "input" | "textarea" => "textbox",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "main" => "main",
        "nav" => "navigation",
        "ol" | "ul" => "list",
        "li" => "listitem",
        "article" => "article",
        "p" => "paragraph",
        "header" => "banner",
        "footer" => "contentinfo",
        "table" => "table",
        "thead" | "tbody" | "tfoot" => "rowgroup",
        "tr" => "row",
        "td" => "cell",
        "th" => "columnheader",
        _ => "generic",
    }
}
impl Builder<'_> {
    fn visit(
        &mut self,
        el: ElementRef,
        parent: (Font, &Variables),
        inherited: &Option<Action>,
        outer: &mut Flow,
        depth: usize,
    ) {
        if depth > 96 || self.engine.hidden.contains(&self.engine.doc.id(el)) {
            return;
        }
        if let Some(root) = self.reader_root {
            let target = self.engine.doc.element(root).unwrap();
            if el.id() != target.id()
                && !el.ancestors().any(|a| a.id() == target.id())
                && !target.ancestors().any(|a| a.id() == el.id())
            {
                return;
            }
        }
        if el.attr("id").is_some_and(|id| self.collapsed.contains(id)) {
            return;
        }
        let mut style = self
            .engine
            .styles
            .compute(el, parent, self.scene.size.map(|x| x as f32));
        if style.invisible || style.clipped || style.layout.display == Display::None {
            return;
        }
        let inherited_font = style.font;
        self.engine.theme.apply(&mut style);
        let tag = el.value().name();
        let doc = self.engine.doc.clone();
        let key = doc.id(el);
        let summary = tag == "summary"
            && el
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|p| p.value().name() == "details");
        let action = match tag {
            _ if summary || self.disclosures.contains(&key) => Some(Action::Click(key)),
            "a" => doc
                .link(el)
                .filter(|url| {
                    url.as_str().len() <= 8192
                        && url.username().is_empty()
                        && url.password().is_none()
                })
                .map(|url| {
                    if el.attr("download").is_some()
                        && matches!(url.scheme(), "http" | "https")
                        && url.origin() == doc.url.origin()
                    {
                        Action::Download(url)
                    } else {
                        Action::Follow(url)
                    }
                })
                .or_else(|| inherited.clone()),
            "input" | "textarea" | "button" if self.targets.contains_key(&key) => {
                Some(self.targets[&key].clone())
            }
            "button" if self.engine.carousel_target(el).is_some() => Some(Action::Click(key)),
            "button" if self.engine.realm.is_some() => Some(Action::Click(key)),
            _ if self.engine.realm.as_mut().is_some_and(|r| {
                matches!(inherited, Some(Action::Click(_)))
                    || (inherited.is_none()
                        && (r.bound(key)
                            || self.engine.worlds.iter_mut().any(|world| world.bound(key))))
            }) =>
            {
                Some(Action::Click(key))
            }
            _ => inherited.clone(),
        };
        if self.scene.info.elements.len() < 3000 {
            let text: String = el
                .children()
                .filter_map(|n| n.value().as_text())
                .flat_map(|t| t.chars())
                .take(180)
                .collect();
            let label = el
                .attr("aria-label")
                .or(el.attr("alt"))
                .or(el.attr("title"))
                .or_else(|| {
                    matches!(action, Some(Action::Submit(..)))
                        .then(|| el.attr("value"))
                        .flatten()
                })
                .unwrap_or(text.trim());
            let [r, g, b, _] = style.font.color;
            self.scene.info.elements.push(Element {
                depth,
                tag: tag.into(),
                role: el
                    .attr("role")
                    .unwrap_or_else(|| {
                        if matches!(action, Some(Action::Submit(..))) {
                            "button"
                        } else if tag == "th"
                            && matches!(el.attr("scope"), Some("row" | "rowgroup"))
                        {
                            "rowheader"
                        } else {
                            role(tag)
                        }
                    })
                    .chars()
                    .take(64)
                    .collect(),
                label: label.chars().take(160).collect(),
                text: text.trim().chars().take(180).collect(),
                id: el
                    .attr("id")
                    .unwrap_or_default()
                    .chars()
                    .take(100)
                    .collect(),
                style: format!(
                    "{} · {}px · #{r:02x}{g:02x}{b:02x}",
                    if style.inline {
                        "inline".to_owned()
                    } else {
                        format!("{:?}", style.layout.display)
                    },
                    style.font.size.round()
                ),
            });
        }
        if tag == "br" {
            if outer.line.is_empty() && outer.spans.is_empty() {
                let blank = Style {
                    size: Size {
                        width: auto(),
                        height: length(style.font.size * style.font.leading),
                    },
                    ..Default::default()
                };
                outer.children.push(self.tree.new_leaf(blank).unwrap());
            } else {
                outer.flush(self);
            }
            outer.space = false;
            return;
        }
        if matches!(tag, "html" | "body") && style.background[3] > 0 && self.scene.canvas[3] == 0 {
            self.scene.canvas = style.background;
            style.background = [0; 4];
        }
        let block = style.image.is_some()
            || !style.inline
            || outer.separate
            || matches!(tag, "img" | "svg");
        let atomic = !outer.separate && (style.atomic_inline || (style.inline && block));
        // Allow an inline wrapper to shrink to the available line width.
        // Taffy's automatic minimum normally preserves all its nested boxes.
        if atomic && !matches!(tag, "img" | "svg") && style.layout.min_size.width == auto() {
            style.layout.min_size.width = zero();
        }
        let mut local = Flow {
            parent_font: style.font,
            align: style.font.align,
            separate: matches!(style.layout.display, Display::Flex | Display::Grid),
            ..Default::default()
        };
        let absolute = style.layout.position == Position::Absolute;
        let positioned_start = self.absolute.len();
        if atomic {
            style.layout.align_self = style.vertical_align;
            let trailing = outer.space;
            outer.text_node(self, true);
            if trailing {
                outer.gap_before = Some(parent.0.word_spacing);
            }
        } else if block && !absolute {
            outer.flush(self);
        }
        // A collapsed space before an inline belongs to the enclosing run.
        // Keep it outside the child's decoration, underline and pointer target.
        if !block && outer.space {
            outer.push_span(" ".into(), parent.0, inherited);
            outer.space = false;
        }
        let flow = if block { &mut local } else { &mut *outer };
        // Inline elements share a paragraph. Carry nested anchor names to
        // the first visible glyph instead of creating a new block.
        if !block
            && let Some(name) = el
                .attr("id")
                .or_else(|| el.attr("name").filter(|_| tag == "a"))
            && !name.is_empty()
            && name.len() <= 1024
            && flow.pending_anchors.len() < 96
        {
            flow.pending_anchors.push(name.to_string());
        }
        let decorated = !block && flow.open_inline(&style, &action);
        if tag == "svg"
            && let Some(url) = doc.image_url(el)
            && let Some(source) = self.engine.inline_svg.get_mut(&url)
        {
            source.rasterize(
                &style.font,
                url,
                &mut self.engine.images,
                &mut self.engine.remaining_pixels,
            );
        }
        let picture = if matches!(tag, "img" | "svg") {
            let preferred = doc.responsive_image(el, self.scene.size[0] as f32);
            if let Some(url) = &preferred
                && !self.engine.images.contains_key(url)
                && self.scene.info.pending.len() < 64
                && !self.scene.info.pending.iter().any(|r| &r.url == url)
            {
                self.scene.info.pending.push(crate::Request {
                    url: url.clone(),
                    kind: crate::ResourceKind::Image,
                });
            }
            preferred
                .filter(|u| self.engine.images.contains_key(u))
                .or_else(|| doc.image_url(el))
                .and_then(|url| {
                    let pix = self.engine.images.get(&url)?;
                    Some(Leaf::Picture(
                        url,
                        Size {
                            width: pix.width() as f32,
                            height: pix.height() as f32,
                        },
                    ))
                })
        } else {
            None
        };
        if matches!(tag, "img" | "svg") && picture.is_none() {
            flow.add(el.attr("alt").unwrap_or_default(), &style, &action);
        } else if tag == "svg" {
            // SVG contents are an isolated image, never additional HTML boxes.
        } else if tag == "input" {
            let password = el
                .attr("type")
                .is_some_and(|s| s.eq_ignore_ascii_case("password"));
            flow.add(
                (!password)
                    .then(|| el.attr("value"))
                    .flatten()
                    .filter(|value| !value.is_empty())
                    .or(el.attr("placeholder"))
                    .unwrap_or_default(),
                &style,
                &action,
            );
        } else if tag == "select" {
            let options = || {
                el.descendent_elements()
                    .filter(|e| e.value().name() == "option")
            };
            if let Some(selected) = options()
                .find(|e| e.attr("selected").is_some())
                .or_else(|| options().next())
            {
                flow.add(&doc.text(selected), &style, &action);
            }
        } else {
            if summary {
                let open = el
                    .parent()
                    .and_then(ElementRef::wrap)
                    .unwrap()
                    .attr("open")
                    .is_some()
                    ^ self.engine.toggled.contains(&key);
                flow.add(if open { "▾ " } else { "▸ " }, &style, &action);
            }
            if tag == "li" && style.font.markers {
                let marker = if el
                    .parent()
                    .and_then(ElementRef::wrap)
                    .is_some_and(|p| p.value().name() == "ol")
                {
                    format!(
                        "{}. ",
                        el.prev_siblings().filter_map(ElementRef::wrap).count() + 1
                    )
                } else {
                    "• ".to_owned()
                };
                flow.add(&marker, &style, &action);
            }
            let closed = if tag == "details" {
                el.child_elements()
                    .find(|e| e.value().name() == "summary")
                    .filter(|s| {
                        !(el.attr("open").is_some() ^ self.engine.toggled.contains(&doc.id(*s)))
                    })
                    .map(|e| e.id())
            } else {
                None
            };
            for child in el.children() {
                if closed.is_some_and(|id| id != child.id()) {
                    continue;
                }
                if let Some(text) = child.value().as_text() {
                    flow.add(text, &style, &action);
                } else if let Some(element) = ElementRef::wrap(child) {
                    self.visit(
                        element,
                        (inherited_font, &style.vars),
                        &action,
                        flow,
                        depth + 1,
                    );
                }
            }
        }
        if decorated {
            flow.close_inline();
        }
        if !block {
            return;
        }
        local.flush(self);
        if style.table == crate::css::TablePart::Table {
            self.layout_table(&mut style.layout, &mut local.children);
        }
        // Static wrappers do not establish a containing block. Collect absolute
        // descendants at the closest positioned box, or the viewport below.
        if style.positioned {
            local
                .children
                .extend(self.absolute.drain(positioned_start..));
        }
        if style.shrink
            && !atomic
            && local.children.len() == 1
            && let Some(Leaf::Paragraph(buf, spans)) =
                self.tree.get_node_context_mut(local.children[0])
        {
            style.layout.size.width =
                length(buf.measure(&mut self.engine.fonts, spans, None).width);
            style.layout.max_size.width = percent(1.0_f32);
        }
        let id = if let Some(Leaf::Picture(url, size)) = picture {
            // Apply simultaneous absolute maxima proportionally before
            // independent box constraints can distort a replaced element.
            let bounds = style.layout.max_size.map(Dimension::from);
            let fixed = |d: Dimension| !d.is_auto() && !d.into_raw().uses_percentage();
            if style.layout.size.width.is_auto()
                && style.layout.size.height.is_auto()
                && fixed(bounds.width)
                && fixed(bounds.height)
                && style.layout.box_sizing == BoxSizing::ContentBox
            {
                let scale = (bounds.width.value() / size.width)
                    .min(bounds.height.value() / size.height)
                    .clamp(0., 1.);
                style.layout.size.width = length(size.width * scale);
                style.layout.size.height = length(size.height * scale);
            }
            style.layout.aspect_ratio = Some(size.width / size.height);
            style.layout.item_is_replaced = true;
            self.tree
                .new_leaf_with_context(style.layout.clone(), Leaf::Picture(url, size))
                .unwrap()
        } else {
            self.tree
                .new_with_children(style.layout.clone(), &local.children)
                .unwrap()
        };
        self.boxes.insert(
            id,
            BoxData {
                style,
                action,
                id: el.attr("id").map(str::to_owned),
            },
        );
        if absolute {
            self.absolute.push(id);
        } else if atomic {
            outer.gaps.push(std::mem::take(&mut outer.gap_before));
            outer.gap_action = None;
            outer.line.push(id);
        } else {
            outer.children.push(id);
        }
    }
    fn compute(&mut self, root: NodeId) {
        let [width, height] = self.scene.size;
        self.tree
            .compute_layout_with_measure(
                root,
                Size {
                    width: AvailableSpace::Definite(width as f32),
                    height: AvailableSpace::Definite(height as f32),
                },
                |inputs, _, leaf, style| {
                    taffy::compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.,
                        |known, avail| {
                            leaf.map(|c| c.measure(&mut self.engine.fonts, known, avail))
                                .unwrap_or(Size::ZERO)
                        },
                    )
                },
            )
            .unwrap();
    }

    // Inline blocks use their last in-flow text baseline. A replaced element
    // or a box without a visible line uses its bottom margin edge instead.
    fn baseline(&mut self, node: NodeId) -> Option<f32> {
        let width = self.tree.layout(node).unwrap().size.width;
        if let Some(Leaf::Paragraph(buf, spans)) = self.tree.get_node_context_mut(node) {
            buf.measure(&mut self.engine.fonts, spans, Some(width));
            return buf.layout_runs().last().map(|r| r.line_y.round());
        }
        let style = self.tree.style(node).unwrap();
        if style.overflow.y != Overflow::Visible {
            return None;
        }
        for child in self.tree.children(node).unwrap().into_iter().rev() {
            if self.tree.style(child).unwrap().position != Position::Absolute
                && let Some(offset) = self.baseline(child)
            {
                return Some(self.tree.layout(child).unwrap().location.y + offset);
            }
        }
        None
    }

    fn align_baselines(&mut self) -> bool {
        // The first layout bottom-aligns each wrapped row. Reserve the largest
        // descent on each row and let layout account for the extra line height.
        let mut changes = Vec::new();
        for row in std::mem::take(&mut self.inline_rows) {
            let mut items = Vec::new();
            for child in self.tree.children(row).unwrap() {
                let style = self.tree.style(child).unwrap();
                if style.align_self.is_some() || style.inset != auto() {
                    continue;
                }
                let l = *self.tree.layout(child).unwrap();
                let bottom = l.size.height + l.margin.bottom;
                let descent = self.baseline(child).map_or(0., |offset| bottom - offset);
                items.push((
                    child,
                    (l.location.y + bottom).round(),
                    descent,
                    l.margin.bottom,
                ));
            }
            for line in items.chunk_by(|a, b| a.1 == b.1) {
                let descent = line.iter().map(|item| item.2).fold(f32::MIN, f32::max);
                for &(id, _, current, margin) in line {
                    if descent > current {
                        changes.push((id, margin + descent - current));
                    }
                }
            }
        }
        for &(id, margin) in &changes {
            let mut style = self.tree.style(id).unwrap().clone();
            style.margin.bottom = length(margin);
            self.tree.set_style(id, style).unwrap();
        }
        !changes.is_empty()
    }
    fn emit(&mut self, node: NodeId, x: f32, y: f32, mut clip: Clip) {
        let l = *self.tree.layout(node).unwrap();
        // Translation is applied to the border box after layout, including
        // descendant clipping, anchors and pointer targets.
        let [[dx, rx], [dy, ry]] = self
            .boxes
            .get(&node)
            .map(|b| b.style.translate)
            .unwrap_or_default();
        let (x, y) = (
            x + l.location.x + dx + rx * l.size.width,
            y + l.location.y + dy + ry * l.size.height,
        );
        let rect = [x, y, l.size.width, l.size.height];
        self.scene.info.content_height = self
            .scene
            .info
            .content_height
            .max((y + l.size.height).min(clip.bottom).ceil() as u32);
        let mut object_fit = ObjectFit::Fill;
        if let Some(data) = self.boxes.remove(&node) {
            if let Some(id) = data.id {
                self.scene.info.anchors.entry(id).or_insert(y as u32);
            }
            if let Some(action) = data.action
                && let Some(rect) = clip.intersect(rect)
            {
                self.scene.info.regions.push(Region { rect, action });
            }
            let s = data.style;
            object_fit = s.object_fit;
            if s.background[3] > 0 || l.border != Rect::ZERO {
                self.scene.list.push(Item {
                    clip,
                    rect,
                    content: Content::Box {
                        background: s.background,
                        border: s.border_color.unwrap_or(s.font.color),
                        widths: l.border,
                        radius: s.radius,
                    },
                });
            }
            if s.tile.dot.is_some() {
                self.scene.list.push(Item {
                    clip,
                    rect,
                    content: Content::Background(None, s.tile),
                });
            }
            if let Some(path) = s.image
                && let Ok(url) = self.engine.doc.base.join(&path)
                && url.as_str().len() <= 8192
                && matches!(url.scheme(), "https" | "http" | "file")
                && l.size.width > 0.
                && l.size.height > 0.
            {
                if self.engine.images.contains_key(&url) {
                    self.scene.list.push(Item {
                        clip,
                        rect: [
                            x + l.border.left,
                            y + l.border.top,
                            l.size.width - l.border.left - l.border.right,
                            l.size.height - l.border.top - l.border.bottom,
                        ],
                        content: Content::Background(Some(url), s.tile),
                    });
                } else if self.scene.info.pending.len() < 64
                    && !self.scene.info.pending.iter().any(|r| r.url == url)
                {
                    self.scene.info.pending.push(crate::Request {
                        url,
                        kind: crate::ResourceKind::Image,
                    });
                }
            }
            if s.layout.overflow.x != Overflow::Visible {
                clip.left = clip.left.max(x + l.border.left);
                clip.right = clip.right.min(x + l.size.width - l.border.right);
            }
            if s.layout.overflow.y != Overflow::Visible {
                clip.top = clip.top.max(y + l.border.top);
                clip.bottom = clip.bottom.min(y + l.size.height - l.border.bottom);
            }
            if clip.left >= clip.right || clip.top >= clip.bottom {
                return;
            }
        }
        if let Some(leaf) = self.tree.get_node_context_mut(node) {
            let mut rect = rect;
            let mut clip = clip;
            let content = match leaf {
                Leaf::Paragraph(buf, spans) => {
                    buf.measure(&mut self.engine.fonts, spans, Some(l.size.width));
                    for run in buf.layout_runs() {
                        let top = y + run.line_top;
                        if top >= clip.bottom || top + run.line_height <= clip.top {
                            continue;
                        }
                        if self.scene.info.lines.len() < 6000
                            && run.glyphs.len() <= self.text_budget
                            && let Some(line) = visible_line(&run, x, top, clip, self.text_budget)
                        {
                            self.text_budget -= line.text.len().max(run.glyphs.len());
                            buf.record_line(&mut self.scene.info, line);
                        }
                        inline::fragments(&mut self.scene, &run, spans, [x, y, l.size.width], clip);
                        let mut start = 0;
                        while start < run.glyphs.len() {
                            let first = &run.glyphs[start];
                            let mut end = start + 1;
                            while end < run.glyphs.len()
                                && run.glyphs[end].metadata == first.metadata
                            {
                                end += 1;
                            }
                            for name in spans[first.metadata].anchors.drain(..) {
                                self.scene.info.anchors.entry(name).or_insert(top as u32);
                            }
                            if let Some(action) = &spans[first.metadata].action
                                && !spans[first.metadata].has_box_target(action)
                            {
                                let mut left = f32::MAX;
                                let mut right = f32::MIN;
                                for g in &run.glyphs[start..end] {
                                    left = left.min(g.x);
                                    right = right.max(g.x + g.w);
                                }
                                let span = &spans[first.metadata];
                                let (hit_y, height) = if span.font.baseline_shift == 0. {
                                    (top, run.line_height)
                                } else {
                                    let ascent = (span.font.size * span.ascent).round();
                                    (
                                        y + run.line_y + first.y - ascent,
                                        ascent + (span.font.size * span.descent).round(),
                                    )
                                };
                                if let Some(rect) =
                                    clip.intersect([x + left, hit_y, right - left, height])
                                {
                                    self.scene.info.regions.push(Region {
                                        rect,
                                        action: action.clone(),
                                    });
                                }
                            }
                            start = end;
                        }
                    }
                    Content::Text(buf.clone(), std::mem::take(spans))
                }
                Leaf::Picture(url, intrinsic) => {
                    let left = l.padding.left + l.border.left;
                    let top = l.padding.top + l.border.top;
                    rect = [
                        x + left,
                        y + top,
                        l.size.width - left - l.padding.right - l.border.right,
                        l.size.height - top - l.padding.bottom - l.border.bottom,
                    ];
                    if rect[2] <= 0. || rect[3] <= 0. {
                        return;
                    }
                    if object_fit != ObjectFit::Fill
                        && intrinsic.width > 0.
                        && intrinsic.height > 0.
                    {
                        let sx = rect[2] / intrinsic.width;
                        let sy = rect[3] / intrinsic.height;
                        let scale = if object_fit == ObjectFit::Cover {
                            // Clip the scaled image to the original content box,
                            // preserving any narrower clip from an ancestor.
                            clip.left = clip.left.max(rect[0]);
                            clip.top = clip.top.max(rect[1]);
                            clip.right = clip.right.min(rect[0] + rect[2]);
                            clip.bottom = clip.bottom.min(rect[1] + rect[3]);
                            sx.max(sy)
                        } else {
                            sx.min(sy)
                        };
                        let (w, h) = (intrinsic.width * scale, intrinsic.height * scale);
                        rect = [
                            rect[0] + (rect[2] - w) / 2.,
                            rect[1] + (rect[3] - h) / 2.,
                            w,
                            h,
                        ];
                    }
                    Content::Image(url.clone())
                }
            };
            self.scene.list.push(Item {
                clip,
                rect,
                content,
            });
        }
        let mut children = self.tree.children(node).unwrap();
        children.sort_by_key(|id| {
            self.boxes.get(id).map_or((0, false), |data| {
                (data.style.z_index, data.style.positioned)
            })
        });
        for child in children {
            self.emit(child, x, y, clip);
        }
    }
}
pub fn build(engine: &mut Engine, size: [u32; 2]) -> Scene {
    let doc = engine.doc.clone();
    if let Some(report) = &mut engine.styles.report {
        report.get_mut().begin_layout();
    }
    let (searches, targets) = crate::forms::collect(&doc);
    let info = PageInfo {
        site_workarounds: doc.site_workarounds,
        searches,
        title: doc.title(),
        pending: engine.imports.clone(),
        hidden_by_filter: engine.hidden.len(),
        scripts_running: engine.realm.is_some(),
        has_scripts: doc
            .html
            .select(&scraper::Selector::parse("script").unwrap())
            .any(|s| crate::script::script_type(s).is_some()),
        verification_form: doc
            .html
            .select(&scraper::Selector::parse("form[hidden] input[name=js_challenge]").unwrap())
            .next()
            .is_some(),
        noscript_redirect: if engine.realm.is_none() {
            doc.noscript_redirect()
        } else {
            None
        },
        console: doc
            .console
            .borrow()
            .iter()
            .cloned()
            .chain(engine.styles.warnings())
            .collect(),
        ..Default::default()
    };
    let scene = Scene {
        size,
        info,
        canvas: [0; 4],
        list: vec![],
    };
    let mut disclosures = std::collections::HashSet::new();
    let mut collapsed = std::collections::HashSet::new();
    // In static pages offer a native disclosure for buttons that explicitly
    // identify the controlled region. Leave scripted controls to their realm.
    if engine.realm.is_none() && !engine.reader {
        let selector = scraper::Selector::parse(
            "button[aria-expanded][aria-controls],[role=button][aria-expanded][aria-controls]",
        )
        .unwrap();
        let mut hidden_switches = std::collections::HashMap::new();
        for button in doc.html.select(&selector).take(256) {
            // A mobile-only drawer switch must not hide the desktop
            // navigation at widths where that switch is absent.
            if std::iter::once(button)
                .chain(button.ancestors().filter_map(ElementRef::wrap))
                .take(32)
                .any(|el| {
                    *hidden_switches.entry(el.id()).or_insert_with(|| {
                        let style = engine.styles.compute(
                            el,
                            (Font::default(), &Variables::default()),
                            size.map(|n| n as f32),
                        );
                        style.layout.display == Display::None || style.invisible
                    })
                })
            {
                continue;
            }
            let key = doc.id(button);
            disclosures.insert(key);
            if (button.attr("aria-expanded") == Some("false")) ^ engine.toggled.contains(&key) {
                collapsed.extend(
                    button
                        .attr("aria-controls")
                        .unwrap_or("")
                        .split_ascii_whitespace()
                        .take(8)
                        .map(str::to_owned),
                );
            }
        }
    }
    let mut b = Builder {
        collapsed,
        disclosures,
        engine,
        absolute: vec![],
        inline_rows: vec![],
        word_budget: 6000,
        tree: TaffyTree::new(),
        scene,
        text_budget: 120000,
        reader_root: None,
        targets,
        boxes: Default::default(),
    };
    let mut flow = Flow::default();
    if b.engine.reader {
        let selector = scraper::Selector::parse("main,article,[role=main]").unwrap();
        b.reader_root = doc
            .html
            .select(&selector)
            .filter(|e| doc.live(*e) && !b.engine.hidden.contains(&doc.id(*e)))
            .take(64)
            .map(|el| (doc.id(el), el.text().map(str::len).sum::<usize>()))
            .filter(|(_, len)| *len >= 250)
            .max_by_key(|(_, len)| *len)
            .map(|(id, _)| id);
    }
    b.visit(
        doc.html.root_element(),
        (Font::default(), &Default::default()),
        &None,
        &mut flow,
        0,
    );
    flow.flush(&mut b);
    flow.children.append(&mut b.absolute);
    let root = b
        .tree
        .new_with_children(
            Style {
                display: Display::Block,
                size: Size {
                    width: length(size[0] as f32),
                    height: length(size[1] as f32),
                },
                ..Default::default()
            },
            &flow.children,
        )
        .unwrap();
    b.compute(root);
    if b.align_baselines() {
        b.compute(root);
    }
    for child in b.tree.children(root).unwrap() {
        b.emit(child, 0., 0., Clip::UNBOUNDED);
    }
    if b.scene.canvas[3] == 0 && b.engine.theme == crate::PageTheme::Dark {
        b.scene.canvas = [24, 27, 31, 255];
    }
    if let Some(report) = &mut b.engine.styles.report {
        b.scene.info.ignored_css = Some(Box::new(report.get_mut().clone()));
    }
    b.scene
}
