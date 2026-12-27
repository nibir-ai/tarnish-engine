//! Render the README animation with two local fonts. See docs/artwork.md.
use ab_glyph::{Font, FontVec, ScaleFont, VariableFont, point};
use gif::{Encoder, Frame, Repeat};
use std::{borrow::Cow, f32::consts::TAU, fs::File, io::BufWriter};

const W: usize = 1320;
const H: usize = 480;
const CX: i32 = 993;
const CY: i32 = 240;
const STEPS: usize = 96;
const RAMP: &[u8] = b".:;~*+=ox%#@";

// Two gradients share black. The second is reserved for the bone-white type.
fn palette() -> Vec<u8> {
    let mut out = Vec::new();
    for stops in [
        [
            [7, 6, 6],
            [36, 23, 20],
            [89, 44, 23],
            [172, 82, 33],
            [232, 155, 72],
            [255, 223, 161],
            [255, 248, 216],
        ],
        [
            [7, 6, 6],
            [42, 35, 31],
            [80, 69, 61],
            [127, 112, 99],
            [170, 158, 144],
            [208, 198, 183],
            [241, 231, 210],
        ],
    ] {
        for i in 0..64 {
            let k = i as f32 / 63. * 6.;
            let j = (k as usize).min(5);
            for c in 0..3 {
                out.push(
                    (stops[j][c] as f32 + (stops[j + 1][c] - stops[j][c]) as f32 * (k - j as f32))
                        as u8,
                );
            }
        }
    }
    out
}

