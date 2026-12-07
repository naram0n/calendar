//! Application state and input handling. Platform-neutral: the backend
//! feeds [`Input`] events and blits the frame from [`App::frame`].

mod render;
mod ui;

use std::collections::HashSet;

use crate::canvas::{Canvas, Rect};
use crate::date::{
    format_mdy_long, format_mdy_short, format_time, parse_date, parse_time, Date, MAX_YEAR,
    MIN_YEAR,
};
use crate::font::Font;
use crate::input::{Button, Cursor, Input, Key, Mods, Response};
use crate::layout::{IconKind, Layout};
use crate::store::{clamp_range, move_item, Event, Mark, Store, DAY_MINUTES, MIN_DURATION};
use crate::text::Text;
use crate::textedit::TextEdit;
use crate::theme::{hex, parse_hex, Palette, Rgb};

pub use ui::{Item, Ui};

const TOAST_MS: u64 = 2600;
pub const PANEL_ANIM_MS: u64 = 160;
pub const CARD_ANIM_MS: u64 = 260;
/// Ticker of a title too long to fit: pause at the start, speed in design
/// units per second, gap between the end and the next copy (x text size).
const TICKER_PAUSE_MS: u64 = 1500;
/// Reminders due this many minutes before a start still pop up.
const STARTUP_CATCH_UP_MIN: u16 = 10;
const TICKER_SPEED: f32 = 240.0;
pub const TICKER_GAP: f32 = 0.6;
/// Events shorter than this many minutes show as a small circle.
pub const SHORT_EVENT: u16 = 30;
/// Tilt of today's card, radians (mockup: about -5.8 degrees).
pub const CARD_ANGLE: f32 = -0.1012;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The year with special-type colors, event dots and weekend shade
    /// (star icon). The ">" before the date opens the types menu.
    Home,
    Habit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Year,
    Day,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Notifications,
    Themes,
    ThemeEditor(u32),
    Settings,
    SpecialMenu,
    HabitMenu,
    UpdateChart,
    EventForm(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    Type(u32),
    Habit(u32),
    ThemeSlot(u32, usize),
    Event(u64),
}

/// A text field that can be edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    TypeName(u32),
    HabitName(u32),
    ThemeName(u32),
    Hex(ColorTarget),
    Title(u64),
    Location(u64),
    StartTime(u64),
    EndTime(u64),
    StartDate(u64),
    EndDate(u64),
    NotifyAt(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventPart {
    Body,
    Top,
    Bottom,
    Delete,
    Notify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormCheck {
    AllDay,
    Multiday,
    NoLocation,
    Notify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Types,
    Habits,
    Themes,
}

/// What is under the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Header,
    /// The date title (Home mode, day view).
    Title,
    /// The "Special view" / "Habit chart" title with its chevron.
    MenuTitle,
    Mode(Mode),
    Button(usize),
    Day(Date),
    EmptyCell,
    Timeline,
    Event {
        id: u64,
        part: EventPart,
    },
    PanelBody,
    Row(usize),
    RowHandle(usize),
    RowCheck(usize),
    RowSwatch(usize),
    RowDelete(usize),
    RowRadio(usize),
    RowEdit(usize),
    AddNew,
    EditorDelete,
    EditorName,
    EditorRadio,
    EditorBack,
    EditorSwatch(usize),
    ChartClose,
    ChartMark(Mark),
    Field(Field),
    Check(FormCheck),
    FormType(Option<u32>),
    FormColor,
    PickerSwatch(usize),
    PickerBody,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Create {
        anchor: u16,
        current: u16,
        start_y: f32,
        moved: bool,
    },
    Move {
        id: u64,
        grab: f32,
        duration: u16,
        start_y: f32,
        moved: bool,
    },
    ResizeTop {
        id: u64,
    },
    ResizeBottom {
        id: u64,
    },
    Reorder {
        list: List,
        from: usize,
        to: usize,
        start_y: f32,
        pitch: f32,
        moved: bool,
    },
}

#[derive(Clone, Debug)]
struct Edit {
    field: Field,
    buf: TextEdit,
}

struct Toast {
    text: String,
    until_ms: u64,
}

/// Day view geometry.
#[derive(Clone, Copy, Debug)]
pub struct DayGeom {
    pub grid: Rect,
    pub row_h: f32,
}

/// An event as placed on the day timeline.
#[derive(Clone, Debug)]
pub struct EvBox {
    pub id: u64,
    pub rect: Rect,
    /// Shorter than [`SHORT_EVENT`]: drawn as a circle in `rect`.
    pub circle: bool,
    pub seg: (u16, u16),
    pub color: Rgb,
}

pub const PICKER_COLORS: [Rgb; 16] = [
    0xB88C8C, 0xA66565, 0xE0A458, 0xCED164, 0x6FA66A, 0x3F8F6B, 0x6590A6, 0x344AC2, 0x9C65A6,
    0xCC3FBC, 0xFFFFFF, 0xB3B3B3, 0x949494, 0x5B5B5B, 0x2B2B2B, 0x000000,
];

pub struct App {
    layout: Layout,
    canvas: Canvas,
    text: Text,
    store: Store,
    mode: Mode,
    view: View,
    panel: Option<Panel>,
    panel_ms: u64,
    picker: Option<(ColorTarget, Rect)>,
    edit: Option<Edit>,
    selected: Date,
    today: Date,
    now_min: u16,
    now_ms: u64,
    hover: Hit,
    mouse: Option<(f32, f32)>,
    wheel_acc: f32,
    sel_event: Option<u64>,
    form_new: bool,
    form_dirty: bool,
    drag: Option<Drag>,
    toast: Option<Toast>,
    list_scroll: usize,
    card_ms: u64,
    fired: HashSet<(u64, Date)>,
    /// False until the first notification check since start (or since
    /// notifications were turned on); that check skips stale reminders.
    notify_primed: bool,
    notices: Vec<(String, String)>,
    dirty: bool,
    /// Area to redraw when only the title ticker moved, and the ticker
    /// offset last drawn.
    partial: Option<Rect>,
    ticker_shown: Option<f32>,
}

/// Rounds minutes to the nearest `step`, clamped to the day.
fn snap_round(m: f32, step: f32) -> u16 {
    ((m / step).round() * step).clamp(0.0, DAY_MINUTES as f32) as u16
}

/// Rounds minutes down to `step`, clamped to the day.
fn snap_down(m: f32, step: f32) -> u16 {
    ((m / step).floor() * step).clamp(0.0, DAY_MINUTES as f32) as u16
}

/// Lanes for overlapping time ranges (input sorted by start).
/// Returns (lane, lane count of the overlap group) per range.
pub fn layout_columns(segs: &[(u16, u16)]) -> Vec<(usize, usize)> {
    let mut out = vec![(0usize, 1usize); segs.len()];
    let mut cluster_start = 0;
    let mut cluster_end = 0u16;
    let mut col_ends: Vec<u16> = Vec::new();
    for (i, &(s, e)) in segs.iter().enumerate() {
        if i > cluster_start && s >= cluster_end {
            for slot in &mut out[cluster_start..i] {
                slot.1 = col_ends.len().max(1);
            }
            col_ends.clear();
            cluster_start = i;
            cluster_end = 0;
        }
        let col = match col_ends.iter().position(|&end| end <= s) {
            Some(c) => {
                col_ends[c] = e;
                c
            }
            None => {
                col_ends.push(e);
                col_ends.len() - 1
            }
        };
        out[i].0 = col;
        cluster_end = cluster_end.max(e);
    }
    let n = segs.len();
    for slot in &mut out[cluster_start..n] {
        slot.1 = col_ends.len().max(1);
    }
    out
}

/// "1HR", "30MIN", "1HR 30MIN".
pub fn duration_label(minutes: u16) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m}MIN"),
        (h, 0) => format!("{h}HR"),
        (h, m) => format!("{h}HR {m}MIN"),
    }
}

fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)
}

