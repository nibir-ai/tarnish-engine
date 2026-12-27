//! Build the README plates. Each one runs as a standalone, script-free SVG.
//! The source drawings use semantic colours, resolved here for each ink stock.
use ab_glyph::{Font, FontVec, OutlineCurve, VariableFont};
use std::{fmt::Write, fs, path::Path};

macro_rules! draw {
    ($buf:expr, $($args:tt)*) => {
        write!($buf, $($args)*).expect("writing to a String")
    }
}

mod crates;
mod dusk;
mod plates;
mod wyrm;

const DARK: [&str; 6] = [
    "#050506", "#e5dccb", "#9c9284", "#dba85b", "#58422e", "#221d18",
];
const LIGHT: [&str; 6] = [
    "#f6efdf", "#221b18", "#65564a", "#85410b", "#c9a678", "#dfd3be",
];

struct Dice(u32);
impl Dice {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
    fn range(&mut self, start: f32, end: f32) -> f32 {
        start + self.unit() * (end - start)
    }
}

// Convert only display lettering to contours. GitHub's image context cannot
// fetch a web font. Ordinary labels remain text in the SVG.
fn display(out: &mut String, text: &str, x: i32, y: i32, size: i32) {
    let mut font =
        FontVec::try_from_vec(include_bytes!("../../../../assets/type/GrenzeGotisch.ttf").to_vec())
            .unwrap();
    font.set_variation(b"wght", 490.);
    let scale = size as f32 / font.units_per_em().unwrap();
    draw!(
        out,
        r##"<g fill="#ink" transform="translate({x} {y}) scale({scale} -{scale})">"##
    );
    let mut advance = 0.;
    let mut prev = None;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        if let Some(p) = prev {
            advance += font.kern_unscaled(p, id);
        }
        if let Some(outline) = font.outline(id) {
            draw!(out, r#"<path transform="translate({advance:.0} 0)" d=""#);
            let mut last = None;
            for curve in outline.curves {
                use OutlineCurve::*;
                let start = match curve {
                    Line(p, _) | Quad(p, ..) | Cubic(p, ..) => p,
                };
                if last != Some(start) {
                    draw!(out, "M{:.0} {:.0}", start.x, start.y);
                }
                last = Some(match curve {
                    Line(_, p) => {
                        draw!(out, "L{:.0} {:.0}", p.x, p.y);
                        p
                    }
                    Quad(_, q, p) => {
                        draw!(out, "Q{:.0} {:.0} {:.0} {:.0}", q.x, q.y, p.x, p.y);
                        p
                    }
                    Cubic(_, q, r, p) => {
                        draw!(
                            out,
                            "C{:.0} {:.0} {:.0} {:.0} {:.0} {:.0}",
                            q.x,
                            q.y,
                            r.x,
                            r.y,
                            p.x,
                            p.y
                        );
                        p
                    }
                });
            }
            out.push_str("Z\"/>");
        }
        prev = Some(id);
        advance += font.h_advance_unscaled(id);
    }
    out.push_str("</g>\n");
}

fn publish(file: &str, title: &str, width: u32, height: u32, body: String) -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/art");
    let check = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--check");
    if !check {
        fs::create_dir_all(&root)?;
    }
    let source = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img">
<title>{title}</title>
{}
<path fill="#paper" d="M0 0H{width}V{height}H0Z"/>
{body}
</svg>
"##,
        include_str!("press.svg.in")
    );
    for (theme, inks) in [("dark", DARK), ("light", LIGHT)] {
        let mut svg = source.clone();
        for (key, ink) in ["#paper", "#ink", "#muted", "#gold", "#ochre", "#wash"]
            .into_iter()
            .zip(inks)
        {
            svg = svg.replace(key, ink);
        }
        let path = root.join(format!("{file}-{theme}.svg"));
        if check {
            if fs::read_to_string(&path)? != svg {
                return Err(std::io::Error::other(format!(
                    "{} needs regeneration",
                    path.display()
                )));
            }
        } else {
            fs::write(path, svg)?;
        }
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    if std::env::args_os().skip(1).any(|arg| arg != "--check") {
        return Err(std::io::Error::other("Usage: engrave [--check]"));
    }
    publish(
        "vigil",
        "Tarnish Engine · A browser written in Rust",
        1280,
        632,
        dusk::vigil(),
    )?;
    plates::publish_all()?;
    crates::links()?;
    publish(
        "wyrms",
        "Two dragons guard the Tarnish seal",
        1280,
        300,
        wyrm::colophon(),
    )
}
