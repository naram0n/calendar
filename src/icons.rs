//! Vector icons, using the shapes from the mockup (design units).

use crate::raster::{pt, Path, Pt};

/// Maps a design-space point to pixels.
pub type Map<'a> = &'a dyn Fn(f32, f32) -> (f32, f32);

const CHEVRON: [(f32, f32); 8] = [
    (94.543, 320.042),
    (103.029, 311.557),
    (136.431, 344.959),
    (135.675, 345.715),
    (136.431, 346.471),
    (103.029, 379.873),
    (94.543, 371.387),
    (120.216, 345.715),
];
const CHEVRON_CENTER: (f32, f32) = (115.487, 345.715);

const HOME: [(f32, f32); 17] = [
    (1625.021, 353.032),
    (1645.376, 333.2),
    (1665.73, 353.032),
    (1670.176, 357.365),
    (1675.53, 362.581),
    (1686.084, 372.865),
    (1675.53, 372.865),
    (1675.53, 404.349),
    (1657.647, 404.349),
    (1657.647, 385.229),
    (1633.104, 385.229),
    (1633.104, 404.349),
    (1615.221, 404.349),
    (1615.221, 372.865),
    (1604.667, 372.865),
    (1615.221, 362.581),
    (1620.575, 357.365),
];

const STAR: [(f32, f32); 10] = [
    (1868.084, 317.636),
    (1882.171, 346.18),
    (1913.672, 350.757),
    (1890.878, 372.976),
    (1896.259, 404.349),
    (1868.084, 389.536),
    (1839.91, 404.349),
    (1845.29, 372.976),
    (1822.497, 350.757),
    (1853.997, 346.18),
];

enum Seg {
    M(f32, f32),
    L(f32, f32),
    C(f32, f32, f32, f32, f32, f32),
}
use Seg::{C, L, M};

const REFRESH_A: [Seg; 13] = [
    M(2050.456, 326.693),
    L(2050.456, 313.021),
    L(2063.469, 320.533),
    L(2076.481, 328.046),
    L(2063.469, 335.559),
    L(2050.456, 343.071),
    L(2050.456, 334.812),
    C(2038.72, 340.716, 2030.668, 352.869, 2030.668, 366.904),
    C(2030.668, 386.733, 2046.741, 402.806, 2066.571, 402.806),
    L(2066.571, 410.212),
    C(2042.654, 410.212, 2023.263, 390.821, 2023.263, 366.904),
    C(2023.263, 348.682, 2034.519, 333.087, 2050.456, 326.693),
    L(2050.456, 326.693),
];

const REFRESH_B: [Seg; 13] = [
    M(2090.565, 331.001),
    L(2090.565, 323.596),
    C(2114.482, 323.596, 2133.873, 342.987, 2133.873, 366.904),
    C(2133.873, 384.422, 2123.471, 399.511, 2108.506, 406.332),
    L(2108.506, 420.854),
    L(2095.494, 413.341),
    L(2082.482, 405.829),
    L(2095.494, 398.316),
    L(2108.506, 390.804),
    L(2108.506, 398.009),
    C(2119.243, 391.803, 2126.467, 380.198, 2126.467, 366.904),
    C(2126.467, 347.074, 2110.394, 331.001, 2090.565, 331.001),
    L(2090.565, 331.001),
];

fn add_polygon(path: &mut Path, pts: &[(f32, f32)], map: Map) {
    let v: Vec<Pt> = pts
        .iter()
        .map(|&(x, y)| {
            let (a, b) = map(x, y);
            pt(a, b)
        })
        .collect();
    path.polygon(&v);
}

fn add_segs(path: &mut Path, segs: &[Seg], map: Map) {
    for s in segs {
        match *s {
            M(x, y) => {
                let (a, b) = map(x, y);
                path.move_to(a, b);
            }
            L(x, y) => {
                let (a, b) = map(x, y);
                path.line_to(a, b);
            }
            C(x1, y1, x2, y2, x, y) => {
                let (a1, b1) = map(x1, y1);
                let (a2, b2) = map(x2, y2);
                let (a, b) = map(x, y);
                path.cubic_to(a1, b1, a2, b2, a, b);
            }
        }
    }
    path.close();
}

/// The ">" chevron centered at (cx, cy). `dir` = 1.0 for ">", -1.0 for "<".
pub fn chevron(path: &mut Path, cx: f32, cy: f32, scale: f32, dir: f32) {
    let map = |x: f32, y: f32| {
        (
            cx + (x - CHEVRON_CENTER.0) * scale * dir,
            cy + (y - CHEVRON_CENTER.1) * scale,
        )
    };
    add_polygon(path, &CHEVRON, &map);
}

pub fn home(path: &mut Path, map: Map) {
    add_polygon(path, &HOME, map);
}

pub fn star(path: &mut Path, map: Map) {
    add_polygon(path, &STAR, map);
}

pub fn refresh(path: &mut Path, map: Map) {
    add_segs(path, &REFRESH_A, map);
    add_segs(path, &REFRESH_B, map);
}

/// A five-point star centered at (cx, cy) with outer radius `r`.
pub fn small_star(path: &mut Path, cx: f32, cy: f32, r: f32) {
    let inner = r * 0.45;
    let pts: Vec<Pt> = (0..10)
        .map(|i| {
            let a = (-90.0 + 36.0 * i as f32).to_radians();
            let rr = if i % 2 == 0 { r } else { inner };
            pt(cx + rr * a.cos(), cy + rr * a.sin())
        })
        .collect();
    path.polygon(&pts);
}

