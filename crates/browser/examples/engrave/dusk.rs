use super::{Dice, display};
use std::fmt::Write;

pub fn embers(out: &mut String, rng: &mut Dice, x: f32, y: f32, w: f32, h: f32, n: usize) {
    out.push_str(r##"<g fill="#gold">"##);
    for _ in 0..n {
        let (cx, cy, r) = (
            rng.range(x, x + w),
            rng.range(y, y + h),
            rng.range(0.6, 2.3),
        );
        draw!(
            out,
            r#"<circle class="ash" cx="{cx:.0}" cy="{cy:.0}" r="{r:.1}" style="animation-duration:{:.1}s;animation-delay:-{:.1}s"/>"#,
            rng.range(4., 10.),
            rng.range(0., 11.)
        );
    }
    out.push_str("</g>");
}

fn sky(out: &mut String, rng: &mut Dice) {
    out.push_str(
        r##"<circle cx="696" cy="248" r="330" fill="url(#glow)" opacity=".39"/>
<g transform="translate(696 248)"><g class="wheel" stroke="#gold">"##,
    );
    for i in 0..244 {
        let r = rng.range(90., 143.) + if i % 7 == 0 { rng.range(30., 142.) } else { 0. };
        draw!(
            out,
            r#"<path transform="rotate({:.2})" d="M0-81V-{r:.0}" opacity="{:.2}"/>"#,
            i as f32 * 360. / 244.,
            rng.range(0.12, 0.7)
        );
    }
    out.push_str(r##"</g><circle r="114" class="gilt" stroke-dasharray="1 8"/><circle r="100" class="gilt" opacity=".6"/>
        <circle r="91" class="gilt"/><circle r="81" fill="#gold"/><circle r="78" cy="-3" fill="#paper"/>
        <path d="M-79 5A80 80 0 0 0 79 5A80 77 0 0 1-79 5" fill="#ink"/>
        <ellipse class="flare" cy="80" rx="130" ry="42" fill="url(#glow)"/>
        <use xlink:href="#star" y="81" class="flare"/>
        </g><g class="mist" fill="#ink">"##);
    for i in 0..80 {
        let yy = i as f32 * 4.7 + 8.;
        let sy = yy / 47.;
        for j in 0..2 {
            let start = rng.range(236., 515.) + j as f32 * 310. + sy.sin() * 72.;
            let width = rng.range(64., 330.);
            let x = start as i32;
            let mut d = String::new();
            let n = (width / 7.) as i32;
            let ridge = |u: f32| {
                yy + 8. * (u * 0.034 + sy).sin()
                    + 5. * (u * 0.073 - sy * 1.6).cos()
                    + 2. * (u * 0.14).sin()
            };
            for step in 0..=n {
                let u = (x + step * 7) as f32;
                let y = ridge(u) + rng.range(-1.5, 1.5);
                draw!(d, "{:.0},{:.0} ", u, y);
            }
            let weight = if yy < 195. { 0.5 } else { 1. };
            draw!(
                out,
                r##"<path d="M{d}" fill="none" stroke="#ink" stroke-width="{:.1}" opacity="{:.2}"/>"##,
                rng.range(0.8, 2.2),
                rng.range(0.08, 0.54) * weight
            );
        }
    }
    out.push_str("</g>");
}

fn shore(out: &mut String, rng: &mut Dice) {
    // The silhouette is cut into separate ridges so that distant towers
    // disappear into the foothills instead of floating on the skyline.
    out.push_str(r##"<defs>
    <g id="spire" stroke-linejoin="round">
      <path fill="#paper" stroke="#muted" d="M0 0V-74L-4-79 0-81 5-103 7-90 12-126 20-89 24-106 26-80 30-79 27-73V0Z"/>
      <path fill="url(#silk)" d="M0 0V-74L11-81 12-126 18-77 11-74V0Z"/>
      <path stroke="#gold" d="M5-58V-67M9-58V-67M20-60V-68M11-116V-137"/>
      <path class="fine" d="M1-45L11-48 26-45M1-42L10-45M-4-79L12-84 29-79M12-74V-48"/>
    </g></defs>"##);
    for row in 0..3 {
        if row == 1 {
            out.push_str(r##"<g transform="translate(479 393) scale(.88)">
              <use xlink:href="#spire" transform="translate(31 0) scale(.76)"/>
              <use xlink:href="#spire" transform="translate(62 0) scale(.94)"/>
              <use xlink:href="#spire" transform="translate(91 12) scale(1.29)"/>
              <use xlink:href="#spire" transform="translate(125 4) scale(.88)"/>
              <use xlink:href="#spire" transform="translate(157 5) scale(.64)"/>
              <use xlink:href="#spire" transform="translate(180 0) scale(.49)"/>
              <path fill="#paper" stroke="#muted" d="M20 14V-23L94-31 109-52 125-31 187-14 205 12Z"/>
              <path class="fine" d="M108-41V-24M103-36V-22M113-36V-22M69-20V-11M76-21V-12M129-19V-10M136-16V-8"/>
              </g>"##);
        }
        let mut ridge = String::new();
        let mut cut = String::new();
        for i in 0..141 {
            let x = 338. + i as f32 * 5.;
            let dx = (x - 696.) / 198.;
            let y = 356. + row as f32 * 27.
                - dx.abs()
                    * (17.
                        + 12. * (x / 23. + row as f32 * 2.).sin()
                        + 21. * (x / 66.).sin()
                        + rng.range(1., 16.));
            draw!(ridge, "{x:.0},{y:.0} ");
            draw!(cut, "M{x:.0} {y:.0}l-14 {:.0}", rng.range(6., 38.));
        }
        draw!(
            out,
            r##"<g opacity="{:.2}"><path fill="#paper" stroke="#muted" d="M{ridge}V437H338Z"/><path class="fine" opacity=".5" d="{cut}"/></g>"##,
            0.41 + row as f32 * 0.25
        );
    }
    out.push_str(r##"<path fill="#paper" d="M390 418H1038V632H390Z"/><g stroke-linecap="round">"##);
    for i in 0..52 {
        let y = 418. + i as f32 * 4.1;
        let half = rng.range(9., 62.) + i as f32 * 0.55;
        let a = 696. - half + rng.range(-28., 22.);
        let b = 696. + half + rng.range(-20., 28.);
        draw!(
            out,
            r##"<path class="stream" stroke="#gold" opacity="{:.1}" stroke-width="2.2" stroke-dasharray="27 3 7 4 17 2 39 1" d="M{a:.0} {y:.0}H{b:.0}"/>"##,
            rng.range(0.34, 0.98)
        );
        for j in 0..3 {
            let x = rng.range(363., 503.) + j as f32 * 131.;
            draw!(
                out,
                r##"<path stroke="#ink" opacity="{:.2}" d="M{x:.0} {y:.0}q40 -2 70 0t{:.0} 0"/>"##,
                rng.range(0.07, 0.55),
                rng.range(31., 96.)
            );
        }
    }
    out.push_str(
        r##"</g><g fill="#ink"><path id="crow" d="M0 0q-7-8-18-5Q-5-5 1 6Q5-5 17-9Q6-10 0 0"/>
       <use xlink:href="#crow" transform="translate(609 141) rotate(-20) scale(.84)"/>
       <use xlink:href="#crow" transform="translate(560 126) rotate(12) scale(.55)"/>
       <use xlink:href="#crow" transform="translate(583 160) rotate(33) scale(.62)"/>
       <use xlink:href="#crow" transform="translate(635 116) rotate(-8) scale(.42)"/>
    </g>"##,
    );
}

pub fn vigil() -> String {
    let mut out = String::new();
    let mut rng = Dice(8273);
    sky(&mut out, &mut rng);
    shore(&mut out, &mut rng);
    out.push_str(r##"<path fill="url(#fade)" d="M448 0H633V632H448Z"/>
      <path fill="#paper" d="M0 0H448V632H0Z"/><path fill="url(#fade)" opacity=".6" d="M448 0H575V632H448Z"/>"##);
    out.push_str(include_str!("sentinel.svg.in"));
    embers(&mut out, &mut rng, 750., 110., 510., 520., 46);
    let version = env!("CARGO_PKG_VERSION");
    draw!(
        out,
        r##"<g transform="translate(98 87) scale(.82)"><use xlink:href="#seal"/></g>
      <text x="155" y="93" class="label">PRE-ALPHA  /  {version}</text>"##,
    );
    display(&mut out, "Tarnish", 61, 255, 165);
    display(&mut out, "Engine", 61, 388, 165);
    out.push_str(r##"<g font-size="31"><text x="69" y="492">An independent browser</text><text x="69" y="534">and rendering engine in Rust.</text></g>
      <path class="gilt" d="M70 582H320L329 577 338 582 329 587 320 582M338 582H404"/><use xlink:href="#star" transform="translate(74 582) scale(.55)"/>"##);
    out
}
