//! Shared external SVG icons. Download the sheet once through normal image
//! policy, then rasterize only referenced icons in the isolated renderer.
use crate::{dom::Document, paint};
use scraper::{ElementRef, Selector};
use std::collections::HashMap;
use url::Url;

pub fn reference(doc: &Document, svg: ElementRef) -> Option<(Url, String)> {
    let child = svg.child_elements().find(|el| el.value().name() == "use")?;
    let raw = child
        .attr("href")
        .or_else(|| {
            child
                .value()
                .attrs()
                .find_map(|(key, value)| (key == "href").then_some(value))
        })?
        .trim();
    if raw.starts_with('#') || raw.len() > 8192 {
        return None;
    }
    let mut url = doc.base.join(raw).ok()?;
    if url.origin() != doc.url.origin()
        || !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let id = url.fragment()?.to_owned();
    if id.is_empty() || id.len() > 256 {
        return None;
    }
    url.set_fragment(None);
    Some((url, id))
}

pub fn decode(
    doc: &Document,
    url: &Url,
    data: &[u8],
    images: &mut HashMap<Url, tiny_skia::Pixmap>,
    remaining: &mut u32,
) -> bool {
    if data.len() > 1024 * 1024 {
        return false;
    }
    let mut targets: HashMap<String, Vec<Url>> = HashMap::new();
    for svg in doc.html.select(&Selector::parse("svg").unwrap()).take(256) {
        if let Some((sheet, id)) = reference(doc, svg)
            && sheet == *url
            && let Some(key) = doc.image_url(svg)
            && !images.contains_key(&key)
        {
            targets.entry(id).or_default().push(key);
        }
    }
    if targets.is_empty() {
        return false;
    }
    let Ok(source) = std::str::from_utf8(data) else {
        return true;
    };
    let Ok(fragment) = resvg::usvg::roxmltree::Document::parse(source) else {
        return true;
    };
    for item in fragment
        .descendants()
        .filter(|n| matches!(n.tag_name().name(), "svg" | "symbol"))
        .take(1024)
    {
        let Some(keys) = item.attribute("id").and_then(|id| targets.remove(id)) else {
            continue;
        };
        let mut markup = source[item.range()].to_owned();
        if item.tag_name().name() == "symbol" {
            markup = markup
                .replacen("<symbol", "<svg", 1)
                .replace("</symbol>", "</svg>");
        }
        if !markup
            .split('>')
            .next()
            .unwrap_or_default()
            .contains("xmlns=")
        {
            markup = markup.replacen("<svg", r#"<svg xmlns="http://www.w3.org/2000/svg""#, 1);
        }
        if let Some(icon) = paint::decode(markup.as_bytes(), *remaining) {
            let area = icon.width() * icon.height();
            for key in keys {
                if *remaining < area {
                    break;
                }
                *remaining -= area;
                images.insert(key, icon.clone());
            }
        }
        if targets.is_empty() || *remaining == 0 {
            break;
        }
    }
    true
}

// Inline SVG inherits page paint, which may change as sheets arrive or
// the viewport changes. Decode visible roots after the cascade is known.
pub struct InlineSvg {
    source: String,
    painted: Option<(crate::css::Color, Option<crate::css::Color>)>,
}
impl InlineSvg {
    pub fn new(source: String) -> Self {
        Self {
            source,
            painted: None,
        }
    }
    pub fn rasterize(
        &mut self,
        font: &crate::css::Font,
        url: Url,
        images: &mut HashMap<Url, tiny_skia::Pixmap>,
        remaining: &mut u32,
    ) {
        let key = (font.color, font.svg_fill);
        if self.painted == Some(key) {
            return;
        }
        if let Some(previous) = images.remove(&url) {
            *remaining += previous.width() * previous.height();
        }
        self.painted = Some(key);
        let mut source = self.source.clone();
        if let Some(end) = source.rfind("</svg>") {
            let rgba =
                |[r, g, b, a]: crate::css::Color| format!("rgba({r},{g},{b},{})", a as f32 / 255.);
            let fill = font
                .svg_fill
                .map(|color| format!("fill:{};", rgba(color)))
                .unwrap_or_default();
            source.insert_str(
                end,
                &format!("<style>svg{{color:{};{fill}}}</style>", rgba(font.color)),
            );
        }
        if let Some(icon) = paint::decode(source.as_bytes(), *remaining) {
            *remaining -= icon.width() * icon.height();
            images.insert(url, icon);
        }
    }
}
