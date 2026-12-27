//! Small synchronous DOM binding for trusted fixtures. One Boa realm per document.
use super::dom::Document;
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
    // Only Rust-owned data. All JS object references live in wrappers.
    #[unsafe_ignore_trace]
    doc: std::cell::RefCell<Document>,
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
            host(ctx)
                .doc
                .borrow()
                .replacements
                .borrow_mut()
                .insert(id, value);
            Ok(JsValue::undefined())
        }),
    )
    .build();
    let add = NativeFunction::from_copy_closure(|this, args, ctx| {
        if argument(args, ctx)? == "click"
            && let (Some(obj), Some(handler)) = (this.as_object(), args.get(1))
        {
            obj.set(js_string!("onclick"), handler.clone(), true, ctx)?;
        }
        Ok(JsValue::undefined())
    });
    let doc = host(ctx).doc.borrow();
    let el = doc.element(id).unwrap();
    let lang = JsString::from(el.attr("lang").unwrap_or_default());
    let name = JsString::from(el.value().name().to_ascii_uppercase());
    let html_id = JsString::from(el.attr("id").unwrap_or_default());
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
    let obj = ObjectInitializer::new(ctx)
        .property(js_string!("lang"), lang, Attribute::all())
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
        .function(move_child(id, true), js_string!("prepend"), 1)
        .function(move_child(id, false), js_string!("appendChild"), 1)
        .function(query_all(Some(id), true), js_string!("querySelectorAll"), 1)
        .function(query_all(Some(id), false), js_string!("querySelector"), 1)
        .property(js_string!("id"), html_id, Attribute::READONLY)
        .property(js_string!("tagName"), name, Attribute::READONLY)
        .accessor(
            js_string!("textContent"),
            Some(getter),
            Some(setter),
            Attribute::ENUMERABLE,
        )
        .function(add, js_string!("addEventListener"), 2)
        .build();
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
                        .filter(|e| doc.live(*e))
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
pub struct Realm(Context);
impl Realm {
    pub fn new(doc: Rc<Document>, external: &crate::Resources) -> Self {
        let mut ctx = Context::default();
        ctx.runtime_limits_mut().set_loop_iteration_limit(100_000);
        ctx.runtime_limits_mut().set_recursion_limit(128);
        ctx.insert_data(Host {
            doc: std::cell::RefCell::new((*doc).clone()),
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
        let on_ready = NativeFunction::from_copy_closure(|this, args, ctx| {
            if argument(args, ctx)? == "DOMContentLoaded"
                && let (Some(obj), Some(func)) = (this.as_object(), args.get(1))
            {
                obj.set(js_string!("onready"), func.clone(), true, ctx)?;
            }
            Ok(JsValue::undefined())
        });
        let document = ObjectInitializer::new(&mut ctx)
            .property(js_string!("body"), body, Attribute::READONLY)
            .property(
                js_string!("title"),
                JsString::from(doc.title()),
                Attribute::all(),
            )
            .function(on_ready, js_string!("addEventListener"), 2)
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
        for el in doc
            .html
            .select(&Selector::parse("script").unwrap())
            .take(64)
        {
            if !matches!(
                el.attr("type"),
                None | Some("" | "text/javascript" | "application/javascript")
            ) {
                continue;
            }
            if el.attr("integrity").is_some() {
                continue;
            }
            let code = if el.attr("src").is_some() {
                let Some(bytes) = doc.url(el, "src").and_then(|url| external.get(&url)) else {
                    continue;
                };
                String::from_utf8_lossy(bytes).into_owned()
            } else {
                doc.text(el)
            };
            if code.len() <= 512 * 1024
                && let Err(e) = ctx
                    .eval(Source::from_bytes(&code))
                    .and_then(|_| ctx.run_jobs())
            {
                host(&ctx).doc.borrow().log(e.to_string());
            }
        }
        if let Ok(handler) = document.get(js_string!("onready"), &mut ctx)
            && let Some(func) = handler.as_callable()
            && let Err(e) = func
                .call(&document.into(), &[], &mut ctx)
                .and_then(|_| ctx.run_jobs())
        {
            host(&ctx).doc.borrow().log(e.to_string());
        }
        Self(ctx)
    }
    pub fn snapshot(&mut self) -> Rc<Document> {
        let ctx = &mut self.0;
        let title = ctx
            .global_object()
            .get(js_string!("document"), ctx)
            .ok()
            .and_then(|v| v.as_object())
            .and_then(|o| o.get(js_string!("title"), ctx).ok())
            .and_then(|v| v.as_string())
            .map(|s| s.to_std_string_escaped());
        let doc = host(ctx).doc.borrow().clone();
        if let Some(title) = title
            && let Some(el) = doc
                .html
                .select(&Selector::parse("head title").unwrap())
                .next()
        {
            doc.replacements.borrow_mut().insert(doc.id(el), title);
        }
        Rc::new(doc)
    }
    pub fn click(&mut self, id: usize) {
        let ctx = &mut self.0;
        let object = host(ctx).wrappers.borrow().get(&id).cloned();
        let Some(obj) = object else { return };
        let result = obj.get(js_string!("onclick"), ctx).and_then(|handler| {
            if let Some(func) = handler.as_callable() {
                let event = ObjectInitializer::new(ctx)
                    .property(js_string!("target"), obj.clone(), Attribute::READONLY)
                    .build();
                func.call(&obj.into(), &[event.into()], ctx)?;
                ctx.run_jobs()?;
            }
            Ok(())
        });
        if let Err(e) = result {
            host(ctx).doc.borrow().log(e.to_string());
        }
    }
    pub fn bound(&mut self, id: usize) -> bool {
        let wrapper = host(&self.0).wrappers.borrow().get(&id).cloned();
        wrapper.is_some_and(|obj| {
            obj.has_own_property(js_string!("onclick"), &mut self.0)
                .unwrap_or(false)
        })
    }
}