impl App {
    /// `today` and `minute` are the local date and minutes after midnight.
    pub fn new(store: Store, today: Date, minute: u16, w: usize, h: usize) -> App {
        let font = Font::parse(crate::FONT_DATA).expect("bundled font is valid (tested)");
        let mut app = App {
            layout: Layout::new(w, h),
            canvas: Canvas::new(w, h),
            text: Text::new(font),
            store,
            mode: Mode::Home,
            view: View::Year,
            panel: None,
            panel_ms: 0,
            picker: None,
            edit: None,
            selected: today,
            today,
            now_min: minute.min(DAY_MINUTES - 1),
            now_ms: 0,
            hover: Hit::None,
            mouse: None,
            wheel_acc: 0.0,
            sel_event: None,
            form_new: false,
            form_dirty: false,
            drag: None,
            toast: None,
            list_scroll: 0,
            card_ms: 0,
            fired: HashSet::new(),
            notify_primed: false,
            notices: Vec::new(),
            dirty: true,
            partial: None,
            ticker_shown: None,
        };
        app.seed_holidays();
        app
    }

    /// Adds the built-in holidays of this year, next year and the selected
    /// year (each once), and saves if that changed anything.
    fn seed_holidays(&mut self) {
        let mut changed = false;
        for y in [self.today.year, self.today.year + 1, self.selected.year] {
            if (MIN_YEAR..=MAX_YEAR).contains(&y) {
                changed |= self.store.seed_year(y);
            }
        }
        if changed {
            self.persist();
        }
    }

    // ----- read access (backend, tests, snapshots) -----

    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn view(&self) -> View {
        self.view
    }
    pub fn panel(&self) -> Option<Panel> {
        self.panel
    }
    pub fn picker_open(&self) -> bool {
        self.picker.is_some()
    }
    pub fn selected(&self) -> Date {
        self.selected
    }
    pub fn store(&self) -> &Store {
        &self.store
    }
    /// Mutable data access for tests and tools. Call [`App::invalidate`] after.
    pub fn store_mut(&mut self) -> &mut Store {
        &mut self.store
    }
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn selected_event(&self) -> Option<u64> {
        self.sel_event
    }
    pub fn is_editing(&self) -> bool {
        self.edit.is_some()
    }
    pub fn editing_field(&self) -> Option<Field> {
        self.edit.as_ref().map(|e| e.field)
    }
    pub fn toast_text(&self) -> Option<&str> {
        self.toast.as_ref().map(|t| t.text.as_str())
    }
    pub fn palette(&self) -> Palette {
        Palette::new(self.store.active_theme())
    }
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// The backend calls this with a monotonic millisecond clock before each
    /// input, so animations start at the right time.
    pub fn set_now_ms(&mut self, ms: u64) {
        self.now_ms = ms;
    }

    /// True while an animation runs (the backend then sends frames).
    pub fn wants_frames(&self) -> bool {
        if self.store.settings.no_animations {
            return false;
        }
        self.anim_running() || self.title_scroll().is_some()
    }

    /// A panel or card animation runs (these need whole frames).
    fn anim_running(&self) -> bool {
        let panel_anim = self.panel.is_some() && self.now_ms < self.panel_ms + PANEL_ANIM_MS;
        let card_anim = self.now_ms < self.card_ms + CARD_ANIM_MS;
        !self.store.settings.no_animations && (panel_anim || card_anim)
    }

