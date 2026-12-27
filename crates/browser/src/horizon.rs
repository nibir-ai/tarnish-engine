//! The native new-tab illustration. All geometry is generated locally.
//! No network requests, downloaded artwork or wallpaper service.
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect,
    SpreadMode, Transform,
};
const W: f32 = 1920.;
const H: f32 = 1200.;
const SEA: f32 = 916.;
const SUN: f32 = 1440.;
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
}
fn color(hex: u32) -> Color {
    let [r, g, b, a] = hex.to_be_bytes();
    Color::from_rgba8(r, g, b, a)
}
fn solid(hex: u32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color(hex));
    paint
}
fn gradient(top: f32, bottom: f32, stops: &[(f32, u32)]) -> Paint<'static> {
    Paint {
        shader: LinearGradient::new(
            Point::from_xy(0., top),
            Point::from_xy(0., bottom),
            stops
                .iter()
                .map(|&(y, c)| GradientStop::new(y, color(c)))
                .collect(),
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap(),
        ..Default::default()
    }
}
fn fill(p: &mut Pixmap, b: PathBuilder, c: &Paint) {
    if let Some(path) = b.finish() {
        p.fill_path(&path, c, FillRule::Winding, Transform::identity(), None);
    }
}
fn polygon(p: &mut Pixmap, points: &[(f32, f32)], hex: u32) {
    let mut b = PathBuilder::new();
    b.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        b.line_to(x, y);
    }
    b.close();
    fill(p, b, &solid(hex));
}
fn ridge(
    p: &mut Pixmap,
    n: &mut Noise,
    points: &[(f32, f32)],
    base: f32,
    top: u32,
    bottom: u32,
    trees: f32,
) {
    let mut shape = PathBuilder::new();
    shape.move_to(points[0].0, base);
    let mut jitter = 0.;
    for pair in points.windows(2) {
        let (x1, y1) = pair[0];
        let (x2, y2) = pair[1];
        for x in (x1 as i32..x2 as i32).step_by(3) {
            let x = x as f32;
            jitter = jitter * 0.8 + (n.next() - 0.5) * 5.;
            let y = (y1 + (x - x1) / (x2 - x1) * (y2 - y1) + jitter).min(base);
            if trees > 0. && n.next() < 0.4 {
                let height = n.next() * trees;
                shape.line_to(x - 2., y);
                shape.line_to(x, y - height);
                shape.line_to(x + 2., y);
            }
            shape.line_to(x, y);
        }
        shape.line_to(x2, y2);
    }
    shape.line_to(points.last().unwrap().0, base);
    shape.close();
    fill(
        p,
        shape,
        &gradient(base - 190., base, &[(0., top), (1., bottom)]),
    );
}
fn pine(p: &mut Pixmap, n: &mut Noise, x: f32, y: f32, h: f32, hex: u32) {
    let mut points = vec![(x, y - h)];
    for scale in 1..=18 {
        let v = scale as f32 / 18.;
        let w = h * (0.025 + v * 0.14) * (0.6 + n.next() * 0.5);
        points.push((x - w, y - h + v * h));
        points.push((x - w * 0.32, y - h + (v - 0.018) * h));
    }
    for scale in (1..=18).rev() {
        let v = scale as f32 / 18.;
        let w = h * (0.025 + v * 0.14) * (0.6 + n.next() * 0.5);
        points.push((x + w * 0.32, y - h + (v - 0.018) * h));
        points.push((x + w, y - h + v * h));
    }
    polygon(p, &points, hex);
}
pub fn draw() -> Pixmap {
    let mut p = Pixmap::new(W as u32, H as u32).unwrap();
    let mut n = Noise(72);
    for _ in 0..700 {
        let x = (n.next() * (W - 2.)) as usize;
        let y = (n.next() * 670.) as usize;
        let alpha = (60. + n.next() * 166.) as u8;
        p.pixels_mut()[y * W as usize + x] = Color::from_rgba8(255, 232, 179, alpha)
            .premultiply()
            .to_color_u8();
    }
    let sea = &[
        (0., 0xf49647ff),
        (0.16, 0xba5828ff),
        (0.55, 0x543123ff),
        (1., 0x20171bff),
    ];
    p.fill_rect(
        Rect::from_xywh(0., SEA, W, H - SEA).unwrap(),
        &gradient(SEA, H, sea),
        Transform::identity(),
        None,
    );
    for (x, y, w) in [
        (100., 346., 310.),
        (1770., 440., 342.),
        (1640., 494., 155.),
        (365., 555., 200.),
        (150., 578., 385.),
        (1205., 752., 210.),
    ] {
        let mut b = PathBuilder::new();
        b.move_to(x - w, y);
        b.cubic_to(
            x - w * 0.3,
            y - 6.,
            x - w * 0.2,
            y - 42.,
            x + w * 0.15,
            y - 23.,
        );
        b.quad_to(x + w * 0.48, y - 30., x + w, y);
        b.close();
        fill(&mut p, b, &solid(0xfcc59612));
    }
    for _ in 0..1300 {
        let x = n.next() * W;
        let t = n.next();
        let y = SEA + t * (H - SEA);
        let w = (n.next() * 58. + 4.) * (0.5 + t);
        let c = if (x - SUN).abs() < n.next() * 165. + 45. {
            0xffedd2b0
        } else if n.next() > 0.6 {
            0xfff6dc44
        } else {
            0x41272422
        };
        let h = 0.6 + 2.8 * t * n.next();
        polygon(
            &mut p,
            &[
                (x - w, y),
                (x + 4., y - h),
                (x + w, y),
                (x + 3., y + h * 0.2),
            ],
            c,
        );
    }
    ridge(
        &mut p,
        &mut n,
        &[
            (0., 686.),
            (150., 715.),
            (270., 669.),
            (372., 713.),
            (427., 705.),
            (566., 777.),
            (630., 765.),
            (721., 823.),
            (803., 797.),
            (948., 841.),
            (1010., 820.),
            (1120., 873.),
            (1350., 917.),
        ],
        SEA,
        0xa05533ff,
        0xe78643ff,
        0.,
    );
    ridge(
        &mut p,
        &mut n,
        &[
            (1450., 916.),
            (1572., 863.),
            (1627., 873.),
            (1724., 776.),
            (1781., 794.),
            (1864., 743.),
            (1922., 719.),
        ],
        SEA,
        0x914632ff,
        0xe69251ff,
        0.,
    );
    ridge(
        &mut p,
        &mut n,
        &[
            (0., 720.),
            (94., 768.),
            (220., 738.),
            (325., 803.),
            (442., 763.),
            (616., 833.),
            (750., 859.),
            (812., 843.),
            (954., 891.),
            (1120., 928.),
        ],
        928.,
        0x50302dff,
        0x8f4937ff,
        0.,
    );
    ridge(
        &mut p,
        &mut n,
        &[
            (1270., 941.),
            (1418., 917.),
            (1558., 905.),
            (1630., 874.),
            (1717., 859.),
            (1830., 805.),
            (1923., 790.),
        ],
        941.,
        0x614035ff,
        0x9d5338ff,
        0.,
    );
    ridge(
        &mut p,
        &mut n,
        &[
            (0., 676.),
            (76., 716.),
            (217., 796.),
            (349., 837.),
            (522., 875.),
            (594., 900.),
            (710., 907.),
            (906., 958.),
        ],
        958.,
        0x38272bff,
        0x5b3431ff,
        7.,
    );
    ridge(
        &mut p,
        &mut n,
        &[
            (1486., 983.),
            (1582., 958.),
            (1652., 953.),
            (1731., 932.),
            (1811., 886.),
            (1923., 850.),
        ],
        983.,
        0x372328ff,
        0x593934ff,
        12.,
    );
    ridge(
        &mut p,
        &mut n,
        &[
            (0., 798.),
            (163., 876.),
            (245., 903.),
            (333., 956.),
            (480., 970.),
            (672., 1028.),
        ],
        1028.,
        0x211821ff,
        0x352425ff,
        18.,
    );
    for (x, y, k) in [
        (430., 560., 0.9),
        (500., 528., 0.62),
        (537., 567., 0.48),
        (1488., 595., 0.76),
        (1540., 555., 0.5),
    ] {
        let mut b = PathBuilder::new();
        b.move_to(x - 26. * k, y - 12. * k);
        b.quad_to(x - 12. * k, y - 12. * k, x, y - 2. * k);
        b.quad_to(x + 10. * k, y - 13. * k, x + 26. * k, y - 13. * k);
        b.quad_to(x + 8. * k, y - 8. * k, x, y + 3. * k);
        b.quad_to(x - 8. * k, y - 7. * k, x - 26. * k, y - 12. * k);
        b.close();
        fill(&mut p, b, &solid(0x100d0bcf));
    }
    ridge(
        &mut p,
        &mut n,
        &[(0., 961.), (160., 1065.), (352., 1115.), (579., 1202.)],
        1202.,
        0x17131aff,
        0x0d0b0eff,
        36.,
    );
    for _ in 0..72 {
        let x = n.next() * 460.;
        let y = 973. + x * 0.49;
        let h = (30. + n.next() * 180.) * (1. - x / 580.);
        pine(&mut p, &mut n, x, y + 14., h, 0x17131aff);
    }
    ridge(
        &mut p,
        &mut n,
        &[
            (1587., 1202.),
            (1651., 1165.),
            (1786., 1110.),
            (1922., 1042.),
        ],
        1202.,
        0x171215ff,
        0x0f0c11ff,
        26.,
    );
    p
}

