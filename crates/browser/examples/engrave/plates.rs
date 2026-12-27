use super::{Dice, display, dusk, publish};
use std::{f32::consts::TAU, fmt::Write};

fn link(name: &str, label: &str, mut drawing: String, x: i32) -> std::io::Result<()> {
    drawing.push_str(r##"<path class="gilt" opacity=".56" d="M25 24H8V41M383 24H400V41M25 280H8V263M383 280H400V263"/>
    <path class="gilt" d="M361 267l18-18m-17 0h17v17"/>"##);
    display(&mut drawing, label, x, 270, 61);
    publish(name, label, 408, 304, drawing)
}

fn volume() -> String {
    let mut out = String::from(
        r##"<g transform="translate(204 118)">
      <ellipse rx="154" ry="95" fill="url(#glow)" opacity=".36"/>
      <g id="leaf">
        <path d="M0 78Q59 54 143 67L115-58Q48-75 0-46Z" fill="url(#metal)" class="cut"/>
        <path d="M0 78Q59 54 143 67L115-58Q48-75 0-46Z" fill="url(#hatch)"/>
        <path class="gilt" d="M0 83Q50 59 146 72L118-57M0 87Q50 63 151 76L121-56"/>
        <path d="M0 63C39 19 73 48 132 12L102-88Q58-94 0-46Z" fill="#paper" stroke="#muted" stroke-width="2"/>"##,
    );
    for i in 0..12 {
        let y = 12 + i * 4;
        draw!(
            out,
            r##"<path class="fine" d="M0 {}C54 {} 71 {} {} {y}"/>"##,
            63 + i,
            16 + i * 3,
            52 + i * 2,
            132 + i / 2
        );
    }
    out.push_str(r##"<path fill="#paper" stroke="#ink" stroke-width="2" d="M0-44Q41-99 99-78L132 23Q67 6 0 63Z"/>
        <path fill="url(#silk)" opacity=".6" d="M0-44Q41-99 99-78Q50-88 14-30L11 48 0 62Z"/>
        <path class="gilt" d="M10-40Q42-82 93-73L119 12Q60 5 13 44Z"/>
        <path d="M21-40L24-18 44-31 41-58Z" fill="#gold"/>
        <path class="cut" fill="#paper" d="M32-47L37-40 32-33 27-39Z"/>"##);
    for i in 0..14 {
        let y = -65 + i * 5;
        if i < 5 {
            draw!(
                out,
                r##"<path class="fine" d="M{} {}q21-9 38-4"/>"##,
                48 + i,
                y + 4
            );
        } else {
            draw!(
                out,
                r##"<path class="fine" d="M25 {}Q54 {} {} {}"/>"##,
                y + 26,
                y - 3,
                86 + i * 2,
                y + 1
            );
        }
    }
    out.push_str(
        r##"</g><use xlink:href="#leaf" transform="scale(-1 1)"/>
    <path d="M-3 20Q-23 74-49 99L-34 94-30 103Q-15 80 4 19Z" fill="#gold" stroke="#paper"/>
    <path class="fine" d="M0-44V60"/>
    <use class="flare" xlink:href="#star" transform="translate(0 -77) scale(1.6)"/>
    <use class="flare" xlink:href="#star" transform="translate(-45 -98) scale(.5)"/>
    </g>"##,
    );
    out
}

fn celestial() -> String {
    let mut out = String::from(
        r##"<defs><clipPath id="sphere"><circle r="72"/></clipPath></defs>
    <style>
    .phase{opacity:0;animation:cycle 6s steps(1,end) infinite}
    @keyframes cycle{0%{opacity:1}4.16%,100%{opacity:0}}
    .phase text{font:10px monospace;white-space:pre;fill:#ink}
    @media(prefers-reduced-motion:reduce){.phase:first-child{opacity:1}}
    </style>
    <g transform="translate(204 113)">
    <circle r="113" fill="url(#glow)" opacity=".48"/>
    <g class="wheel gilt"><circle r="92" stroke-dasharray="1 4"/>
    <circle r="96" stroke-dasharray="2 23" stroke-width="8"/>
    <circle r="89"/><circle r="85" opacity=".54"/>
    <use xlink:href="#star" x="92"/><use xlink:href="#star" x="-92"/></g>
    <g class="wheel" style="animation-duration:26s;animation-direction:reverse">
      <ellipse class="fine" rx="126" ry="43" transform="rotate(-22)"/>
      <ellipse class="fine" rx="119" ry="32" transform="rotate(63)"/>
    </g>
    <circle r="73" stroke="#muted" fill="#paper"/><g clip-path="url(#sphere)">"##,
    );
    // Orthographic projection of the lit hemisphere. Sample longitude on
    // each frame, keeping character positions fixed on the type grid.
    let ramp = b" .:,;+=xo%#@";
    for phase in 0..24 {
        let angle = TAU * phase as f32 / 24.;
        draw!(
            out,
            r#"<g class="phase" style="animation-delay:-{:.2}s">"#,
            (24 - phase) as f32 / 4.
        );
        for j in -9..=9 {
            let y = j as f32 / 9.2;
            let mut row = String::new();
            let half = (12.65 * (1. - y * y).sqrt()) as i32;
            for i in -half..=half {
                let x = i as f32 / 12.65;
                let z = (1. - x * x - y * y).max(0.).sqrt();
                let lon = x.atan2(z) + angle;
                let lat = y.asin();
                let land = (lon * 4. + (lat * 6.).sin() * 1.8).cos()
                    + (3. * lon - lat * 6.).sin()
                    + (lon * 7. + lat * 11.).sin() * 0.64;
                let lit = (0.63 - 0.44 * x - 0.48 * y + 0.25 * z).max(0.);
                let grid = (lon * 6.).sin().abs() < 0.12 || (lat * 9.).sin().abs() < 0.08;
                let v = lit
                    * if grid {
                        0.8
                    } else if land > 0.1 {
                        0.56 + 0.16 * land
                    } else {
                        0.16
                    };
                row.push(ramp[(v * 11.).clamp(1., 11.) as usize] as char);
            }
            draw!(
                out,
                r#"<text y="{}" text-anchor="middle">{row}</text>"#,
                j * 8 + 3
            );
        }
        out.push_str("</g>");
    }
    out.push_str(
        r##"</g><g class="wheel" style="animation-duration:26s;animation-direction:reverse">
      <path transform="rotate(-22)" class="gilt" d="M-126 0A126 43 0 0 0 126 0"/>
      <path transform="rotate(63)" class="fine" d="M-119 0A119 32 0 0 0 119 0"/>
      <use xlink:href="#star" transform="translate(115 -42) scale(.8)"/>
    </g></g>"##,
    );
    out
}

fn heading(label: &str, title: &str) -> String {
    let mut out = format!(
        r##"<text x="60" y="81" class="label">{label}</text>
    <path class="gilt" d="M62 227H347L355 223 363 227 355 231 347 227M363 227H425"/>
    <use xlink:href="#star" transform="translate(70 227) scale(.63)"/>"##
    );
    display(&mut out, title, 55, 184, 114);
    out
}

fn nave() -> String {
    let mut out = String::from(include_str!("nave.svg.in"));
    out.push_str(
        r##"<g transform="translate(913 265)"><g class="walk">
    <ellipse cy="-31" rx="228" ry="271" fill="url(#glow)" opacity=".48"/>
    <g transform="translate(0 -98)">
    <circle r="82" fill="#paper" stroke="#ink"/>
    <circle r="79" class="fine" stroke-dasharray="2 3"/>
    <circle r="74" class="gilt"/><g class="wheel">"##,
    );
    for i in 0..16 {
        draw!(
            out,
            r##"<use xlink:href="#floret" transform="rotate({})"/>"##,
            i as f32 * 22.5
        );
    }
    out.push_str(
        r##"</g><circle r="17" fill="#paper" stroke="#gold"/>
    <use xlink:href="#star" class="flare"/></g>
    <g class="fine" opacity=".6">"##,
    );
    for i in -5_i32..=5 {
        let x = i * 16;
        draw!(out, r#"<path d="M{} 55V1l7-14 7 14V55M{x} 54V1"/>"#, x - 7);
    }
    out.push_str(r##"</g><path fill="#paper" d="M-650 53H630V314H-650Z"/>"##);
    for i in -15..=15 {
        let x = i * 57;
        draw!(
            out,
            r##"<path class="fine" opacity=".5" d="M{} 53L{x} 265"/>"##,
            x / 5
        );
    }
    for i in 0..41 {
        let y = 53. + 0.131 * (i * i) as f32;
        draw!(
            out,
            r##"<path class="fine" opacity="{:.2}" d="M-600 {y:.1}h1200"/>"##,
            0.1 + (i % 4) as f32 * 0.1
        );
    }
    for i in [-2, -1, 1, 2] {
        let x = i * 67;
        draw!(
            out,
            r##"<path class="gilt stream" stroke-dasharray="8 18 4 70" d="M{x} 265L{} 53"/>"##,
            x / 5
        );
    }
    for i in 0..7 {
        let y = 46 + i * 4;
        let dx = 68 + i * 4;
        draw!(
            out,
            r##"<path fill="#paper" stroke="#muted" d="M-{dx} {y}H{dx}v4H-{dx}Z"/>"##
        );
    }
    for depth in 0..6 {
        let z = 0.815 * 1.373_f32.powi(depth);
        draw!(
            out,
            r##"<use xlink:href="#arch" transform="scale({z:.3})"/>"##
        );
        if depth % 2 == 1 {
            let x = z * 77.;
            let y = -z * 35.;
            for side in [-1., 1.] {
                draw!(
                    out,
                    r##"<use xlink:href="#lamp" transform="translate({:.1} {y:.1}) scale({:.2})"/>"##,
                    x * side,
                    z * 0.46
                );
            }
        }
    }
    out.push_str(r##"<g class="beams" fill="url(#ray)">
    <path d="M-46-131L-205 210H-62L-15-117ZM40-152L132 210H220L56-123ZM-32-148L-72 211H-28L-20-124Z"/>
    </g></g></g>
    <path fill="#paper" d="M0 0H542V480H0Z"/>
    <path fill="url(#fade)" d="M540 0H775V480H540Z"/>
    <text x="60" y="93" class="label">II   /   ARCHITECTURE</text>"##);
    display(&mut out, "Inside the", 56, 221, 132);
    display(&mut out, "engine", 56, 332, 132);
    out.push_str(
        r##"<path class="gilt" d="M64 413H312L320 409 328 413 320 417 312 413M328 413H396"/>
    <use xlink:href="#star" transform="translate(70 413) scale(.6)"/>"##,
    );
    dusk::embers(&mut out, &mut Dice(973), 673., 93., 500., 352., 60);
    out
}

pub fn publish_all() -> std::io::Result<()> {
    link("book", "Guide", volume(), 138)?;
    link("orbit", "Architecture", celestial(), 62)?;
    link("key", "Security", include_str!("key.svg.in").into(), 110)?;
    let mut forge = heading("I   /   DESKTOP", "Build from source");
    forge.push_str(include_str!("forge.svg.in"));
    dusk::embers(&mut forge, &mut Dice(62), 836., 82., 303., 57., 40);
    publish("forge", "Build from source", 1280, 284, forge)?;
    publish("nave", "Inside the engine", 1280, 480, nave())?;
    let mut raven = heading("III   /   HEADLESS", "Render a page");
    raven.push_str(include_str!("raven.svg.in"));
    publish("raven", "Render a page", 1280, 284, raven)?;
    let mut balance = heading("IV   /   VERIFICATION", "Run the tests");
    balance.push_str(include_str!("balance.svg.in"));
    publish("balance", "Run the tests", 1280, 284, balance)?;
    Ok(())
}
