pub mod zen {
    use eframe::egui::Color32;
    include!(concat!(env!("OUT_DIR"), "/chrome.rs"));
}
use eframe::egui::*;
pub const INK: Color32 = zen::BROWSER_TOOLBAR_TEXT_COLOR;
pub const ACCENT: Color32 = Color32::from_rgb(228, 192, 122);
pub const HOVER: Color32 = Color32::from_rgb(59, 58, 57);
pub const SURFACE: Color32 = zen::BROWSER_CONTENT_BACKGROUND;
pub const BASE: Color32 = zen::THEMED_TOOLBAR_BG_TRANSPARENT;
pub const MUTED: Color32 = Color32::from_rgb(188, 186, 183);
pub const STRIP: Color32 = zen::MAIN_BROWSER_BACKGROUND;
pub const DIVIDER: Color32 = zen::INPUT_BORDER_COLOR;
pub const DANGER: Color32 = Color32::from_rgb(255, 165, 135);
#[derive(Copy, Clone)]
pub enum Icon {
    Sidebar,
    Search,
    Copy,
    Settings,
    Inspector,
    Tabs,
    Split,
    Detach,
    Theme(bool),
    Back,
    Forward,
    Refresh,
    Home,
    Plus,
    Close,
    Menu,
    Download,
    Globe,
    Folder,
    Star(bool),
    Clock,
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
    match which {
        Icon::Sidebar => {
            p.rect_stroke(
                Rect::from_min_max(pt(2., 3.), pt(22., 21.)),
                3,
                stroke,
                StrokeKind::Inside,
            );
            line(&[(9., 4.), (9., 20.)]);
        }
        Icon::Copy => {
            p.rect_stroke(
                Rect::from_min_max(pt(8., 8.), pt(21., 21.)),
                2,
                stroke,
                StrokeKind::Inside,
            );
            line(&[(4., 16.), (3., 16.), (3., 3.), (16., 3.), (16., 5.)]);
        }
        Icon::Search => {
            p.circle_stroke(pt(10., 10.), 7. * sc, stroke);
            line(&[(15., 15.), (21., 21.)]);
        }
        Icon::Settings => {
            for (x, y) in [(8., 6.), (16., 12.), (10., 18.)] {
                line(&[(2., y), (x - 2., y)]);
                p.circle_stroke(pt(x, y), 2. * sc, stroke);
                line(&[(x + 2., y), (22., y)]);
            }
        }
        Icon::Inspector => {
            line(&[(8., 5.), (2., 12.), (8., 19.)]);
            line(&[(16., 5.), (22., 12.), (16., 19.)]);
            line(&[(14., 3.), (10., 21.)]);
        }
        Icon::Detach => {
            line(&[(10., 4.), (3., 4.), (3., 21.), (20., 21.), (20., 14.)]);
            line(&[(13., 3.), (21., 3.), (21., 11.)]);
            line(&[(21., 3.), (10., 14.)]);
        }
        Icon::Split => {
            p.rect_stroke(
                Rect::from_min_max(pt(2., 4.), pt(22., 20.)),
                3,
                stroke,
                StrokeKind::Inside,
            );
            line(&[(12., 4.), (12., 20.)]);
        }
        Icon::Tabs => line(&[(5., 9.), (12., 16.), (19., 9.)]),
        Icon::Theme(true) => {
            p.circle_stroke(c, 4.5 * sc, stroke);
            for i in 0..8 {
                let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * sc;
                p.line_segment([c + v * 7.5, c + v * 10.], stroke);
            }
        }
        Icon::Theme(false) => {
            line(&[
                (10., 2.),
                (6., 4.),
                (3., 8.),
                (2.5, 12.),
                (4., 17.),
                (8., 20.5),
                (13., 21.5),
                (18., 20.),
                (21., 16.),
                (16., 16.),
                (12., 14.),
                (9., 10.),
                (9., 6.),
                (10., 2.),
            ]);
        }
        Icon::Download => {
            line(&[(12., 2.), (12., 15.)]);
            line(&[(6., 9.), (12., 15.), (18., 9.)]);
            line(&[(3., 15.), (3., 21.), (21., 21.), (21., 15.)]);
        }
        Icon::Logo => {
            // A broken solar disk and the point of light above its horizon.
            let arc = (0..=32)
                .map(|i| {
                    let a = -1.03 + i as f32 * 5.20 / 32.;
                    pt(12. + 9. * a.cos(), 12.5 + 9. * a.sin())
                })
                .collect();
            p.line(arc, Stroke::new(2. * sc, ACCENT));
            for (x, y) in [(12., 0.), (18., 10.), (12., 19.), (6., 10.)] {
                let (dx, dy) = if x == 12. { (1.9, 0.) } else { (0., 1.9) };
                p.add(Shape::convex_polygon(
                    vec![pt(x, y), pt(12. - dx, 10. - dy), pt(12. + dx, 10. + dy)],
                    ACCENT,
                    Stroke::NONE,
                ));
            }
        }
        Icon::Back | Icon::Forward => {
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
        Icon::Folder => {
            line(&[
                (2., 6.),
                (2., 4.),
                (9., 4.),
                (11., 7.),
                (22., 7.),
                (22., 20.),
                (2., 20.),
                (2., 6.),
            ]);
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
        Icon::Clock => {
            p.circle_stroke(c, 9. * sc, stroke);
            line(&[(12., 6.), (12., 12.), (16., 14.)]);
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
pub fn focus_ring(ui: &Ui, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.shrink(1.),
            4,
            Stroke::new(1.6_f32, ACCENT),
            StrokeKind::Inside,
        );
    }
}
pub fn button(ui: &mut Ui, c: Pos2, kind: Icon, enabled: bool, tip: &str) -> bool {
    let rect = Rect::from_center_size(c, vec2(31., 31.));
    let response = ui.interact(
        rect,
        ui.id().with(tip),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, tip));
    if enabled && response.hovered() {
        ui.painter()
            .rect_filled(rect, zen::TOOLBARBUTTON_BORDER_RADIUS, HOVER);
    }
    let color = if !enabled {
        Color32::from_gray(121)
    } else if matches!(kind, Icon::Star(true)) {
        ACCENT
    } else {
        INK
    };
    icon(ui.painter(), c, zen::TOOLBAR_BUTTON_SIZE + 2., kind, color);
    focus_ring(ui, &response);
    enabled
        && response
            .on_hover_text(tip)
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
}
