//! Text measurement and drawing with a glyph bitmap cache.

use std::collections::HashMap;

use crate::canvas::{Canvas, Color, Rect};
use crate::font::{Font, OutlineSink};
use crate::raster::{Path, Rasterizer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

struct Glyph {
    left: i32,
    top: i32,
    w: usize,
    h: usize,
    mask: Vec<u8>,
}

/// Number of horizontal sub-pixel positions cached per glyph.
const SUBPIXEL: f32 = 4.0;
const CACHE_LIMIT: usize = 6000;

pub struct Text {
    font: Font,
    cache: HashMap<u64, Option<Glyph>>,
    ras: Rasterizer,
}

struct PathSink<'a> {
    path: &'a mut Path,
    scale: f32,
    dx: f32,
}

impl OutlineSink for PathSink<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(x * self.scale + self.dx, -y * self.scale);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(x * self.scale + self.dx, -y * self.scale);
    }
    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let s = self.scale;
        self.path.cubic_to(
            x1 * s + self.dx,
            -y1 * s,
            x2 * s + self.dx,
            -y2 * s,
            x * s + self.dx,
            -y * s,
        );
    }
    fn close(&mut self) {
        self.path.close();
    }
}

struct RotSink<'a> {
    path: &'a mut Path,
    sc: f32,
    pen: f32,
    x: f32,
    y: f32,
    sin: f32,
    cos: f32,
}

impl RotSink<'_> {
    fn map(&self, fx: f32, fy: f32) -> (f32, f32) {
        let lx = self.pen + fx * self.sc;
        let ly = -fy * self.sc;
        (
            self.x + lx * self.cos - ly * self.sin,
            self.y + lx * self.sin + ly * self.cos,
        )
    }
}

impl OutlineSink for RotSink<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (a, b) = self.map(x, y);
        self.path.move_to(a, b);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (a, b) = self.map(x, y);
        self.path.line_to(a, b);
    }
    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a1, b1) = self.map(x1, y1);
        let (a2, b2) = self.map(x2, y2);
        let (a, b) = self.map(x, y);
        self.path.cubic_to(a1, b1, a2, b2, a, b);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

impl Text {
    pub fn new(font: Font) -> Text {
        Text {
            font,
            cache: HashMap::new(),
            ras: Rasterizer::new(),
        }
    }

    pub fn font(&self) -> &Font {
        &self.font
    }

    fn scale(&self, size: f32) -> f32 {
        size / self.font.units_per_em
    }

    /// Advance width of `s` at `size` pixels.
    pub fn width(&self, s: &str, size: f32) -> f32 {
        let sc = self.scale(size);
        s.chars()
            .map(|c| self.font.advance(self.font.glyph_or_notdef(c)) * sc)
            .sum()
    }

    /// Height of capital letters in pixels.
    pub fn cap(&self, size: f32) -> f32 {
        self.font.cap_height * self.scale(size)
    }

    /// Largest size not above `size` at which `s` fits in `max_w`.
    pub fn fit(&self, s: &str, size: f32, max_w: f32) -> f32 {
        let w = self.width(s, size);
        if w <= max_w || w <= 0.0 {
            size
        } else {
            (size * max_w / w).max(1.0)
        }
    }

    /// Cuts `s` and adds "..." so it fits in `max_w`.
    pub fn ellipsize(&self, s: &str, size: f32, max_w: f32) -> String {
        if self.width(s, size) <= max_w {
            return s.to_string();
        }
        let dots = self.width("...", size);
        let mut out = String::new();
        let mut w = 0.0;
        let sc = self.scale(size);
        for c in s.chars() {
            let cw = self.font.advance(self.font.glyph_or_notdef(c)) * sc;
            if w + cw + dots > max_w {
                break;
            }
            w += cw;
            out.push(c);
        }
        let trimmed = out.trim_end().len();
        out.truncate(trimmed);
        if dots <= max_w {
            out.push_str("...");
        }
        out
    }

    /// X offset of the caret placed before char `index`.
    pub fn caret_x(&self, s: &str, index: usize, size: f32) -> f32 {
        let sc = self.scale(size);
        s.chars()
            .take(index)
            .map(|c| self.font.advance(self.font.glyph_or_notdef(c)) * sc)
            .sum()
    }

