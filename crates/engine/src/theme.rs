//! Adjust authored colors by their role before shaping text. Images and
//! transparent areas retain their original pixels.
use crate::css::{Color, Computed};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageTheme {
    #[default]
    Original,
    Light,
    Dark,
}

impl PageTheme {
    fn color(self, color: Color, range: (f32, f32)) -> Color {
        if self == Self::Original || color[3] == 0 {
            return color;
        }
        let [r, g, b, a] = color;
        let [r, g, b] = [r, g, b].map(f32::from);
        let y = 0.213 * r + 0.715 * g + 0.072 * b;
        let target = if y < range.0 {
            range.0 + (range.0 - y) * 0.28
        } else if y > range.1 {
            range.1 - (y - range.1) * 0.28
        } else {
            y
        };
        let channel = |v: f32| (target + v - y).round().clamp(0., 255.) as u8;
        [channel(r), channel(g), channel(b), a]
    }

    pub(crate) fn apply(self, style: &mut Computed) {
        let (text, surface, edge) = match self {
            Self::Original => return,
            Self::Light => ((18., 70.), (199., 255.), (65., 172.)),
            Self::Dark => ((178., 240.), (19., 75.), (88., 178.)),
        };
        style.font.color = self.color(style.font.color, text);
        style.background = self.color(style.background, surface);
        style.border_color = style.border_color.map(|c| self.color(c, edge));
    }
}
