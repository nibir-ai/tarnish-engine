mod blocker;
mod downloads;
mod form;
mod horizon;
mod icons;
mod ipc;
mod loader;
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
    let mut capture = None;
    let mut dump = false;
    let mut network = false;
    let mut private = false;
    let mut scripts = false;
    let mut web_scripts = false;
    let mut clicks = Vec::new();
    let mut view = View::new(1200, 820);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("Tarnish {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--renderer" => return ipc::renderer(),
            "--scripts" => scripts = true,
            "--web-scripts" => web_scripts = true,
            "--private" => private = true,
            "--dump" => dump = true,
            "--reader" => view.reader = true,
            "--network" => network = true,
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
                    r#"Tarnish {} · experimental Rust browser

tarnish [URL or path] [--scripts] [--private]
tarnish [URL or path] [--dump] [--network] [--reader]
        [--screenshot FILE.png] [--size WIDTHxHEIGHT] [--click X,Y]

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
    let headless = dump || network || capture.is_some();
    ensure!(
        clicks.is_empty() || headless,
        "Use --click with --dump or --screenshot"
    );
    ensure!(
        headless || !view.reader,
        "Use F9 in a window or --reader with --dump or --screenshot"
    );
    let url = address(
        target
            .as_deref()
            .unwrap_or(if headless { TOUR } else { HOME }),
    )?;
    let mut loader = Loader::new()?;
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
    while session.loading() {
        if session.pump(std::time::Duration::from_millis(70))? {
            frame = session.draw(Draw { view, click: None })?;
        }
    }
    for (x, y) in clicks {
        let Some(tarnish_engine::Action::Click(id)) = frame.info.hit(x, y) else {
            bail!("No scripted control at {x},{y}")
        };
        frame = session.draw(Draw {
            view,
            click: Some(*id),
        })?;
    }
    if network {
        eprintln!("{}", serde_json::to_string_pretty(&frame.network)?);
    }
    if dump {
        println!("{}", serde_json::to_string_pretty(frame.info.as_ref())?);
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
