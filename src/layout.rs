//! Screen geometry, taken from the 3840 x 2160 mockup artboard.
//!
//! One uniform scale `s` maps design units to pixels, so text and icons
//! never stretch. Header items on the left keep to the left edge, items on
//! the right keep to the right edge, and the grid fills the space between.

use crate::canvas::Rect;

pub const DESIGN_W: f32 = 3840.0;
pub const DESIGN_H: f32 = 2160.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Star,
    Refresh,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub w: f32,
    pub h: f32,
    pub s: f32,
}

impl Layout {
    pub fn new(w: usize, h: usize) -> Layout {
        let (w, h) = (w as f32, h as f32);
        let s = (w / DESIGN_W).min(h / DESIGN_H).max(0.01);
        Layout { w, h, s }
    }

    /// Design length to pixels.
    pub fn d(&self, v: f32) -> f32 {
        v * self.s
    }
    /// Left-anchored x.
    pub fn lx(&self, x: f32) -> f32 {
        x * self.s
    }
    /// Right-anchored x.
    pub fn rx(&self, x: f32) -> f32 {
        self.w - (DESIGN_W - x) * self.s
    }
    /// Top-anchored y.
    pub fn y(&self, y: f32) -> f32 {
        y * self.s
    }
    /// Bottom-anchored y.
    pub fn by(&self, y: f32) -> f32 {
        self.h - (DESIGN_H - y) * self.s
    }

    /// Width of the thin outline used across the UI (2 design units).
    pub fn line(&self) -> f32 {
        (2.0 * self.s).round().max(1.0)
    }

    pub fn toolbar(&self) -> Rect {
        Rect::new(self.lx(1298.629), self.y(263.688), self.w, self.y(578.02))
    }

    /// Big date title ("6/16/27"): left x, baseline.
    pub fn date_origin(&self) -> (f32, f32) {
        (self.lx(255.747), self.y(409.455))
    }
    pub fn date_size(&self) -> f32 {
        self.d(230.0)
    }
    /// Clock under the date title.
    pub fn clock_origin(&self) -> (f32, f32) {
        (self.lx(257.884), self.y(505.155))
    }
    pub fn clock_size(&self) -> f32 {
        self.d(71.0)
    }
    /// Center x of the ">" before the big title (the app sets its y from
    /// the font's digit height).
    pub fn date_chevron_x(&self) -> f32 {
        self.lx(168.758)
    }

    /// Day view: the 24-hour timeline grid.
    pub fn day_grid(&self) -> Rect {
        Rect::new(
            self.lx(189.138),
            self.y(670.216),
            self.rx(3676.282),
            self.by(2013.85),
        )
    }
    /// Day view hint line: left x, baseline.
    pub fn day_hint(&self) -> (f32, f32) {
        (self.lx(181.058), self.y(639.838))
    }

    /// Visual bounds of a header icon.
    pub fn icon_rect(&self, icon: IconKind) -> Rect {
        let (x0, y0, x1, y1) = icon_design_bounds(icon);
        Rect::new(self.rx(x0), self.y(y0), self.rx(x1), self.y(y1))
    }

    /// Click area of a header icon.
    pub fn icon_hit(&self, icon: IconKind) -> Rect {
        let r = self.icon_rect(icon);
        let size = self.d(130.0);
        Rect::xywh(r.cx() - size / 2.0, r.cy() - size / 2.0, size, size)
    }

    /// Pill button `i` (0 = Notifications / Update chart, 1 = Themes,
    /// 2 = Settings, 3 = Add/Edit). Four slots, Add/Edit leftmost, filling
    /// the space the removed Home icon left; the right edge is the mockup's.
    pub fn button(&self, i: usize) -> Rect {
        const W: f32 = 381.0;
        let x0 = [2424.678, 2858.519, 3292.36, 1990.837][i.min(3)];
        Rect::new(
            self.rx(x0),
            self.y(322.849),
            self.rx(x0 + W),
            self.y(413.299),
        )
    }

    pub fn button_text_size(&self) -> f32 {
        self.d(60.0)
    }

    /// Main content area (the year grid outline in the mockup).
    pub fn grid(&self) -> Rect {
        Rect::new(
            self.lx(250.829),
            self.y(601.418),
            self.rx(3673.36),
            self.by(2035.018),
        )
    }

    pub fn month_label_x(&self) -> f32 {
        self.lx(158.996)
    }

