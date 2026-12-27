use eframe::egui::*;
pub const INK: Color32 = Color32::from_rgb(29, 51, 61);
pub const TEAL: Color32 = Color32::from_rgb(22, 108, 111);
pub const CORAL: Color32 = Color32::from_rgb(236, 113, 68);
pub const HOVER: Color32 = Color32::from_rgb(221, 231, 231);
#[derive(Copy, Clone)]
pub enum Icon {
    Back,
    Forward,
    Refresh,
    Home,
    Plus,
    Close,
    Menu,
    Shield,
    Key,
    Download,
    Globe,
    Search,
    Go,
    Star(bool),
    Code,
    Bookmarks,
    Lock,
    Info,
    Logo,
}
pub fn icon(p: &Painter, c: Pos2, size: f32, which: Icon, color: Color32) {
    let sc = size / 24.;
    let pt = |x: f32, y: f32| c + vec2(x - 12., y - 12.) * sc;
    let stroke = Stroke::new(1.85 * sc, color);
    let line = |coords: &[(f32, f32)]| {
        p.line(coords.iter().map(|&(x, y)| pt(x, y)).collect(), stroke);
    };
    let poly = |coords: &[(f32, f32)], fill: Color32| {
        p.add(Shape::convex_polygon(
            coords.iter().map(|&(x, y)| pt(x, y)).collect(),
            fill,
            Stroke::NONE,
        ));
    };
    match which {
        Icon::Shield => {
            line(&[
                (12., 2.),
                (20., 5.),
                (20., 11.),
                (18., 16.),
                (12., 22.),
                (6., 16.),
                (4., 11.),
                (4., 5.),
                (12., 2.),
            ]);
            line(&[(8., 11.), (11., 14.), (16., 8.)]);
        }
        Icon::Key => {
            p.circle_stroke(pt(7., 14.), 5., stroke);
            line(&[(12., 14.), (22., 14.), (22., 18.)]);
            line(&[(18., 14.), (18., 17.)]);
        }
        Icon::Download => {
            line(&[(12., 2.), (12., 15.)]);
            line(&[(6., 9.), (12., 15.), (18., 9.)]);
            line(&[(3., 15.), (3., 21.), (21., 21.), (21., 15.)]);
        }
        Icon::Logo => {
            let copper = Color32::from_rgb(204, 133, 60);
            let gold = Color32::from_rgb(255, 215, 145);
            let dark = Color32::from_rgb(36, 24, 21);
            p.circle_filled(c, size * 0.42, dark);
            p.circle_stroke(c, size * 0.395, Stroke::new(sc, copper));
            poly(&[(10.7, 8.), (12., 7.), (13.3, 8.), (12., 23.5)], gold);
            p.line_segment([pt(12., 1.), pt(12., 9.)], Stroke::new(sc * 1.3, gold));
            p.circle_filled(pt(12., 2.), sc * 1.55, copper);
            p.line(
                vec![pt(5., 10.), pt(12., 8.), pt(19., 10.)],
                Stroke::new(sc * 1.2, copper),
            );
        }
        Icon::Back | Icon::Forward | Icon::Go => {
            let a = if matches!(which, Icon::Back) { -1. } else { 1. };
            line(&[(12. - a * 8., 12.), (12. + a * 8., 12.)]);
            line(&[(12. + a, 5.), (12. + a * 8., 12.), (12. + a, 19.)]);
        }
        Icon::Refresh => {
            let points = (0..30)
                .map(|i| {
                    let a = 0.36 + i as f32 * 0.177;
                    pt(12. + 8. * a.cos(), 12. + 8. * a.sin())
                })
                .collect();
            p.line(points, stroke);
            line(&[(19.8, 3.), (19.8, 8.5), (14., 8.5)]);
        }
        Icon::Home => line(&[
            (2., 11.),
            (12., 3.),
            (22., 11.),
            (20., 10.),
            (20., 21.),
            (14., 21.),
            (14., 14.),
            (10., 14.),
            (10., 21.),
            (4., 21.),
            (4., 10.),
        ]),
        Icon::Plus => {
            line(&[(4., 12.), (20., 12.)]);
            line(&[(12., 4.), (12., 20.)]);
        }
        Icon::Close => {
            line(&[(5., 5.), (19., 19.)]);
            line(&[(5., 19.), (19., 5.)]);
        }
        Icon::Menu => {
            for y in [6., 12., 18.] {
                line(&[(3., y), (21., y)]);
            }
        }
        Icon::Globe => {
            p.circle_stroke(c, 9. * sc, stroke);
            p.add(Shape::ellipse_stroke(c, vec2(4., 9.) * sc, stroke));
            line(&[(3., 12.), (21., 12.)]);
        }
        Icon::Search => {
            p.circle_stroke(pt(10., 10.), 7. * sc, stroke);
            line(&[(15., 15.), (21., 21.)]);
        }
        Icon::Star(full) => {
            let pts: Vec<_> = (0..10)
                .map(|i| {
                    let r = if i % 2 == 0 { 10.2 } else { 5.3 };
                    let a = i as f32 * std::f32::consts::PI / 5.;
                    pt(12. + r * a.sin(), 12. - r * a.cos())
                })
                .collect();
            if full {
                for i in 0..10 {
                    p.add(Shape::convex_polygon(
                        vec![c, pts[i], pts[(i + 1) % 10]],
                        color,
                        Stroke::NONE,
                    ));
                }
            }
            p.add(Shape::closed_line(pts, stroke));
        }
        Icon::Bookmarks => line(&[
            (5., 3.),
            (19., 3.),
            (19., 21.),
            (12., 16.),
            (5., 21.),
            (5., 3.),
        ]),
        Icon::Code => {
            line(&[(7., 6.), (1., 12.), (7., 18.)]);
            line(&[(17., 6.), (23., 12.), (17., 18.)]);
            line(&[(14., 3.), (10., 21.)]);
        }
        Icon::Lock => {
            p.rect_stroke(
                Rect::from_min_max(pt(5., 10.), pt(19., 21.)),
                3,
                stroke,
                StrokeKind::Middle,
            );
            p.line(
                (0..=16)
                    .map(|i| {
                        let a = i as f32 * std::f32::consts::PI / 16.;
                        pt(12. + 4.5 * a.cos(), 9.5 - 6. * a.sin())
                    })
                    .collect(),
                stroke,
            );
        }
        Icon::Info => {
            p.circle_stroke(c, 9. * sc, stroke);
            p.circle_filled(pt(12., 8.), 1.3 * sc, color);
            line(&[(12., 11.), (12., 17.)]);
        }
    }
}
pub fn button(ui: &mut Ui, c: Pos2, kind: Icon, enabled: bool, tip: &str) -> bool {
    let rect = Rect::from_center_size(c, vec2(31., 31.));
    let response = ui.interact(rect, ui.id().with(tip), Sense::click());
    if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 9, HOVER);
    }
    let color = if !enabled {
        Color32::from_gray(184)
    } else if matches!(kind, Icon::Star(true)) {
        TEAL
    } else {
        INK
    };
    icon(ui.painter(), c, 19., kind, color);
    enabled
        && response
            .on_hover_text(tip)
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
}