    /// Char index nearest to x offset `dx`.
    pub fn index_at(&self, s: &str, size: f32, dx: f32) -> usize {
        let sc = self.scale(size);
        let mut x = 0.0;
        for (i, c) in s.chars().enumerate() {
            let cw = self.font.advance(self.font.glyph_or_notdef(c)) * sc;
            if dx < x + cw / 2.0 {
                return i;
            }
            x += cw;
        }
        s.chars().count()
    }

    fn glyph(&mut self, gid: u16, size_q: u32, sub: u32) -> Option<&Glyph> {
        let key = gid as u64 | ((sub as u64) << 16) | ((size_q as u64) << 24);
        if !self.cache.contains_key(&key) {
            if self.cache.len() >= CACHE_LIMIT {
                self.cache.clear();
            }
            let g = self.render_glyph(gid, size_q as f32 / 4.0, sub as f32 / SUBPIXEL);
            self.cache.insert(key, g);
        }
        self.cache.get(&key).and_then(|g| g.as_ref())
    }

    fn render_glyph(&mut self, gid: u16, size: f32, dx: f32) -> Option<Glyph> {
        let mut path = Path::new();
        let scale = self.scale(size);
        let mut sink = PathSink {
            path: &mut path,
            scale,
            dx,
        };
        if self.font.outline(gid, &mut sink).is_err() {
            return None;
        }
        path.close();
        let (x0, y0, x1, y1) = path.bounds()?;
        let left = x0.floor() as i32;
        let top = y0.floor() as i32;
        let w = (x1.ceil() as i32 - left).max(0) as usize;
        let h = (y1.ceil() as i32 - top).max(0) as usize;
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return None;
        }
        self.ras.reset(w, h);
        self.ras.add_path(&path, left as f32, top as f32);
        let mut mask = Vec::new();
        self.ras.coverage(&mut mask);
        Some(Glyph {
            left,
            top,
            w,
            h,
            mask,
        })
    }

    /// Draws `s` with its left edge at `x` and baseline at `baseline`.
    /// Returns the advance width.
    pub fn draw(
        &mut self,
        c: &mut Canvas,
        s: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
    ) -> f32 {
        if !(size.is_finite() && x.is_finite() && baseline.is_finite()) || size < 1.0 {
            return 0.0;
        }
        let size = size.min(2000.0);
        let size_q = (size * 4.0).round() as u32;
        let sc = self.scale(size);
        let by = baseline.round() as i32;
        let mut pen = x;
        for ch in s.chars() {
            let gid = self.font.glyph_or_notdef(ch);
            let adv = self.font.advance(gid) * sc;
            let ix = pen.floor();
            let sub = (((pen - ix) * SUBPIXEL).floor() as u32).min(SUBPIXEL as u32 - 1);
            if pen > -1e6 && pen < 1e6 {
                let ixi = ix as i32;
                if let Some(g) = self.glyph(gid, size_q, sub) {
                    c.blit_mask(&g.mask, g.w, g.h, ixi + g.left, by + g.top, color);
                }
            }
            pen += adv;
        }
        pen - x
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_aligned(
        &mut self,
        c: &mut Canvas,
        s: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: Color,
        align: Align,
    ) -> f32 {
        let w = self.width(s, size);
        let x = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        self.draw(c, s, x, baseline, size, color);
        x
    }

    /// Draws `s` rotated by `angle` radians about (x, baseline). Uses the
    /// outlines directly (no cache): for a few short labels only.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_rotated(
        &mut self,
        c: &mut Canvas,
        s: &str,
        x: f32,
        baseline: f32,
        size: f32,
        angle: f32,
        color: Color,
    ) {
        if !(size.is_finite() && x.is_finite() && baseline.is_finite() && angle.is_finite())
            || size < 1.0
        {
            return;
        }
        let sc = self.scale(size.min(2000.0));
        let (sin, cos) = angle.sin_cos();
        let mut path = Path::new();
        let mut pen = 0.0;
        for ch in s.chars() {
            let gid = self.font.glyph_or_notdef(ch);
            let mut sink = RotSink {
                path: &mut path,
                sc,
                pen,
                x,
                y: baseline,
                sin,
                cos,
            };
            let _ = self.font.outline(gid, &mut sink);
            path.close();
            pen += self.font.advance(gid) * sc;
        }
        c.fill_path(&path, color);
    }

    /// Splits `s` into lines no wider than `max_w` (words longer than a
    /// line are cut).
    pub fn wrap(&self, s: &str, size: f32, max_w: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut cur = String::new();
        for word in s.split_whitespace() {
            let candidate = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            if self.width(&candidate, size) <= max_w {
                cur = candidate;
                continue;
            }
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            if self.width(word, size) <= max_w {
                cur = word.to_string();
            } else {
                lines.push(self.ellipsize(word, size, max_w));
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        lines
    }

    /// Draws `s` centered in `r` (capital letters centered vertically).
    pub fn draw_centered(&mut self, c: &mut Canvas, s: &str, r: Rect, size: f32, color: Color) {
        let baseline = r.cy() + self.cap(size) / 2.0;
        self.draw_aligned(c, s, r.cx(), baseline, size, color, Align::Center);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::rgb;

    fn text() -> Text {
        Text::new(Font::parse(crate::FONT_DATA).unwrap())
    }

    #[test]
    fn measure_and_fit() {
        let t = text();
        assert!((t.width("2027", 230.0) - 509.45).abs() < 0.01);
        assert!((t.cap(36.0) - 18.0).abs() < 0.01);
        let s = t.fit("Notifications", 60.0, 382.0);
        assert!(s < 60.0 && t.width("Notifications", s) <= 382.01);
        assert_eq!(t.fit("Themes", 60.0, 382.0), 60.0);
    }

    #[test]
    fn ellipsize_and_caret() {
        let t = text();
        let e = t.ellipsize("A very long event title that does not fit", 20.0, 120.0);
        assert!(e.ends_with("..."));
        assert!(t.width(&e, 20.0) <= 120.0);
        assert_eq!(t.ellipsize("Short", 20.0, 500.0), "Short");
        assert_eq!(t.ellipsize("Short", 20.0, 1.0), "");
        assert_eq!(t.caret_x("AB", 0, 10.0), 0.0);
        let w = t.width("AB", 10.0);
        assert!((t.caret_x("AB", 2, 10.0) - w).abs() < 1e-4);
        assert_eq!(t.index_at("AB", 10.0, -5.0), 0);
        assert_eq!(t.index_at("AB", 10.0, 1000.0), 2);
    }

    #[test]
    fn draws_ink_inside_bounds() {
        let mut t = text();
        let mut c = Canvas::new(200, 60);
        c.clear(rgb(0xFFFFFF));
        let adv = t.draw(&mut c, "2027", 10.0, 45.0, 40.0, rgb(0x000000));
        assert!((adv - t.width("2027", 40.0)).abs() < 1e-3);
        let dark = c.px.iter().filter(|&&p| p != 0xFFFFFF).count();
        assert!(dark > 100, "text drew {dark} pixels");
        // Nothing above the cap line or below the baseline (digits have no descenders).
        for y in 0..60usize {
            for x in 0..200usize {
                if c.pixel(x, y) != 0xFFFFFF {
                    assert!((24..=46).contains(&y), "ink at ({x},{y})");
                }
            }
        }
        // Off-canvas text and odd sizes must not panic.
        t.draw(&mut c, "Hello", -500.0, -500.0, 30.0, rgb(0));
        t.draw(&mut c, "Hello", 1e9, 1e9, 30.0, rgb(0));
        t.draw(&mut c, "Hello", 0.0, 10.0, f32::NAN, rgb(0));
        t.draw(&mut c, "\u{1F600}<>$", 0.0, 50.0, 30.0, rgb(0));
        // Rotated text draws ink near its origin.
        let mut r = Canvas::new(200, 100);
        r.clear(rgb(0xFFFFFF));
        t.draw_rotated(&mut r, "16", 50.0, 60.0, 40.0, -0.1, rgb(0));
        assert!(r.px.iter().any(|&p| p != 0xFFFFFF));
        t.draw_rotated(&mut r, "16", f32::NAN, 60.0, 40.0, -0.1, rgb(0));
    }

    #[test]
    fn wraps_words() {
        let t = text();
        let lines = t.wrap("10005 Wall Street New York, NY", 20.0, 120.0);
        assert!(lines.len() >= 2);
        for l in &lines {
            assert!(t.width(l, 20.0) <= 120.0);
        }
        assert!(t.wrap("", 20.0, 100.0).is_empty());
        let long = t.wrap("Supercalifragilisticexpialidocious", 20.0, 60.0);
        assert_eq!(long.len(), 1);
        assert!(long[0].ends_with("..."));
    }
}
