//! Themes. A theme has six colors (the theme editor slots); every other
//! color in the UI is derived from them in [`Palette`].

use crate::canvas::{rgb, with_alpha, Color};

/// 0xRRGGBB
pub type Rgb = u32;

pub const SLOT_MONTH: usize = 0;
pub const SLOT_TEXT: usize = 1;
pub const SLOT_GRID: usize = 2;
pub const SLOT_FRONT: usize = 3;
pub const SLOT_MIDDLE: usize = 4;
pub const SLOT_BACK: usize = 5;

pub const SLOT_NAMES: [&str; 6] = [
    "Month label",
    "Text and icons",
    "Grid color",
    "Front BG",
    "Middle BG",
    "Back BG",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub id: u32,
    pub name: String,
    /// Month label, text and icons, grid, front BG, middle BG, back BG.
    pub colors: [Rgb; 6],
}

/// The built-in themes, in list order. "Development Gray" is the mockup.
pub fn default_themes() -> Vec<Theme> {
    let t = |id: u32, name: &str, colors: [Rgb; 6]| Theme {
        id,
        name: name.to_string(),
        colors,
    };
    vec![
        t(
            1,
            "Development Gray",
            [0x000000, 0x000000, 0x000000, 0xB3B3B3, 0x949494, 0x5B5B5B],
        ),
        t(
            2,
            "Light Mode V1",
            [0x1B1E23, 0x1B1E23, 0x9AA3AF, 0xF7F8FA, 0xE3E6EB, 0xCDD2DA],
        ),
        t(
            3,
            "Dark Mode V1",
            [0xE4E5E7, 0xE4E5E7, 0x4A4D55, 0x1B1C20, 0x2A2C31, 0x0E0F11],
        ),
        t(
            4,
            "Vampire",
            [0xE0313F, 0xF0E2E2, 0x6B1D24, 0x1C0A0C, 0x3A1015, 0x0C0405],
        ),
        t(
            5,
            "Razer Green",
            [0x44D62C, 0x44D62C, 0x1F5F16, 0x111111, 0x1D1D1D, 0x000000],
        ),
        t(
            6,
            "Purple Rain",
            [0xD9B8FF, 0xEFE4FF, 0x6B4A99, 0x2A1842, 0x3D2560, 0x150B22],
        ),
        t(
            7,
            "AMOLED Black",
            [0xFFFFFF, 0xE6E6E6, 0x3A3A3A, 0x000000, 0x121212, 0x000000],
        ),
        t(
            8,
            "Discord-y",
            [0xFFFFFF, 0xDBDEE1, 0x4E5058, 0x313338, 0x2B2D31, 0x1E1F22],
        ),
        t(
            9,
            "Gameboy Color",
            [0x0F380F, 0x0F380F, 0x306230, 0x9BBC0F, 0x8BAC0F, 0x306230],
        ),
    ]
}

/// Mixes `a` toward `b` by `t` (0..=1).
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let x = ((a >> shift) & 0xFF) as f32;
        let y = ((b >> shift) & 0xFF) as f32;
        ((x + (y - x) * t).round() as u32).min(255) << shift
    };
    ch(16) | ch(8) | ch(0)
}

/// True when 25% darker would change no channel by more than 4 levels.
fn front_is_black(c: Rgb) -> bool {
    [16, 8, 0].iter().all(|s| (c >> s) & 0xFF < 0x14)
}

