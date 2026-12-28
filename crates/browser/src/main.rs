mod blocker;
mod downloads;
mod extensions;
mod form;
mod icons;
mod ipc;
mod loader;
mod memory;
mod print;
mod profile;
mod reading;
mod tab;
mod ui;
mod vault;
use anyhow::{Context, Result, bail, ensure};
use ipc::{Draw, Session};
use loader::{HOME, Loader, TOUR, address};
use tarnish_engine::View;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut target = None;
    let mut pdf = None;
    let mut capture = None;
    let mut dump = false;
    let mut css_report = false;
    let mut network = false;
    let mut private = false;
    let mut scripts = false;
    let mut web_scripts = false;
    let mut site_workarounds = true;
    let mut clicks = Vec::new();
    let mut folders = vec![];
    let mut view = View::new(1200, 820);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("Tarnished {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--renderer" => return ipc::renderer(),
            "--scripts" => scripts = true,
            "--web-scripts" => web_scripts = true,
            "--no-site-workarounds" => site_workarounds = false,
            "--extension" => {
                ensure!(
                    folders.len() < extensions::MAX_EXTENSIONS,
                    "Too many extension folders"
                );
                folders.push(
                    args.next()
                        .context("Expected an unpacked extension folder")?,
                );
            }
            "--private" => private = true,
            "--dump" => dump = true,
            "--css-report" => css_report = true,
            "--scroll" => {
                view.scroll = args
                    .next()
                    .context("Expected a scroll offset in CSS pixels")?
                    .parse()?
            }
            "--reader" => view.reader = true,
            "--dark" => view.theme = tarnish_engine::PageTheme::Dark,
            "--light" => view.theme = tarnish_engine::PageTheme::Light,
            "--network" => network = true,
            "--pdf" => pdf = Some(args.next().context("Expected a PDF output path")?),
            "--screenshot" => capture = Some(args.next().context("Expected a PNG output path")?),
            "--click" => {
                let pos = args.next().context("Expected X,Y")?;
                let (x, y) = pos.split_once(',').context("Expected X,Y")?;
                clicks.push((x.parse::<f32>()?, y.parse::<f32>()?));
            }
            "--size" => {
                let size = args.next().context("Expected WIDTHxHEIGHT")?;
                let (w, h) = size.split_once('x').context("Expected WIDTHxHEIGHT")?;
                view.width = w.parse()?;
                view.height = h.parse()?;
                ensure!(view.pixels().is_some(), "Unsupported viewport dimensions");
            }
            "--help" | "-h" => {
                println!(
                    r#"Tarnished {} · Desktop web browser

tarnish [URL or path] [--scripts] [--private]
tarnish [URL or path] [--dump] [--css-report] [--network] [--reader] [--scroll Y]
        [--extension FOLDER] [--dark | --light] [--pdf FILE.pdf] [--screenshot FILE.png] [--size WIDTHxHEIGHT] [--click X,Y]

--css-report prints ignored CSS as JSON or adds it to --dump.
--scroll Y sets the headless vertical scroll offset in CSS pixels.
--no-site-workarounds disables site-specific rendering and navigation rules for this session.
--scripts enables inline JavaScript for trusted local files.
--web-scripts opts in the initial trusted HTTPS origin for this session on Linux.
The graphical browser starts at about:home. Headless output defaults to about:tarnish."#,
                    env!("CARGO_PKG_VERSION"),
                );
                return Ok(());
            }
            _ if arg.starts_with('-') => bail!("Unknown option {arg}"),
            _ => ensure!(
                target.replace(arg).is_none(),
                "Please provide one URL or path"
            ),
        }
    }
    let headless = dump || css_report || network || capture.is_some() || pdf.is_some();
    ensure!(
        clicks.is_empty() || headless,
        "Use --click with --dump or --screenshot"
    );
    ensure!(
        headless
            || (view.scroll == 0
                && !view.reader
                && view.theme == tarnish_engine::PageTheme::Original),
        "Page display flags require --dump or --screenshot"
    );
    let url = address(
        target
            .as_deref()
            .unwrap_or(if headless { TOUR } else { HOME }),
    )?;
    let mut loader = Loader::new()?;
    loader.site_workarounds = site_workarounds;
    loader.css_report = css_report;
    ensure!(
        headless || folders.is_empty(),
        "Use the Extensions panel in desktop windows"
    );
    for folder in folders {
        std::sync::Arc::make_mut(&mut loader.extensions)
            .push(extensions::Extension::load(std::path::Path::new(&folder))?);
    }
    if web_scripts {
        ensure!(
            url.scheme() == "https",
            "--web-scripts requires a trusted HTTPS URL"
        );
        loader
            .script_origins
            .insert(url.origin().ascii_serialization());
    }
    if !headless {
        #[cfg(target_os = "linux")]
        rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)?;
        return ui::run(loader, url, scripts, private, target.is_none() && !scripts);
    }
    let mut session = Session::begin(loader.navigation(), url, scripts)?;
    session.pump(std::time::Duration::from_millis(38))?;
    let mut frame = session.draw(Draw { view, click: None })?;
    // Let the page settle after startup and each requested click. Await
    // network responses even when a timer triggered the request.
    let settle = |session: &mut Session, frame: &mut ipc::Frame| -> Result<()> {
        use std::time::{Duration, Instant};
        let mut budget = Duration::from_millis(300);
        let mut ticks = 0;
        loop {
            if session.loading() {
                if session.pump(Duration::from_millis(70))? {
                    *frame = session.draw(Draw { view, click: None })?;
                }
            } else if let Some(delay) = session.next_wake()
                && ticks < 12
                && delay <= budget
            {
                let start = Instant::now();
                std::thread::sleep(delay);
                *frame = session.draw(Draw { view, click: None })?;
                budget = budget.saturating_sub(start.elapsed());
                ticks += 1;
            } else {
                break;
            }
        }
        Ok(())
    };
    settle(&mut session, &mut frame)?;
    for (x, y) in clicks {
        let Some(tarnish_engine::Action::Click(id)) = frame.info.hit(x, y) else {
            bail!("No scripted control at {x},{y}")
        };
        frame = session.draw(Draw {
            view,
            click: Some(*id),
        })?;
        settle(&mut session, &mut frame)?;
    }
    if network {
        eprintln!("{}", serde_json::to_string_pretty(&frame.network)?);
    }
    if dump {
        println!("{}", serde_json::to_string_pretty(frame.info.as_ref())?);
    }
    if css_report && !dump {
        println!("{}", serde_json::to_string_pretty(&frame.info.ignored_css)?);
    }
    if let Some(path) = pdf {
        print::save(&mut session, view, std::path::Path::new(&path))?;
    }
    if let Some(path) = capture {
        image::save_buffer_with_format(
            path,
            &frame.rgba,
            view.width,
            view.height,
            image::ColorType::Rgba8,
            image::ImageFormat::Png,
        )?;
    }
    Ok(())
}
