//! Resolve web modules as URLs. Only the parent can fetch a dependency.
//! Boa's path metadata stores the referrer URL and is never opened as a file.
use crate::{Engine, Resources, script::script_type};
use boa_engine::{
    Context, JsNativeError, JsResult, JsString, Module, Source,
    ast::scope::Scope,
    interner::Interner,
    module::{ModuleLoader, Referrer},
    parser::Parser,
};
use scraper::Selector;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    rc::Rc,
};
use url::Url;

fn resolve(base: &Url, specifier: &str, page: &Url) -> Option<Url> {
    if specifier.len() > 8192 {
        return None;
    }
    let url = if specifier.starts_with("./")
        || specifier.starts_with("../")
        || specifier.starts_with('/')
    {
        base.join(specifier).ok()?
    } else {
        // Bare package names require an import map.
        Url::parse(specifier).ok()?
    };
    (url.scheme() == "https"
        && url.origin() == page.origin()
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().len() <= 8192)
        .then_some(url)
}

/// A bounded work list for the renderer. Parse each module once for discovery,
/// including re-exports, without treating string literals as import statements.
#[derive(Default)]
pub struct ModuleGraph {
    started: bool,
    waiting: Vec<Url>,
    visited: HashSet<Url>,
}

impl ModuleGraph {
    pub fn discover(&mut self, engine: &Engine, resources: &Resources) -> Vec<Url> {
        let doc = &engine.doc;
        if doc.url.scheme() != "https" || !engine.permits_scripts() {
            return vec![];
        }
        let mut work = VecDeque::from(std::mem::take(&mut self.waiting));
        work.retain(|url| resources.contains_key(url));
        if !self.started {
            self.started = true;
            for el in doc
                .html
                .select(&Selector::parse("script").unwrap())
                .take(64)
                .filter(|el| script_type(*el) == Some(true))
            {
                if el.attr("src").is_some() {
                    if let Some(url) = doc.url(el, "src")
                        && resources.contains_key(&url)
                        && self.visited.insert(url.clone())
                    {
                        work.push_back(url);
                    }
                } else {
                    self.scan(&doc.text(el), &doc.base, &doc.url, &mut work);
                }
            }
        }
        while let Some(url) = work.pop_front() {
            if let Some(bytes) = resources.get(&url) {
                self.scan(&String::from_utf8_lossy(bytes), &url, &doc.url, &mut work);
            } else {
                self.waiting.push(url);
            }
        }
        self.waiting.clone()
    }

    fn scan(&mut self, code: &str, base: &Url, page: &Url, work: &mut VecDeque<Url>) {
        if code.len() > 512 * 1024 || self.visited.len() >= 32 {
            return;
        }
        let mut names = Interner::default();
        let Ok(module) =
            Parser::new(Source::from_bytes(code)).parse_module(&Scope::new_global(), &mut names)
        else {
            return;
        };
        for name in module.items().requests() {
            if self.visited.len() >= 32 {
                break;
            }
            if let Some(request) = names.resolve_expect(name).utf8()
                && let Some(url) = resolve(base, request, page)
                && self.visited.insert(url.clone())
            {
                work.push_back(url);
            }
        }
    }
}

pub(crate) struct WebModules {
    page: Url,
    sources: Resources,
    parsed: RefCell<HashMap<Url, Module>>,
}
impl WebModules {
    pub fn new(page: &Url, sources: &Resources) -> Self {
        Self {
            page: page.clone(),
            sources: sources.clone(),
            parsed: RefCell::default(),
        }
    }
    pub fn get(&self, url: &Url, ctx: &mut Context) -> JsResult<Module> {
        if let Some(module) = self.parsed.borrow().get(url) {
            return Ok(module.clone());
        }
        let bytes = self
            .sources
            .get(url)
            .ok_or_else(|| JsNativeError::typ().with_message("Module source is unavailable"))?;
        let module = Module::parse(
            Source::from_bytes(bytes).with_path(Path::new(url.as_str())),
            None,
            ctx,
        )?;
        self.parsed.borrow_mut().insert(url.clone(), module.clone());
        Ok(module)
    }
}
impl ModuleLoader for WebModules {
    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        specifier: JsString,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let url = referrer
            .path()
            .and_then(Path::to_str)
            .and_then(|s| Url::parse(s).ok())
            .and_then(|base| resolve(&base, &specifier.to_std_string_escaped(), &self.page))
            .ok_or_else(|| {
                JsNativeError::typ().with_message("Module must use a same-origin HTTPS URL")
            })?;
        self.get(&url, &mut context.borrow_mut())
    }
}
