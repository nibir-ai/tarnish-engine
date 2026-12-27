//! A stable element index shared by the script realm, layout and hit testing.
use ego_tree::{NodeId, iter::Edge};
use scraper::{ElementRef, Html, Selector};
use std::{cell::RefCell, collections::HashMap};
use url::Url;

#[derive(Clone)]
pub struct Document {
    pub html: Html,
    pub base: Url,
    pub url: Url,
    ids: Vec<NodeId>,
    index: HashMap<NodeId, usize>,
    // Replacing textContent hides the original subtree. Keep the source tree
    // alive so that wrappers retained by script keep their identity.
    pub replacements: RefCell<HashMap<usize, String>>,
    pub console: RefCell<Vec<String>>,
}
impl Document {
    pub fn new(url: Url, source: &str, scripts: bool) -> Self {
        use html5ever::{driver, tendril::TendrilSink};
        // Render the fallback markup of sites that offer it to non-scripted agents.
        let mut opts = driver::ParseOpts::default();
        opts.tree_builder.scripting_enabled = scripts;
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
            html,
            base,
            url,
            ids,
            index,
            replacements: RefCell::default(),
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
        let edits = self.replacements.borrow();
        if !el.ancestors().any(|a| a.id() == self.html.tree.root().id()) {
            return false;
        }
        edits.is_empty()
            || !el
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(|e| edits.contains_key(&self.id(e)))
    }
    pub fn text(&self, el: ElementRef) -> String {
        let edits = self.replacements.borrow();
        if edits.is_empty() {
            return el.text().collect();
        }
        let mut out = String::new();
        let mut skip = None;
        for edge in el.traverse() {
            match edge {
                Edge::Open(n) if skip.is_none() => {
                    if let Some(text) = n.value().as_text() {
                        out.push_str(text);
                    } else if let Some(e) = ElementRef::wrap(n)
                        && let Some(text) = edits.get(&self.id(e))
                    {
                        out.push_str(text);
                        skip = Some(n.id());
                    }
                }
                Edge::Close(n) if skip == Some(n.id()) => skip = None,
                _ => {}
            }
        }
        out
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
            self.replacements.borrow_mut().remove(&id);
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
