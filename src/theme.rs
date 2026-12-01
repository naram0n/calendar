//! Color themes. "Gray" matches the mockup.

use crate::canvas::{rgb, with_alpha, Color};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    /// Top band behind the header.
    pub backdrop: Color,
    /// Toolbar strip behind the icons and buttons.
    pub toolbar: Color,
    /// Main surface (year grid, day view).
    pub surface: Color,
    /// Weekend cells.
    pub weekend: Color,
    /// Text, icons and outlines.
    pub ink: Color,
    /// Day counter next to the year (mockup color in "Gray").
    pub muted: Color,
    /// Secondary text with good contrast (times, hour labels, hints).
    pub ink2: Color,
    /// Grid lines.
    pub line: Color,
    /// Light lines (half hours).
    pub faint: Color,
    pub hover: Color,
    pub selected: Color,
    /// Badge behind today's number.
    pub today_bg: Color,
    pub today_fg: Color,
    pub event_bg: Color,
    pub event_fg: Color,
    pub panel: Color,
    pub accent: Color,
}

pub const THEMES: [Theme; 3] = [
    Theme {
        id: "gray",
        name: "Gray",
        backdrop: rgb(0x5B5B5B),
        toolbar: rgb(0x949494),
        surface: rgb(0xB3B3B3),
        weekend: rgb(0x989898),
        ink: rgb(0x000000),
        muted: rgb(0x989898),
        ink2: rgb(0x3F3F3F),
        line: rgb(0x000000),
        faint: rgb(0x9E9E9E),
        hover: with_alpha(0xFFFFFF, 0x3C),
        selected: rgb(0xE2E2E2),
        today_bg: rgb(0x000000),
        today_fg: rgb(0xFFFFFF),
        event_bg: rgb(0xD6D6D6),
        event_fg: rgb(0x000000),
        panel: rgb(0xC4C4C4),
        accent: rgb(0x000000),
    },
    Theme {
        id: "light",
        name: "Light",
        backdrop: rgb(0xCDD2DA),
        toolbar: rgb(0xE3E6EB),
        surface: rgb(0xF7F8FA),
        weekend: rgb(0xE6E9EE),
        ink: rgb(0x1B1E23),
        muted: rgb(0x8E96A1),
        ink2: rgb(0x58606C),
        line: rgb(0x9AA3AF),
        faint: rgb(0xDDE1E7),
        hover: with_alpha(0x2F6FDE, 0x1C),
        selected: rgb(0xCFDFFB),
        today_bg: rgb(0x2F6FDE),
        today_fg: rgb(0xFFFFFF),
        event_bg: rgb(0xDCE7FC),
        event_fg: rgb(0x1B1E23),
        panel: rgb(0xFFFFFF),
        accent: rgb(0x2F6FDE),
    },
    Theme {
        id: "dark",
        name: "Dark",
        backdrop: rgb(0x0E0F11),
        toolbar: rgb(0x2A2C31),
        surface: rgb(0x1B1C20),
        weekend: rgb(0x24262B),
        ink: rgb(0xE4E5E7),
        muted: rgb(0x737880),
        ink2: rgb(0xA4A8AF),
        line: rgb(0x43464D),
        faint: rgb(0x2B2D32),
        hover: with_alpha(0xFFFFFF, 0x14),
        selected: rgb(0x33415A),
        today_bg: rgb(0xE4E5E7),
        today_fg: rgb(0x1B1C20),
        event_bg: rgb(0x2C3A52),
        event_fg: rgb(0xE4E5E7),
        panel: rgb(0x26282D),
        accent: rgb(0x8AB4F8),
    },
];

pub fn theme_index(id: &str) -> usize {
    THEMES.iter().position(|t| t.id == id).unwrap_or(0)
}