// Draw the sun and boats in window coordinates so tiles and ultrawide
// displays can share the same landscape texture without distorting them.
pub fn paint(p: &eframe::egui::Painter, r: eframe::egui::Rect, texture: eframe::egui::TextureId) {
    use eframe::egui::{Color32, Mesh, Pos2, Rect, Shape, Stroke, pos2, vec2};
    let at = |x, y| r.min + vec2(x * r.width() / W, y * r.height() / H);
    let mut sky = Mesh::default();
    for (y, col) in [
        (0., [13, 11, 16]),
        (0.47, [55, 34, 33]),
        (0.78, [139, 71, 40]),
        (1.01, [255, 172, 82]),
    ] {
        let i = sky.vertices.len() as u32;
        let [red, green, blue] = col;
        for x in [0., W] {
            sky.colored_vertex(at(x, y * SEA), Color32::from_rgb(red, green, blue));
        }
        if i >= 2 {
            sky.add_triangle(i - 2, i - 1, i);
            sky.add_triangle(i - 1, i + 1, i);
        }
    }
    p.add(sky);
    let radius = (r.height() * 0.071).min(r.width() * 0.065);
    let sun = at(SUN, SEA) - vec2(0., radius * 0.94);
    p.circle_filled(
        sun,
        radius * 1.75,
        Color32::from_rgba_unmultiplied(255, 223, 164, 62),
    );
    p.circle_filled(
        sun,
        radius * 1.32,
        Color32::from_rgba_unmultiplied(255, 207, 130, 78),
    );
    p.circle_filled(sun, radius, Color32::from_rgb(255, 242, 187));
    p.image(
        texture,
        r,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
    for (base, k) in [(at(1198., 1044.), 0.88), (at(776., 980.), 0.3)] {
        let scale = k * (r.height() / H).min(r.width() / W * 1.15);
        let point = |x, y| base + vec2(x, y) * scale;
        let shape = |points: &[(f32, f32)], c| {
            p.add(Shape::convex_polygon(
                points.iter().map(|&(x, y)| point(x, y)).collect(),
                c,
                Stroke::NONE,
            ));
        };
        shape(
            &[(-44., -10.), (43., -10.), (29., 0.), (-29., 0.)],
            Color32::from_rgb(39, 24, 26),
        );
        shape(
            &[(-2., -111.), (-2., -14.), (-41., -14.)],
            Color32::from_rgb(255, 245, 218),
        );
        shape(
            &[(2., -111.), (22., -76.), (39., -20.), (2., -14.)],
            Color32::from_rgb(255, 253, 243),
        );
        shape(
            &[(1., -112.), (1., -124.), (18., -120.)],
            Color32::from_rgb(233, 113, 73),
        );
    }
}
