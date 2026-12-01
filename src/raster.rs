//! Anti-aliased polygon rasterizer and path helpers.
//!
//! The rasterizer uses signed-area accumulation (the same method as
//! `font-rs`). Each edge adds its signed coverage to a buffer; a running sum
//! along each row gives the winding coverage of every pixel. Coverage is
//! `min(1, |sum|)`, so contours with opposite direction cut holes and
//! contours with the same direction merge.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

pub const fn pt(x: f32, y: f32) -> Pt {
    Pt { x, y }
}

/// A set of closed polygons in device pixels.
#[derive(Default, Clone, Debug)]
pub struct Path {
    pts: Vec<Pt>,
    /// (start, end) index ranges of finished contours.
    contours: Vec<(usize, usize)>,
    open_start: Option<usize>,
}

impl Path {
    pub fn new() -> Path {
        Path::default()
    }

    pub fn is_empty(&self) -> bool {
        self.pts.is_empty()
    }

    pub fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.open_start = Some(self.pts.len());
        self.pts.push(pt(x, y));
    }

    pub fn line_to(&mut self, x: f32, y: f32) {
        if self.open_start.is_none() {
            self.move_to(x, y);
            return;
        }
        self.pts.push(pt(x, y));
    }

    pub fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p0 = match self.pts.last() {
            Some(&p) if self.open_start.is_some() => p,
            _ => {
                self.move_to(x, y);
                return;
            }
        };
        // Segment count from the second differences (flatness bound).
        let ddx = (p0.x - 2.0 * x1 + x2).abs().max((x1 - 2.0 * x2 + x).abs());
        let ddy = (p0.y - 2.0 * y1 + y2).abs().max((y1 - 2.0 * y2 + y).abs());
        let dd = (ddx * ddx + ddy * ddy).sqrt();
        let n = ((0.75 * dd / 0.15).sqrt().ceil() as usize).clamp(1, 64);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let mt = 1.0 - t;
            let a = mt * mt * mt;
            let b = 3.0 * mt * mt * t;
            let c = 3.0 * mt * t * t;
            let d = t * t * t;
            self.pts.push(pt(
                a * p0.x + b * x1 + c * x2 + d * x,
                a * p0.y + b * y1 + c * y2 + d * y,
            ));
        }
    }

    /// Closes the current contour (the closing edge is implicit).
    pub fn close(&mut self) {
        if let Some(start) = self.open_start.take() {
            let end = self.pts.len();
            if end - start >= 3 {
                self.contours.push((start, end));
            } else {
                self.pts.truncate(start);
            }
        }
    }

    /// Adds a closed polygon.
    pub fn polygon(&mut self, points: &[Pt]) {
        if points.len() < 3 {
            return;
        }
        self.move_to(points[0].x, points[0].y);
        for p in &points[1..] {
            self.line_to(p.x, p.y);
        }
        self.close();
    }

    pub fn contours(&self) -> impl Iterator<Item = &[Pt]> {
        self.contours.iter().map(move |&(s, e)| &self.pts[s..e])
    }

    /// Bounding box (min x, min y, max x, max y) of closed contours.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let mut it = self.contours().flatten();
        let first = it.next()?;
        let mut b = (first.x, first.y, first.x, first.y);
        for p in it {
            b.0 = b.0.min(p.x);
            b.1 = b.1.min(p.y);
            b.2 = b.2.max(p.x);
            b.3 = b.3.max(p.y);
        }
        Some(b)
    }

    /// Rounded rectangle. `reverse` flips the winding (use it to cut a hole).
    pub fn round_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, reverse: bool) {
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let r = r.max(0.0).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        let mut pts = Vec::with_capacity(40);
        // Corner centers, clockwise in screen space starting top-left.
        let corners = [
            (x0 + r, y0 + r, 180.0f32),
            (x1 - r, y0 + r, 270.0),
            (x1 - r, y1 - r, 0.0),
            (x0 + r, y1 - r, 90.0),
        ];
        let steps = if r < 1.0 {
            1
        } else {
            ((r.sqrt() * 2.5) as usize).clamp(3, 16)
        };
        for (cx, cy, start) in corners {
            for k in 0..=steps {
                let a = (start + 90.0 * k as f32 / steps as f32).to_radians();
                pts.push(pt(cx + r * a.cos(), cy + r * a.sin()));
            }
        }
        if reverse {
            pts.reverse();
        }
        self.polygon(&pts);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32) {
        if r <= 0.0 {
            return;
        }
        let n = ((r * 2.0).sqrt() * 4.0).clamp(8.0, 64.0) as usize;
        let pts: Vec<Pt> = (0..n)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                pt(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.polygon(&pts);
    }

    /// Adds the outline of every contour of `src` as a stroke of `width`.
    pub fn stroke_of(&mut self, src: &Path, width: f32) {
        for c in src.contours() {
            self.stroke_polyline(c, true, width);
        }
    }

    /// Strokes a polyline with round joins. All pieces get the same winding,
    /// so overlaps merge.
    pub fn stroke_polyline(&mut self, pts: &[Pt], closed: bool, width: f32) {
        let hw = width / 2.0;
        if pts.len() < 2 || hw <= 0.0 {
            return;
        }
        let n = pts.len();
        let seg_count = if closed { n } else { n - 1 };
        for i in 0..seg_count {
            let a = pts[i];
            let b = pts[(i + 1) % n];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-4 {
                continue;
            }
            let nx = -dy / len * hw;
            let ny = dx / len * hw;
            self.positive_polygon(&[
                pt(a.x + nx, a.y + ny),
                pt(b.x + nx, b.y + ny),
                pt(b.x - nx, b.y - ny),
                pt(a.x - nx, a.y - ny),
            ]);
        }
        for (i, p) in pts.iter().enumerate() {
            if closed || (i > 0 && i < n - 1) {
                self.positive_circle(p.x, p.y, hw);
            }
        }
    }

    fn positive_polygon(&mut self, poly: &[Pt]) {
        if signed_area(poly) < 0.0 {
            let mut v = poly.to_vec();
            v.reverse();
            self.polygon(&v);
        } else {
            self.polygon(poly);
        }
    }

    fn positive_circle(&mut self, cx: f32, cy: f32, r: f32) {
        let n = (r.sqrt() * 4.0).clamp(6.0, 24.0) as usize;
        let pts: Vec<Pt> = (0..n)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                pt(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        self.positive_polygon(&pts);
    }
}

pub fn signed_area(poly: &[Pt]) -> f32 {
    let n = poly.len();
    let mut a = 0.0;
    for i in 0..n {
        let p = poly[i];
        let q = poly[(i + 1) % n];
        a += p.x * q.y - q.x * p.y;
    }
    a / 2.0
}

/// Coverage accumulator for one rectangular region.
#[derive(Default)]
pub struct Rasterizer {
    w: usize,
    h: usize,
    stride: usize,
    acc: Vec<f32>,
}

impl Rasterizer {
    pub fn new() -> Rasterizer {
        Rasterizer::default()
    }

    pub fn reset(&mut self, w: usize, h: usize) {
        self.w = w;
        self.h = h;
        self.stride = w + 2;
        self.acc.clear();
        self.acc.resize(self.stride * h, 0.0);
    }

    pub fn width(&self) -> usize {
        self.w
    }

    pub fn height(&self) -> usize {
        self.h
    }

    /// Adds all contours of `path`, offset by (-ox, -oy).
    pub fn add_path(&mut self, path: &Path, ox: f32, oy: f32) {
        for c in path.contours() {
            let n = c.len();
            for i in 0..n {
                let a = c[i];
                let b = c[(i + 1) % n];
                self.line(a.x - ox, a.y - oy, b.x - ox, b.y - oy);
            }
        }
    }

    /// Adds one edge. Coordinates outside the region are clipped correctly.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
            return;
        }
        let w = self.w as f32;
        let h = self.h as f32;
        if y0 == y1 || self.w == 0 || self.h == 0 {
            return;
        }
        if (y0 <= 0.0 && y1 <= 0.0) || (y0 >= h && y1 >= h) {
            return;
        }
        // Clip vertically: rows outside the region get nothing.
        let dxdy = (x1 - x0) / (y1 - y0);
        let (mut ax, mut ay, mut bx, mut by) = (x0, y0, x1, y1);
        if ay < 0.0 {
            ax += (0.0 - ay) * dxdy;
            ay = 0.0;
        } else if ay > h {
            ax += (h - ay) * dxdy;
            ay = h;
        }
        if by < 0.0 {
            bx += (0.0 - by) * dxdy;
            by = 0.0;
        } else if by > h {
            bx += (h - by) * dxdy;
            by = h;
        }
        if ay == by {
            return;
        }
        // Split where the edge crosses x = 0 or x = w, then clamp x. An edge
        // left of the region still covers the whole row to its right; an edge
        // right of the region covers nothing visible.
        let mut ts = [0.0f32, 1.0, 1.0, 1.0];
        let mut n = 1;
        for bound in [0.0, w] {
            if (ax < bound) != (bx < bound) && ax != bx {
                let t = (bound - ax) / (bx - ax);
                if t > 0.0 && t < 1.0 {
                    ts[n] = t;
                    n += 1;
                }
            }
        }
        ts[n] = 1.0;
        n += 1;
        ts[..n].sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for k in 0..n - 1 {
            let (t0, t1) = (ts[k], ts[k + 1]);
            if t1 <= t0 {
                continue;
            }
            let px0 = (ax + (bx - ax) * t0).clamp(0.0, w);
            let py0 = ay + (by - ay) * t0;
            let px1 = (ax + (bx - ax) * t1).clamp(0.0, w);
            let py1 = ay + (by - ay) * t1;
            self.draw(px0, py0, px1, py1);
        }
    }

    /// Edge already inside [0, w] x [0, h].
    fn draw(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        if y0 == y1 {
            return;
        }
        let w = self.w as f32;
        let (dir, ax, ay, bx, by) = if y0 < y1 {
            (1.0f32, x0, y0, x1, y1)
        } else {
            (-1.0f32, x1, y1, x0, y0)
        };
        let ay = ay.max(0.0);
        let dxdy = (bx - ax) / (by - ay);
        let mut x = ax;
        let ystart = ay.floor() as usize;
        let yend = (by.ceil() as usize).min(self.h);
        for y in ystart..yend {
            let row = y * self.stride;
            let dy = ((y + 1) as f32).min(by) - (y as f32).max(ay);
            if dy <= 0.0 {
                continue;
            }
            let xnext = x + dxdy * dy;
            let d = dy * dir;
            let (xa, xb) = if x < xnext { (x, xnext) } else { (xnext, x) };
            let xa = xa.clamp(0.0, w);
            let xb = xb.clamp(0.0, w);
            let xaf = xa.floor();
            let xai = xaf as usize;
            let xbc = xb.ceil();
            let xbi = xbc as usize;
            if xbi <= xai + 1 {
                let xmf = 0.5 * (xa + xb) - xaf;
                self.acc[row + xai] += d - d * xmf;
                self.acc[row + xai + 1] += d * xmf;
            } else {
                let s = (xb - xa).recip();
                let x0f = xa - xaf;
                let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
                let x1f = xb - xbc + 1.0;
                let am = 0.5 * s * x1f * x1f;
                self.acc[row + xai] += d * a0;
                if xbi == xai + 2 {
                    self.acc[row + xai + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - x0f);
                    self.acc[row + xai + 1] += d * (a1 - a0);
                    for xi in xai + 2..xbi - 1 {
                        self.acc[row + xi] += d * s;
                    }
                    let a2 = a1 + (xbi - xai - 3) as f32 * s;
                    self.acc[row + xbi - 1] += d * (1.0 - a2 - am);
                }
                self.acc[row + xbi] += d * am;
            }
            x = xnext;
        }
    }

    /// Writes 8-bit coverage (w * h, row-major) into `out`.
    pub fn coverage(&self, out: &mut Vec<u8>) {
        out.clear();
        out.resize(self.w * self.h, 0);
        for y in 0..self.h {
            let row = y * self.stride;
            let mut acc = 0.0f32;
            let dst = &mut out[y * self.w..(y + 1) * self.w];
            for (x, o) in dst.iter_mut().enumerate() {
                acc += self.acc[row + x];
                let c = acc.abs().min(1.0);
                *o = (c * 255.0 + 0.5) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raster(path: &Path, w: usize, h: usize) -> Vec<u8> {
        let mut r = Rasterizer::new();
        r.reset(w, h);
        r.add_path(path, 0.0, 0.0);
        let mut out = Vec::new();
        r.coverage(&mut out);
        out
    }

    #[test]
    fn full_square() {
        let mut p = Path::new();
        p.polygon(&[pt(2.0, 2.0), pt(6.0, 2.0), pt(6.0, 6.0), pt(2.0, 6.0)]);
        let c = raster(&p, 8, 8);
        for y in 0..8 {
            for x in 0..8 {
                let inside = (2..6).contains(&x) && (2..6).contains(&y);
                assert_eq!(c[y * 8 + x], if inside { 255 } else { 0 }, "({x},{y})");
            }
        }
    }

    #[test]
    fn half_pixel_edges_and_area() {
        let mut p = Path::new();
        p.polygon(&[pt(1.5, 1.0), pt(4.5, 1.0), pt(4.5, 3.0), pt(1.5, 3.0)]);
        let c = raster(&p, 6, 4);
        assert_eq!(c[6 + 1], 128);
        assert_eq!(c[6 + 2], 255);
        assert_eq!(c[6 + 4], 128);
        let total: u32 = c.iter().map(|&v| v as u32).sum();
        // 3 x 2 = 6 pixels of area.
        assert!((total as f32 / 255.0 - 6.0).abs() < 0.05);
    }

    #[test]
    fn triangle_area_and_clipping() {
        // Triangle far bigger than the region; must not panic and must fill.
        let mut p = Path::new();
        p.polygon(&[pt(-50.0, -50.0), pt(100.0, -40.0), pt(-30.0, 90.0)]);
        let c = raster(&p, 10, 10);
        assert!(c.iter().all(|&v| v == 255));
        // Fully outside: nothing.
        let mut q = Path::new();
        q.polygon(&[pt(20.0, 0.0), pt(30.0, 0.0), pt(30.0, 10.0)]);
        assert!(raster(&q, 10, 10).iter().all(|&v| v == 0));
        // Fully left of the region: both clamped edges cancel out.
        let mut l = Path::new();
        l.polygon(&[
            pt(-20.0, 0.0),
            pt(-10.0, 0.0),
            pt(-10.0, 10.0),
            pt(-20.0, 10.0),
        ]);
        assert!(raster(&l, 10, 10).iter().all(|&v| v == 0));
    }

    #[test]
    fn diagonal_triangle_area() {
        let mut p = Path::new();
        p.polygon(&[pt(0.3, 0.2), pt(9.7, 0.2), pt(0.3, 9.6)]);
        let c = raster(&p, 10, 10);
        let total: f32 = c.iter().map(|&v| v as f32 / 255.0).sum();
        let expect = 0.5 * 9.4 * 9.4;
        assert!((total - expect).abs() < 0.2, "{total} vs {expect}");
    }

    #[test]
    fn hole_by_reverse_winding() {
        let mut p = Path::new();
        p.round_rect(0.0, 0.0, 10.0, 10.0, 0.0, false);
        p.round_rect(3.0, 3.0, 7.0, 7.0, 0.0, true);
        let c = raster(&p, 10, 10);
        assert_eq!(c[5 * 10 + 5], 0);
        assert_eq!(c[10 + 1], 255);
    }

    #[test]
    fn stroke_union_has_no_holes() {
        let mut p = Path::new();
        let square = [pt(2.0, 2.0), pt(18.0, 2.0), pt(18.0, 18.0), pt(2.0, 18.0)];
        p.stroke_polyline(&square, true, 2.0);
        let c = raster(&p, 20, 20);
        // On the stroke, including corners.
        for (x, y) in [(2, 10), (10, 2), (17, 10), (10, 17), (2, 2), (17, 17)] {
            assert!(c[y * 20 + x] >= 120, "({x},{y}) = {}", c[y * 20 + x]);
        }
        assert_eq!(c[10 * 20 + 10], 0);
    }

    #[test]
    fn huge_and_nan_input_is_safe() {
        let mut r = Rasterizer::new();
        r.reset(16, 16);
        r.line(f32::NAN, 0.0, 3.0, 5.0);
        r.line(-1e30, -1e30, 1e30, 1e30);
        r.line(1e30, 1e30, -1e30, 3.0);
        let mut out = Vec::new();
        r.coverage(&mut out);
        assert_eq!(out.len(), 256);
        r.reset(0, 0);
        r.line(0.0, 0.0, 5.0, 5.0);
        r.coverage(&mut out);
        assert!(out.is_empty());
    }
}