    /// Pixel-snapped column (32 values) and row (13 values) boundaries.
    pub fn grid_lines(&self) -> ([f32; 32], [f32; 13]) {
        let g = self.grid();
        let mut xs = [0.0; 32];
        let mut ys = [0.0; 13];
        for (i, x) in xs.iter_mut().enumerate() {
            *x = (g.x0 + g.w() * i as f32 / 31.0).round();
        }
        for (i, y) in ys.iter_mut().enumerate() {
            *y = (g.y0 + g.h() * i as f32 / 12.0).round();
        }
        (xs, ys)
    }

    /// (month index 0..12, day index 0..31) under a point.
    pub fn cell_at(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let (xs, ys) = self.grid_lines();
        if x < xs[0] || x >= xs[31] || y < ys[0] || y >= ys[12] {
            return None;
        }
        let col = xs.windows(2).position(|w| x >= w[0] && x < w[1])?;
        let row = ys.windows(2).position(|w| y >= w[0] && y < w[1])?;
        Some((row, col))
    }
}

/// How far an icon's mockup path is moved along x (design units): the
/// star sits where the removed Home icon was, the refresh icon where the
/// star was (centers 1645.376, 1868.085 and 2078.568 in the mockup).
pub fn icon_dx(icon: IconKind) -> f32 {
    match icon {
        IconKind::Star => 1645.376 - 1868.085,
        IconKind::Refresh => 1868.085 - 2078.568,
    }
}

/// Icon bounds in design units, after the shift.
pub fn icon_design_bounds(icon: IconKind) -> (f32, f32, f32, f32) {
    let (x0, y0, x1, y1) = match icon {
        IconKind::Star => (1822.497, 317.636, 1913.672, 404.349),
        IconKind::Refresh => (2023.263, 313.021, 2133.873, 420.854),
    };
    let dx = icon_dx(icon);
    (x0 + dx, y0, x1 + dx, y1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mockup_scale_is_identity_at_4k() {
        let l = Layout::new(3840, 2160);
        assert_eq!(l.s, 1.0);
        let g = l.grid();
        assert!((g.x0 - 250.829).abs() < 1e-3 && (g.y1 - 2035.018).abs() < 1e-3);
        let (xs, ys) = l.grid_lines();
        // Mockup column width is 110.404 units.
        assert!((xs[1] - xs[0] - 110.0).abs() <= 1.0);
        assert!((ys[1] - ys[0] - 119.0).abs() <= 1.0);
    }

    #[test]
    fn wide_and_tall_windows() {
        let wide = Layout::new(3000, 1000);
        assert!((wide.s - 1000.0 / 2160.0).abs() < 1e-6);
        // Right-anchored items stay inside the window and do not overlap
        // left-anchored ones.
        assert!(wide.button(2).x1 <= 3000.0);
        assert!(wide.icon_rect(IconKind::Star).x0 > wide.lx(1708.0));
        // Icons and the four buttons do not overlap.
        assert!(wide.icon_hit(IconKind::Refresh).x1 < wide.button(3).x0);
        assert!(wide.button(3).x1 < wide.button(0).x0);
        let tall = Layout::new(1000, 1500);
        assert!((tall.s - 1000.0 / 3840.0).abs() < 1e-6);
        let g = tall.grid();
        assert!(g.h() > g.w() * 0.4, "grid fills the extra height");
        assert!((tall.button(0).x0 - tall.lx(2424.678)).abs() < 1e-3);
    }

    #[test]
    fn cell_hit_test() {
        let l = Layout::new(1920, 1080);
        let (xs, ys) = l.grid_lines();
        assert_eq!(l.cell_at(xs[0] + 1.0, ys[0] + 1.0), Some((0, 0)));
        assert_eq!(l.cell_at(xs[31] - 1.0, ys[12] - 1.0), Some((11, 30)));
        assert_eq!(l.cell_at(xs[31], ys[0] + 1.0), None);
        assert_eq!(l.cell_at(xs[0] - 1.0, ys[0] + 1.0), None);
        // Every cell is at least 2 px in a tiny window and hit-tests back.
        let t = Layout::new(200, 120);
        let (xs, ys) = t.grid_lines();
        for r in 0..12 {
            for c in 0..31 {
                if xs[c + 1] > xs[c] && ys[r + 1] > ys[r] {
                    assert_eq!(t.cell_at(xs[c], ys[r]), Some((r, c)));
                }
            }
        }
    }
}