    /// Notifications due since the last call: (title, body).
    pub fn take_notifications(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.notices)
    }

    pub fn close_to_tray(&self) -> bool {
        self.store.settings.close_to_tray
    }

    /// The tray icon is needed for "close to tray" and for notifications.
    pub fn tray_wanted(&self) -> bool {
        self.store.settings.close_to_tray || self.store.settings.notifications
    }

    /// Shows a short message at the bottom of the window.
    pub fn show_toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            until_ms: self.now_ms + TOAST_MS,
        });
        self.dirty = true;
    }

    /// Renders if needed and returns the frame (0x00RRGGBB, top-down rows).
    pub fn frame(&mut self) -> (&[u32], usize, usize) {
        if self.canvas.w > 0 && self.canvas.h > 0 {
            if self.dirty || self.anim_running() {
                self.render_frame();
                self.dirty = false;
                self.partial = None;
                self.ticker_shown = self.title_scroll();
            } else if let Some(r) = self.partial.take() {
                // Only the ticker moved: redraw its strip of the last frame.
                self.canvas.set_limit(Some(r));
                self.render_frame();
                self.canvas.set_limit(None);
                self.ticker_shown = self.title_scroll();
            }
        }
        (&self.canvas.px, self.canvas.w, self.canvas.h)
    }

    pub fn cursor(&self) -> Cursor {
        if let Some(d) = self.drag {
            return match d {
                Drag::ResizeTop { .. } | Drag::ResizeBottom { .. } => Cursor::SizeNS,
                Drag::Move { moved: true, .. } | Drag::Reorder { .. } => Cursor::Move,
                _ => Cursor::Arrow,
            };
        }
        match self.hover {
            Hit::None
            | Hit::Header
            | Hit::PanelBody
            | Hit::EmptyCell
            | Hit::Day(_)
            | Hit::Timeline
            | Hit::PickerBody => Cursor::Arrow,
            Hit::Event {
                part: EventPart::Top | EventPart::Bottom,
                ..
            } => Cursor::SizeNS,
            Hit::Event {
                part: EventPart::Body,
                ..
            } => Cursor::Arrow,
            Hit::RowHandle(_) => Cursor::Move,
            Hit::Field(_) => Cursor::IBeam,
            _ => Cursor::Hand,
        }
    }

    /// Progress (0..=1) of the panel drop-down animation.
    pub fn panel_progress(&self) -> f32 {
        if self.store.settings.no_animations {
            return 1.0;
        }
        ease_out(self.now_ms.saturating_sub(self.panel_ms) as f32 / PANEL_ANIM_MS as f32)
    }

    /// Progress (0..=1) of today's card tilt animation.
    pub fn card_progress(&self) -> f32 {
        if self.store.settings.no_animations {
            return 1.0;
        }
        ease_out(self.now_ms.saturating_sub(self.card_ms) as f32 / CARD_ANIM_MS as f32)
    }

    // ----- day view geometry -----

    pub fn day_geom(&self) -> DayGeom {
        let g = self.layout.day_grid();
        DayGeom {
            grid: g,
            row_h: (g.h() / 24.0).max(0.5),
        }
    }

    pub fn min_to_y(&self, g: &DayGeom, m: f32) -> f32 {
        g.grid.y0 + m * g.row_h / 60.0
    }

    pub fn y_to_min(&self, g: &DayGeom, y: f32) -> f32 {
        ((y - g.grid.y0) * 60.0 / g.row_h).clamp(0.0, DAY_MINUTES as f32)
    }

    /// Events of the selected day placed in lanes, in `events_on` order.
    pub fn event_boxes(&self, g: &DayGeom) -> Vec<EvBox> {
        let l = &self.layout;
        let day = self.selected;
        let evs = self.store.events_on(day);
        let segs: Vec<(u16, u16)> = evs
            .iter()
            .map(|e| e.segment_on(day).unwrap_or((0, 1)))
            .collect();
        let cols = layout_columns(&segs);
        let lanes = cols.iter().map(|c| c.0 + 1).max().unwrap_or(1);
        // Lanes start where the mockup puts them; the space on the left
        // stays free for clicks that add events.
        let lead = l.d(459.7).min(g.grid.w() * 0.2);
        let x0 = g.grid.x0 + lead;
        let avail = (g.grid.w() - lead - l.d(40.0)).max(1.0);
        let (mut lane_w, mut gap) = (l.d(422.0), l.d(84.0));
        if lanes as f32 * (lane_w + gap) - gap > avail {
            gap = l.d(12.0);
            lane_w = ((avail - gap * (lanes - 1) as f32) / lanes as f32).max(1.0);
        }
        let r = l.d(21.4).max(4.0);
        evs.iter()
            .zip(segs)
            .zip(cols)
            .map(|((e, seg), (col, _))| {
                let x = x0 + col as f32 * (lane_w + gap);
                let y0 = self.min_to_y(g, seg.0 as f32);
                let y1 = self.min_to_y(g, seg.1 as f32);
                let circle = seg.1 - seg.0 < SHORT_EVENT;
                let rect = if circle {
                    let cy = (y0 + r).min(g.grid.y1 - r);
                    let cx = x + lane_w / 2.0;
                    Rect::new(cx - r, cy - r, cx + r, cy + r)
                } else {
                    Rect::new(x, y0, x + lane_w, y1.max(y0 + 2.0))
                };
                EvBox {
                    id: e.id,
                    rect,
                    circle,
                    seg,
                    color: self.store.event_color(e),
                }
            })
            .collect()
    }

    // ----- hit testing -----

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if let Some(ui) = self.picker_ui() {
            if let Some(h) = ui.hit(x, y) {
                return h;
            }
        }
        if let Some(ui) = self.panel_ui() {
            if let Some(h) = ui.hit(x, y) {
                return h;
            }
        }
        if let Some(h) = self.hit_header(x, y) {
            return h;
        }
        match self.view {
            View::Year => match self.layout.cell_at(x, y) {
                Some((row, col)) => {
                    match Date::new(self.selected.year, row as u8 + 1, col as u8 + 1) {
                        Some(d) => Hit::Day(d),
                        None => Hit::EmptyCell,
                    }
                }
                None => Hit::None,
            },
            View::Day => self.hit_day(x, y),
        }
    }

    fn title_rect(&self) -> Rect {
        let l = &self.layout;
        let (x, _) = l.date_origin();
        let w = self
            .text
            .width(&self.title_text(), l.date_size())
            .min(self.title_max_w());
        // In the year view the ">" before the title is part of it.
        let x0 = match self.menu_chevron_rect() {
            Some(c) => c.x0,
            None => x - l.d(20.0),
        };
        Rect::new(x0, l.y(240.0), x + w + l.d(20.0), l.y(440.0))
    }

    /// The big header title: the date, or in the habit chart the name of
    /// the habit that "Update chart" marks.
    pub fn title_text(&self) -> String {
        if self.view == View::Year && self.mode == Mode::Habit {
            match self.active_habit().and_then(|h| self.store.habit_index(h)) {
                Some(i) => self.store.habits[i].name.clone(),
                None => "Habit chart".into(),
            }
        } else {
            format_mdy_short(self.selected)
        }
    }

    /// Widest the title may be; a longer one scrolls (or is cut with "...").
    pub fn title_max_w(&self) -> f32 {
        let l = &self.layout;
        l.lx(1250.0) - l.date_origin().0
    }

    /// Strip the title is drawn in; a scrolling title is clipped to it.
    pub fn title_band(&self) -> Rect {
        let l = &self.layout;
        let (x, base) = l.date_origin();
        let size = l.date_size();
        Rect::new(
            x,
            base - size * 1.2,
            x + self.title_max_w(),
            base + size * 0.4,
        )
    }

    /// Ticker offset in px of a title too long to fit; None when it fits
    /// or animations are off (then it is cut with "...").
    pub fn title_scroll(&self) -> Option<f32> {
        let l = &self.layout;
        let size = l.date_size();
        let w = self.text.width(&self.title_text(), size);
        if w <= self.title_max_w() || self.store.settings.no_animations {
            return None;
        }
        let speed = l.d(TICKER_SPEED) / 1000.0;
        let run_ms = ((w + size * TICKER_GAP) / speed) as u64;
        let t = self.now_ms % (TICKER_PAUSE_MS + run_ms.max(1));
        // Whole pixels, so the glyph cache serves every frame.
        Some((t.saturating_sub(TICKER_PAUSE_MS) as f32 * speed).round())
    }

    /// Header buttons shown: 0 Notifications / Update chart, 1 Themes,
    /// 2 Settings, 3 Add/Edit (Home only, drawn leftmost).
    pub fn buttons(&self) -> &'static [usize] {
        match self.mode {
            Mode::Home => &[0, 1, 2, 3],
            Mode::Habit => &[0, 1, 2],
        }
    }

    pub fn button_label(&self, i: usize) -> &'static str {
        match i {
            0 => match self.mode {
                Mode::Home => "Notifications",
                Mode::Habit => "Update chart",
            },
            1 => "Themes",
            2 => "Settings",
            _ => "Add/Edit",
        }
    }

    /// Area of the ">" before the title in the year view; the whole title
    /// opens the types menu (Home) or the habit list (Habit chart).
    pub fn menu_chevron_rect(&self) -> Option<Rect> {
        if self.view != View::Year {
            return None;
        }
        let l = &self.layout;
        // Level with the middle of the digits, measured from the font.
        let cx = l.date_chevron_x();
        let (_, base) = l.date_origin();
        let cy = base - self.text.cap(l.date_size()) / 2.0;
        let s = l.d(110.0);
        Some(Rect::xywh(cx - s / 2.0, cy - s / 2.0, s, s))
    }

    fn hit_header(&self, x: f32, y: f32) -> Option<Hit> {
        let l = &self.layout;
        for (icon, mode) in [
            (IconKind::Star, Mode::Home),
            (IconKind::Refresh, Mode::Habit),
        ] {
            if l.icon_hit(icon).contains(x, y) {
                return Some(Hit::Mode(mode));
            }
        }
        for &i in self.buttons() {
            if l.button(i).contains(x, y) {
                return Some(Hit::Button(i));
            }
        }
        if self.title_rect().contains(x, y) {
            return Some(if self.view == View::Year {
                Hit::MenuTitle
            } else {
                Hit::Title
            });
        }
        let top = match self.view {
            View::Year => l.grid().y0,
            View::Day => l.day_grid().y0,
        };
        (y < top).then_some(Hit::Header)
    }

    /// Delete cross and notification box of an event block.
    pub fn event_parts(&self, b: &EvBox) -> (Option<Rect>, Option<Rect>) {
        let l = &self.layout;
        if b.circle {
            return (None, None);
        }
        let r = b.rect;
        let hit = |cx: f32, cy: f32| {
            let s = l.d(44.0).max(10.0);
            Rect::xywh(cx - s / 2.0, cy - s / 2.0, s, s)
        };
        if self.is_large_block(r) {
            let del = hit(r.x1 - l.d(44.0), r.y0 + l.d(54.0));
            let notify = self
                .large_block_lines(b)
                .1
                .map(|base| {
                    let s = l.d(24.0);
                    let x1 = r.x1 - l.d(32.0);
                    Rect::new(x1 - s, base - s * 0.8, x1, base + s * 0.2)
                })
                .map(|bx| bx.expand(l.d(8.0)));
            (Some(del), notify)
        } else if r.h() >= l.d(46.0) {
            (Some(hit(r.x1 - l.d(48.5), r.y0 + l.d(17.0))), None)
        } else {
            (Some(hit(r.x1 - l.d(46.5), r.cy())), None)
        }
    }

    pub fn is_large_block(&self, r: Rect) -> bool {
        r.h() >= self.layout.d(110.0) && r.w() >= self.layout.d(200.0)
    }

    /// Text lines of a large block: (text, baseline) and the baseline of the
    /// "Notification?" line.
    pub fn large_block_lines(&self, b: &EvBox) -> (Vec<(String, f32)>, Option<f32>) {
        let l = &self.layout;
        let Some(e) = self.store.event(b.id) else {
            return (Vec::new(), None);
        };
        let r = b.rect;
        let size = l.d(31.0);
        let pitch = l.d(37.0);
        let max_w = r.w() - l.d(36.0) - l.d(70.0);
        let mut lines = Vec::new();
        let mut y = r.y0 + l.d(62.0);
        let title = if e.title.is_empty() {
            "Untitled".to_string()
        } else {
            e.title.clone()
        };
        lines.push((self.text.ellipsize(&title, size, max_w), y));
        y += pitch;
        let time = format!("Time : {}", self.time_label(e, b.seg));
        for w in self.text.wrap(&time, size, r.w() - l.d(72.0)) {
            lines.push((w, y));
            y += pitch;
        }
        if !e.location.is_empty() {
            for w in self
                .text
                .wrap(&e.location, size, r.w() - l.d(72.0))
                .into_iter()
                .take(3)
            {
                lines.push((w, y));
                y += pitch;
            }
        }
        y += pitch * 0.6;
        let notify = (y < r.y1 - l.d(12.0)).then_some(y);
        lines.retain(|(_, base)| *base < r.y1 - l.d(8.0));
        (lines, notify)
    }

    /// "All day", "1HR (00:00-01:00)".
    pub fn time_label(&self, e: &Event, seg: (u16, u16)) -> String {
        if seg == (0, DAY_MINUTES) {
            return "All day".to_string();
        }
        let m = self.store.settings.military;
        format!(
            "{} ({}-{})",
            duration_label(seg.1 - seg.0),
            format_time(seg.0, m),
            format_time(seg.1, m)
        ) + if e.is_multiday() { " +" } else { "" }
    }

    fn hit_day(&self, x: f32, y: f32) -> Hit {
        let g = self.day_geom();
        if !g.grid.contains(x, y) {
            return Hit::None;
        }
        let boxes = self.event_boxes(&g);
        let edge = self.layout.d(12.0).max(4.0);
        let ordered = boxes
            .iter()
            .filter(|b| Some(b.id) == self.sel_event)
            .chain(boxes.iter().rev().filter(|b| Some(b.id) != self.sel_event));
        for b in ordered {
            if b.circle {
                let (cx, cy) = (b.rect.cx(), b.rect.cy());
                let r = b.rect.w() / 2.0;
                if (x - cx).powi(2) + (y - cy).powi(2) <= r * r {
                    return Hit::Event {
                        id: b.id,
                        part: EventPart::Body,
                    };
                }
                continue;
            }
            if !b.rect.contains(x, y) {
                continue;
            }
            let (del, notify) = self.event_parts(b);
            if del.is_some_and(|r| r.contains(x, y)) {
                return Hit::Event {
                    id: b.id,
                    part: EventPart::Delete,
                };
            }
            if notify.is_some_and(|r| r.contains(x, y)) {
                return Hit::Event {
                    id: b.id,
                    part: EventPart::Notify,
                };
            }
            let single = self.store.event(b.id).is_some_and(|e| !e.is_multiday());
            let part = if single && b.rect.h() > edge * 3.0 && y < b.rect.y0 + edge {
                EventPart::Top
            } else if single && b.rect.h() > edge * 3.0 && y >= b.rect.y1 - edge {
                EventPart::Bottom
            } else {
                EventPart::Body
            };
            return Hit::Event { id: b.id, part };
        }
        Hit::Timeline
    }

    fn refresh_hover(&mut self) {
        self.hover = match self.mouse {
            Some((x, y)) => self.hit(x, y),
            None => Hit::None,
        };
    }

    // ----- input -----

    pub fn handle(&mut self, input: Input) -> Response {
        let mut r = Response::default();
        match input {
            Input::Resize { w, h } => {
                self.layout = Layout::new(w, h);
                self.canvas.resize(w, h);
                self.picker = None;
                r.repaint = true;
            }
            Input::MouseMove { x, y } => {
                self.mouse = Some((x, y));
                if self.drag.is_some() {
                    self.drag_to(y);
                    r.repaint = true;
                } else {
                    let h = self.hit(x, y);
                    if h != self.hover {
                        self.hover = h;
                        r.repaint = true;
                    }
                }
            }
            Input::MouseDown {
                x,
                y,
                button,
                double,
            } => {
                self.mouse = Some((x, y));
                self.mouse_down(x, y, button, double, &mut r);
                r.repaint = true;
            }
            Input::MouseUp { x, y, .. } => {
                self.mouse = Some((x, y));
                if self.drag.is_some() {
                    self.drag_to(y);
                    self.finish_drag();
                    r.repaint = true;
                }
                r.capture = Some(false);
            }
            Input::CaptureLost => {
                if let Some(drag) = self.drag {
                    // Another window took the mouse: keep a move or resize,
                    // drop an unfinished new event or reorder.
                    match drag {
                        Drag::Create { .. } | Drag::Reorder { .. } => self.drag = None,
                        _ => self.finish_drag(),
                    }
                    r.repaint = true;
                }
            }
            Input::Wheel { x, y, notches } => {
                self.mouse = Some((x, y));
                if self.wheel(x, y, notches) {
                    r.repaint = true;
                }
            }
            Input::MouseLeave => {
                self.mouse = None;
                if self.hover != Hit::None {
                    self.hover = Hit::None;
                    r.repaint = true;
                }
            }
            Input::Key { key, mods } => {
                r.repaint = self.key(key, mods);
            }
            Input::Char(c) => {
                if let Some(e) = self.edit.as_mut() {
                    r.repaint = e.buf.insert(c);
                }
            }
            Input::Paste(s) => {
                if let Some(e) = self.edit.as_mut() {
                    r.repaint = e.buf.insert_str(&s);
                }
            }
            Input::Tick { today, minute, ms } => {
                self.now_ms = self.now_ms.max(ms);
                let minute = minute.min(DAY_MINUTES - 1);
                if today != self.today {
                    self.today = today;
                    self.card_ms = self.now_ms;
                    self.seed_holidays();
                    r.repaint = true;
                }
                if minute != self.now_min {
                    self.now_min = minute;
                    r.repaint = true;
                }
                // Each event fires once per day (see `fired`).
                self.check_notifications();
                if let Some(t) = &self.toast {
                    if self.now_ms >= t.until_ms {
                        self.toast = None;
                        r.repaint = true;
                    }
                }
            }
            Input::Frame { ms } => {
                self.now_ms = self.now_ms.max(ms);
                if self.dirty || self.anim_running() {
                    r.repaint = true;
                } else if self.title_scroll() != self.ticker_shown {
                    let b = self.title_band().expand(1.0);
                    self.partial = Some(b);
                    let px = |v: f32| v.round() as i32;
                    r.repaint_rect = Some((px(b.x0), px(b.y0), px(b.x1), px(b.y1)));
                }
            }
        }
        if r.repaint {
            if self.drag.is_none() {
                self.refresh_hover();
            }
            self.dirty = true;
        }
        r
    }

    fn check_notifications(&mut self) {
        if !self.store.settings.notifications {
            self.notify_primed = false;
            return;
        }
        // After a start, only reminders from the last few minutes still pop
        // up; older ones were shown before the restart (or are stale). Later
        // checks catch up on everything missed, e.g. during sleep.
        let stale_before = if self.notify_primed {
            0
        } else {
            self.now_min.saturating_sub(STARTUP_CATCH_UP_MIN)
        };
        self.notify_primed = true;
        let m = self.store.settings.military;
        let due: Vec<(u64, String, String)> = self
            .store
            .due_notifications(self.today, self.now_min)
            .into_iter()
            .inspect(|e| {
                if e.notify_at < stale_before {
                    self.fired.insert((e.id, self.today));
                }
            })
            .map(|e| {
                let title = if e.title.is_empty() {
                    "Event".to_string()
                } else {
                    e.title.clone()
                };
                let mut body = format!("{} - {}", format_time(e.start, m), format_time(e.end, m));
                if !e.location.is_empty() {
                    body.push_str(&format!(", {}", e.location));
                }
                (e.id, title, body)
            })
            .collect();
        for (id, title, body) in due {
            if self.fired.insert((id, self.today)) {
                self.notices.push((title, body));
            }
        }
    }

    fn panel_rect(&self) -> Option<Rect> {
        self.panel_ui().map(|u| u.rect)
    }

    fn mouse_down(&mut self, x: f32, y: f32, button: Button, double: bool, r: &mut Response) {
        let hit = self.hit(x, y);
        // The color picker sits on top of everything.
        if self.picker.is_some() {
            match hit {
                Hit::PickerSwatch(i) => {
                    if let Some((target, _)) = self.picker {
                        self.set_color(target, PICKER_COLORS[i % PICKER_COLORS.len()]);
                        self.commit_edit_quiet();
                        self.picker = None;
                    }
                }
                Hit::Field(f @ Field::Hex(_)) => self.start_edit(f),
                Hit::PickerBody => {}
                _ => {
                    self.commit_edit();
                    self.picker = None;
                }
            }
            return;
        }
        // A click outside the field being edited commits the edit.
        if let Some(e) = &self.edit {
            if hit != Hit::Field(e.field) {
                self.commit_edit();
            }
        }
        if let Some(p) = self.panel {
            let inside = self.panel_rect().is_some_and(|pr| pr.contains(x, y));
            if inside {
                if button == Button::Left {
                    self.panel_click(p, hit, double, y, r);
                }
                return;
            }
            if matches!(p, Panel::EventForm(_)) {
                // The form closes; the click then acts on what is under it.
                self.close_form();
            } else {
                match hit {
                    Hit::Button(i) if button == Button::Left => self.press_button(i),
                    Hit::Mode(m) if button == Button::Left => self.set_mode(m),
                    Hit::MenuTitle if button == Button::Left => self.toggle_menu(),
                    _ => self.close_panel(),
                }
                return;
            }
        }
        if button == Button::Right {
            if let Hit::Day(d) = hit {
                self.select(d);
            }
            return;
        }
        match hit {
            Hit::None | Hit::Header | Hit::EmptyCell | Hit::PanelBody => self.sel_event = None,
            Hit::Mode(m) => self.set_mode(m),
            Hit::Button(i) => self.press_button(i),
            Hit::Title => match self.view {
                View::Year => self.open_day(self.selected),
                View::Day => self.back_to_year(),
            },
            Hit::MenuTitle => self.toggle_menu(),
            Hit::Day(d) => {
                self.select(d);
                if double {
                    match self.mode {
                        Mode::Habit => self.open_panel(Panel::UpdateChart),
                        _ => self.open_day(d),
                    }
                }
            }
            Hit::Event { id, part } => match part {
                EventPart::Delete => self.delete_event(id),
                EventPart::Notify => {
                    self.store.update_event(id, |e| e.notify = !e.notify);
                    self.persist();
                }
                EventPart::Top | EventPart::Bottom => {
                    self.sel_event = Some(id);
                    self.drag = Some(if part == EventPart::Top {
                        Drag::ResizeTop { id }
                    } else {
                        Drag::ResizeBottom { id }
                    });
                    r.capture = Some(true);
                }
                EventPart::Body => {
                    self.sel_event = Some(id);
                    if double {
                        self.open_form(id, false);
                    } else if let Some(e) = self.store.event(id) {
                        if !e.is_multiday() {
                            let g = self.day_geom();
                            let grab = self.y_to_min(&g, y) - e.start as f32;
                            self.drag = Some(Drag::Move {
                                id,
                                grab,
                                duration: e.end - e.start,
                                start_y: y,
                                moved: false,
                            });
                            r.capture = Some(true);
                        }
                    }
                }
            },
            Hit::Timeline => {
                self.sel_event = None;
                let g = self.day_geom();
                let m = self.y_to_min(&g, y);
                let a = snap_down(m, 15.0);
                self.drag = Some(Drag::Create {
                    anchor: a,
                    current: a,
                    start_y: y,
                    moved: false,
                });
                r.capture = Some(true);
            }
            _ => {}
        }
    }

    fn panel_click(&mut self, p: Panel, hit: Hit, double: bool, y: f32, r: &mut Response) {
        match (p, hit) {
            (_, Hit::Field(f)) => self.start_edit(f),
            (Panel::Notifications, Hit::Row(i)) => {
                let item = self
                    .store
                    .upcoming(self.today, self.now_min, 8)
                    .get(i)
                    .map(|e| (e.id, e.start_date));
                if let Some((id, date)) = item {
                    self.close_panel();
                    self.open_day(date);
                    self.sel_event = Some(id);
                }
            }
            (Panel::Settings, Hit::Row(i) | Hit::RowCheck(i)) => {
                self.store.settings.toggle(i);
                if i == 4 {
                    self.card_ms = 0;
                }
                self.persist();
            }
            (Panel::Themes, Hit::Row(i) | Hit::RowRadio(i)) => {
                if let Some(t) = self.store.themes.get(i) {
                    self.store.settings.theme = t.id;
                    self.persist();
                }
            }
            (Panel::Themes, Hit::RowEdit(i)) => {
                if let Some(t) = self.store.themes.get(i) {
                    self.panel = Some(Panel::ThemeEditor(t.id));
                }
            }
            (Panel::Themes, Hit::AddNew) => {
                let id = self.store.add_theme("New theme");
                self.store.settings.theme = id;
                self.persist();
                self.panel = Some(Panel::ThemeEditor(id));
                self.start_edit(Field::ThemeName(id));
            }
            (Panel::ThemeEditor(id), Hit::EditorDelete) => {
                if self.store.remove_theme(id) {
                    self.persist();
                    self.panel = Some(Panel::Themes);
                } else {
                    self.show_toast("The last theme cannot be deleted");
                }
            }
            (Panel::ThemeEditor(id), Hit::EditorName) => self.start_edit(Field::ThemeName(id)),
            (Panel::ThemeEditor(id), Hit::EditorRadio) => {
                self.store.settings.theme = id;
                self.persist();
            }
            (Panel::ThemeEditor(_), Hit::EditorBack) => self.panel = Some(Panel::Themes),
            (Panel::ThemeEditor(id), Hit::EditorSwatch(slot)) => {
                self.open_picker(ColorTarget::ThemeSlot(id, slot))
            }
            (Panel::SpecialMenu | Panel::HabitMenu, Hit::MenuTitle) => self.close_panel(),
            (Panel::SpecialMenu | Panel::HabitMenu | Panel::Themes, Hit::RowHandle(i)) => {
                let list = match p {
                    Panel::SpecialMenu => List::Types,
                    Panel::HabitMenu => List::Habits,
                    _ => List::Themes,
                };
                let pitch = self
                    .layout
                    .d(if list == List::Themes { 101.8 } else { 100.5 });
                self.drag = Some(Drag::Reorder {
                    list,
                    from: i,
                    to: i,
                    start_y: y,
                    pitch,
                    moved: false,
                });
                r.capture = Some(true);
            }
            (Panel::SpecialMenu, Hit::RowCheck(i)) => {
                if let Some(t) = self.store.types.get_mut(i) {
                    t.visible = !t.visible;
                    self.persist();
                }
            }
            (Panel::SpecialMenu, Hit::RowSwatch(i)) => {
                if let Some(t) = self.store.types.get(i) {
                    self.open_picker(ColorTarget::Type(t.id));
                }
            }
            (Panel::SpecialMenu, Hit::RowDelete(i)) => {
                if let Some(t) = self.store.types.get(i) {
                    let (id, name) = (t.id, t.name.clone());
                    self.store.remove_type(id);
                    self.persist();
                    self.show_toast(format!("Deleted {name}"));
                }
            }
            (Panel::SpecialMenu, Hit::Row(i)) => {
                if double {
                    if let Some(t) = self.store.types.get(i) {
                        self.start_edit(Field::TypeName(t.id));
                    }
                }
            }
            (Panel::SpecialMenu, Hit::AddNew) => {
                let id = self.store.add_type("New type");
                self.persist();
                self.start_edit(Field::TypeName(id));
            }
            (Panel::HabitMenu, Hit::RowCheck(i)) => {
                if let Some(h) = self.store.habits.get_mut(i) {
                    h.visible = !h.visible;
                    self.persist();
                }
            }
            (Panel::HabitMenu, Hit::RowSwatch(i)) => {
                if let Some(h) = self.store.habits.get(i) {
                    self.open_picker(ColorTarget::Habit(h.id));
                }
            }
            (Panel::HabitMenu, Hit::RowDelete(i)) => {
                if let Some(h) = self.store.habits.get(i) {
                    let (id, name) = (h.id, h.name.clone());
                    self.store.remove_habit(id);
                    self.persist();
                    self.show_toast(format!("Deleted {name}"));
                }
            }
            (Panel::HabitMenu, Hit::Row(i)) => {
                if let Some(h) = self.store.habits.get(i) {
                    let id = h.id;
                    if double {
                        self.start_edit(Field::HabitName(id));
                    } else {
                        self.store.settings.habit = id;
                        self.persist();
                    }
                }
            }
            (Panel::HabitMenu, Hit::AddNew) => {
                let id = self.store.add_habit("New habit");
                self.store.settings.habit = id;
                self.persist();
                self.start_edit(Field::HabitName(id));
            }
            (Panel::UpdateChart, Hit::ChartClose) => self.close_panel(),
            (Panel::UpdateChart, Hit::ChartMark(m)) => self.set_mark(Some(m), true),
            (Panel::EventForm(id), Hit::Check(c)) => self.form_check(id, c),
            (Panel::EventForm(id), Hit::FormType(kind)) => {
                self.store.update_event(id, |e| {
                    e.kind = kind;
                    e.color = None;
                });
                self.form_dirty = true;
                self.persist();
            }
            (Panel::EventForm(id), Hit::FormColor) => self.open_picker(ColorTarget::Event(id)),
            _ => {}
        }
    }

    fn form_check(&mut self, id: u64, c: FormCheck) {
        match c {
            // All day is 0:00 to 24:00; unticking gives 9:00 to 10:00.
            FormCheck::AllDay => {
                self.store.update_event(id, |e| {
                    (e.start, e.end) = if (e.start, e.end) == (0, DAY_MINUTES) {
                        (540, 600)
                    } else {
                        (0, DAY_MINUTES)
                    };
                });
            }
            FormCheck::Multiday => {
                self.store.update_event(id, |e| {
                    if e.is_multiday() {
                        e.end_date = e.start_date;
                        if e.end <= e.start {
                            e.end = (e.start + 60).min(DAY_MINUTES);
                        }
                    } else {
                        e.end_date = e.start_date.add_days(1);
                    }
                });
            }
            FormCheck::NoLocation => {
                let has = self.store.event(id).is_some_and(|e| !e.location.is_empty());
                if has {
                    self.store.update_event(id, |e| e.location.clear());
                } else {
                    self.start_edit(Field::Location(id));
                }
            }
            FormCheck::Notify => {
                self.store.update_event(id, |e| e.notify = !e.notify);
            }
        }
        self.form_dirty = true;
        self.persist();
    }

    fn drag_to(&mut self, y: f32) {
        let Some(drag) = self.drag else {
            return;
        };
        if let Drag::Reorder {
            list,
            from,
            start_y,
            pitch,
            moved,
            ..
        } = drag
        {
            let len = match list {
                List::Types => self.store.types.len(),
                List::Habits => self.store.habits.len(),
                List::Themes => self.store.themes.len(),
            };
            let delta = ((y - start_y) / pitch.max(1.0)).round() as i64;
            let to = (from as i64 + delta).clamp(0, len.saturating_sub(1) as i64) as usize;
            self.drag = Some(Drag::Reorder {
                list,
                from,
                to,
                start_y,
                pitch,
                moved: moved || (y - start_y).abs() > 3.0,
            });
            return;
        }
        let g = self.day_geom();
        let m = self.y_to_min(&g, y);
        match drag {
            Drag::Create {
                anchor,
                start_y,
                moved,
                ..
            } => {
                self.drag = Some(Drag::Create {
                    anchor,
                    current: snap_round(m, 15.0),
                    start_y,
                    moved: moved || (y - start_y).abs() > 4.0,
                });
            }
            Drag::Move {
                id,
                grab,
                duration,
                start_y,
                moved,
            } => {
                let moved = moved || (y - start_y).abs() > 3.0;
                if moved {
                    let start = snap_round(m - grab, 15.0).min(DAY_MINUTES - duration);
                    self.store.update_event(id, |e| {
                        e.start = start;
                        e.end = start + duration;
                    });
                }
                self.drag = Some(Drag::Move {
                    id,
                    grab,
                    duration,
                    start_y,
                    moved,
                });
            }
            Drag::ResizeTop { id } => {
                if let Some(end) = self.store.event(id).map(|e| e.end) {
                    let start = snap_round(m, 15.0).min(end - MIN_DURATION);
                    self.store.update_event(id, |e| e.start = start);
                }
            }
            Drag::ResizeBottom { id } => {
                if let Some(start) = self.store.event(id).map(|e| e.start) {
                    let end = snap_round(m, 15.0).clamp(start + MIN_DURATION, DAY_MINUTES);
                    self.store.update_event(id, |e| e.end = end);
                }
            }
            Drag::Reorder { .. } => {}
        }
    }

    fn finish_drag(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        match drag {
            Drag::Create {
                anchor,
                current,
                moved,
                ..
            } => {
                let (start, end, title_edit) = if moved {
                    let s = anchor.min(current);
                    (s, anchor.max(current).max(s + MIN_DURATION), true)
                } else {
                    // A click: one hour at the clicked hour.
                    let s = (anchor / 60 * 60).min(DAY_MINUTES - 60);
                    (s, s + 60, true)
                };
                let id = self.store.add_event(Event::new(self.selected, start, end));
                self.persist();
                self.open_form(id, true);
                self.form_dirty = moved;
                if title_edit {
                    self.start_edit(Field::Title(id));
                }
            }
            Drag::Move { id, moved, .. } => {
                if moved {
                    if self.sel_event == Some(id)
                        && matches!(self.panel, Some(Panel::EventForm(f)) if f == id)
                    {
                        self.form_dirty = true;
                    }
                    self.persist();
                }
            }
            Drag::ResizeTop { .. } | Drag::ResizeBottom { .. } => {
                self.form_dirty = true;
                self.persist();
            }
            Drag::Reorder {
                list,
                from,
                to,
                moved,
                ..
            } => {
                if moved && from != to {
                    match list {
                        List::Types => move_item(&mut self.store.types, from, to),
                        List::Habits => move_item(&mut self.store.habits, from, to),
                        List::Themes => move_item(&mut self.store.themes, from, to),
                    }
                    self.persist();
                }
            }
        }
    }

    fn wheel(&mut self, x: f32, y: f32, notches: f32) -> bool {
        if self.picker.is_some() || !notches.is_finite() || self.drag.is_some() {
            return false;
        }
        if let Some(p) = self.panel {
            if self.panel_rect().is_some_and(|r| r.contains(x, y)) {
                let step = if notches > 0.0 { -1 } else { 1 };
                match (p, self.hit(x, y)) {
                    (Panel::EventForm(id), Hit::Field(f)) => {
                        self.adjust_field(id, f, step);
                        return true;
                    }
                    (Panel::EventForm(_), _) => {
                        let (start, count, total) = self.form_type_rows();
                        let next = (start as i64 + step).clamp(0, (total - count) as i64) as usize;
                        let changed = next != start;
                        self.list_scroll = next;
                        return changed;
                    }
                    (Panel::SpecialMenu | Panel::HabitMenu | Panel::Themes, _) => {
                        let len = match p {
                            Panel::SpecialMenu => self.store.types.len(),
                            Panel::HabitMenu => self.store.habits.len(),
                            _ => self.store.themes.len(),
                        };
                        let next = (self.list_scroll as i64 + step)
                            .clamp(0, len.saturating_sub(1) as i64)
                            as usize;
                        let changed = next != self.list_scroll;
                        self.list_scroll = next;
                        return changed;
                    }
                    _ => return false,
                }
            }
            if !matches!(p, Panel::EventForm(_)) {
                return false;
            }
        }
        self.wheel_acc += notches;
        let steps = self.wheel_acc.trunc();
        if steps == 0.0 {
            return false;
        }
        self.wheel_acc -= steps;
        // Wheel down (negative notches) goes to the next day.
        let n = -(steps as i64);
        match self.view {
            View::Year => self.select(self.selected.add_days(n)),
            View::Day => self.change_day(n),
        }
        true
    }

    /// Wheel over a form field: times by 15 minutes, dates by one day.
    fn adjust_field(&mut self, id: u64, f: Field, step: i64) {
        if self.edit.is_some() {
            return;
        }
        let dm = step * 15;
        self.store.update_event(id, |e| {
            let add = |v: u16, max: u16| (v as i64 + dm).clamp(0, max as i64) as u16;
            match f {
                Field::StartTime(_) => {
                    let len = if e.is_multiday() { 0 } else { e.end - e.start };
                    e.start = add(e.start, DAY_MINUTES - MIN_DURATION);
                    if !e.is_multiday() {
                        e.end = (e.start + len).min(DAY_MINUTES);
                    }
                }
                Field::EndTime(_) => e.end = add(e.end, DAY_MINUTES),
                Field::NotifyAt(_) => e.notify_at = add(e.notify_at, DAY_MINUTES - 1),
                Field::StartDate(_) => {
                    let span = e.end_date.to_days() - e.start_date.to_days();
                    e.start_date = e.start_date.add_days(step);
                    e.end_date = e.start_date.add_days(span);
                }
                Field::EndDate(_) if e.is_multiday() || step > 0 => {
                    e.end_date = e.end_date.add_days(step).max(e.start_date);
                }
                _ => {}
            }
        });
        self.form_dirty = true;
        self.persist();
    }

    fn key(&mut self, key: Key, mods: Mods) -> bool {
        if self.edit.is_some() {
            match key {
                Key::Enter | Key::Tab => self.commit_edit(),
                Key::Escape => self.edit = None,
                _ => {
                    let Some(e) = self.edit.as_mut() else {
                        return false;
                    };
                    let f = &mut e.buf;
                    match key {
                        Key::Backspace if mods.ctrl => {
                            f.backspace_word();
                        }
                        Key::Backspace => {
                            f.backspace();
                        }
                        Key::Delete => {
                            f.delete();
                        }
                        Key::Left => f.left(),
                        Key::Right => f.right(),
                        Key::Home => f.home(),
                        Key::End => f.end(),
                        _ => return false,
                    }
                }
            }
            return true;
        }
        if key == Key::Escape {
            if self.picker.take().is_some() {
                return true;
            }
            if let Some(p) = self.panel {
                match p {
                    Panel::EventForm(_) => self.close_form(),
                    Panel::ThemeEditor(_) => self.panel = Some(Panel::Themes),
                    _ => self.close_panel(),
                }
                return true;
            }
        }
        if key == Key::F5 {
            self.reload();
            return true;
        }
        if mods.ctrl && key == Key::Char('N') {
            self.close_panel();
            if self.view == View::Year {
                self.open_day(self.selected);
            }
            self.new_event_now();
            return true;
        }
        match self.view {
            View::Year => match key {
                Key::Left => self.select(self.selected.add_days(-1)),
                Key::Right => self.select(self.selected.add_days(1)),
                Key::Up => self.select(self.selected.add_months(-1)),
                Key::Down => self.select(self.selected.add_months(1)),
                Key::PageUp => self.step_year(-1),
                Key::PageDown => self.step_year(1),
                Key::Home => self.go_today(),
                Key::Enter => match self.mode {
                    Mode::Habit => self.open_panel(Panel::UpdateChart),
                    _ => self.open_day(self.selected),
                },
                Key::Char('Y') if self.mode == Mode::Habit => self.set_mark(Some(Mark::Yes), false),
                Key::Char('N') if self.mode == Mode::Habit => self.set_mark(Some(Mark::No), false),
                Key::Char('S') if self.mode == Mode::Habit => {
                    self.set_mark(Some(Mark::Sorta), false)
                }
                Key::Delete | Key::Backspace if self.mode == Mode::Habit => {
                    self.set_mark(None, false)
                }
                _ => return false,
            },
            View::Day => match key {
                Key::Escape => {
                    if self.sel_event.is_some() {
                        self.sel_event = None;
                    } else {
                        self.back_to_year();
                    }
                }
                Key::Left => self.change_day(-1),
                Key::Right => self.change_day(1),
                Key::Home => self.go_today(),
                Key::Delete | Key::Backspace => match self.sel_event {
                    Some(id) => self.delete_event(id),
                    None => return false,
                },
                Key::Enter => match self.sel_event {
                    Some(id) => self.open_form(id, false),
                    None => return false,
                },
                _ => return false,
            },
        }
        true
    }

    // ----- actions -----

    fn select(&mut self, d: Date) {
        if d != self.selected {
            self.card_ms = self.now_ms;
        }
        let new_year = d.year != self.selected.year;
        self.selected = d;
        if new_year {
            self.seed_holidays();
        }
    }

    fn step_year(&mut self, n: i32) {
        let y =
            (self.selected.year as i64 + n as i64).clamp(MIN_YEAR as i64, MAX_YEAR as i64) as i32;
        self.select(self.selected.with_year(y));
    }

    fn set_mode(&mut self, m: Mode) {
        self.commit_edit();
        self.close_panel();
        self.drag = None;
        self.view = View::Year;
        self.sel_event = None;
        if m == Mode::Home && self.mode == Mode::Home {
            self.select(self.today);
        }
        if m != self.mode {
            self.card_ms = self.now_ms;
        }
        self.mode = m;
    }

    fn go_today(&mut self) {
        self.set_mode(Mode::Home);
        self.select(self.today);
    }

    fn press_button(&mut self, i: usize) {
        match i {
            0 => match self.mode {
                Mode::Home => self.toggle_panel(Panel::Notifications),
                Mode::Habit => self.toggle_panel(Panel::UpdateChart),
            },
            1 => {
                if matches!(self.panel, Some(Panel::Themes | Panel::ThemeEditor(_))) {
                    self.close_panel();
                } else {
                    self.open_panel(Panel::Themes);
                }
            }
            2 => self.toggle_panel(Panel::Settings),
            _ => self.special_add_edit(),
        }
    }

    fn toggle_menu(&mut self) {
        let p = if self.mode == Mode::Habit {
            Panel::HabitMenu
        } else {
            Panel::SpecialMenu
        };
        self.toggle_panel(p);
    }

    fn toggle_panel(&mut self, p: Panel) {
        if self.panel == Some(p) {
            self.close_panel();
        } else {
            self.open_panel(p);
        }
    }

    fn open_panel(&mut self, p: Panel) {
        self.commit_edit();
        if matches!(self.panel, Some(Panel::EventForm(_))) {
            self.close_form();
        }
        self.picker = None;
        self.panel = Some(p);
        self.panel_ms = self.now_ms;
        self.list_scroll = 0;
    }

    fn close_panel(&mut self) {
        if matches!(self.panel, Some(Panel::EventForm(_))) {
            self.close_form();
            return;
        }
        self.commit_edit();
        self.picker = None;
        self.panel = None;
    }

    fn open_day(&mut self, d: Date) {
        self.commit_edit();
        self.close_panel();
        self.view = View::Day;
        self.select(d);
        self.sel_event = None;
    }

    fn back_to_year(&mut self) {
        self.commit_edit();
        self.close_panel();
        self.drag = None;
        self.view = View::Year;
        self.sel_event = None;
    }

    fn change_day(&mut self, n: i64) {
        self.commit_edit();
        self.close_panel();
        self.drag = None;
        self.select(self.selected.add_days(n));
        self.sel_event = None;
    }

    fn open_picker(&mut self, target: ColorTarget) {
        self.commit_edit();
        let anchor = match self.mouse {
            Some((x, y)) => Rect::xywh(x, y, 1.0, 1.0),
            None => Rect::xywh(self.layout.w / 2.0, self.layout.h / 2.0, 1.0, 1.0),
        };
        self.picker = Some((target, anchor));
    }

    fn color_of(&self, t: ColorTarget) -> Option<Rgb> {
        match t {
            ColorTarget::Type(id) => self.store.type_index(id).map(|i| self.store.types[i].color),
            ColorTarget::Habit(id) => self
                .store
                .habit_index(id)
                .map(|i| self.store.habits[i].color),
            ColorTarget::ThemeSlot(id, s) => self
                .store
                .theme_index(id)
                .map(|i| self.store.themes[i].colors[s.min(5)]),
            ColorTarget::Event(id) => self.store.event(id).map(|e| self.store.event_color(e)),
        }
    }

    fn set_color(&mut self, t: ColorTarget, c: Rgb) {
        let c = c & 0xFF_FFFF;
        match t {
            ColorTarget::Type(id) => {
                if let Some(i) = self.store.type_index(id) {
                    self.store.types[i].color = c;
                }
            }
            ColorTarget::Habit(id) => {
                if let Some(i) = self.store.habit_index(id) {
                    self.store.habits[i].color = c;
                }
            }
            ColorTarget::ThemeSlot(id, s) => {
                if let Some(i) = self.store.theme_index(id) {
                    self.store.themes[i].colors[s.min(5)] = c;
                }
            }
            ColorTarget::Event(id) => {
                self.store.update_event(id, |e| {
                    e.color = Some(c);
                    e.kind = None;
                });
                self.form_dirty = true;
            }
        }
        self.persist();
    }

    // ----- habits -----

    /// The habit that "Update chart" and Y/N/S change.
    pub fn active_habit(&self) -> Option<u32> {
        let s = self.store.settings.habit;
        if self.store.habit_index(s).is_some() {
            Some(s)
        } else {
            self.store.habits.first().map(|h| h.id)
        }
    }

    /// Sets the active habit's mark on the selected day. From the chart
    /// dialog, choosing the current mark again clears it.
    fn set_mark(&mut self, m: Option<Mark>, toggle: bool) {
        let Some(h) = self.active_habit() else {
            self.show_toast("Add a habit first");
            return;
        };
        let cur = self.store.mark(h, self.selected);
        let next = if toggle && cur == m { None } else { m };
        self.store.set_mark(h, self.selected, next);
        self.persist();
    }

    // ----- events -----

    fn special_add_edit(&mut self) {
        let day = self.selected;
        let existing = self
            .store
            .events_on(day)
            .into_iter()
            .find(|e| {
                e.kind.is_some_and(|k| {
                    self.store
                        .type_index(k)
                        .is_some_and(|i| self.store.types[i].visible)
                })
            })
            .map(|e| e.id);
        match existing {
            Some(id) => self.open_form(id, false),
            None => {
                let id = self.store.add_event(Event::new(day, 0, DAY_MINUTES));
                self.persist();
                self.open_form(id, true);
                self.start_edit(Field::Title(id));
            }
        }
    }

    fn new_event_now(&mut self) {
        let start = if self.selected == self.today {
            (snap_down(self.now_min as f32, 60.0) + 60).min(DAY_MINUTES - 60)
        } else {
            9 * 60
        };
        let id = self
            .store
            .add_event(Event::new(self.selected, start, start + 60));
        self.persist();
        self.open_form(id, true);
        self.start_edit(Field::Title(id));
    }

    fn open_form(&mut self, id: u64, is_new: bool) {
        if self.store.event(id).is_none() {
            return;
        }
        self.commit_edit();
        if let Some(Panel::EventForm(old)) = self.panel {
            if old != id {
                self.close_form();
            }
        }
        if self.panel != Some(Panel::EventForm(id)) {
            self.panel = Some(Panel::EventForm(id));
            self.panel_ms = self.now_ms;
            self.form_new = is_new;
            self.form_dirty = false;
            self.list_scroll = 0;
        }
        self.picker = None;
        self.sel_event = Some(id);
    }

    /// Closes the event form. A new event that was never touched is removed.
    fn close_form(&mut self) {
        self.commit_edit();
        self.picker = None;
        if let Some(Panel::EventForm(id)) = self.panel.take() {
            let untouched = self.store.event(id).is_some_and(|e| e.title.is_empty());
            if self.form_new && !self.form_dirty && untouched {
                self.store.remove_event(id);
                if self.sel_event == Some(id) {
                    self.sel_event = None;
                }
                self.persist();
            }
        }
        self.form_new = false;
        self.form_dirty = false;
    }

    fn delete_event(&mut self, id: u64) {
        if self
            .edit
            .as_ref()
            .is_some_and(|e| field_event(e.field) == Some(id))
        {
            self.edit = None;
        }
        if self.panel == Some(Panel::EventForm(id)) {
            self.panel = None;
            self.picker = None;
        }
        if let Some(
            Drag::Move { id: d, .. } | Drag::ResizeTop { id: d } | Drag::ResizeBottom { id: d },
        ) = self.drag
        {
            if d == id {
                self.drag = None;
            }
        }
        if self.store.remove_event(id).is_some() {
            self.persist();
            self.show_toast("Event deleted");
        }
        if self.sel_event == Some(id) {
            self.sel_event = None;
        }
    }

    fn reload(&mut self) {
        self.commit_edit();
        self.drag = None;
        self.picker = None;
        self.panel = None;
        if self.store.path().is_none() {
            self.show_toast("No data file to reload");
            return;
        }
        match self.store.reload() {
            Ok(()) => {
                self.seed_holidays();
                if self
                    .sel_event
                    .is_some_and(|id| self.store.event(id).is_none())
                {
                    self.sel_event = None;
                }
                self.show_toast("Reloaded");
            }
            Err(e) => self.show_toast(format!("Could not reload: {e}")),
        }
    }

    fn persist(&mut self) {
        if let Err(e) = self.store.save() {
            self.show_toast(format!("Could not save: {e}"));
        }
    }

    // ----- text fields -----

    /// The current text of a field (shown when it is not being edited).
    pub fn field_value(&self, f: Field) -> String {
        let m = self.store.settings.military;
        let ev = |id: u64| self.store.event(id);
        match f {
            Field::TypeName(id) => self
                .store
                .type_index(id)
                .map(|i| self.store.types[i].name.clone()),
            Field::HabitName(id) => self
                .store
                .habit_index(id)
                .map(|i| self.store.habits[i].name.clone()),
            Field::ThemeName(id) => self
                .store
                .theme_index(id)
                .map(|i| self.store.themes[i].name.clone()),
            Field::Hex(t) => self.color_of(t).map(hex),
            Field::Title(id) => ev(id).map(|e| e.title.clone()),
            Field::Location(id) => ev(id).map(|e| e.location.clone()),
            Field::StartTime(id) => ev(id).map(|e| format_time(e.start, m)),
            Field::EndTime(id) => ev(id).map(|e| format_time(e.end, m)),
            Field::StartDate(id) => ev(id).map(|e| format_mdy_short(e.start_date)),
            Field::EndDate(id) => ev(id).map(|e| format_mdy_short(e.end_date)),
            Field::NotifyAt(id) => ev(id).map(|e| format_time(e.notify_at, m)),
        }
        .unwrap_or_default()
    }

    /// (shown text, caret char index) of a field.
    pub fn field_display(&self, f: Field) -> (String, Option<usize>) {
        match &self.edit {
            Some(e) if e.field == f => (e.buf.text.clone(), Some(e.buf.caret)),
            _ => (self.field_value(f), None),
        }
    }

    fn start_edit(&mut self, f: Field) {
        if self.edit.as_ref().is_some_and(|e| e.field == f) {
            return;
        }
        self.commit_edit();
        let value = self.field_value(f);
        self.edit = Some(Edit {
            field: f,
            buf: TextEdit::new(&value),
        });
    }

    fn commit_edit_quiet(&mut self) {
        self.edit = None;
    }

    /// Applies the edited text. Bad input shows a message and keeps the old value.
    fn commit_edit(&mut self) {
        let Some(Edit { field, buf }) = self.edit.take() else {
            return;
        };
        let text = buf.text.trim().to_string();
        let name = |t: &str, fallback: &str| {
            if t.is_empty() {
                fallback.to_string()
            } else {
                t.to_string()
            }
        };
        let mut ok = true;
        match field {
            Field::TypeName(id) => {
                if let Some(i) = self.store.type_index(id) {
                    let old = self.store.types[i].name.clone();
                    self.store.types[i].name = crate::store::clean_text(&name(&text, &old));
                }
            }
            Field::HabitName(id) => {
                if let Some(i) = self.store.habit_index(id) {
                    let old = self.store.habits[i].name.clone();
                    self.store.habits[i].name = crate::store::clean_text(&name(&text, &old));
                }
            }
            Field::ThemeName(id) => {
                if let Some(i) = self.store.theme_index(id) {
                    let old = self.store.themes[i].name.clone();
                    self.store.themes[i].name = crate::store::clean_text(&name(&text, &old));
                }
            }
            Field::Hex(t) => match parse_hex(&text) {
                Some(c) => {
                    self.set_color(t, c);
                    return;
                }
                None => {
                    ok = false;
                    self.show_toast("Use a color like #B88C8C");
                }
            },
            Field::Title(id) => {
                self.store.update_event(id, |e| e.title = text.clone());
                if !text.is_empty() {
                    self.form_dirty = true;
                }
            }
            Field::Location(id) => {
                self.store.update_event(id, |e| e.location = text.clone());
                self.form_dirty = true;
            }
            Field::StartTime(id) | Field::EndTime(id) | Field::NotifyAt(id) => {
                match parse_time(&text) {
                    Some(t) => {
                        self.store.update_event(id, |e| match field {
                            Field::StartTime(_) => {
                                e.start = t;
                                if !e.is_multiday() && e.end <= t {
                                    e.end = (t + 60).min(DAY_MINUTES);
                                }
                            }
                            Field::EndTime(_) => {
                                let end = if t == 0 { DAY_MINUTES } else { t };
                                if !e.is_multiday() && end <= e.start {
                                    let (s, en) = clamp_range(e.start, end);
                                    e.start = s;
                                    e.end = en;
                                } else {
                                    e.end = end;
                                }
                            }
                            _ => e.notify_at = t,
                        });
                        self.form_dirty = true;
                    }
                    None => {
                        ok = false;
                        self.show_toast("Use a time like 09:30 or 9:30PM");
                    }
                }
            }
            Field::StartDate(id) | Field::EndDate(id) => match parse_date(&text) {
                Some(d) => {
                    self.store.update_event(id, |e| {
                        if let Field::StartDate(_) = field {
                            let span = e.end_date.to_days() - e.start_date.to_days();
                            e.start_date = d;
                            e.end_date = d.add_days(span);
                        } else {
                            e.end_date = d.max(e.start_date);
                        }
                    });
                    self.form_dirty = true;
                }
                None => {
                    ok = false;
                    self.show_toast("Use a date like 6/16/27");
                }
            },
        }
        if ok {
            self.persist();
        }
    }
}

/// The event a field belongs to, if any.
fn field_event(f: Field) -> Option<u64> {
    match f {
        Field::Title(id)
        | Field::Location(id)
        | Field::StartTime(id)
        | Field::EndTime(id)
        | Field::StartDate(id)
        | Field::EndDate(id)
        | Field::NotifyAt(id)
        | Field::Hex(ColorTarget::Event(id)) => Some(id),
        _ => None,
    }
}

/// "6/16/2027" (Update chart dialog).
pub fn long_date(d: Date) -> String {
    format_mdy_long(d)
}

#[cfg(test)]
mod tests;
