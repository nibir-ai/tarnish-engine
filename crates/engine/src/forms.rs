//! Single-field, same-origin GET searches. The browser checks the destination again.
use crate::{Action, QueryControl, QueryForm, dom::Document};
use scraper::Selector;
use std::collections::HashMap;

pub fn collect(doc: &Document) -> (Vec<QueryForm>, HashMap<usize, Action>) {
    let mut forms = vec![];
    let mut targets = HashMap::new();
    for form in doc.html.select(&Selector::parse("form").unwrap()).take(32) {
        if !doc.live(form) {
            continue;
        }
        if !form
            .attr("method")
            .unwrap_or("get")
            .eq_ignore_ascii_case("get")
        {
            // DuckDuckGo's HTML page uses POST even for its search bar.
            // Bind our own GET search to those two controls. Never serialize
            // a POST form, its action, pagination tokens or other fields.
            if doc.site_workarounds
                && doc.url.origin().ascii_serialization() == "https://html.duckduckgo.com"
                && doc.url.path() == "/html/"
                && form.attr("name") == Some("x")
                && form.attr("action") == Some("/html/")
                && form.attr("method") == Some("post")
                && let Some(input) = form
                    .select(
                        &Selector::parse("input#search_form_input_homepage[type=text][name=q]")
                            .unwrap(),
                    )
                    .next()
                && let Some(button) = form
                    .select(&Selector::parse("input#search_button_homepage[type=submit]").unwrap())
                    .next()
            {
                targets.insert(doc.id(input), Action::Search(forms.len()));
                targets.insert(doc.id(button), Action::Submit(forms.len(), 1));
                forms.push(QueryForm {
                    action: doc.url.join("/html/").unwrap(),
                    key: "q".into(),
                    initial: input
                        .attr("value")
                        .unwrap_or_default()
                        .chars()
                        .take(256)
                        .collect(),
                    controls: vec![
                        QueryControl::Field,
                        QueryControl::Submit(String::new(), String::new()),
                    ],
                    max_length: 2048,
                });
            }
            continue;
        }
        let Some(mut action) = form
            .attr("action")
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(|s| doc.base.join(s).ok())
            .unwrap_or_else(|| Some(doc.url.clone()))
        else {
            continue;
        };
        if action.origin() != doc.url.origin()
            || !matches!(action.scheme(), "http" | "https")
            || !action.username().is_empty()
            || action.password().is_some()
            || action.as_str().len() > 2048
        {
            continue;
        }
        action.set_query(None);
        action.set_fragment(None);
        let mut field = None;
        let mut controls = vec![];
        let mut keys = vec![];
        let mut allowed = true;
        for control in form
            .descendent_elements()
            .filter(|e| matches!(e.value().name(), "input" | "button" | "select" | "textarea"))
        {
            if control.attr("disabled").is_some()
                || control
                    .ancestors()
                    .filter_map(scraper::ElementRef::wrap)
                    .any(|a| a.value().name() == "fieldset" && a.attr("disabled").is_some())
            {
                continue;
            }
            let name = control.attr("name").unwrap_or("");
            let value = control.attr("value").unwrap_or("");
            if name.len() > 128
                || value.len() > 1024
                || control.attr("form").is_some()
                || controls.len() >= 40
            {
                allowed = false;
                break;
            }
            if control.value().name() == "select" {
                if control.attr("multiple").is_some() {
                    allowed = false;
                    break;
                }
                let options = || {
                    control
                        .descendent_elements()
                        .filter(|e| e.value().name() == "option")
                };
                if !name.is_empty()
                    && let Some(option) = options()
                        .find(|o| o.attr("selected").is_some())
                        .or_else(|| options().next())
                    && option.attr("disabled").is_none()
                    && !option
                        .ancestors()
                        .filter_map(scraper::ElementRef::wrap)
                        .any(|a| a.value().name() == "optgroup" && a.attr("disabled").is_some())
                {
                    let value = option
                        .attr("value")
                        .map(str::to_owned)
                        .unwrap_or_else(|| doc.text(option).trim().to_owned());
                    if value.len() > 1024 {
                        allowed = false;
                        break;
                    }
                    controls.push(QueryControl::Hidden(name.to_owned(), value));
                }
                continue;
            }
            let ty = control
                .attr("type")
                .unwrap_or(if control.value().name() == "button" {
                    "submit"
                } else {
                    "text"
                })
                .to_ascii_lowercase();
            match ty.as_str() {
                "hidden" if !name.is_empty() => {
                    controls.push(QueryControl::Hidden(name.to_owned(), value.to_owned()))
                }
                "checkbox" | "radio" if control.value().name() == "input" => {
                    if !name.is_empty() && control.attr("checked").is_some() {
                        controls.push(QueryControl::Hidden(
                            name.to_owned(),
                            control.attr("value").unwrap_or("on").to_owned(),
                        ));
                    }
                }
                "text" | "search"
                    if !name.is_empty()
                        && field.is_none()
                        && matches!(control.value().name(), "input" | "textarea")
                        && control.attr("readonly").is_none()
                        && !matches!(
                            control.attr("autocomplete"),
                            Some(
                                "username" | "current-password" | "new-password" | "one-time-code"
                            )
                        ) =>
                {
                    let limit = control
                        .attr("maxlength")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(2048)
                        .min(2048);
                    let initial = if control.value().name() == "textarea" {
                        doc.text(control)
                    } else {
                        value.to_owned()
                    };
                    if initial.len() > 1024 {
                        allowed = false;
                        break;
                    }
                    field = Some((name.to_owned(), initial, limit));
                    controls.push(QueryControl::Field);
                    keys.push((doc.id(control), Action::Search(forms.len())));
                }
                "submit"
                    if control.attr("formaction").is_none()
                        && control.attr("formmethod").is_none() =>
                {
                    keys.push((doc.id(control), Action::Submit(forms.len(), controls.len())));
                    controls.push(QueryControl::Submit(name.to_owned(), value.to_owned()));
                }
                "hidden" | "button" | "reset" => {}
                _ => {
                    allowed = false;
                    break;
                }
            }
        }
        if allowed && let Some((key, initial, max_length)) = field {
            targets.extend(keys);
            forms.push(QueryForm {
                action,
                key,
                initial,
                controls,
                max_length,
            });
        }
    }
    (forms, targets)
}
