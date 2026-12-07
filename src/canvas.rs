//! A 32-bit software framebuffer (0x00RRGGBB, the Win32 DIB layout) with
//! clipped, anti-aliased drawing.

use crate::raster::{Path, Rasterizer};

/// 0xAARRGGBB. Alpha 0xFF is opaque.
pub type Color = u32;

pub const fn rgb(c: u32) -> Color {
    0xFF00_0000 | (c & 0x00FF_FFFF)
}

pub const fn with_alpha(c: Color, a: u8) -> Color {
    ((a as u32) << 24) | (c & 0x00FF_FFFF)
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub const fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect { x0, y0, x1, y1 }
    }
    pub fn xywh(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(x, y, x + w, y + h)
    }
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn cx(&self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }
    pub fn cy(&self) -> f32 {
        (self.y0 + self.y1) / 2.0
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(self.x0 + d, self.y0 + d, self.x1 - d, self.y1 - d)
    }
    pub fn expand(&self, d: f32) -> Rect {
        self.inset(-d)
    }
    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        Rect::new(
            self.x0.max(o.x0),
            self.y0.max(o.y0),
            self.x1.min(o.x1),
            self.y1.min(o.y1),
        )
    }
}

/// Blends `src` over `dst` with alpha `a` (0..=255). Output keeps the
/// 0x00RRGGBB layout.
#[inline]
pub fn blend(dst: u32, src: u32, a: u32) -> u32 {
    if a >= 255 {
        return src & 0x00FF_FFFF;
    }
    if a == 0 {
        return dst;
    }
    let ia = 255 - a;
    let mut rb = (src & 0x00FF_00FF) * a + (dst & 0x00FF_00FF) * ia + 0x0080_0080;
    rb = ((rb + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
    let mut g = (src & 0x0000_FF00) * a + (dst & 0x0000_FF00) * ia + 0x0000_8000;
    g = ((g + ((g >> 8) & 0x0000_FF00)) >> 8) & 0x0000_FF00;
    rb | g
}

#[derive(Clone, Copy)]
struct IClip {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
    clip: IClip,
    /// Outer bound of all drawing (the whole canvas unless a partial redraw
    /// set a smaller one); clips never reach outside it.
    limit: IClip,
    ras: Rasterizer,
    mask: Vec<u8>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        let mut c = Canvas {
            w: 0,
            h: 0,
            px: Vec::new(),
            clip: IClip {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            },
            limit: IClip {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            },
            ras: Rasterizer::new(),
            mask: Vec::new(),
        };
        c.resize(w, h);
        c
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        // Guard against absurd sizes (16384 x 16384 max).
        let w = w.min(16384);
        let h = h.min(16384);
        self.w = w;
        self.h = h;
        self.px.clear();
        self.px.resize(w * h, 0);
        self.set_limit(None);
    }

    /// Bounds all drawing to `r` (None: the whole canvas), for redrawing
    /// one area of the last frame.
    pub fn set_limit(&mut self, r: Option<Rect>) {
        self.limit = IClip {
            x0: 0,
            y0: 0,
            x1: self.w as i32,
            y1: self.h as i32,
        };
        if let Some(r) = r {
            self.set_clip(r);
            self.limit = self.clip;
        }
        self.reset_clip();
    }

    /// Bottom edge of the drawing bound (see `set_limit`).
    pub fn limit_bottom(&self) -> f32 {
        self.limit.y1 as f32
    }

    pub fn reset_clip(&mut self) {
        self.clip = self.limit;
    }

    /// Restricts drawing to `r` (rounded to whole pixels) inside the canvas.
    pub fn set_clip(&mut self, r: Rect) {
        let m = self.limit;
        let x0 = (r.x0.round() as i32).clamp(m.x0, m.x1);
        let y0 = (r.y0.round() as i32).clamp(m.y0, m.y1);
        let x1 = (r.x1.round() as i32).clamp(x0, m.x1);
        let y1 = (r.y1.round() as i32).clamp(y0, m.y1);
        self.clip = IClip { x0, y0, x1, y1 };
    }

    pub fn clear(&mut self, color: Color) {
        let c = color & 0x00FF_FFFF;
        let m = self.limit;
        for y in m.y0 as usize..m.y1 as usize {
            self.px[y * self.w + m.x0 as usize..y * self.w + m.x1 as usize].fill(c);
        }
    }

    /// Fills a rectangle whose edges are rounded to whole pixels (crisp).
    pub fn fill_rect(&mut self, r: Rect, color: Color) {
        let x0 = (r.x0.round() as i32).max(self.clip.x0);
        let y0 = (r.y0.round() as i32).max(self.clip.y0);
        let x1 = (r.x1.round() as i32).min(self.clip.x1);
        let y1 = (r.y1.round() as i32).min(self.clip.y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let a = color >> 24;
        if a == 0 {
            return;
        }
        let (x0, x1) = (x0 as usize, x1 as usize);
        for y in y0 as usize..y1 as usize {
            let row = &mut self.px[y * self.w + x0..y * self.w + x1];
            if a >= 255 {
                row.fill(color & 0x00FF_FFFF);
            } else {
                for p in row {
                    *p = blend(*p, color, a);
                }
            }
        }
    }

    /// Draws a border of `width` pixels inside `r`.
    pub fn stroke_rect(&mut self, r: Rect, width: f32, color: Color) {
        let w = width.max(1.0);
        self.fill_rect(Rect::new(r.x0, r.y0, r.x1, r.y0 + w), color);
        self.fill_rect(Rect::new(r.x0, r.y1 - w, r.x1, r.y1), color);
        self.fill_rect(Rect::new(r.x0, r.y0 + w, r.x0 + w, r.y1 - w), color);
        self.fill_rect(Rect::new(r.x1 - w, r.y0 + w, r.x1, r.y1 - w), color);
    }

    /// Fills a path with anti-aliasing.
    pub fn fill_path(&mut self, path: &Path, color: Color) {
        let Some((bx0, by0, bx1, by1)) = path.bounds() else {
            return;
        };
        if !(bx0.is_finite() && by0.is_finite() && bx1.is_finite() && by1.is_finite()) {
            return;
        }
        let x0 = (bx0.floor().max(-1e6) as i32).max(self.clip.x0);
        let y0 = (by0.floor().max(-1e6) as i32).max(self.clip.y0);
        let x1 = (bx1.ceil().min(1e6) as i32).min(self.clip.x1);
        let y1 = (by1.ceil().min(1e6) as i32).min(self.clip.y1);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        self.ras.reset(w, h);
        self.ras.add_path(path, x0 as f32, y0 as f32);
        let mut mask = std::mem::take(&mut self.mask);
        self.ras.coverage(&mut mask);
        self.blit_mask(&mask, w, h, x0, y0, color);
        self.mask = mask;
    }

    /// Blends an 8-bit coverage mask at (x, y), clipped.
    pub fn blit_mask(&mut self, mask: &[u8], mw: usize, mh: usize, x: i32, y: i32, color: Color) {
        let ca = color >> 24;
        if ca == 0 || mw == 0 || mh == 0 || mask.len() < mw * mh {
            return;
        }
        let sx0 = (self.clip.x0 - x).max(0);
        let sy0 = (self.clip.y0 - y).max(0);
        let sx1 = (self.clip.x1 - x).min(mw as i32);
        let sy1 = (self.clip.y1 - y).min(mh as i32);
        if sx1 <= sx0 || sy1 <= sy0 {
            return;
        }
        for sy in sy0..sy1 {
            let dy = (y + sy) as usize;
            let mrow = &mask[sy as usize * mw..];
            let drow = dy * self.w;
            for sx in sx0..sx1 {
                let m = mrow[sx as usize] as u32;
                if m == 0 {
                    continue;
                }
                let a = if ca >= 255 { m } else { (m * ca + 127) / 255 };
                let idx = drow + (x + sx) as usize;
                self.px[idx] = blend(self.px[idx], color, a);
            }
        }
    }

    /// Fills a rounded rectangle.
    pub fn fill_round_rect(&mut self, r: Rect, radius: f32, color: Color) {
        let mut p = Path::new();
        p.round_rect(r.x0, r.y0, r.x1, r.y1, radius, false);
        self.fill_path(&p, color);
    }

    /// Draws a rounded-rectangle outline of `width`, centered on the edge of `r`.
    pub fn stroke_round_rect(&mut self, r: Rect, radius: f32, width: f32, color: Color) {
        let hw = width / 2.0;
        let mut p = Path::new();
        p.round_rect(
            r.x0 - hw,
            r.y0 - hw,
            r.x1 + hw,
            r.y1 + hw,
            radius + hw,
            false,
        );
        p.round_rect(
            r.x0 + hw,
            r.y0 + hw,
            r.x1 - hw,
            r.y1 - hw,
            (radius - hw).max(0.0),
            true,
        );
        self.fill_path(&p, color);
    }

    /// Dashed rounded-rectangle outline (the "add new" buttons).
    pub fn stroke_dashed_round_rect(
        &mut self,
        r: Rect,
        radius: f32,
        width: f32,
        dash: f32,
        gap: f32,
        color: Color,
    ) {
        let mut outline = Path::new();
        outline.round_rect(r.x0, r.y0, r.x1, r.y1, radius, false);
        let Some(pts) = outline.contours().next().map(|c| c.to_vec()) else {
            return;
        };
        let dash = dash.max(1.0);
        let gap = gap.max(1.0);
        let mut out = Path::new();
        let n = pts.len();
        let mut on = true;
        let mut left = dash;
        let mut cur: Vec<crate::raster::Pt> = vec![pts[0]];
        for i in 0..n {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            let len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
            let mut t0 = 0.0;
            while len > 0.0 && (len - t0) > left {
                t0 += left;
                let p =
                    crate::raster::pt(a.x + (b.x - a.x) * t0 / len, a.y + (b.y - a.y) * t0 / len);
                if on {
                    cur.push(p);
                    out.stroke_polyline(&cur, false, width);
                }
                cur.clear();
                cur.push(p);
                on = !on;
                left = if on { dash } else { gap };
            }
            left -= len - t0;
            if on {
                cur.push(b);
            }
        }
        if on && cur.len() > 1 {
            out.stroke_polyline(&cur, false, width);
        }
        self.fill_path(&out, color);
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        let mut p = Path::new();
        p.circle(cx, cy, r);
        self.fill_path(&p, color);
    }

    /// Reads a pixel as 0x00RRGGBB (tests and snapshots).
    pub fn pixel(&self, x: usize, y: usize) -> u32 {
        if x < self.w && y < self.h {
            self.px[y * self.w + x]
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_math() {
        assert_eq!(blend(0x000000, 0xFFFFFF, 255), 0xFFFFFF);
        assert_eq!(blend(0x123456, 0xFFFFFF, 0), 0x123456);
        let mid = blend(0x000000, 0xFFFFFF, 128);
        assert_eq!(mid, 0x808080);
        assert_eq!(blend(0xFFFFFF, 0xFFFFFF, 77), 0xFFFFFF);
        assert_eq!(blend(0x000000, 0x000000, 200), 0x000000);
    }

    #[test]
    fn rect_fill_and_clip() {
        let mut c = Canvas::new(10, 10);
        c.clear(rgb(0x000000));
        c.set_clip(Rect::new(2.0, 2.0, 8.0, 8.0));
        c.fill_rect(Rect::new(-5.0, -5.0, 50.0, 50.0), rgb(0xFFFFFF));
        assert_eq!(c.pixel(1, 1), 0);
        assert_eq!(c.pixel(2, 2), 0xFFFFFF);
        assert_eq!(c.pixel(7, 7), 0xFFFFFF);
        assert_eq!(c.pixel(8, 8), 0);
        c.reset_clip();
        c.fill_circle(5.0, 5.0, 100.0, rgb(0x00FF00));
        assert_eq!(c.pixel(0, 0), 0x00FF00);
        c.fill_rect(Rect::new(0.0, 0.0, 10.0, 10.0), with_alpha(0xFF0000, 0));
        assert_eq!(c.pixel(0, 0), 0x00FF00);
    }

    #[test]
    fn zero_and_huge_sizes() {
        let mut c = Canvas::new(0, 0);
        c.fill_rect(Rect::new(0.0, 0.0, 10.0, 10.0), rgb(0xFFFFFF));
        c.fill_circle(5.0, 5.0, 5.0, rgb(0xFFFFFF));
        c.resize(3, 2);
        assert_eq!(c.px.len(), 6);
        c.fill_round_rect(Rect::new(-1e9, -1e9, 1e9, 1e9), 4.0, rgb(0x0000FF));
        assert!(c.px.iter().all(|&p| p == 0x0000FF));
    }
}