/// Relative luminance (0..=1), sRGB approximation.
pub fn luminance(c: Rgb) -> f32 {
    let r = ((c >> 16) & 0xFF) as f32 / 255.0;
    let g = ((c >> 8) & 0xFF) as f32 / 255.0;
    let b = (c & 0xFF) as f32 / 255.0;
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Parses "#RRGGBB", "RRGGBB" or "#RGB".
pub fn parse_hex(s: &str) -> Option<Rgb> {
    let h = s.trim().trim_start_matches('#');
    let valid = h.chars().all(|c| c.is_ascii_hexdigit());
    match (h.len(), valid) {
        (6, true) => u32::from_str_radix(h, 16).ok(),
        (3, true) => {
            let v = u32::from_str_radix(h, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xF, (v >> 4) & 0xF, v & 0xF);
            Some((r * 17) << 16 | (g * 17) << 8 | (b * 17))
        }
        _ => None,
    }
}

pub fn hex(c: Rgb) -> String {
    format!("#{:06X}", c & 0xFF_FFFF)
}

/// Every color the UI draws with.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub month: Color,
    pub text: Color,
    pub grid: Color,
    pub front: Color,
    pub middle: Color,
    pub back: Color,
    /// Weekend cells ("Shade weekends"): the front background 25% darker, or
    /// 25% lighter when it is near black (AMOLED) and darker would not show.
    pub weekend: Color,
    /// Alternate timeline rows, the active habit row.
    pub stripe: Color,
    /// Clock, placeholders, "add new" buttons.
    pub muted: Color,
    pub hover: Color,
    /// Shade over days before today.
    pub past: Color,
    pub shadow: Color,
    /// Color of an event with no type and no own color.
    pub event: Color,
    /// Fill of the "delete" crosses.
    pub delete: Color,
    /// Check marks drawn on filled check boxes.
    pub on_text: Color,
}

pub const DEFAULT_EVENT_COLOR: Rgb = 0xB88C8C;

impl Palette {
    pub fn new(t: &Theme) -> Palette {
        let c = t.colors;
        let front = c[SLOT_FRONT];
        let text = c[SLOT_TEXT];
        Palette {
            month: rgb(c[SLOT_MONTH]),
            text: rgb(text),
            grid: rgb(c[SLOT_GRID]),
            front: rgb(front),
            middle: rgb(c[SLOT_MIDDLE]),
            back: rgb(c[SLOT_BACK]),
            weekend: rgb(if front_is_black(front) {
                mix(front, 0xFFFFFF, 0.25)
            } else {
                mix(front, 0x000000, 0.25)
            }),
            stripe: rgb(mix(front, text, 0.15)),
            muted: rgb(mix(front, text, 0.15)),
            hover: with_alpha(text, 0x1C),
            past: with_alpha(c[SLOT_BACK], 0x4D),
            shadow: with_alpha(0x000000, 0x94),
            event: rgb(DEFAULT_EVENT_COLOR),
            delete: rgb(0xA66565),
            on_text: rgb(front),
        }
    }

    /// Text color that reads well on `bg`.
    pub fn text_on(&self, bg: Rgb) -> Color {
        if luminance(bg) > 0.45 {
            rgb(0x000000)
        } else {
            rgb(0xFFFFFF)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mockup_colors_come_out_of_development_gray() {
        let p = Palette::new(&default_themes()[0]);
        assert_eq!(p.stripe & 0xFF_FFFF, 0x989898);
        // 25% darker than the B3B3B3 background.
        assert_eq!(p.weekend & 0xFF_FFFF, 0x868686);
        assert_eq!(p.muted & 0xFF_FFFF, 0x989898);
        assert_eq!(p.front & 0xFF_FFFF, 0xB3B3B3);
        assert_eq!(p.past >> 24, 0x4D);
        let t = default_themes();
        // Light Mode: F7F8FA 25% darker. AMOLED Black: 25% lighter.
        assert_eq!(Palette::new(&t[1]).weekend & 0xFF_FFFF, 0xB9BABC);
        assert_eq!(Palette::new(&t[6]).weekend & 0xFF_FFFF, 0x404040);
    }

    #[test]
    fn nine_unique_themes() {
        let t = default_themes();
        assert_eq!(t.len(), 9);
        let mut ids: Vec<u32> = t.iter().map(|t| t.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), 9);
        // Text must contrast with the front background in every theme.
        for th in &t {
            let d = (luminance(th.colors[SLOT_TEXT]) - luminance(th.colors[SLOT_FRONT])).abs();
            assert!(d > 0.35, "{} contrast {d}", th.name);
        }
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(parse_hex("#B88C8C"), Some(0xB88C8C));
        assert_eq!(parse_hex("b88c8c"), Some(0xB88C8C));
        assert_eq!(parse_hex("#fff"), Some(0xFFFFFF));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("zzzzzz"), None);
        assert_eq!(parse_hex("+12345"), None);
        assert_eq!(hex(0xB88C8C), "#B88C8C");
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
    }
}
