use super::{Dice, dusk};
use std::fmt::Write;

// Draw a receding row of scales along the spine's local tangent.
// The near side of the neck is wider than the tail at the outer margin.
fn spine(x: f32) -> (f32, f32, f32) {
    let t = x / 59.;
    (
        144. - 58. * t.sin(),
        20. + 0.087 * (x + 20.),
        (-58. / 59. * t.cos()).atan().to_degrees(),
    )
}
pub fn colophon() -> String {
    let mut out = String::from(include_str!("wyrm.svg.in"));
    out.push_str(r##"<g id="beast">"##);
    let mut ridge = String::new();
    for x in (-48..370).step_by(14) {
        let (y, r, a) = spine(x as f32);
        draw!(ridge, "{x},{:.0} ", y - r);
        draw!(
            out,
            r##"<path transform="translate({x} {y:.0}) rotate({a:.0})" d="M-8 -{r:.0}l-14-25 31 26" stroke="#muted" fill="url(#silk)"/>"##
        );
    }
    for x in (-48..370).rev().step_by(14) {
        let (y, r, _) = spine(x as f32);
        draw!(ridge, "{x},{:.0} ", y + r);
    }
    draw!(
        out,
        r##"<path d="M{ridge}Z" fill="#paper" stroke="#ink"/>"##
    );
    for x in (-30..368).step_by(14) {
        let (y, r, a) = spine(x as f32);
        draw!(
            out,
            r#"<g transform="translate({x} {y:.1}) rotate({a:.1})">"#
        );
        for row in -4_i32..=4 {
            let lat = row as f32 * 0.29;
            let dy = r * lat.sin() * 0.93;
            let sy = r / 32. * lat.cos();
            draw!(
                out,
                r##"<use xlink:href="#scale" transform="translate({} {dy:.0}) scale(1 {sy:.2})" opacity="{:.2}"/>"##,
                (row.abs() % 2) * 7,
                0.68 - 0.079 * row as f32
            );
        }
        out.push_str("</g>");
    }
    out.push_str(r##"<use xlink:href="#head"/>
    <g class="gilt stream" stroke-dasharray="43 7 14 2 31 3">
      <path d="M516 182Q547 148 576 162T634 170M527 181Q566 160 583 176T639 165M534 184Q562 177 569 189T625 186M518 180Q552 134 574 156"/>
    </g></g>
    <use xlink:href="#beast" transform="translate(1280 0) scale(-1 1)"/>
    <g transform="translate(640 150)">
     <circle r="155" fill="url(#glow)" class="flare"/>
     <circle r="83" class="gilt" stroke-dasharray="1 6"/>
     <g class="wheel">
     <circle r="74" class="gilt" stroke-dasharray="2 15" stroke-width="7"/>
     <use xlink:href="#star" x="-74"/><use xlink:href="#star" x="74"/>
     </g>
     <circle r="67" stroke="#gold" fill="#paper"/>
     <circle r="63" class="fine" opacity=".55"/>
     <use xlink:href="#seal" transform="scale(1.56)"/>
     <path class="gilt" d="M0-128V-75M0 76V124"/><use xlink:href="#star" y="125"/><use xlink:href="#star" y="-128"/>
    </g>"##);
    dusk::embers(&mut out, &mut Dice(2519), 476., 58., 339., 209., 32);
    out
}
