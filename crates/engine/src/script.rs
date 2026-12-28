//! DOM, script scheduling and event bindings for trusted fixtures. One Boa realm per document.
use super::{dom::Document, modules::WebModules};
use boa_engine::object::builtins::JsArray;
use boa_engine::{
    object::{FunctionObjectBuilder, ObjectInitializer},
    property::Attribute,
    *,
};
use boa_gc::GcRefCell;
use scraper::Selector;
use std::{collections::HashMap, rc::Rc};

#[derive(Trace, Finalize, JsData)]
struct Host {
    // Only Rust-owned data is excluded from tracing.
    #[unsafe_ignore_trace]
    doc: Rc<std::cell::RefCell<Document>>,
    add: JsValue,
    remove: JsValue,
    dispatch: JsObject,
    has_click: JsObject,
    style: boa_engine::object::builtins::JsFunction,
    element_proto: JsObject,
    tasks: JsObject,
    deliver: Option<JsObject>,
    #[unsafe_ignore_trace]
    requests: std::cell::RefCell<Vec<crate::DataRequest>>,
    #[unsafe_ignore_trace]
    serial: std::cell::Cell<u32>,
    wrappers: GcRefCell<HashMap<usize, JsObject>>,
}
fn host(ctx: &Context) -> &Host {
    ctx.get_data::<Host>().unwrap()
}
fn argument(args: &[JsValue], ctx: &mut Context) -> JsResult<String> {
    Ok(args
        .first()
        .cloned()
        .unwrap_or_default()
        .to_string(ctx)?
        .to_std_string_escaped())
}
fn wrapper(id: usize, ctx: &mut Context) -> JsObject {
    if let Some(obj) = host(ctx).wrappers.borrow().get(&id) {
        return obj.clone();
    }
    let getter = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_copy_closure(move |_, _, ctx| {
            let doc = host(ctx).doc.borrow();
            Ok(JsString::from(doc.text(doc.element(id).unwrap())).into())
        }),
    )
    .build();
    let setter = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_copy_closure(move |_, args, ctx| {
            let value = argument(args, ctx)?;
            host(ctx).doc.borrow_mut().set_text(id, value);
            Ok(JsValue::undefined())
        }),
    )
    .build();
    let doc = host(ctx).doc.borrow();
    let el = doc.element(id).unwrap();
    let name = JsString::from(el.value().name().to_ascii_uppercase());
    drop(doc);
    let inner_get = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_copy_closure(move |_, _, ctx| {
            let html = host(ctx).doc.borrow().element(id).unwrap().inner_html();
            Ok(JsString::from(html).into())
        }),
    )
    .build();
    let inner_set = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_copy_closure(move |_, args, ctx| {
            let value = argument(args, ctx)?;
            host(ctx).doc.borrow_mut().insert(id, "replace", &value);
            Ok(JsValue::undefined())
        }),
    )
    .build();
    let parent = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_copy_closure(move |_, _, ctx| {
            let parent = {
                let doc = host(ctx).doc.borrow();
                doc.element(id)
                    .and_then(|el| el.parent())
                    .and_then(scraper::ElementRef::wrap)
                    .map(|el| doc.id(el))
            };
            Ok(parent
                .map(|i| JsValue::from(wrapper(i, ctx)))
                .unwrap_or_else(JsValue::null))
        }),
    )
    .build();
    let detach = NativeFunction::from_copy_closure(move |_, _, ctx| {
        host(ctx).doc.borrow_mut().detach(id);
        Ok(JsValue::undefined())
    });
    let matches = NativeFunction::from_copy_closure(move |_, args, ctx| {
        let key = argument(args, ctx)?;
        let doc = host(ctx).doc.borrow();
        Ok(Selector::parse(&key)
            .is_ok_and(|s| s.matches(&doc.element(id).unwrap()))
            .into())
    });
    let children = FunctionObjectBuilder::new(
        ctx.realm(),
        NativeFunction::from_copy_closure(move |_, _, ctx| {
            let keys = {
                let doc = host(ctx).doc.borrow();
                doc.element(id)
                    .unwrap()
                    .child_elements()
                    .take(2048)
                    .map(|el| doc.id(el))
                    .collect::<Vec<_>>()
            };
            Ok(array(keys, ctx))
        }),
    )
    .build();
    let adjacent = NativeFunction::from_copy_closure(move |_, args, ctx| {
        let where_ = argument(args, ctx)?.to_ascii_lowercase();
        let text = argument(args.get(1..).unwrap_or_default(), ctx)?;
        host(ctx).doc.borrow_mut().insert(id, &where_, &text);
        Ok(JsValue::undefined())
    });
    let get_attr = NativeFunction::from_copy_closure(move |_, args, ctx| {
        let name = argument(args, ctx)?.to_ascii_lowercase();
        let doc = host(ctx).doc.borrow();
        Ok(doc
            .element(id)
            .unwrap()
            .attr(&name)
            .map(|s| JsString::from(s).into())
            .unwrap_or_else(JsValue::null))
    });
    let style = host(ctx).style.clone();
    let property = NativeFunction::from_copy_closure(move |_, args, ctx| {
        let name = argument(args, ctx)?;
        let value = argument(args.get(1..).unwrap_or_default(), ctx)?;
        let priority = argument(args.get(2..).unwrap_or_default(), ctx)?;
        let mut doc = host(ctx).doc.borrow_mut();
        let text = doc.element(id).unwrap().attr("style").unwrap_or_default();
        let (old, new) = super::css::inline_property(
            text,
            &name,
            (args.len() >= 3).then_some((&value, &priority)),
        );
        if let Some(updated) = new {
            doc.attribute(id, "style", Some(&updated));
        }
        Ok(JsString::from(old).into())
    });
    let add = host(ctx).add.clone();
    let remove = host(ctx).remove.clone();
    let obj = ObjectInitializer::new(ctx)
        .accessor(
            js_string!("parentElement"),
            Some(parent),
            None,
            Attribute::ENUMERABLE,
        )
        .function(detach, js_string!("remove"), 0)
        .function(matches, js_string!("matches"), 1)
        .accessor(
            js_string!("style"),
            Some(style),
            None,
            Attribute::ENUMERABLE,
        )
        .function(property, js_string!("__inlineStyle"), 3)
        .accessor(
            js_string!("children"),
            Some(children),
            None,
            Attribute::ENUMERABLE,
        )
        .accessor(
            js_string!("innerHTML"),
            Some(inner_get),
            Some(inner_set),
            Attribute::ENUMERABLE,
        )
        .accessor(
            js_string!("innerText"),
            Some(getter.clone()),
            Some(setter.clone()),
            Attribute::ENUMERABLE,
        )
        .function(adjacent, js_string!("insertAdjacentHTML"), 2)
        .function(get_attr, js_string!("getAttribute"), 1)
        .function(change_attr(id, false), js_string!("setAttribute"), 2)
        .function(change_attr(id, true), js_string!("removeAttribute"), 1)
        .function(move_child(id, true), js_string!("__prepend"), 1)
        .function(move_child(id, false), js_string!("__append"), 1)
        .function(query_all(Some(id), true), js_string!("querySelectorAll"), 1)
        .function(query_all(Some(id), false), js_string!("querySelector"), 1)
        .property(js_string!("tagName"), name, Attribute::READONLY)
        .accessor(
            js_string!("textContent"),
            Some(getter),
            Some(setter),
            Attribute::ENUMERABLE,
        )
        .property(js_string!("addEventListener"), add, Attribute::all())
        .property(js_string!("removeEventListener"), remove, Attribute::all())
        .build();
    obj.set_prototype(Some(host(ctx).element_proto.clone()));
    host(ctx).wrappers.borrow_mut().insert(id, obj.clone());
    obj
}
fn array(keys: Vec<usize>, ctx: &mut Context) -> JsValue {
    let objects = keys
        .into_iter()
        .map(|key| JsValue::from(wrapper(key, ctx)))
        .collect::<Vec<_>>();
    JsArray::from_iter(objects, ctx).into()
}
fn change_attr(id: usize, remove: bool) -> NativeFunction {
    NativeFunction::from_copy_closure(move |_, args, ctx| {
        let name = argument(args, ctx)?.to_ascii_lowercase();
        let value = if remove {
            None
        } else {
            Some(argument(args.get(1..).unwrap_or_default(), ctx)?)
        };
        host(ctx)
            .doc
            .borrow_mut()
            .attribute(id, &name, value.as_deref());
        Ok(JsValue::undefined())
    })
}
fn move_child(id: usize, first: bool) -> NativeFunction {
    NativeFunction::from_copy_closure(move |_, args, ctx| {
        if let Some(child) = args.first().and_then(JsValue::as_object) {
            let key = host(ctx)
                .wrappers
                .borrow()
                .iter()
                .find(|(_, obj)| JsObject::equals(obj, &child))
                .map(|(k, _)| *k);
            if let Some(key) = key {
                host(ctx).doc.borrow_mut().move_child(id, key, first);
            }
        }
        Ok(args.first().cloned().unwrap_or_default())
    })
}
fn query_all(parent: Option<usize>, all: bool) -> NativeFunction {
    NativeFunction::from_copy_closure(move |_, args, ctx| {
        let key = argument(args, ctx)?;
        let keys = {
            let doc = host(ctx).doc.borrow();
            let root = parent
                .and_then(|id| doc.element(id))
                .unwrap_or_else(|| doc.html.root_element());
            Selector::parse(&key)
                .ok()
                .map(|s| {
                    root.select(&s)
                        .filter(|e| parent.is_some() || doc.live(*e))
                        .take(if all { 2048 } else { 1 })
                        .map(|e| doc.id(e))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        if all {
            Ok(array(keys, ctx))
        } else {
            Ok(keys
                .first()
                .map(|id| JsValue::from(wrapper(*id, ctx)))
                .unwrap_or_else(JsValue::null))
        }
    })
}
fn query(by_id: bool) -> NativeFunction {
    NativeFunction::from_copy_closure(move |_, args, ctx| {
        let key = argument(args, ctx)?;
        let doc = host(ctx).doc.borrow();
        let found = if by_id {
            doc.html
                .root_element()
                .descendent_elements()
                .find(|e| e.attr("id") == Some(&key) && doc.live(*e))
        } else {
            Selector::parse(&key)
                .ok()
                .and_then(|s| doc.html.select(&s).find(|e| doc.live(*e)))
        };
        let key = found.map(|e| doc.id(e));
        drop(doc);
        Ok(match key {
            Some(e) => wrapper(e, ctx).into(),
            None => JsValue::null(),
        })
    })
}
// Both resource discovery and execution must agree on eligible scripts.
pub(crate) fn script_type(el: scraper::ElementRef) -> Option<bool> {
    if el.attr("integrity").is_some() {
        return None;
    }
    match el
        .attr("type")
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        ""
        | "text/javascript"
        | "application/javascript"
        | "text/ecmascript"
        | "application/ecmascript"
            if el.attr("nomodule").is_none() =>
        {
            Some(false)
        }
        "module" => Some(true),
        _ => None,
    }
}
pub struct Realm(Context);
impl Realm {
    fn bindings(
        shared: Rc<std::cell::RefCell<Document>>,
        page: bool,
        modules: Rc<WebModules>,
    ) -> Context {
        let doc = shared.borrow();
        let mut ctx = Context::builder()
            .module_loader(modules)
            .build()
            .expect("script context");
        ctx.runtime_limits_mut().set_loop_iteration_limit(100_000);
        ctx.runtime_limits_mut().set_recursion_limit(128);
        let events = ctx
            .eval(Source::from_bytes(include_str!("events.js")))
            .expect("built-in event bindings")
            .as_object()
            .unwrap();
        let add = events
            .get(js_string!("addEventListener"), &mut ctx)
            .unwrap();
        let remove = events
            .get(js_string!("removeEventListener"), &mut ctx)
            .unwrap();
        let dispatch = events
            .get(js_string!("dispatch"), &mut ctx)
            .unwrap()
            .as_callable()
            .unwrap();
        let has_click = events
            .get(js_string!("hasClick"), &mut ctx)
            .unwrap()
            .as_callable()
            .unwrap();
        let style = ctx
            .eval(Source::from_bytes(include_str!("style.js")))
            .expect("inline style binding")
            .as_function()
            .unwrap();
        let element_proto = ctx
            .eval(Source::from_bytes(include_str!("element.js")))
            .expect("element prototype")
            .as_object()
            .unwrap();
        let started = std::time::Instant::now();
        ctx.register_global_callable(
            js_string!("__monotonic"),
            0,
            NativeFunction::from_copy_closure(move |_, _, _| {
                Ok((started.elapsed().as_secs_f64() * 1000.).into())
            }),
        )
        .unwrap();
        let tasks = ctx
            .eval(Source::from_bytes(include_str!("tasks.js")))
            .expect("callback scheduler")
            .as_callable()
            .unwrap();
        let deliver = if page && doc.url.scheme() == "https" {
            let enqueue = FunctionObjectBuilder::new(
                ctx.realm(),
                NativeFunction::from_copy_closure(|_, args, ctx| {
                    let input = argument(args, ctx)?;
                    let host = host(ctx);
                    let doc = host.doc.borrow();
                    let url = doc
                        .base
                        .join(&input)
                        .ok()
                        .filter(|u| {
                            u.origin() == doc.url.origin()
                                && u.as_str().len() <= 8192
                                && u.username().is_empty()
                                && u.password().is_none()
                        })
                        .ok_or_else(
                            || js_error!(TypeError: "Only same-origin HTTPS data is supported"),
                        )?;
                    let id = host.serial.get();
                    if id >= 16 {
                        return Err(js_error!(TypeError: "Page data request limit reached"));
                    }
                    host.serial.set(id + 1);
                    host.requests
                        .borrow_mut()
                        .push(crate::DataRequest { id, url });
                    Ok(id.into())
                }),
            )
            .build();
            let init = ctx
                .eval(Source::from_bytes(include_str!("fetch.js")))
                .unwrap()
                .as_callable()
                .unwrap();
            init.call(&JsValue::undefined(), &[enqueue.into()], &mut ctx)
                .unwrap()
                .as_callable()
        } else {
            None
        };
        ctx.insert_data(Host {
            deliver,
            requests: Default::default(),
            serial: Default::default(),
            tasks,
            element_proto,
            style,
            add: add.clone(),
            remove: remove.clone(),
            dispatch,
            has_click,
            doc: shared.clone(),
            wrappers: Default::default(),
        });
        let body = doc
            .html
            .select(&Selector::parse("body").unwrap())
            .next()
            .map(|el| JsValue::from(wrapper(doc.id(el), &mut ctx)))
            .unwrap_or_else(JsValue::null);
        let language = JsArray::from_iter([JsValue::from(js_string!("en"))], &mut ctx);
        let navigator = ObjectInitializer::new(&mut ctx)
            .property(js_string!("languages"), language, Attribute::READONLY)
            .property(
                js_string!("language"),
                js_string!("en"),
                Attribute::READONLY,
            )
            .build();
        ctx.register_global_property(js_string!("navigator"), navigator, Attribute::READONLY)
            .unwrap();
        ctx.register_global_property(
            js_string!("window"),
            ctx.global_object(),
            Attribute::READONLY,
        )
        .unwrap();
        ctx.register_global_property(
            js_string!("addEventListener"),
            add.clone(),
            Attribute::all(),
        )
        .unwrap();
        ctx.register_global_property(
            js_string!("removeEventListener"),
            remove.clone(),
            Attribute::all(),
        )
        .unwrap();
        let title_get = FunctionObjectBuilder::new(
            ctx.realm(),
            NativeFunction::from_copy_closure(|_, _, ctx| {
                Ok(JsString::from(host(ctx).doc.borrow().title()).into())
            }),
        )
        .build();
        let title_set = FunctionObjectBuilder::new(
            ctx.realm(),
            NativeFunction::from_copy_closure(|_, args, ctx| {
                let title = argument(args, ctx)?;
                let mut doc = host(ctx).doc.borrow_mut();
                let current = doc
                    .html
                    .select(&Selector::parse("head title").unwrap())
                    .next()
                    .map(|el| doc.id(el));
                let id = current.or_else(|| {
                    let head = doc
                        .html
                        .select(&Selector::parse("head").unwrap())
                        .next()
                        .map(|el| doc.id(el))?;
                    let id = doc.create("title")?;
                    doc.move_child(head, id, false);
                    Some(id)
                });
                if let Some(id) = id {
                    doc.set_text(id, title);
                }
                Ok(JsValue::undefined())
            }),
        )
        .build();
        let root = wrapper(doc.id(doc.html.root_element()), &mut ctx);
        let create = NativeFunction::from_copy_closure(|_, args, ctx| {
            let name = argument(args, ctx)?.to_ascii_lowercase();
            let id =
                host(ctx).doc.borrow_mut().create(&name).ok_or_else(
                    || js_error!(TypeError: "Invalid element or document limit reached"),
                )?;
            Ok(wrapper(id, ctx).into())
        });
        let head = doc
            .html
            .select(&Selector::parse("head").unwrap())
            .next()
            .map(|el| JsValue::from(wrapper(doc.id(el), &mut ctx)))
            .unwrap_or_else(JsValue::null);
        let document = ObjectInitializer::new(&mut ctx)
            .property(js_string!("head"), head, Attribute::READONLY)
            .function(create, js_string!("createElement"), 1)
            .property(js_string!("documentElement"), root, Attribute::READONLY)
            .property(js_string!("body"), body, Attribute::READONLY)
            .accessor(
                js_string!("title"),
                Some(title_get),
                Some(title_set),
                Attribute::ENUMERABLE,
            )
            .property(js_string!("addEventListener"), add, Attribute::all())
            .property(js_string!("removeEventListener"), remove, Attribute::all())
            .function(query_all(None, true), js_string!("querySelectorAll"), 1)
            .function(query(true), js_string!("getElementById"), 1)
            .function(query(false), js_string!("querySelector"), 1)
            .build();
        let log = NativeFunction::from_copy_closure(|_, args, ctx| {
            let values = args
                .iter()
                .map(|a| a.to_string(ctx).map(|s| s.to_std_string_escaped()))
                .collect::<JsResult<Vec<_>>>()?;
            host(ctx).doc.borrow().log(values.join(" "));
            Ok(JsValue::undefined())
        });
        let console = ObjectInitializer::new(&mut ctx)
            .function(log, js_string!("log"), 1)
            .build();
        ctx.register_global_property(
            js_string!("document"),
            document.clone(),
            Attribute::READONLY,
        )
        .unwrap();
        ctx.register_global_property(js_string!("console"), console, Attribute::READONLY)
            .unwrap();
        ctx.eval(Source::from_bytes(include_str!("window.js")))
            .expect("document helpers");
        ctx
    }
    pub fn content_world(&self, sources: &[String]) -> Self {
        let doc = host(&self.0).doc.clone();
        let modules = Rc::new(WebModules::new(&doc.borrow().url, &crate::Resources::new()));
        let mut ctx = Self::bindings(doc, false, modules);
        ctx.eval(Source::from_bytes("document.readyState = 'complete'"))
            .unwrap();
        for code in sources {
            if let Err(e) = ctx
                .eval(Source::from_bytes(code))
                .and_then(|_| ctx.run_jobs())
            {
                host(&ctx).doc.borrow().log(format!("Extension: {e}"));
            }
        }
        Self(ctx)
    }
    pub fn new(doc: Rc<Document>, external: &crate::Resources) -> Self {
        let modules = Rc::new(WebModules::new(&doc.url, external));
        let mut ctx = Self::bindings(
            Rc::new(std::cell::RefCell::new((*doc).clone())),
            true,
            modules.clone(),
        );
        let document = ctx
            .global_object()
            .get(js_string!("document"), &mut ctx)
            .unwrap();
        let mut realm = Self(ctx);
        let mut deferred = vec![];
        for el in doc
            .html
            .select(&Selector::parse("script").unwrap())
            .take(64)
        {
            let Some(module) = script_type(el) else {
                continue;
            };
            let external_url = doc.url(el, "src");
            let code = if el.attr("src").is_some() {
                let Some(bytes) = external_url.as_ref().and_then(|url| external.get(url)) else {
                    continue;
                };
                String::from_utf8_lossy(bytes).into_owned()
            } else {
                doc.text(el)
            };
            if code.len() > 512 * 1024 {
                continue;
            }
            if module
                || (external_url.is_some()
                    && el.attr("defer").is_some()
                    && el.attr("async").is_none())
            {
                deferred.push((code, module, external_url));
            } else {
                realm.evaluate(&code, None);
            }
        }
        realm.ready(&document, "interactive");
        for (source, module, url) in deferred {
            let parsed = module.then(|| match url {
                Some(url) => modules.get(&url, &mut realm.0),
                None => Module::parse(
                    Source::from_bytes(&source).with_path(std::path::Path::new(doc.base.as_str())),
                    None,
                    &mut realm.0,
                ),
            });
            realm.evaluate(&source, parsed);
        }
        realm.dispatch(js_string!("DOMContentLoaded"), vec![document.clone()]);
        realm.ready(&document, "complete");
        realm.dispatch(js_string!("load"), vec![]);
        realm
    }
    fn evaluate(&mut self, code: &str, module: Option<JsResult<Module>>) {
        use boa_engine::builtins::promise::PromiseState;
        let ctx = &mut self.0;
        let result = if let Some(parsed) = module {
            parsed.and_then(|module| {
                let promise = module.load_link_evaluate(ctx);
                ctx.run_jobs()?;
                if let PromiseState::Rejected(value) = promise.state() {
                    return Err(JsError::from_opaque(value));
                }
                Ok(())
            })
        } else {
            ctx.eval(Source::from_bytes(code))
                .and_then(|_| ctx.run_jobs())
        };
        if let Err(e) = result {
            host(ctx).doc.borrow().log(e.to_string());
        }
    }
    fn ready(&mut self, document: &JsValue, state: &str) {
        let _ = document.as_object().unwrap().set(
            js_string!("readyState"),
            JsString::from(state),
            false,
            &mut self.0,
        );
        self.dispatch(js_string!("readystatechange"), vec![document.clone()]);
    }
    fn tasks(&mut self, run: bool) -> Option<u32> {
        let ctx = &mut self.0;
        let advance = host(ctx).tasks.clone();
        match advance
            .call(&JsValue::undefined(), &[run.into()], ctx)
            .and_then(|n| {
                if run {
                    ctx.run_jobs()?;
                }
                Ok(n.as_number())
            }) {
            Ok(Some(n)) if n >= 0. && n.is_finite() => Some(n as u32),
            Err(e) => {
                host(ctx).doc.borrow().log(e.to_string());
                None
            }
            _ => None,
        }
    }
    pub fn next_wake(&mut self) -> Option<u32> {
        self.tasks(false)
    }
    pub fn run_due(&mut self) -> bool {
        self.tasks(true).is_some_and(|n| n > 0)
    }
    fn dispatch(&mut self, kind: JsString, mut path: Vec<JsValue>) -> bool {
        let ctx = &mut self.0;
        path.push(ctx.global_object().into());
        let path = JsArray::from_iter(path, ctx);
        let dispatch = host(ctx).dispatch.clone();
        let result = dispatch
            .call(&JsValue::undefined(), &[kind.into(), path.into()], ctx)
            .and_then(|prevented| ctx.run_jobs().map(|()| prevented.to_boolean()));
        result.unwrap_or_else(|error| {
            host(ctx).doc.borrow().log(error.to_string());
            false
        })
    }
    pub fn take_requests(&self) -> Vec<crate::DataRequest> {
        host(&self.0).requests.take()
    }
    pub fn deliver(&mut self, id: u32, status: u16, url: &str, body: &str) {
        let ctx = &mut self.0;
        if let Some(handler) = host(ctx).deliver.clone()
            && let Err(err) = handler
                .call(
                    &JsValue::undefined(),
                    &[
                        id.into(),
                        status.into(),
                        JsString::from(url).into(),
                        JsString::from(body).into(),
                    ],
                    ctx,
                )
                .and_then(|_| ctx.run_jobs())
        {
            host(ctx).doc.borrow().log(err.to_string());
        }
    }
    pub fn snapshot(&self) -> Rc<Document> {
        Rc::new(host(&self.0).doc.borrow().clone())
    }
    pub fn click(&mut self, id: usize) -> bool {
        let ctx = &mut self.0;
        let ids = {
            let doc = host(ctx).doc.borrow();
            let Some(el) = doc.element(id) else {
                return false;
            };
            std::iter::once(id)
                .chain(
                    el.ancestors()
                        .filter_map(scraper::ElementRef::wrap)
                        .map(|parent| doc.id(parent)),
                )
                .take(97)
                .collect::<Vec<_>>()
        };
        let mut path: Vec<JsValue> = ids.into_iter().map(|id| wrapper(id, ctx).into()).collect();
        if let Ok(document) = ctx.global_object().get(js_string!("document"), ctx) {
            path.push(document);
        }
        self.dispatch(js_string!("click"), path)
    }
    pub fn bound(&mut self, id: usize) -> bool {
        let ctx = &mut self.0;
        let wrapper = host(ctx).wrappers.borrow().get(&id).cloned();
        wrapper.is_some_and(|obj| {
            obj.has_own_property(js_string!("onclick"), ctx)
                .unwrap_or(false)
                || host(ctx)
                    .has_click
                    .clone()
                    .call(&obj.into(), &[], ctx)
                    .is_ok_and(|v| v.to_boolean())
        })
    }
}
