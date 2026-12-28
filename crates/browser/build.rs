//! Compile the native UI tokens and bundled content filters at build time.
use adblock::{Engine, FilterSet};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn expand(root: &Path, file: &str, out: &mut String, depth: usize) {
    assert!(depth < 8 && file.ends_with(".txt") && !file.contains(['/', '\\']));
    let text = fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file} {e}"));
    let mut stack = vec![true];
    for line in text.lines() {
        if let Some(condition) = line.strip_prefix("!#if ") {
            // Tarnish is a desktop native client without any extension API or HTML filtering.
            let enabled = condition.trim().starts_with('!');
            stack.push(enabled);
        } else if line.starts_with("!#else") {
            let top = stack.last_mut().unwrap();
            *top = !*top;
        } else if line.starts_with("!#endif") {
            assert!(stack.len() > 1);
            stack.pop();
        } else if stack.iter().all(|active| *active) {
            if let Some(include) = line.strip_prefix("!#include ") {
                expand(root, include.trim(), out, depth + 1);
            } else if !line.starts_with('!') && !line.trim().is_empty() {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    assert_eq!(stack.len(), 1, "Unbalanced directives in {file}");
}
// The subset in chrome.css contains a single literal per custom property.
// Fail at build time if an upstream update introduces a new value type.
fn chrome_tokens() {
    let path = "../../assets/zen/chrome.css";
    println!("cargo:rerun-if-changed={path}");
    let mut code = String::new();
    for line in fs::read_to_string(path).unwrap().lines() {
        let Some(property) = line.trim().strip_prefix("--") else {
            continue;
        };
        let (name, value) = property.split_once(':').unwrap();
        let name = name
            .trim_start_matches("zen-")
            .replace('-', "_")
            .to_uppercase();
        let value = value
            .trim_end_matches(';')
            .trim_end_matches(" !important")
            .trim();
        if let Some(px) = value.strip_suffix("px") {
            let size = px.parse::<u16>().unwrap();
            code.push_str(&format!("pub const {name}: f32 = {size}.0;\n"));
        } else {
            let hex = value.strip_prefix('#').expect("expected #rrggbb or px");
            assert_eq!(hex.len(), 6);
            let [_, r, g, b] = u32::from_str_radix(hex, 16).unwrap().to_be_bytes();
            code.push_str(&format!(
                "pub const {name}: Color32 = Color32::from_rgb({r}, {g}, {b});\n"
            ));
        }
    }
    fs::write(
        PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("chrome.rs"),
        code,
    )
    .unwrap();
}

fn main() {
    chrome_tokens();
    let root = Path::new("../../assets/filters");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut set = FilterSet::new(false);
    for file in [
        "easylist.txt",
        "easyprivacy.txt",
        "ubo-filters.txt",
        "ubo-privacy.txt",
        "ubo-badware.txt",
        "ubo-unbreak.txt",
    ] {
        let mut expanded = String::new();
        expand(root, file, &mut expanded, 0);
        set.add_filter_list(expanded, Default::default());
    }
    let bytes = Engine::new_with_filter_set(set).serialize();
    fs::write(
        PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("filters.dat"),
        bytes,
    )
    .unwrap();
}
