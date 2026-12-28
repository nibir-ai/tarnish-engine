//! A script-free view of public metadata already delivered in YouTube HTML.
//! Never execute the assignment, interpret streaming URLs or call private APIs.
use crate::dom::Document;
use scraper::Selector;
use serde_json::Value;
use std::fmt::Write;

fn escape(value: &str, limit: usize) -> String {
    value
        .chars()
        .take(limit)
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn data(doc: &Document, name: &str) -> Option<Value> {
    let global = format!("window[\"{name}\"]");
    let value = doc
        .html
        .select(&Selector::parse("script:not([src])").unwrap())
        .filter_map(|el| el.text().next())
        .find_map(|text| {
            let text = text.trim_start();
            let text = text.strip_prefix("var ").unwrap_or(text).trim_start();
            text.strip_prefix(name)
                .or_else(|| text.strip_prefix(&global))?
                .trim_start()
                .strip_prefix('=')
                .map(str::trim_start)
        })?;
    if value.len() > 3 * 1024 * 1024 || !value.starts_with('{') {
        return None;
    }
    serde_json::Deserializer::from_str(value)
        .into_iter::<Value>()
        .next()?
        .ok()
}

fn valid_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn results(node: &Value, out: &mut String, seen: &mut Vec<String>) {
    if seen.len() >= 24 {
        return;
    }
    if let Some(video) = node.get("videoRenderer") {
        let Some(id) = video["videoId"].as_str().filter(|id| valid_id(id)) else {
            return;
        };
        let Some(title) = video["title"]["runs"][0]["text"].as_str() else {
            return;
        };
        if seen.iter().any(|s| s == id) {
            return;
        }
        seen.push(id.to_owned());
        let title = escape(title, 180);
        let channel = escape(
            video["ownerText"]["runs"][0]["text"]
                .as_str()
                .unwrap_or_default(),
            100,
        );
        let time = escape(
            video["lengthText"]["simpleText"]
                .as_str()
                .unwrap_or_default(),
            20,
        );
        let _ = write!(
            out,
            r#"<article><a href="/watch?v={id}"><img src="https://i.ytimg.com/vi/{id}/mqdefault.jpg" width="224" height="126" alt="Video thumbnail"></a><div><h2><a href="/watch?v={id}">{title}</a></h2><p>{channel}</p><small>{time}</small></div></article>"#
        );
    } else if let Some(items) = node.as_array() {
        for item in items {
            results(item, out, seen);
        }
    } else if let Some(obj) = node.as_object() {
        for (name, item) in obj {
            if !matches!(name.as_str(), "adSlotRenderer" | "promotedVideoRenderer") {
                results(item, out, seen);
            }
        }
    }
}

pub fn basic(doc: &Document) -> Option<String> {
    if doc.url.origin().ascii_serialization() != "https://www.youtube.com"
        || !matches!(doc.url.path(), "/" | "/results" | "/watch")
    {
        return None;
    }
    let mut body = String::new();
    let mut title = "YouTube".to_owned();
    let query = doc
        .url
        .query_pairs()
        .find(|(key, _)| key == "search_query")
        .map(|(_, q)| escape(&q, 256))
        .unwrap_or_default();
    if doc.url.path() == "/watch" {
        let response = data(doc, "ytInitialPlayerResponse")?;
        let details = &response["videoDetails"];
        let id = details["videoId"].as_str().filter(|id| valid_id(id))?;
        title = escape(details["title"].as_str()?, 180);
        let channel = escape(details["author"].as_str().unwrap_or_default(), 100);
        let description = escape(
            details["shortDescription"].as_str().unwrap_or_default(),
            4000,
        );
        let _ = write!(
            body,
            r#"<img class="cover" src="https://i.ytimg.com/vi/{id}/hqdefault.jpg" alt="Video thumbnail"><h2>{title}</h2><b>{channel}</b><p>{description}</p>"#
        );
    } else {
        let response = data(doc, "ytInitialData");
        let mut seen = vec![];
        if let Some(contents) = response.as_ref().and_then(|data| data.get("contents")) {
            results(contents, &mut body, &mut seen);
        } else {
            // Keep search usable on a bare app shell, leaving verification
            // pages, errors and other documents on the original HTML path.
            doc.html
                .select(&Selector::parse("ytd-app #search-input").unwrap())
                .next()?;
        }
        if seen.is_empty() {
            if doc.url.path() == "/results" {
                body.push_str("<h2>No video listings available in this response</h2><p>Try another search.</p>");
            } else {
                body.push_str("<h2>Search YouTube</h2><p>Enter a topic or channel above to see video titles, thumbnails and descriptions.</p>");
            }
        }
    }
    Some(format!(
        r#"<!doctype html><title>{title} · Basic view</title><style>{}</style>
    <main><header><a href="/">YouTube</a> &nbsp; / &nbsp; Tarnished basic view</header>
    <form action="/results" method="get"><input type="search" name="search_query" value="{query}" placeholder="Search YouTube"><button>Search</button></form>
    <p class="notice">Video playback is unavailable in Tarnished. Open a listing to read its details.</p>{body}</main>"#,
        include_str!("youtube.css")
    ))
}
