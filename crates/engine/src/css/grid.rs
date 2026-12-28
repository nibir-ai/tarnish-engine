//! Bound explicit placements before asking layout to allocate implicit tracks.
use super::{Units, components, number};
use taffy::{prelude::*, style::GridPlacement};

fn placement(value: &str) -> Option<GridPlacement> {
    let value = value.trim();
    if value == "auto" {
        return Some(GridPlacement::Auto);
    }
    if let Some(span_value) = value.strip_prefix("span ") {
        let n = span_value.trim().parse::<u16>().ok()?;
        return (1..=128).contains(&n).then(|| span(n));
    }
    if let Ok(n) = value.parse::<i16>() {
        return (n != 0 && (-129..=129).contains(&n)).then(|| line(n));
    }
    (value.len() <= 128
        && value.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')))
    .then(|| GridPlacement::NamedLine(value.to_owned(), 1))
}

pub(super) fn place(style: &mut Style, key: &str, value: &str) {
    let axis = if key.starts_with("grid-column") {
        &mut style.grid_column
    } else {
        &mut style.grid_row
    };
    if key.ends_with("-start") || key.ends_with("-end") {
        if let Some(edge) = placement(value) {
            if key.ends_with("-start") {
                axis.start = edge;
            } else {
                axis.end = edge;
            }
        }
    } else {
        let (a, b) = value.split_once('/').unwrap_or((value, "auto"));
        if let (Some(start), Some(end)) = (placement(a), placement(b)) {
            *axis = Line { start, end };
        }
    }
}

pub(super) fn template(style: &mut Style, key: &str, value: &str, u: Units) -> bool {
    let repeated;
    let spec = if let Some((count, tracks)) = value
        .strip_prefix("repeat(")
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|s| s.split_once(','))
    {
        let Ok(n) = count.trim().parse::<usize>() else {
            return false;
        };
        if !(1..=64).contains(&n) || tracks.len() > 1024 {
            return false;
        }
        repeated = format!("{} ", tracks.trim()).repeat(n);
        &repeated
    } else {
        value
    };
    let mut tracks = Vec::new();
    let mut names = vec![Vec::new()];
    if spec != "none" {
        for part in components(spec).take(257) {
            if let Some(group) = part.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                let line = &mut names[tracks.len()];
                for name in group.split_ascii_whitespace() {
                    if name.len() > 128 || line.len() >= 16 {
                        return false;
                    }
                    line.push(name.to_owned());
                }
                continue;
            }
            if tracks.len() >= 128 {
                return false;
            }
            let Some(track) = track(part, u) else {
                return false;
            };
            tracks.push(track);
            names.push(Vec::new());
        }
    }
    if names.iter().all(Vec::is_empty) {
        names.clear();
    }
    if key == "grid-template-columns" {
        style.grid_template_columns = tracks;
        style.grid_template_column_names = names;
    } else {
        style.grid_template_rows = tracks;
        style.grid_template_row_names = names;
    }
    true
}
fn track(x: &str, u: Units) -> Option<taffy::style::GridTemplateComponent<String>> {
    if let Some(n) = x.strip_suffix("fr") {
        Some(fr(number(n)?))
    } else if let Some((min, max)) = x
        .strip_prefix("minmax(")
        .and_then(|x| x.strip_suffix(')'))
        .and_then(|x| x.split_once(','))
    {
        let max = max.trim();
        let upper = if let Some(n) = max.strip_suffix("fr") {
            fr(number(n)?)
        } else {
            u.dim(max)?
        };
        Some(minmax(u.dim(min.trim())?, upper))
    } else {
        u.dim(x)
    }
}
