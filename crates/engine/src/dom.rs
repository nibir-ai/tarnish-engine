//! A stable element index shared by the script realm, layout and hit testing.
use ego_tree::NodeId;
use scraper::{ElementRef, Html, Selector};
use std::{cell::RefCell, collections::HashMap};
use url::Url;

#[derive(Clone)]
pub struct Document {
    pub site_workarounds: bool,
    pub html: Html,
    pub base: Url,
    pub url: Url,
    ids: Vec<NodeId>,
    index: HashMap<NodeId, usize>,
    pub console: RefCell<Vec<String>>,
}
impl Document {
    pub fn new(url: Url, source: &str, options: crate::ParseOptions) -> Self {
        use html5ever::{driver, tendril::TendrilSink};
        // Render the fallback markup of sites that offer it to non-scripted agents.
        let mut opts = driver::ParseOpts::default();
        opts.tree_builder.scripting_enabled = options.scripts;
        let html = driver::parse_document(scraper::HtmlTreeSink::new(Html::new_document()), opts)
            .one(source);
        let ids: Vec<_> = html
            .root_element()
            .descendent_elements()
            .map(|e| e.id())
            .collect();
        let index = ids.iter().enumerate().map(|(i, &n)| (n, i)).collect();
        let base = html
            .select(&Selector::parse("base[href]").unwrap())
            .next()
            .and_then(|e| url.join(e.attr("href")?).ok())
            .unwrap_or_else(|| url.clone());
        Self {
            site_workarounds: options.site_workarounds,
            html,
            base,
            url,
            ids,
            index,
            console: RefCell::default(),
        }
    }
    pub fn id(&self, el: ElementRef) -> usize {
        self.index[&el.id()]
    }
    pub fn element(&self, id: usize) -> Option<ElementRef<'_>> {
        ElementRef::wrap(self.html.tree.get(*self.ids.get(id)?)?)
    }
    pub fn url(&self, el: ElementRef, attr: &str) -> Option<Url> {
        let value = el.attr(attr)?.trim();
        (!value.is_empty())
            .then(|| self.base.join(value).ok())
            .flatten()
    }
    pub fn link(&self, el: ElementRef) -> Option<Url> {
        let link = self.url(el, "href")?;
        // The HTML search endpoint wraps result URLs in a script-only
        // redirect page. Resolve the real target for hover, copy and click.
        // Never initiate navigation just because a page contains a redirect.
        if self.site_workarounds
            && self.url.host_str() == Some("html.duckduckgo.com")
            && self.url.scheme() == "https"
            && self.url.port().is_none()
            && self.url.path() == "/html/"
            && link.host_str() == Some("duckduckgo.com")
            && link.scheme() == "https"
            && link.port().is_none()
            && link.path() == "/l/"
            && link.username().is_empty()
            && link.password().is_none()
            && link.as_str().len() <= 8192
            && let Some((_, raw)) = link.query_pairs().find(|(key, _)| key == "uddg")
        {
            let target = Url::parse(&raw).ok()?;
            return matches!(target.scheme(), "https" | "http").then_some(target);
        }
        Some(link)
    }
    // Surface immediate same-origin fallback links for an explicit navigation.
    // A page must not initiate an unbounded refresh loop in the browser.
    pub fn noscript_redirect(&self) -> Option<Url> {
        let selector = Selector::parse("noscript meta[http-equiv][content]").unwrap();
        self.html.select(&selector).take(16).find_map(|el| {
            if !el
                .attr("http-equiv")?
                .trim()
                .eq_ignore_ascii_case("refresh")
            {
                return None;
            }
            let (delay, destination) = el.attr("content")?.split_once(';')?;
            let (key, value) = destination.split_once('=')?;
            if delay.trim() != "0" || !key.trim().eq_ignore_ascii_case("url") {
                return None;
            }
            let dest = self
                .base
                .join(value.trim().trim_matches(['\'', '"']))
                .ok()?;
            (dest != self.url
                && dest.as_str().len() <= 8192
                && dest.username().is_empty()
                && dest.password().is_none()
                && matches!(dest.scheme(), "http" | "https")
                && dest.origin() == self.url.origin())
            .then_some(dest)
        })
    }
    pub fn live(&self, el: ElementRef) -> bool {
        el.ancestors().any(|a| a.id() == self.html.tree.root().id())
    }
    pub fn text(&self, el: ElementRef) -> String {
        el.text().collect()
    }
    // Retained JS wrappers continue to refer to detached nodes. Build text
    // nodes directly so that assigning textContent never parses markup.
    pub fn set_text(&mut self, id: usize, value: String) {
        if value.len() > 512 * 1024 {
            return;
        }
        let tree = &mut self.html.tree;
        let root = self.ids[id];
        while let Some(child) = tree.get(root).unwrap().first_child().map(|n| n.id()) {
            tree.get_mut(child).unwrap().detach();
        }
        if !value.is_empty() {
            tree.get_mut(root)
                .unwrap()
                .append(scraper::Node::Text(scraper::node::Text {
                    text: value.into(),
                }));
        }
    }
    pub fn create(&mut self, name: &str) -> Option<usize> {
        use html5ever::{QualName, ns};
        if self.ids.len() >= 32000
            || name.len() > 128
            || !name.starts_with(|ch: char| ch.is_ascii_alphabetic())
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b':'))
        {
            return None;
        }
        let el = scraper::node::Element::new(QualName::new(None, ns!(html), name.into()), vec![]);
        let node = self.html.tree.orphan(scraper::Node::Element(el)).id();
        let id = self.ids.len();
        self.ids.push(node);
        self.index.insert(node, id);
        Some(id)
    }
    pub fn detach(&mut self, id: usize) {
        let node = self.ids[id];
        if self.html.root_element().id() != node {
            self.html.tree.get_mut(node).unwrap().detach()
        }
    }
    // Select one supported source. A picture can contain alternatives for
    // both the screen size and the codecs the server expects us to decode.
    pub fn responsive_image(&self, el: ElementRef, viewport: f32) -> Option<Url> {
        if el.value().name() != "img" {
            return None;
        }
        let target_width = el
            .attr("width")
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|w| *w > 0)
            .map_or(viewport, |w| viewport.min(w as f32));
        let choose = |source: ElementRef| {
            let set = source
                .attr("data-srcset")
                .or_else(|| source.attr("srcset"))?;
            if set.len() > 65536 || set.contains("data:") {
                return None;
            }
            set.split(',')
                .take(32)
                .filter_map(|item| {
                    let mut parts = item.split_whitespace();
                    let path = parts.next()?;
                    let descriptor = parts.next().unwrap_or("1x");
                    let density = if let Some(w) = descriptor.strip_suffix('w') {
                        w.parse::<u32>().ok()? as f32 / target_width.max(1.)
                    } else {
                        let d = descriptor.strip_suffix('x')?.parse::<f32>().ok()?;
                        if d > 1.
                            && source == el
                            && el
                                .attr("src")
                                .is_some_and(|src| !src.is_empty() && !src.starts_with("data:"))
                        {
                            return None;
                        }
                        d
                    };
                    if !density.is_finite()
                        || density <= 0.
                        || parts.next().is_some()
                        || path.len() > 8192
                    {
                        return None;
                    }
                    let url = self.base.join(path).ok()?;
                    if !matches!(url.scheme(), "http" | "https" | "file") {
                        return None;
                    }
                    Some((density, url))
                })
                .min_by(|(a, _), (b, _)| match (*a >= 1., *b >= 1.) {
                    (true, true) => a.total_cmp(b),
                    _ => b.total_cmp(a),
                })
                .map(|(_, url)| url)
        };
        if let Some(picture) = el
            .parent()
            .and_then(ElementRef::wrap)
            .filter(|e| e.value().name() == "picture")
        {
            for source in picture.child_elements().take(32).take_while(|s| *s != el) {
                if source.value().name() == "source"
                    && matches!(
                        source.attr("type"),
                        None | Some(
                            "image/webp"
                                | "image/png"
                                | "image/jpeg"
                                | "image/gif"
                                | "image/svg+xml"
                        )
                    )
                    && source
                        .attr("media")
                        .is_none_or(|m| crate::css::media_matches(m, viewport))
                    && let Some(url) = choose(source)
                {
                    return Some(url);
                }
            }
        }
        choose(el)
    }
    pub fn image_url(&self, el: ElementRef) -> Option<Url> {
        if el.value().name() == "svg" {
            return Url::parse(&format!("tarnish-svg:{}", self.id(el))).ok();
        }
        self.url(el, "data-src")
            .or_else(|| self.url(el, "data-original"))
            .or_else(|| self.url(el, "data-lazy-src"))
            .or_else(|| self.url(el, "src").filter(|u| u.scheme() != "data"))
            .or_else(|| {
                el.attr("srcset")?
                    .split(',')
                    .find_map(|item| self.base.join(item.split_whitespace().next()?).ok())
            })
            .or_else(|| self.url(el, "src"))
    }
    pub fn title(&self) -> String {
        self.html
            .select(&Selector::parse("head title").unwrap())
            .next()
            .map(|el| {
                self.text(el)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    }
    pub fn log(&self, s: String) {
        let mut console = self.console.borrow_mut();
        if console.len() < 100 {
            console.push(s.chars().take(1024).collect());
        }
    }
}

impl Document {
    pub fn insert(&mut self, id: usize, position: &str, html: &str) {
        if html.len() > 512 * 1024 || self.ids.len() > 32000 {
            return;
        }
        let Some(&target) = self.ids.get(id) else {
            return;
        };
        let Some(el) = self.element(id) else { return };
        if el.value().name() == "html"
            || !matches!(
                position,
                "replace" | "beforebegin" | "afterbegin" | "afterend" | "beforeend"
            )
        {
            return;
        }
        if matches!(position, "beforebegin" | "afterend") && el.parent().is_none() {
            return;
        }
        let tree = &mut self.html.tree;
        let fragment = Html::parse_fragment(html);
        let root = tree.extend_tree(fragment.tree).id();
        let Some(container) = tree.get(root).and_then(|node| node.first_child()) else {
            return;
        };
        for element in container.descendants().filter_map(ElementRef::wrap) {
            self.index.insert(element.id(), self.ids.len());
            self.ids.push(element.id());
        }
        let mut children: Vec<_> = container.children().map(|n| n.id()).collect();
        if matches!(position, "afterbegin" | "afterend") {
            children.reverse();
        }
        if position == "replace" {
            while let Some(child) = tree
                .get(target)
                .and_then(|e| e.first_child())
                .map(|n| n.id())
            {
                tree.get_mut(child).unwrap().detach();
            }
        }
        for child in children {
            let mut node = tree.get_mut(target).unwrap();
            match position {
                "beforebegin" => node.insert_id_before(child),
                "afterbegin" => node.prepend_id(child),
                "afterend" => node.insert_id_after(child),
                _ => node.append_id(child),
            };
        }
    }
    pub fn move_child(&mut self, id: usize, child: usize, at_start: bool) {
        if id == child {
            return;
        }
        let (Some(&a), Some(&b)) = (self.ids.get(id), self.ids.get(child)) else {
            return;
        };
        if self.html.root_element().id() == b {
            return;
        }
        let tree = &mut self.html.tree;
        if tree.get(a).unwrap().ancestors().any(|n| n.id() == b) {
            return;
        }
        let mut parent = tree.get_mut(a).unwrap();
        if at_start {
            parent.prepend_id(b);
        } else {
            parent.append_id(b);
        }
    }
    pub fn attribute(&mut self, id: usize, key: &str, value: Option<&str>) {
        use html5ever::{Attribute, QualName, ns};
        if key.len() > 128 || value.is_some_and(|s| s.len() > 65536) {
            return;
        }
        let Some(&node) = self.ids.get(id) else {
            return;
        };
        let mut node = self.html.tree.get_mut(node).unwrap();
        let scraper::Node::Element(el) = node.value() else {
            return;
        };
        let mut attrs: Vec<_> = el
            .attrs
            .iter()
            .filter(|(k, _)| &*k.local != key)
            .map(|(name, v)| Attribute {
                name: name.clone(),
                value: v.clone(),
            })
            .collect();
        if let Some(value) = value {
            attrs.push(Attribute {
                name: QualName::new(None, ns!(), key.into()),
                value: value.into(),
            });
        }
        *el = scraper::node::Element::new(el.name.clone(), attrs);
    }
}
