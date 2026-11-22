//! Bitmap fonts from the original's resource pack: a white glyph sheet plus a
//! table of 16-byte glyph records (see MECHANICS.md, "Fonts").

use egui::{Color32, Painter, Pos2, Rect, TextureHandle, Vec2};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub advance: f32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub xoff: f32,
    pub yoff: f32,
}

pub struct BitmapFont {
    pub tex: TextureHandle,
    pub glyphs: HashMap<char, Glyph>,
    pub sheet: Vec2,
    /// Distance from the top of a line to the bottom of the tallest glyph.
    pub line_height: f32,
}

/// How text is set off from the background.
#[derive(Clone, Copy, PartialEq)]
pub enum Edge {
    None,
    /// Black outline with a drop shadow, as on every 4000 page.
    Shadow,
}

impl BitmapFont {
    pub fn parse(tex: TextureHandle, metrics: &[u8]) -> BitmapFont {
        let mut glyphs = HashMap::new();
        let mut line_height: f32 = 0.0;
        let rd = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        for rec in metrics.chunks_exact(16) {
            let code = rd(rec, 0);
            let ch = char::from_u32((code & 0xff) as u32).unwrap_or('?');
            let g = Glyph {
                advance: rd(rec, 2) as f32,
                x: rd(rec, 4) as f32,
                y: rd(rec, 6) as f32,
                w: rd(rec, 8) as f32,
                h: rd(rec, 10) as f32,
                xoff: rd(rec, 12) as i16 as f32,
                yoff: rd(rec, 14) as i16 as f32,
            };
            if ch != ' ' {
                line_height = line_height.max(g.yoff + g.h);
            }
            glyphs.insert(ch, g);
        }
        let size = tex.size();
        BitmapFont { tex, glyphs, sheet: Vec2::new(size[0] as f32, size[1] as f32), line_height }
    }

    fn glyph(&self, c: char) -> Option<&Glyph> {
        self.glyphs
            .get(&c)
            .or_else(|| self.glyphs.get(&c.to_ascii_uppercase()))
            .or_else(|| self.glyphs.get(&c.to_ascii_lowercase()))
    }

    pub fn width(&self, text: &str) -> f32 {
        text.chars().map(|c| self.glyph(c).map(|g| g.advance).unwrap_or(8.0)).sum()
    }

    fn pass(&self, p: &Painter, map: &dyn Fn(Pos2) -> Pos2, scale: f32, text: &str, at: Pos2, color: Color32) {
        let mut x = at.x;
        for c in text.chars() {
            if let Some(g) = self.glyph(c) {
                if g.w > 0.0 && g.h > 0.0 {
                    let min = map(Pos2::new(x + g.xoff, at.y + g.yoff));
                    let rect = Rect::from_min_size(min, Vec2::new(g.w, g.h) * scale);
                    let uv = Rect::from_min_max(
                        Pos2::new(g.x / self.sheet.x, g.y / self.sheet.y),
                        Pos2::new((g.x + g.w) / self.sheet.x, (g.y + g.h) / self.sheet.y),
                    );
                    p.image(self.tex.id(), rect, uv, color);
                }
                x += g.advance;
            } else {
                x += 8.0;
            }
        }
    }

    /// Draws `text` with its line top at `at` (screen units, mapped by `map`).
    pub fn draw(
        &self,
        p: &Painter,
        map: &dyn Fn(Pos2) -> Pos2,
        scale: f32,
        text: &str,
        at: Pos2,
        color: Color32,
        edge: Edge,
    ) {
        if edge == Edge::Shadow {
            let black = Color32::from_black_alpha(255);
            for (dx, dy) in [(3.0, 3.0), (2.0, 2.0)] {
                self.pass(p, map, scale, text, at + Vec2::new(dx, dy), black);
            }
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)] {
                self.pass(p, map, scale, text, at + Vec2::new(dx, dy), black);
            }
        }
        self.pass(p, map, scale, text, at, color);
    }
}
