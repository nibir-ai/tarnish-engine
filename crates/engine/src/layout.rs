//! Build anonymous inline formatting contexts between block children. Taffy
//! solves the box tree, calling back into our text and replaced-element sizing.
use crate::{
    Action, Element, Engine, PageInfo, Region,
    css::{Color, Computed, Font, Variables},
};
use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping};
use scraper::ElementRef;
use taffy::prelude::*;
use url::Url;

pub struct Scene {
    pub size: [u32; 2],
    pub canvas: Color,
    pub info: PageInfo,
    pub list: Vec<Item>,
}
pub struct Item {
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
    Text(Buffer, Vec<Span>),
    Image(Url),
    Background(Url, crate::css::Background),
}
pub struct Span {
    pub text: String,
    pub font: Font,
    pub action: Option<Action>,
    pub bg: Color,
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
    Paragraph(Buffer, Vec<Span>),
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
            Self::Paragraph(buf, _) => {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(w) => Some(w),
                    AvailableSpace::MinContent => Some(1.),
                    AvailableSpace::MaxContent => None,
                });
                let size = measure_text(buf, fonts, width);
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
    tree: TaffyTree<Leaf>,
    boxes: std::collections::HashMap<NodeId, BoxData>,
}
#[derive(Default)]
struct Flow {
    children: Vec<NodeId>,
    spans: Vec<Span>,
    line: Vec<NodeId>,
    align: Option<cosmic_text::Align>,
    space: bool,
    separate: bool,
}
impl Flow {
    fn add(&mut self, value: &str, style: &Computed, action: &Option<Action>, bg: Color) {
        let mut text = String::new();
        if style.font.pre {
            text.push_str(value);
        } else {
            for ch in value.chars() {
                if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                    self.space = !self.spans.is_empty() || !text.is_empty();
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
            self.spans.push(Span {
                text,
                font: style.font,
                action: action.clone(),
                bg,
            });
        }
    }
    // Keep pure text in a single shaped paragraph. When an atomic inline
    // interrupts it, build a wrapping line of text runs and actual boxes.
    fn flush(&mut self, b: &mut Builder) {
        self.text_node(b, !self.line.is_empty());
        if self.line.is_empty() {
            return;
        }
        let style = Style {
            display: Display::Flex,
            flex_wrap: FlexWrap::Wrap,
            align_items: Some(AlignItems::Center),
            justify_content: match self.align {
                Some(cosmic_text::Align::Center) => Some(JustifyContent::Center),
                Some(cosmic_text::Align::Right) => Some(JustifyContent::End),
                _ => None,
            },
            ..Default::default()
        };
        self.children
            .push(b.tree.new_with_children(style, &self.line).unwrap());
        self.line.clear();
    }
    fn text_node(&mut self, b: &mut Builder, in_line: bool) {
        self.space = false;
        if self.spans.is_empty() {
            return;
        }
        let spans = std::mem::take(&mut self.spans);
        let f = spans[0].font;
        let fonts = &mut b.engine.fonts;
        let mut buffer = Buffer::new(fonts, metrics(f));
        buffer.set_wrap(if f.nowrap {
            cosmic_text::Wrap::None
        } else {
            cosmic_text::Wrap::Word
        });
        let runs = spans
            .iter()
            .enumerate()
            .map(|(i, s)| (s.text.as_str(), attrs(s.font).metadata(i)));
        buffer.set_rich_text(runs, &attrs(f), Shaping::Advanced, f.align);
        let style = Style {
            display: Display::Block,
            ..Default::default()
        };
        let nodes = if in_line {
            &mut self.line
        } else {
            &mut self.children
        };
        nodes.push(
            b.tree
                .new_leaf_with_context(style, Leaf::Paragraph(buffer, spans))
                .unwrap(),
        );
    }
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
                .url(el, "href")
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
            "input" | "button" if self.targets.contains_key(&key) => {
                Some(self.targets[&key].clone())
            }
            "button" if self.engine.realm.is_some() => Some(Action::Click(key)),
            _ if self.engine.realm.as_mut().is_some_and(|r| r.bound(key))
                && inherited.is_none() =>
            {
                Some(Action::Click(key))
            }
            _ => inherited.clone(),
        };
        let replacement = doc.replacements.borrow().get(&key).cloned();
        if self.scene.info.elements.len() < 3000 {
            let text = replacement.clone().unwrap_or_else(|| {
                el.children()
                    .filter_map(|n| n.value().as_text())
                    .flat_map(|t| t.chars())
                    .take(180)
                    .collect()
            });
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
        if tag == "br" && (!outer.line.is_empty() || !outer.spans.is_empty()) {
            outer.flush(self);
            return;
        }
        if tag == "br" {
            outer.space = false;
            outer.spans.push(Span {
                text: "\u{200b}".into(),
                font: style.font,
                action: None,
                bg: [0; 4],
            });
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
            align: style.font.align,
            separate: matches!(style.layout.display, Display::Flex | Display::Grid),
            ..Default::default()
        };
        if atomic {
            outer.text_node(self, true);
        } else if block {
            outer.flush(self);
        }
        let flow = if block { &mut local } else { &mut *outer };
        let bg = if block { [0; 4] } else { style.background };
        let picture = if matches!(tag, "img" | "svg") {
            doc.image_url(el).and_then(|url| {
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
        if let Some(value) = replacement {
            flow.add(&value, &style, &action, bg);
        } else if matches!(tag, "img" | "svg") && picture.is_none() {
            flow.add(el.attr("alt").unwrap_or_default(), &style, &action, bg);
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
                    .or(el.attr("placeholder"))
                    .unwrap_or_default(),
                &style,
                &action,
                bg,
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
                flow.add(&doc.text(selected), &style, &action, bg);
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
                flow.add(if open { "▾ " } else { "▸ " }, &style, &action, bg);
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
                flow.add(&marker, &style, &action, bg);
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
                    flow.add(text, &style, &action, bg);
                } else if let Some(element) = ElementRef::wrap(child) {
                    self.visit(element, (style.font, &style.vars), &action, flow, depth + 1);
                }
            }
        }
        if !block {
            return;
        }
        local.flush(self);
        if style.shrink
            && !atomic
            && local.children.len() == 1
            && let Some(Leaf::Paragraph(buf, _)) = self.tree.get_node_context_mut(local.children[0])
        {
            style.layout.size.width = length(measure_text(buf, &mut self.engine.fonts, None).width);
            style.layout.max_size.width = percent(1.0_f32);
        }
        let id = if let Some(Leaf::Picture(url, size)) = picture {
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
        if atomic {
            outer.line.push(id);
        } else {
            outer.children.push(id);
        }
    }
    fn emit(&mut self, node: NodeId, x: f32, y: f32) {
        let l = *self.tree.layout(node).unwrap();
        let (x, y) = (x + l.location.x, y + l.location.y);
        let rect = [x, y, l.size.width, l.size.height];
        self.scene.info.content_height = self
            .scene
            .info
            .content_height
            .max((y + l.size.height).ceil() as u32);
        if let Some(data) = self.boxes.remove(&node) {
            if let Some(id) = data.id {
                self.scene.info.anchors.entry(id).or_insert(y as u32);
            }
            if let Some(action) = data.action {
                self.scene.info.regions.push(Region { rect, action });
            }
            let s = data.style;
            if s.background[3] > 0 || l.border != Rect::ZERO {
                self.scene.list.push(Item {
                    rect,
                    content: Content::Box {
                        background: s.background,
                        border: s.border_color.unwrap_or(s.font.color),
                        widths: l.border,
                        radius: s.radius,
                    },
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
                        rect: [
                            x + l.border.left,
                            y + l.border.top,
                            l.size.width - l.border.left - l.border.right,
                            l.size.height - l.border.top - l.border.bottom,
                        ],
                        content: Content::Background(url, s.tile),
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
        }
        if let Some(leaf) = self.tree.get_node_context_mut(node) {
            let mut rect = rect;
            let content = match leaf {
                Leaf::Paragraph(buf, spans) => {
                    measure_text(buf, &mut self.engine.fonts, Some(l.size.width));
                    for run in buf.layout_runs() {
                        if self.scene.info.lines.len() < 6000
                            && !run.glyphs.is_empty()
                            && run.glyphs.len() <= self.text_budget
                        {
                            let lo = run.glyphs.iter().map(|g| g.start).min().unwrap();
                            let hi = run.glyphs.iter().map(|g| g.end).max().unwrap();
                            if let Some(text) = run.text.get(lo..hi)
                                && text.len() <= self.text_budget
                            {
                                self.text_budget -= text.len().max(run.glyphs.len());
                                let mut stops = Vec::with_capacity(run.glyphs.len() + 1);
                                let mut left = f32::MAX;
                                let mut right = f32::MIN;
                                for glyph in run.glyphs {
                                    let (start, end) = (x + glyph.x, x + glyph.x + glyph.w);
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
                                self.scene.info.lines.push(crate::TextLine {
                                    text: text.to_owned(),
                                    rect: [left, y + run.line_top, right - left, run.line_height],
                                    stops,
                                });
                            }
                        }
                        let mut start = 0;
                        while start < run.glyphs.len() {
                            let first = &run.glyphs[start];
                            let mut end = start + 1;
                            while end < run.glyphs.len()
                                && run.glyphs[end].metadata == first.metadata
                            {
                                end += 1;
                            }
                            let last = &run.glyphs[end - 1];
                            if let Some(action) = &spans[first.metadata].action {
                                self.scene.info.regions.push(Region {
                                    rect: [
                                        x + first.x,
                                        y + run.line_top,
                                        last.x + last.w - first.x,
                                        run.line_height,
                                    ],
                                    action: action.clone(),
                                });
                            }
                            start = end;
                        }
                    }
                    Content::Text(buf.clone(), std::mem::take(spans))
                }
                Leaf::Picture(url, _) => {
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
                    Content::Image(url.clone())
                }
            };
            self.scene.list.push(Item { rect, content });
        }
        for child in self.tree.children(node).unwrap() {
            self.emit(child, x, y);
        }
    }
}
pub fn build(engine: &mut Engine, size: [u32; 2]) -> Scene {
    let doc = engine.doc.clone();
    let (searches, targets) = crate::forms::collect(&doc);
    let info = PageInfo {
        searches,
        title: doc.title(),
        pending: engine.imports.clone(),
        hidden_by_filter: engine.hidden.len(),
        scripts_running: engine.realm.is_some(),
        noscript_redirect: if engine.realm.is_none() {
            doc.noscript_redirect()
        } else {
            None
        },
        console: doc.console.borrow().clone(),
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
        for button in doc.html.select(&selector).take(256) {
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
    let root = b
        .tree
        .new_with_children(
            Style {
                display: Display::Block,
                size: Size {
                    width: length(size[0] as f32),
                    height: auto(),
                },
                ..Default::default()
            },
            &flow.children,
        )
        .unwrap();
    b.tree
        .compute_layout_with_measure(
            root,
            Size {
                width: AvailableSpace::Definite(size[0] as f32),
                height: AvailableSpace::Definite(size[1] as f32),
            },
            |known, avail, _, leaf, _| {
                leaf.map(|c| c.measure(&mut b.engine.fonts, known, avail))
                    .unwrap_or(Size::ZERO)
            },
        )
        .unwrap();
    b.emit(root, 0., 0.);
    b.scene
}
