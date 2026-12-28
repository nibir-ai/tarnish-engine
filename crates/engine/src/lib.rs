//! Tarnish's document renderer. The embedder supplies all input bytes. Neither
//! navigation nor subresource discovery performs a network request here.
mod css;
pub use css::report::CssReport;
mod dom;
mod forms;
mod layout;
mod modules;
pub use modules::ModuleGraph;
mod paint;
mod script;
mod sprite;
mod theme;
mod youtube;
use cosmic_text::{FontSystem, SwashCache};
use scraper::Selector;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};
pub use theme::PageTheme;
use url::Url;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub enum Action {
    Follow(Url),
    Download(Url),
    Click(usize),
    Search(usize),
    Submit(usize, usize),
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Region {
    pub rect: [f32; 4],
    pub action: Action,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Element {
    pub depth: usize,
    pub tag: String,
    pub role: String,
    pub label: String,
    pub id: String,
    pub text: String,
    pub style: String,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct TextLine {
    pub text: String,
    pub rect: [f32; 4],
    /// Text byte offset and horizontal coordinate in quarter CSS pixels.
    pub stops: Vec<(usize, i32)>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum QueryControl {
    Hidden(String, String),
    Field,
    Submit(String, String),
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct QueryForm {
    pub action: Url,
    pub key: String,
    pub initial: String,
    pub controls: Vec<QueryControl>,
    pub max_length: usize,
}
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct PageInfo {
    pub site_workarounds: bool,
    pub searches: Vec<QueryForm>,
    pub lines: Vec<TextLine>,
    pub pending: Vec<Request>,
    pub hidden_by_filter: usize,
    pub scripts_running: bool,
    #[serde(default)]
    pub has_scripts: bool,
    #[serde(default)]
    pub verification_form: bool,
    pub noscript_redirect: Option<Url>,
    pub title: String,
    pub content_height: u32,
    pub regions: Vec<Region>,
    pub anchors: HashMap<String, u32>,
    pub elements: Vec<Element>,
    pub console: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored_css: Option<Box<CssReport>>,
}
/// Per-document decisions made before parsing or substituting any markup.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct ParseOptions {
    #[serde(default)]
    pub css_report: bool,
    pub scripts: bool,
    pub site_workarounds: bool,
}
impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            scripts: false,
            site_workarounds: true,
            css_report: false,
        }
    }
}

impl PageInfo {
    pub fn hit(&self, x: f32, y: f32) -> Option<&Action> {
        self.regions
            .iter()
            .rev()
            .find(|item| {
                let [l, t, w, h] = item.rect;
                x >= l && x < l + w && y >= t && y < t + h
            })
            .map(|item| &item.action)
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct View {
    /// CSS viewport, scroll offset and device pixels per CSS pixel.
    pub width: u32,
    pub height: u32,
    pub scroll: u32,
    pub scale: f32,
    pub reader: bool,
    #[serde(default)]
    pub theme: PageTheme,
}
impl View {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            scroll: 0,
            scale: 1.,
            reader: false,
            theme: PageTheme::Original,
        }
    }
    pub fn pixels(self) -> Option<[u32; 2]> {
        if !(0.25..=6.).contains(&self.scale) || self.width == 0 || self.height == 0 {
            return None;
        }
        let [w, h] =
            [self.width, self.height].map(|x| (x as f32 * self.scale).round().max(1.) as u32);
        (w <= 16384 && h <= 16384 && w * h <= 20_000_000).then_some([w, h])
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub enum ResourceKind {
    Script,
    Css,
    Image,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Request {
    pub url: Url,
    pub kind: ResourceKind,
}
#[derive(Serialize, Deserialize, Default)]
pub struct PageSeed {
    pub requests: Vec<Request>,
    pub classes: Vec<String>,
    pub ids: Vec<String>,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct DataRequest {
    pub id: u32,
    pub url: Url,
}
pub type Resources = HashMap<Url, Vec<u8>>;

pub struct Engine {
    doc: Rc<dom::Document>,
    styles: css::Cascade,
    images: HashMap<Url, tiny_skia::Pixmap>,
    inline_svg: HashMap<Url, sprite::InlineSvg>,
    realm: Option<script::Realm>,
    hidden: HashSet<usize>,
    toggled: HashSet<usize>,
    doodles_slide: Option<usize>,
    doodles_count: usize,
    sheets: Resources,
    imports: Vec<Request>,
    remaining_pixels: u32,
    fonts: FontSystem,
    cache: SwashCache,
    scene: Option<layout::Scene>,
    reader: bool,
    theme: PageTheme,
    user_css: Vec<String>,
    worlds: Vec<script::Realm>,
}
impl Engine {
    pub fn parse(url: Url, html: &str) -> Self {
        Self::parse_with_scripts(url, html, false)
    }
    pub fn parse_with_scripts(url: Url, html: &str, scripts: bool) -> Self {
        Self::parse_with_options(
            url,
            html,
            ParseOptions {
                scripts,
                ..Default::default()
            },
        )
    }
    pub fn parse_with_options(url: Url, html: &str, options: ParseOptions) -> Self {
        let ParseOptions {
            css_report,
            scripts,
            site_workarounds,
        } = options;
        let doodles_slide = (site_workarounds
            && !scripts
            && url.origin().ascii_serialization() == "https://doodles.google"
            && url.path() == "/")
            .then_some(0);
        let mut document = dom::Document::new(url, html, options);
        if site_workarounds
            && !scripts
            && let Some(view) = youtube::basic(&document)
        {
            document = dom::Document::new(document.url, &view, options);
        }
        let doodles_count = if doodles_slide.is_some() {
            document
                .html
                .select(&Selector::parse(".tout-carousel .glue-carousel__item").unwrap())
                .count()
        } else {
            0
        };
        let doc = Rc::new(document);
        let mut fonts = FontSystem::new();
        for (generic, choices) in [
            (
                "sans",
                ["Liberation Sans", "Arial", "Noto Sans", "DejaVu Sans"],
            ),
            (
                "serif",
                [
                    "Liberation Serif",
                    "Times New Roman",
                    "Noto Serif",
                    "DejaVu Serif",
                ],
            ),
            (
                "mono",
                [
                    "Liberation Mono",
                    "Consolas",
                    "Noto Sans Mono",
                    "DejaVu Sans Mono",
                ],
            ),
        ] {
            if let Some(name) = choices.into_iter().find(|name| {
                fonts
                    .db()
                    .faces()
                    .any(|f| f.families.iter().any(|(n, _)| n == name))
            }) {
                match generic {
                    "sans" => fonts.db_mut().set_sans_serif_family(name),
                    "serif" => fonts.db_mut().set_serif_family(name),
                    _ => fonts.db_mut().set_monospace_family(name),
                }
            }
        }
        Self {
            doc,
            styles: css::Cascade::with_report(css_report),
            images: HashMap::new(),
            inline_svg: HashMap::new(),
            realm: None,
            hidden: HashSet::new(),
            toggled: HashSet::new(),
            doodles_slide,
            doodles_count,
            sheets: Resources::new(),
            imports: vec![],
            remaining_pixels: 24_000_000,
            fonts,
            cache: SwashCache::new(),
            scene: None,
            theme: PageTheme::Original,
            user_css: vec![],
            worlds: vec![],
            reader: false,
        }
    }
    pub fn seed(&self) -> PageSeed {
        let mut classes = HashSet::new();
        let mut ids = HashSet::new();
        for el in self.doc.html.root_element().descendent_elements() {
            if ids.len() < 4096
                && let Some(id) = el.value().id()
                && id.len() < 128
            {
                ids.insert(id);
            }
            for class in el.value().classes().take(32) {
                if classes.len() < 8192 && class.len() < 128 {
                    classes.insert(class);
                }
            }
        }
        PageSeed {
            requests: self.requests(),
            ids: ids.into_iter().map(str::to_owned).collect(),
            classes: classes.into_iter().map(str::to_owned).collect(),
        }
    }
    pub fn hide(&mut self, selectors: Vec<String>) {
        self.hidden.clear();
        for rule in selectors {
            if let Ok(selector) = Selector::parse(&rule) {
                self.hidden
                    .extend(self.doc.html.select(&selector).map(|el| self.doc.id(el)));
            }
        }
        self.scene = None;
    }
    pub fn permits_scripts(&self) -> bool {
        !self
            .doc
            .html
            .select(&Selector::parse("meta[http-equiv]").unwrap())
            .any(|e| {
                e.attr("http-equiv")
                    .is_some_and(|name| name.trim().eq_ignore_ascii_case("content-security-policy"))
            })
    }
    pub fn script_requests(&self) -> Vec<Request> {
        let mut seen = HashSet::new();
        self.doc
            .html
            .select(&Selector::parse("script[src]:not([integrity])").unwrap())
            .filter(|el| script::script_type(*el).is_some())
            .filter_map(|el| self.doc.url(el, "src"))
            .filter(|url| {
                url.scheme() == "https" && url.as_str().len() <= 8192 && seen.insert(url.clone())
            })
            .take(16)
            .map(|url| Request {
                url,
                kind: ResourceKind::Script,
            })
            .collect()
    }
    pub fn requests(&self) -> Vec<Request> {
        let mut out = Vec::new();
        for el in self.doc.html.select(
            &Selector::parse("link[rel~=stylesheet][href],img[src], img[data-src],img[data-original],img[data-lazy-src],img[srcset],svg")
                .unwrap(),
        ) {
            let (url,kind) = match el.value().name() {
                "img" => (self.doc.image_url(el),ResourceKind::Image),
                "svg" => (sprite::reference(&self.doc,el).map(|(url,_)|url),ResourceKind::Image),
                _ => (self.doc.url(el,"href"),ResourceKind::Css),
            };
            if let Some(url) = url
                && !matches!(url.scheme(),"data"|"tarnish-svg")
                && el.attr("media") != Some("print")
                && url.as_str().len() <= 8192
                && !out.iter().any(|r: &Request| r.url == url)
            {
                out.push(Request { url, kind });
                if out.len() == 384 {
                    break;
                }
            }
        }
        out.sort_by_key(|r| r.kind == ResourceKind::Image);
        out
    }
    /// Finish loading sheets in document order, irrespective of fetch order.
    pub fn load(&mut self, resources: Resources, scripts: bool) {
        if scripts {
            self.doodles_slide = None;
        }
        self.images.clear();
        self.inline_svg.clear();
        self.sheets.clear();
        self.remaining_pixels = 24_000_000;
        self.update_styles();
        self.embedded_images();
        self.add_resources(resources);
        self.worlds.clear();
        self.realm = None;
        if scripts {
            self.execute(&Resources::new());
        }
        self.scene = None;
    }
    fn embedded_images(&mut self) {
        let mut remaining: usize = 4 * 1024 * 1024;
        let mut count = 0;
        let selector = Selector::parse("svg,img[src]").unwrap();
        for el in self.doc.html.select(&selector) {
            if count >= 128 || self.remaining_pixels == 0 || remaining == 0 {
                break;
            }
            let Some(url) = self.doc.image_url(el) else {
                continue;
            };
            if self.images.contains_key(&url) || self.inline_svg.contains_key(&url) {
                continue;
            }
            let data = match url.scheme() {
                "data" if url.as_str().len() <= 1024 * 1024 => {
                    let Ok(uri) = data_url::DataUrl::process(url.as_str()) else {
                        continue;
                    };
                    if uri.mime_type().type_ != "image" {
                        continue;
                    }
                    let Ok((bytes, _)) = uri.decode_to_vec() else {
                        continue;
                    };
                    bytes
                }
                "tarnish-svg" if el.value().name() == "svg" => {
                    if sprite::reference(&self.doc, el).is_some()
                        || el
                            .ancestors()
                            .filter_map(scraper::ElementRef::wrap)
                            .any(|n| n.value().name() == "svg")
                    {
                        continue;
                    }
                    let mut svg = el.html();
                    if el.attr("xmlns").is_none() {
                        svg = svg.replacen("<svg", r#"<svg xmlns="http://www.w3.org/2000/svg""#, 1);
                    }
                    if svg.len() <= remaining && svg.len() <= 1024 * 1024 {
                        remaining -= svg.len();
                        count += 1;
                        self.inline_svg.insert(url, sprite::InlineSvg::new(svg));
                    }
                    continue;
                }
                _ => continue,
            };
            remaining = remaining.saturating_sub(data.len());
            count += 1;
            if let Some(image) = paint::decode(&data, self.remaining_pixels) {
                self.remaining_pixels -= image.width() * image.height();
                self.images.insert(url, image);
            }
        }
    }
    fn update_styles(&mut self) {
        self.styles = css::Cascade::with_report(self.styles.report.is_some());
        self.imports.clear();
        if self.reader {
            self.styles.reader = true;
            self.styles.extend(include_str!("reader.css"), true);
            return;
        }
        let doc = self.doc.clone();
        // In a repository view the logged-out marketing drawer depends on
        // JavaScript to close. Keep the repository navigation in normal flow.
        if doc.site_workarounds
            && doc.url.host_str() == Some("github.com")
            && doc
                .html
                .select(&Selector::parse("#repos-split-pane-content").unwrap())
                .next()
                .is_some()
        {
            self.styles.extend(include_str!("github.css"), true);
        }
        if doc.site_workarounds
            && doc.url.host_str() == Some("www.wikipedia.org")
            && doc.url.path() == "/"
        {
            self.styles.extend("#search-form button[type=submit]{min-width:100px!important; padding:4px!important} #search-form .svg-search-icon{display:block!important;width:auto!important;height:auto!important;background:none!important;font-style:normal} #search-form #searchInput {min-width:0!important}", true);
        }
        let mut budget = 64;
        for el in doc
            .html
            .select(&Selector::parse("style,link[rel~=stylesheet]").unwrap())
        {
            if el.attr("media") == Some("print") || !doc.live(el) {
                continue;
            }
            if el.value().name() == "style" {
                self.include_sheet(&doc.base, &doc.text(el), 0, &mut budget, el.attr("media"));
            } else if let Some(url) = doc.url(el, "href")
                && let Some(bytes) = self.sheets.get(&url)
            {
                let text = String::from_utf8_lossy(bytes).into_owned();
                self.include_sheet(&url, &text, 0, &mut budget, el.attr("media"));
            }
        }
        if let Some(slide) = self.doodles_slide {
            self.styles.extend(include_str!("doodles.css"), true);
            self.styles.extend(&format!(".tout-carousel .glue-carousel__item:not(:nth-child({})){{display:none!important}}",slide+1),true);
            for (direction, hide) in [
                ("prev", slide == 0),
                ("next", slide + 1 >= self.doodles_count),
            ] {
                if hide {
                    self.styles.extend(&format!(".tout-carousel .glue-carousel__button--{direction}, .tout-carousel #{direction}-mobile-btn{{display:none!important}}"),true);
                }
            }
        }
        for sheet in &self.user_css {
            self.styles.extend(sheet, true);
        }
    }
    pub fn set_user_css(&mut self, sheets: Vec<String>) {
        self.user_css = sheets;
        self.update_styles();
        self.scene = None;
    }
    fn include_sheet(
        &mut self,
        base: &Url,
        text: &str,
        depth: usize,
        budget: &mut usize,
        media: Option<&str>,
    ) {
        if depth < 4 {
            for url in css::imports(text, base) {
                if *budget == 0 {
                    break;
                }
                *budget -= 1;
                if let Some(bytes) = self.sheets.get(&url) {
                    let source = String::from_utf8_lossy(bytes).into_owned();
                    self.include_sheet(&url, &source, depth + 1, budget, media);
                } else if !self.imports.iter().any(|r| r.url == url) {
                    self.imports.push(Request {
                        url,
                        kind: ResourceKind::Css,
                    });
                }
            }
        }
        self.styles.extend_media(text, true, Some(base), media);
    }
    /// Incorporate a new batch without discarding script state. Rebuild the
    /// cascade in document order only when another stylesheet arrived.
    pub fn add_resources(&mut self, mut resources: Resources) {
        if resources.is_empty() {
            return;
        }
        let mut style_changed = false;
        let mut requested = self.requests();
        requested.extend(self.imports.clone());
        if let Some(scene) = &self.scene {
            requested.extend(scene.info.pending.clone());
        }
        for req in requested {
            let Some(bytes) = resources.remove(&req.url) else {
                continue;
            };
            match req.kind {
                ResourceKind::Script => continue,
                ResourceKind::Css => {
                    self.sheets.insert(req.url, bytes);
                    style_changed = true;
                }
                ResourceKind::Image => {
                    if bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<')
                        && sprite::decode(
                            &self.doc,
                            &req.url,
                            &bytes,
                            &mut self.images,
                            &mut self.remaining_pixels,
                        )
                    {
                        continue;
                    }
                    if let Some(image) = paint::decode(&bytes, self.remaining_pixels) {
                        self.remaining_pixels -= image.width() * image.height();
                        self.images.insert(req.url, image);
                    }
                }
            }
        }
        if style_changed {
            self.update_styles();
        }
        self.scene = None;
    }
    pub fn execute(&mut self, external: &Resources) {
        self.execute_with_content_scripts(external, &[]);
    }
    pub fn execute_with_content_scripts(&mut self, external: &Resources, scripts: &[Vec<String>]) {
        let realm = script::Realm::new(self.doc.clone(), external);
        self.worlds = scripts
            .iter()
            .map(|sources| realm.content_world(sources))
            .collect();
        self.doc = realm.snapshot();
        self.realm = Some(realm);
        self.update_styles();
        self.embedded_images();
        self.scene = None;
    }
    pub fn take_data_requests(&self) -> Vec<DataRequest> {
        self.realm
            .as_ref()
            .map(script::Realm::take_requests)
            .unwrap_or_default()
    }
    pub fn data_response(&mut self, id: u32, status: u16, url: &str, body: &[u8]) {
        if let Some(realm) = &mut self.realm {
            realm.deliver(id, status, url, &String::from_utf8_lossy(body));
            self.refresh_document();
        }
    }
    fn refresh_document(&mut self) {
        if let Some(realm) = &self.realm {
            self.doc = realm.snapshot();
            self.update_styles();
            self.embedded_images();
            self.scene = None;
        }
    }
    pub fn next_wake_ms(&mut self) -> Option<u32> {
        self.realm
            .iter_mut()
            .chain(&mut self.worlds)
            .filter_map(script::Realm::next_wake)
            .min()
    }
    pub fn run_due_tasks(&mut self) -> bool {
        let mut changed = false;
        for realm in self.realm.iter_mut().chain(&mut self.worlds) {
            changed |= realm.run_due();
        }
        if changed {
            self.refresh_document();
        }
        changed
    }
    fn carousel_target(&self, el: scraper::ElementRef) -> Option<usize> {
        let slide = self.doodles_slide?;
        if el.value().name() != "button"
            || !el
                .ancestors()
                .filter_map(scraper::ElementRef::wrap)
                .any(|ancestor| {
                    ancestor
                        .value()
                        .classes()
                        .any(|class| class == "tout-carousel")
                })
        {
            return None;
        }
        let button = |direction: &str| {
            el.value()
                .classes()
                .any(|class| class.strip_prefix("glue-carousel__button--") == Some(direction))
                || el.attr("id").and_then(|id| id.strip_suffix("-mobile-btn")) == Some(direction)
        };
        if button("prev") {
            slide.checked_sub(1)
        } else if button("next") && slide + 1 < self.doodles_count {
            Some(slide + 1)
        } else {
            None
        }
    }
    pub fn click(&mut self, id: usize) {
        let Some(el) = self.doc.element(id) else {
            return;
        };
        if let Some(slide) = self.carousel_target(el) {
            self.doodles_slide = Some(slide);
            self.update_styles();
            self.scene = None;
            return;
        }
        let disclosure = if self.realm.is_none()
            && el.attr("aria-controls").is_some()
            && el.attr("aria-expanded").is_some()
        {
            Some(id)
        } else {
            std::iter::once(el)
                .chain(el.ancestors().filter_map(scraper::ElementRef::wrap))
                .take_while(|el| !matches!(el.value().name(), "button" | "a" | "input"))
                .find(|el| el.value().name() == "summary")
                .map(|summary| self.doc.id(summary))
        };
        let mut prevented = false;
        if let Some(realm) = &mut self.realm {
            prevented = realm.click(id);
            for world in &mut self.worlds {
                prevented |= world.click(id);
            }
            self.refresh_document();
        }
        if let Some(key) = disclosure
            && !prevented
        {
            if !self.toggled.insert(key) {
                self.toggled.remove(&key);
            }
            self.scene = None;
        }
    }
    pub fn layout(&mut self, view: View) -> &PageInfo {
        if self.reader != view.reader {
            self.reader = view.reader;
            self.update_styles();
            self.scene = None;
        }
        if self.theme != view.theme {
            self.theme = view.theme;
            self.scene = None;
        }
        let size = [view.width, view.height];
        if self.scene.as_ref().is_none_or(|s| s.size != size) {
            self.scene = Some(layout::build(self, size));
        }
        &self.scene.as_ref().unwrap().info
    }
    /// Returns opaque RGBA8. A scroll reuses layout and rerasterizes visible runs.
    pub fn render(&mut self, view: View) -> Option<(&PageInfo, Vec<u8>)> {
        let [w, h] = view.pixels()?;
        self.layout(view);
        let scene = self.scene.as_ref()?;
        let mut target = tiny_skia::Pixmap::new(w, h)?;
        paint::raster(
            scene,
            view,
            &mut target,
            &mut self.fonts,
            &mut self.cache,
            &self.images,
        );
        Some((&scene.info, target.take()))
    }
}
