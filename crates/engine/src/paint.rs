use crate::{
    View,
    css::Color,
    layout::{Content, Scene},
};
use cosmic_text::{FontSystem, SwashCache};
use std::{collections::HashMap, io::Cursor};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};
use url::Url;

pub fn decode(data: &[u8], budget: u32) -> Option<Pixmap> {
    if data.len() <= 1024 * 1024
        && let Ok(text) = std::str::from_utf8(data)
        && text.trim_start().starts_with('<')
        && text.contains("<svg")
    {
        let mut resolvers = resvg::usvg::Resolvers::default();
        resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
        resolvers.image_href.resolve_data = Box::new(|_, _, _, _| None);
        let tree = resvg::usvg::Tree::from_str(text, &Default::default(), &resolvers).ok()?;
        let size = tree.size().to_int_size();
        if size.width() > 4096 || size.height() > 4096 || size.width() * size.height() > budget {
            return None;
        }
        let mut pm = resvg::tiny_skia::Pixmap::new(size.width(), size.height())?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::identity(),
            &mut pm.as_mut(),
        );
        return Pixmap::from_vec(
            pm.take(),
            tiny_skia::IntSize::from_wh(size.width(), size.height())?,
        );
    }
    let reader = || {
        image::ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .ok()
    };
    let (w, h) = reader()?.into_dimensions().ok()?;
    if w.checked_mul(h)? > budget || w > 8192 || h > 8192 {
        return None;
    }
    let mut decoder = reader()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    decoder.limits(limits);
    let mut bytes = decoder.decode().ok()?.into_rgba8().into_raw();
    for rgba in bytes.as_chunks_mut::<4>().0 {
        for i in 0..3 {
            rgba[i] = (rgba[i] as u16 * rgba[3] as u16 / 255) as u8;
        }
    }
    Pixmap::from_vec(bytes, tiny_skia::IntSize::from_wh(w, h)?)
}
fn path(p: &mut PathBuilder, [x, y, w, h]: [f32; 4], radius: f32) {
    let r = radius.min(w / 2.).min(h / 2.).max(0.);
    if w <= 0. || h <= 0. {
        return;
    }
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.quad_to(x + w, y, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.quad_to(x + w, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.quad_to(x, y + h, x, y + h - r);
    p.line_to(x, y + r);
    p.quad_to(x, y, x + r, y);
    p.close();
}
fn paint([r, g, b, a]: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, a);
    paint
}
fn fill(p: &mut Pixmap, rect: [f32; 4], color: Color, r: f32) {
    if color[3] == 0 {
        return;
    }
    let [x, y, w, h] = rect;
    if r <= 0. {
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            p.fill_rect(rect, &paint(color), Transform::identity(), None);
        }
    } else {
        let mut shape = PathBuilder::new();
        path(&mut shape, rect, r);
        if let Some(shape) = shape.finish() {
            p.fill_path(
                &shape,
                &paint(color),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}
pub fn raster(
    scene: &Scene,
    view: View,
    p: &mut Pixmap,
    fonts: &mut FontSystem,
    cache: &mut SwashCache,
    images: &HashMap<Url, Pixmap>,
) {
    let scale = view.scale;
    let (width, height) = (p.width(), p.height());
    p.fill(tiny_skia::Color::WHITE);
    fill(p, [0., 0., width as f32, height as f32], scene.canvas, 0.);
    for item in &scene.list {
        let [l, t, cw, ch] = item.rect;
        let [x, y, w, h] = [l, t - view.scroll as f32, cw, ch].map(|a| a * scale);
        if y + h < 0. || y > height as f32 || x + w < 0. || x > width as f32 {
            continue;
        }
        match &item.content {
            Content::Box {
                background,
                border,
                widths,
                radius,
            } => {
                let r = radius * scale;
                fill(p, [x, y, w, h], *background, r);
                let [a, b, c, d] =
                    [widths.left, widths.top, widths.right, widths.bottom].map(|v| v * scale);
                if a + b + c + d > 0. {
                    let mut shape = PathBuilder::new();
                    path(&mut shape, [x, y, w, h], r);
                    path(
                        &mut shape,
                        [x + a, y + b, w - a - c, h - b - d],
                        r - a.max(b),
                    );
                    if let Some(shape) = shape.finish() {
                        p.fill_path(
                            &shape,
                            &paint(*border),
                            FillRule::EvenOdd,
                            Transform::identity(),
                            None,
                        );
                    }
                }
            }
            Content::Background(url, tile) => {
                let Some(img) = images.get(url) else { continue };
                let mut start = [x, y];
                let mut end = [x + w, y + h];
                let mut origin = [0.; 2];
                for (axis, pixels) in [img.width(), img.height()].into_iter().enumerate() {
                    let size = pixels as f32 * scale;
                    origin[axis] = start[axis]
                        + tile.position[axis] * scale
                        + (end[axis] - start[axis] - size) * tile.fraction[axis];
                    if !tile.repeat[axis] {
                        start[axis] = start[axis].max(origin[axis]);
                        end[axis] = end[axis].min(origin[axis] + size);
                    }
                }
                let Some(clip) = Rect::from_ltrb(start[0], start[1], end[0], end[1]) else {
                    continue;
                };
                let pattern = Paint {
                    shader: tiny_skia::Pattern::new(
                        img.as_ref(),
                        tiny_skia::SpreadMode::Repeat,
                        tiny_skia::FilterQuality::Bilinear,
                        1.,
                        Transform::from_row(scale, 0., 0., scale, origin[0], origin[1]),
                    ),
                    ..Default::default()
                };
                p.fill_rect(clip, &pattern, Transform::identity(), None);
            }
            Content::Image(url) => {
                if let Some(img) = images.get(url) {
                    let transform = Transform::from_row(
                        w / img.width() as f32,
                        0.,
                        0.,
                        h / img.height() as f32,
                        x,
                        y,
                    );
                    let filter = tiny_skia::PixmapPaint {
                        quality: tiny_skia::FilterQuality::Bilinear,
                        ..Default::default()
                    };
                    p.draw_pixmap(0, 0, img.as_ref(), &filter, transform, None);
                }
            }
            Content::Text(buf, spans) => {
                for run in buf.layout_runs() {
                    let top = y + run.line_top * scale;
                    if top > height as f32 {
                        break;
                    }
                    if top + run.line_height * scale < 0. {
                        continue;
                    }
                    for glyph in run.glyphs {
                        let span = &spans[glyph.metadata];
                        fill(
                            p,
                            [
                                x + glyph.x * scale,
                                top,
                                glyph.w * scale,
                                run.line_height * scale,
                            ],
                            span.bg,
                            0.,
                        );
                        if span.font.underline {
                            fill(
                                p,
                                [
                                    x + glyph.x * scale,
                                    y + (run.line_y + 2.) * scale,
                                    glyph.w * scale,
                                    scale.max(1.),
                                ],
                                span.font.color,
                                0.,
                            );
                        }
                    }
                    let bytes = p.data_mut();
                    for glyph in run.glyphs {
                        let g = glyph.physical((x, y + run.line_y * scale), scale);
                        cache.with_pixels(
                            fonts,
                            g.cache_key,
                            glyph.color_opt.unwrap_or(cosmic_text::Color::rgb(0, 0, 0)),
                            |dx, dy, c| {
                                let (px, py) =
                                    (g.x.saturating_add(dx) as u32, g.y.saturating_add(dy) as u32);
                                if px >= width || py >= height {
                                    return;
                                }
                                let i = ((py * width + px) * 4) as usize;
                                let rgba = c.as_rgba();
                                let alpha = rgba[3] as u16;
                                for k in 0..3 {
                                    bytes[i + k] = ((rgba[k] as u16 * alpha
                                        + bytes[i + k] as u16 * (255 - alpha)
                                        + 127)
                                        / 255)
                                        as u8;
                                }
                            },
                        );
                    }
                }
            }
        }
    }
}