fn hash(mut n: u32) -> f32 {
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

#[derive(Clone)]
struct Canvas(Vec<u8>);
impl Canvas {
    fn dot(&mut self, x: i32, y: i32, c: u8) {
        if (x as usize) < W && (y as usize) < H {
            self.0[y as usize * W + x as usize] = c;
        }
    }
    fn star(&mut self, x: i32, y: i32, r: i32, c: u8) {
        for i in -r..=r {
            let b = (c as f32 * (1. - 0.64 * i.abs() as f32 / r as f32)) as u8;
            let w = r / (3 + 3 * i.abs());
            for k in -w..=w {
                self.dot(x + k, y + i, b);
                self.dot(x + i, y + k, b);
            }
        }
    }
    fn text(
        &mut self,
        font: &FontVec,
        content: &str,
        size: f32,
        x: f32,
        y: f32,
        spacing: f32,
    ) -> f32 {
        let scale = font.as_scaled(size);
        let mut pen = x;
        let mut prev = None;
        for ch in content.chars() {
            let mut glyph = scale.scaled_glyph(ch);
            if let Some(id) = prev {
                pen += scale.kern(id, glyph.id);
            }
            glyph.position = point(pen, y);
            prev = Some(glyph.id);
            pen += scale.h_advance(glyph.id) + spacing;
            if let Some(path) = font.outline_glyph(glyph) {
                let min = path.px_bounds().min;
                path.draw(|u, v, coverage| {
                    let shade = if size > 60. {
                        60. - v as f32 * 0.065
                    } else {
                        49.
                    };
                    if coverage > 0.01 {
                        self.dot(
                            min.x as i32 + u as i32,
                            min.y as i32 + v as i32,
                            64 + (coverage * shade) as u8,
                        );
                    }
                });
            }
        }
        pen - x
    }
}

fn landscape(display: &FontVec, mono: &FontVec) -> Canvas {
    let mut canvas = Canvas(vec![0; W * H]);
    for x in 0..W {
        let dx = x as f32 - CX as f32;
        let peaks = [0., 1., 2., 3.].map(|level| {
            let phase = x as f32 * 0.017 + level * 40.;
            let ridge = phase.sin() * 14. + (phase * 3.4).sin() * 4. + (phase * 12.7).sin() * 2.;
            383. + level * 29. - 0.00028 * dx.powi(2) + ridge + hash(x as u32) * 3.
        });
        for y in 0..H {
            let dy = y as f32 - 350.;
            let light = (-((dx / 346.).powi(2) + (dy / 145.).powi(2))).exp();
            let haze = (x as f32 * 0.027 + (y as f32 * 0.082).sin() + y as f32 * 0.21).sin();
            let mut v = 3. + light * (26. + haze * 1.4 + 1.9 * (dy * 0.049).cos());
            for (layer, top) in peaks.iter().enumerate() {
                if y as f32 > *top {
                    v = (16. - layer as f32 * 5.) * light;
                }
            }
            let grain = hash((y * W + x) as u32) * 2.6;
            canvas.0[y * W + x] = ((v + grain) * ((x as f32 + 80.) / 900.).min(1.)) as u8;
        }
    }
    for i in 1..=680 {
        let x = (hash(i) * W as f32) as i32;
        let y = (hash(i + 850) * H as f32) as i32;
        if (x > 700 || !(95..=370).contains(&y)) && y < 310 {
            canvas.star(
                x,
                y,
                if i % 43 == 0 { 5 } else { 1 },
                (hash(i + 2000) * 24.) as u8 + 11,
            );
        }
    }
    for x in 78..=335 {
        canvas.dot(x, 130, 24);
    }
    canvas.star(94, 130, 15, 54);
    canvas.star(122, 130, 4, 41);
    canvas.star(332, 130, 3, 42);
    let title = "Tarnish Engine";
    let width = display.as_scaled(1.);
    let size = 624.
        / title
            .chars()
            .map(|c| width.h_advance(width.glyph_id(c)))
            .sum::<f32>();
    canvas.text(display, title, size, 72., 264., 0.);
    canvas.text(mono, "A WEB BROWSER WRITTEN IN RUST", 25., 80., 337., 4.);
    canvas
}

fn sphere(c: &mut Canvas, font: &FontVec, t: f32) {
    for sy in -141..=141 {
        for sx in -141..=141 {
            let r = ((sx * sx + sy * sy) as f32).sqrt();
            if r <= 141. {
                let rim = ((r - 133.) / 8.).max(0.).powi(4);
                let light = (0.5 - (sx + sy) as f32 / 400.).clamp(0., 1.);
                c.dot(
                    CX + sx,
                    CY + sy,
                    (4. + light * 5. + rim * (13. + 31. * light)) as u8,
                );
            }
        }
    }
    for row in -15..=15 {
        for col in -26..=26 {
            let x = col as f32 * 5.5 / 138.;
            let y = row as f32 * 9. / 138.;
            let z2 = 1. - x * x - y * y;
            if z2 <= 0. {
                continue;
            }
            let z = z2.sqrt();
            let lat = (0.31 * x + 0.93 * y - 0.195 * z).clamp(-1., 1.).asin();
            let lon = (x * 0.95 - y * 0.316).atan2(z + 0.2 * y) + t;
            let wave = (lon * 5. + 2.3 * (lat * 7.).cos()).sin()
                + (lon * 3. - lat * 6.).cos()
                + 0.7 * (lon * 16. + lat * 11.).sin();
            let grid = (lon * 9.).sin().abs() < 0.1 || (lat * 9.).sin().abs() < 0.13;
            let lum = (-x * 0.73 - y * 0.48 + z * 0.54).max(0.);
            let value = (if grid {
                0.74
            } else if wave > 0.2 {
                0.54 + wave * 0.13
            } else {
                0.13 + 0.1 * wave
            }) * (0.48 + lum * 0.68)
                + 0.35 * (1. - z).powi(3);
            let ch = RAMP[(value * 11.).clamp(0., 11.) as usize];
            let gx = CX + (x * 138.).round() as i32;
            let gy = CY + row * 9;
            let mut glyph = font.as_scaled(12.5).scaled_glyph(ch as char);
            glyph.position = point((gx - 2) as f32, (gy + 4) as f32);
            if let Some(path) = font.outline_glyph(glyph) {
                let min = path.px_bounds().min;
                path.draw(|u, v, a| {
                    let shade = 12. + (value * 32. + lum * 20.).min(51.);
                    c.dot(
                        min.x as i32 + u as i32,
                        min.y as i32 + v as i32,
                        (5. + (shade - 5.) * a.sqrt()) as u8,
                    );
                });
            }
        }
    }
}

// Tilt circles around the horizontal axis, then rotate in the image plane.
// Paint the far halves first to preserve occlusion with the globe.
fn rings(c: &mut Canvas, t: f32, front: bool) {
    for (radius, tilt, roll) in [
        (198., 0.99, 0.),
        (175., 0.35 + 0.30 * t.sin(), 0.91 + t),
        (185., 0.5 - 0.23 * t.sin(), -1.01 - t),
        (264., 0.245, -0.34),
    ] {
        let (s, r) = roll.sin_cos();
        for step in 0..4096 {
            let a = step as f32 * TAU / 4096.;
            let (y, x) = a.sin_cos();
            if (y > 0.) != front {
                continue;
            }
            let u = x * r - y * tilt * s;
            let v = x * s + y * tilt * r;
            let light = (24.
                + 18. * (-u - v * 0.7)
                + 7. * (3. * a + t).sin()
                + if front { 8. } else { 0. })
            .clamp(16., 62.);
            let length = if step % 128 == 0 {
                10
            } else if step % 32 == 0 {
                5
            } else {
                1
            };
            for offset in -2..=length {
                let rad = radius + offset as f32;
                let shade = match offset {
                    -2 => 17,
                    -1 => light as u8,
                    0 => (light * 0.85) as u8,
                    1 => 11,
                    _ => light as u8,
                };
                c.dot(
                    CX + (u * rad).round() as i32,
                    CY + (v * rad).round() as i32,
                    shade,
                );
            }
            if step % 1024 == 0 {
                c.star(CX + (u * radius) as i32, CY + (v * radius) as i32, 8, 59);
            }
        }
    }
}

fn sword(c: &mut Canvas) {
    for y in 26..455 {
        let w = match y {
            26..=50 => 12 - (y - 38_i32).abs(),
            51..=117 => {
                if y % 9 == 0 {
                    9
                } else {
                    6
                }
            }
            118..=143 => 17 - (y - 130_i32).abs() / 2,
            _ => ((455 - y) as f32 * 0.043).ceil() as i32,
        };
        for x in -w - 2..=w + 2 {
            let value = if x.abs() > w {
                4
            } else if y < 118 {
                if x.abs() == w || (x + y * 2) % 13 == 0 {
                    47
                } else if x < 0 {
                    25
                } else {
                    11
                }
            } else if x.abs() == w {
                57
            } else if x == 0 {
                48
            } else if x < 0 {
                111
            } else {
                87
            };
            c.dot(CX + x, y, value);
        }
    }
    for x in -94_i32..=94 {
        let u = x.abs();
        let y = 122 + (u as f32 * 0.045).powi(2) as i32;
        let w = if u > 79 {
            8 - (u - 87).abs()
        } else {
            7 - u / 18
        };
        for j in -w - 2..=w + 2 {
            c.dot(
                CX + x,
                y + j,
                if j.abs() > w {
                    5
                } else if j == -w {
                    59
                } else if j <= 0 {
                    44
                } else {
                    18
                },
            );
        }
    }
    for y in -21_i32..=21 {
        let w = (21 - y.abs()) * 3 / 4;
        for x in -w..=w {
            c.dot(CX + x, 124 + y, if x.abs() == w { 55 } else { 7 });
        }
    }
    c.star(CX, 124, 13, 62);
    c.star(CX, 38, 7, 58);
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut display =
        FontVec::try_from_vec(std::fs::read(args.next().expect("Display typeface"))?)?;
    display.set_variation(b"wght", 560.);
    let mono = FontVec::try_from_vec(std::fs::read(args.next().expect("Monospace typeface"))?)?;
    let file = BufWriter::new(File::create(args.next().expect("Output GIF"))?);
    let mut gif = Encoder::new(file, W as u16, H as u16, &palette())?;
    gif.set_repeat(Repeat::Infinite)?;
    let background = landscape(&display, &mono);
    let mut previous = vec![255; W * H];
    for frame in 0..STEPS {
        let mut c = background.clone();
        let t = TAU * frame as f32 / STEPS as f32;
        rings(&mut c, t, false);
        sphere(&mut c, &mono, t);
        rings(&mut c, t, true);
        sword(&mut c);
        for (old, new) in previous.iter_mut().zip(&mut c.0) {
            if *old == *new {
                *new = 127;
            } else {
                *old = *new;
            }
        }
        gif.write_frame(&Frame {
            width: W as u16,
            height: H as u16,
            delay: 8,
            dispose: gif::DisposalMethod::Keep,
            transparent: Some(127),
            buffer: Cow::Owned(c.0),
            ..Frame::default()
        })?;
    }
    Ok(())
}