/// A check mark inside the square (x, y, size).
pub fn check(path: &mut Path, x: f32, y: f32, size: f32, width: f32) {
    let pts = [
        pt(x + size * 0.2, y + size * 0.52),
        pt(x + size * 0.42, y + size * 0.74),
        pt(x + size * 0.8, y + size * 0.28),
    ];
    path.stroke_polyline(&pts, false, width);
}

/// Chevron rotated by `angle` radians (0 = ">", PI/2 = "v").
pub fn chevron_rotated(path: &mut Path, cx: f32, cy: f32, scale: f32, angle: f32) {
    let (s, c) = angle.sin_cos();
    let map = |x: f32, y: f32| {
        let dx = (x - CHEVRON_CENTER.0) * scale;
        let dy = (y - CHEVRON_CENTER.1) * scale;
        (cx + dx * c - dy * s, cy + dx * s + dy * c)
    };
    add_polygon(path, &CHEVRON, &map);
}

/// The red "delete" cross from the mockup, centered at (cx, cy).
const DELETE_X: [(f32, f32); 12] = [
    (1145.78, 524.84),
    (1156.203, 514.417),
    (1170.511, 528.725),
    (1184.819, 514.417),
    (1195.242, 524.84),
    (1180.934, 539.148),
    (1194.752, 552.966),
    (1184.329, 563.389),
    (1170.511, 549.571),
    (1156.693, 563.389),
    (1146.27, 552.966),
    (1160.088, 539.148),
];
const DELETE_X_CENTER: (f32, f32) = (1170.511, 538.903);

pub fn delete_cross(path: &mut Path, cx: f32, cy: f32, scale: f32) {
    let map = |x: f32, y: f32| {
        (
            cx + (x - DELETE_X_CENTER.0) * scale,
            cy + (y - DELETE_X_CENTER.1) * scale,
        )
    };
    add_polygon(path, &DELETE_X, &map);
}

/// Six-dot drag handle centered at (cx, cy); dot radius 4.13 design units.
pub fn handle_dots(path: &mut Path, cx: f32, cy: f32, scale: f32) {
    for (dx, dy) in [
        (-11.775, -16.05),
        (11.775, -16.05),
        (-11.775, 0.0),
        (11.775, 0.0),
        (-11.775, 16.05),
        (11.775, 16.05),
    ] {
        path.circle(cx + dx * scale, cy + dy * scale, (4.13 * scale).max(0.8));
    }
}

/// Thin "x" (close button) of `size` pixels, stroke `width`.
pub fn close_cross(path: &mut Path, cx: f32, cy: f32, size: f32, width: f32) {
    let h = size / 2.0;
    path.stroke_polyline(&[pt(cx - h, cy - h), pt(cx + h, cy + h)], false, width);
    path.stroke_polyline(&[pt(cx - h, cy + h), pt(cx + h, cy - h)], false, width);
}

/// Pencil (edit) icon centered at (cx, cy). `vertical`: tip down.
pub fn pencil(path: &mut Path, cx: f32, cy: f32, scale: f32, vertical: bool) {
    if vertical {
        // Body, rounded cap, tip (theme editor mockup), centered at 2396.775, 986.3.
        let (ox, oy) = (2396.775, 986.3);
        let m = |x: f32, y: f32| (cx + (x - ox) * scale, cy + (y - oy) * scale);
        add_polygon(
            path,
            &[
                (2387.964, 962.966),
                (2405.585, 962.966),
                (2405.585, 1008.082),
                (2387.964, 1008.082),
            ],
            &m,
        );
        let mut cap = vec![(2387.964, 961.562), (2405.585, 961.562)];
        for k in 0..=8 {
            let a = (k as f32 / 8.0) * std::f32::consts::PI;
            cap.push((2396.775 + 8.81 * a.cos(), 956.573 - 8.81 * a.sin()));
        }
        add_polygon(path, &cap, &m);
        add_polygon(
            path,
            &[
                (2396.775, 1024.864),
                (2387.964, 1009.604),
                (2405.585, 1009.604),
            ],
            &m,
        );
    } else {
        let (ox, oy) = (1098.4, 1808.6);
        let m = |x: f32, y: f32| (cx + (x - ox) * scale, cy + (y - oy) * scale);
        add_polygon(
            path,
            &[
                (1106.69, 1785.832),
                (1119.151, 1798.292),
                (1087.248, 1830.194),
                (1074.788, 1817.734),
            ],
            &m,
        );
        add_polygon(
            path,
            &[
                (1111.211, 1781.312),
                (1117.441, 1778.732),
                (1123.671, 1781.312),
                (1126.251, 1787.542),
                (1123.671, 1793.772),
                (1120.143, 1797.3),
                (1107.683, 1784.839),
            ],
            &m,
        );
        add_polygon(
            path,
            &[
                (1069.152, 1835.831),
                (1071.432, 1827.32),
                (1073.712, 1818.81),
                (1079.943, 1825.04),
                (1086.173, 1831.27),
                (1077.662, 1833.55),
            ],
            &m,
        );
    }
}
