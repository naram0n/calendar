//! Year View: a year-at-a-glance and day-timeline calendar.
//!
//! The crate has no dependencies. All drawing is done in software into a
//! 32-bit pixel buffer (`canvas`), so the same code renders on every
//! platform; the Win32 backend (`win32`) only opens the window, forwards
//! input and copies the buffer to the screen.

pub mod app;
pub mod canvas;
pub mod date;
pub mod font;
pub mod holidays;
pub mod icons;
pub mod input;
pub mod layout;
pub mod raster;
pub mod store;
pub mod text;
pub mod textedit;
pub mod theme;

#[cfg(any(windows, feature = "win32-check"))]
pub mod win32;

/// The Optician Sans font (SIL Open Font License 1.1), used for all text,
/// as a ready-made outline table (see `font`).
pub static FONT_DATA: &[u8] = include_bytes!("../assets/font.bin");
