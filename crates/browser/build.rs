//! Compile the bundled filter data once at build time. The application only
//! deserializes the resulting read-only bytes embedded in its executable.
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
fn main() {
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
