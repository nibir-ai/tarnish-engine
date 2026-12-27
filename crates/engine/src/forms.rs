//! A deliberately small subset of GET forms. Never promote a login or POST
//! form into a search. The browser independently checks the destination.
use crate::{Action, QueryControl, QueryForm, dom::Document};
use scraper::Selector;
use std::collections::HashMap;

pub fn collect(doc: &Document) -> (Vec<QueryForm>, HashMap<usize, Action>) {
    let mut forms = vec![];
    let mut targets = HashMap::new();
    for form in doc.html.select(&Selector::parse("form").unwrap()).take(32) {
        if !doc.live(form)
            || !form
                .attr("method")
                .unwrap_or("get")
                .eq_ignore_ascii_case("get")
        {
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
                "text" | "search"
                    if !name.is_empty()
                        && field.is_none()
                        && control.value().name() == "input"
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
                    field = Some((name.to_owned(), value.to_owned(), limit));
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
