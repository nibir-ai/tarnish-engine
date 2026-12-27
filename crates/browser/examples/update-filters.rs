//! Download the filter sources into a temporary directory. No changes are
//! made to the checkout without --apply. All URLs and filenames are fixed.
use anyhow::{Result, ensure};
use reqwest::{blocking::Client, redirect::Policy};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    time::Duration,
};

fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    ensure!(
        args.is_empty() || args == ["--apply"],
        "Expected no arguments or --apply"
    );
    let apply = !args.is_empty();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/filters");
    let mut sources = vec![
        "easylist.txt",
        "easyprivacy.txt",
        "ubo-filters.txt",
        "ubo-privacy.txt",
        "ubo-badware.txt",
        "ubo-unbreak.txt",
        "resource-abuse.txt",
        "ubo-link-shorteners.txt",
        "filters-general.txt",
    ];
    let years: Vec<_> = (2020..=2026).map(|y| format!("filters-{y}.txt")).collect();
    sources.extend(years.iter().map(String::as_str));
    let client = Client::builder()
        .redirect(Policy::none())
        .https_only(true)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .user_agent("Tarnish/0.2.1 filter source updater")
        .build()?;
    let mut changed = Vec::new();
    for &file in &sources {
        let address = if file.starts_with("easy") {
            format!("https://easylist.to/easylist/{file}")
        } else {
            let upstream = match file {
                "ubo-filters.txt" | "ubo-privacy.txt" | "ubo-badware.txt" | "ubo-unbreak.txt" => {
                    &file[4..]
                }
                _ => file,
            };
            format!(
                "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/{upstream}"
            )
        };
        println!("Checking {file}");
        let mut response = client.get(&address).send();
        for _ in 0..2 {
            if response.is_ok() {
                break;
            }
            response = client.get(&address).send();
        }
        let response = response?.error_for_status()?;
        ensure!(
            response.status().as_u16() == 200,
            "Unexpected response for {file}"
        );
        let mut body = String::new();
        response
            .take(8 * 1024 * 1024 + 1)
            .read_to_string(&mut body)?;
        let previous = fs::read(root.join(file))?;
        ensure!(
            body.len() >= previous.len() / 2
                && body.len() <= 8 * 1024 * 1024
                && !body.contains('\0')
                && (body.starts_with('!') || body.starts_with("[Adblock")),
            "Unexpected filter data from {file}"
        );
        for include in body
            .lines()
            .filter_map(|line| line.strip_prefix("!#include "))
        {
            ensure!(
                include.trim() == "filters-mobile.txt" || sources.contains(&include.trim()),
                "New include in {file} requires review"
            );
        }
        if previous == body.as_bytes() {
            continue;
        }
        println!("{file} · {} bytes", body.len());
        let mut next = tempfile::NamedTempFile::new_in(&root)?;
        next.write_all(body.as_bytes())?;
        next.as_file().sync_all()?;
        changed.push((file, next));
    }
    println!("{} changed files", changed.len());
    if apply {
        for (name, next) in changed {
            next.persist(root.join(name))?;
        }
        println!("Review the source changes, test and rebuild Tarnish to embed the new lists.");
    } else {
        println!("Check only. Pass --apply to update local filter sources.");
    }
    Ok(())
}
