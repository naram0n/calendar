//! Platform-neutral input events, plus pure helpers that decode Win32
//! message parameters (kept here so they are unit-tested on every host).

use crate::date::Date;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Enter,
    Escape,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Tab,
    F5,
    /// A letter or digit key (upper case), used with Ctrl for shortcuts.
    Char(char),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Resize {
        w: usize,
        h: usize,
    },
    MouseMove {
        x: f32,
        y: f32,
    },
    MouseDown {
        x: f32,
        y: f32,
        button: Button,
        double: bool,
    },
    MouseUp {
        x: f32,
        y: f32,
        button: Button,
    },
    /// Positive notches scroll up (away from the user).
    Wheel {
        x: f32,
        y: f32,
        notches: f32,
    },
    MouseLeave,
    CaptureLost,
    Key {
        key: Key,
        mods: Mods,
    },
    Char(char),
    Paste(String),
    /// Periodic clock update: local date, minutes after midnight, and a
    /// monotonic millisecond counter.
    Tick {
        today: Date,
        minute: u16,
        ms: u64,
    },
    /// Animation frame (sent about 60 times a second while
    /// `App::wants_frames` is true).
    Frame {
        ms: u64,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    IBeam,
    SizeNS,
    Move,
}

/// What the platform must do after an input event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub repaint: bool,
    /// Repaint only this area (x0, y0, x1, y1 in pixels); used when only the
    /// title ticker moved. Ignored when `repaint` is set.
    pub repaint_rect: Option<(i32, i32, i32, i32)>,
    /// `Some(true)`: capture the mouse; `Some(false)`: release it.
    pub capture: Option<bool>,
}

/// Signed client coordinates from a mouse message `lParam`
/// (`GET_X_LPARAM` / `GET_Y_LPARAM`).
pub fn lparam_point(lparam: isize) -> (i32, i32) {
    let x = (lparam & 0xFFFF) as u16 as i16 as i32;
    let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

/// Client size from a `WM_SIZE` `lParam`.
pub fn lparam_size(lparam: isize) -> (usize, usize) {
    (
        (lparam & 0xFFFF) as usize,
        ((lparam >> 16) & 0xFFFF) as usize,
    )
}

/// Wheel notches from a `WM_MOUSEWHEEL` `wParam` (120 units per notch).
pub fn wheel_notches(wparam: usize) -> f32 {
    ((wparam >> 16) & 0xFFFF) as u16 as i16 as f32 / 120.0
}

/// Maps a Win32 virtual-key code to a [`Key`].
pub fn vk_to_key(vk: usize) -> Option<Key> {
    Some(match vk {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x1B => Key::Escape,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x23 => Key::End,
        0x24 => Key::Home,
        0x25 => Key::Left,
        0x26 => Key::Up,
        0x27 => Key::Right,
        0x28 => Key::Down,
        0x2E => Key::Delete,
        0x74 => Key::F5,
        0x30..=0x39 | 0x41..=0x5A => Key::Char(vk as u8 as char),
        _ => return None,
    })
}

/// Joins UTF-16 code units from `WM_CHAR` into chars (handles surrogate
/// pairs, drops unpaired surrogates).
#[derive(Default, Debug)]
pub struct Utf16Decoder {
    high: Option<u16>,
}

impl Utf16Decoder {
    pub fn push(&mut self, unit: u16) -> Option<char> {
        match unit {
            0xD800..=0xDBFF => {
                self.high = Some(unit);
                None
            }
            0xDC00..=0xDFFF => {
                let high = self.high.take()?;
                let c = 0x10000 + (((high as u32) - 0xD800) << 10) + ((unit as u32) - 0xDC00);
                char::from_u32(c)
            }
            _ => {
                self.high = None;
                char::from_u32(unit as u32)
            }
        }
    }
}

/// Reads a NUL-terminated UTF-16 buffer (clipboard text) into a String.
pub fn utf16_until_nul(units: &[u16]) -> String {
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_points() {
        assert_eq!(lparam_point(0x0020_0010), (16, 32));
        // Negative coordinates (mouse captured outside the window).
        let neg = ((0xFFFEu32 as isize) << 16) | 0xFFFF;
        assert_eq!(lparam_point(neg), (-1, -2));
        assert_eq!(lparam_size(0x0438_0780), (1920, 1080));
    }

    #[test]
    fn decode_wheel() {
        assert_eq!(wheel_notches(120 << 16), 1.0);
        assert_eq!(wheel_notches((0xFF88usize) << 16), -1.0);
        assert_eq!(wheel_notches(0x0078_0008), 1.0); // MK_CONTROL bit in low word
    }

    #[test]
    fn keys() {
        assert_eq!(vk_to_key(0x25), Some(Key::Left));
        assert_eq!(vk_to_key(0x56), Some(Key::Char('V')));
        assert_eq!(vk_to_key(0x10), None);
    }

    #[test]
    fn utf16() {
        let mut d = Utf16Decoder::default();
        assert_eq!(d.push('a' as u16), Some('a'));
        assert_eq!(d.push(0xD83D), None);
        assert_eq!(d.push(0xDE00), Some('\u{1F600}'));
        assert_eq!(d.push(0xDE00), None);
        assert_eq!(utf16_until_nul(&[72, 105, 0, 99]), "Hi");
        assert_eq!(utf16_until_nul(&[72, 105]), "Hi");
    }
}
