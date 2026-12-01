//! Application state and input handling. Platform-neutral: the backend
//! feeds [`Input`] events and blits the frame from [`App::frame`].

mod render;

use crate::canvas::{Canvas, Rect};
use crate::date::{Date, MAX_YEAR, MIN_YEAR};
use crate::font::Font;
use crate::input::{Button, Cursor, Input, Key, Mods, Response};
use crate::layout::{IconKind, Layout};
use crate::store::{Event, Store, DAY_MINUTES, MIN_DURATION};
use crate::text::Text;
use crate::textedit::TextEdit;
use crate::theme::{Theme, THEMES};

/// Hours visible in the day timeline without scrolling.
pub const VISIBLE_HOURS: f32 = 12.0;
const TOAST_MS: u64 = 2600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Year,
    Day,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Notifications,
    Themes,
    Settings,
}

impl Panel {
    pub fn index(self) -> usize {
        match self {
            Panel::Notifications => 0,
            Panel::Themes => 1,
            Panel::Settings => 2,
        }
    }
    pub fn from_index(i: usize) -> Panel {
        match i {
            0 => Panel::Notifications,
            1 => Panel::Themes,
            _ => Panel::Settings,
        }
    }
}

pub const SETTING_LABELS: [&str; 3] = ["24-hour clock", "Shade weekends", "Show day counter"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventPart {
    Body,
    Top,
    Bottom,
    Delete,
}

/// What is under the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Chevron,
    Icon(IconKind),
    Button(usize),
    PanelRow(usize),
    PanelBody,
    Header,
    Day(Date),
    EmptyCell,
    DayPrev,
    DayNext,
    DayBack,
    DayNew,
    Event { id: u64, part: EventPart },
    Timeline,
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
}

#[derive(Clone, Debug)]
struct Edit {
    id: u64,
    field: TextEdit,
    is_new: bool,
}

struct Toast {
    text: String,
    until_ms: u64,
}

/// Geometry of the day view.
#[derive(Clone, Copy, Debug)]
pub struct DayGeom {
    pub title_baseline: f32,
    pub title_size: f32,
    pub prev: Rect,
    pub next: Rect,
    pub date_x: f32,
    pub new_btn: Rect,
    pub back_btn: Rect,
    pub timeline: Rect,
    pub area_x0: f32,
    pub area_x1: f32,
    pub hour_h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelRow {
    Upcoming { id: u64, date: Date },
    Empty,
    Theme(usize),
    Toggle(usize),
}

#[derive(Clone, Debug)]
pub struct PanelGeom {
    pub rect: Rect,
    pub title: Option<(&'static str, f32)>,
    pub rows: Vec<(Rect, PanelRow)>,
}

pub struct App {
    layout: Layout,
    canvas: Canvas,
    text: Text,
    store: Store,
    view: View,
    panel: Option<Panel>,
    year: i32,
    selected: Date,
    today: Date,
    now_min: u16,
    now_ms: u64,
    hover: Hit,
    mouse: Option<(f32, f32)>,
    wheel_acc: f32,
    scroll: f32,
    sel_event: Option<u64>,
    edit: Option<Edit>,
    drag: Option<Drag>,
    toast: Option<Toast>,
    dirty: bool,
}

/// Rounds minutes to the nearest `step`, clamped to the day.
fn snap_round(m: f32, step: f32) -> u16 {
    ((m / step).round() * step).clamp(0.0, DAY_MINUTES as f32) as u16
}

/// Rounds minutes down to `step`, clamped to the day.
fn snap_down(m: f32, step: f32) -> u16 {
    ((m / step).floor() * step).clamp(0.0, DAY_MINUTES as f32) as u16
}

/// Side-by-side columns for overlapping events (input sorted by start).
/// Returns (column, column count) per event.
pub fn layout_columns(events: &[Event]) -> Vec<(usize, usize)> {
    let mut out = vec![(0usize, 1usize); events.len()];
    let mut cluster_start = 0;
    let mut cluster_end = 0u16;
    let mut col_ends: Vec<u16> = Vec::new();
    for (i, e) in events.iter().enumerate() {
        if i > cluster_start && e.start >= cluster_end {
            for slot in &mut out[cluster_start..i] {
                slot.1 = col_ends.len().max(1);
            }
            col_ends.clear();
            cluster_start = i;
            cluster_end = 0;
        }
        let col = match col_ends.iter().position(|&end| end <= e.start) {
            Some(c) => {
                col_ends[c] = e.end;
                c
            }
            None => {
                col_ends.push(e.end);
                col_ends.len() - 1
            }
        };
        out[i].0 = col;
        cluster_end = cluster_end.max(e.end);
    }
    let n = events.len();
    for slot in &mut out[cluster_start..n] {
        slot.1 = col_ends.len().max(1);
    }
    out
}

impl App {
    /// `today` and `minute` are the local date and minutes after midnight.
    pub fn new(store: Store, today: Date, minute: u16, w: usize, h: usize) -> App {
        let font = Font::parse(crate::FONT_DATA).expect("bundled font is valid (tested)");
        App {
            layout: Layout::new(w, h),
            canvas: Canvas::new(w, h),
            text: Text::new(font),
            store,
            view: View::Year,
            panel: None,
            year: today.year,
            selected: today,
            today,
            now_min: minute.min(DAY_MINUTES - 1),
            now_ms: 0,
            hover: Hit::None,
            mouse: None,
            wheel_acc: 0.0,
            scroll: 7.0 * 60.0,
            sel_event: None,
            edit: None,
            drag: None,
            toast: None,
            dirty: true,
        }
    }

    // ----- read access (backend, tests, snapshots) -----

    pub fn view(&self) -> View {
        self.view
    }
    pub fn panel(&self) -> Option<Panel> {
        self.panel
    }
    pub fn year(&self) -> i32 {
        self.year
    }
    pub fn selected(&self) -> Date {
        self.selected
    }
    pub fn store(&self) -> &Store {
        &self.store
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
    pub fn edit_text(&self) -> Option<&str> {
        self.edit.as_ref().map(|e| e.field.text.as_str())
    }
    pub fn toast_text(&self) -> Option<&str> {
        self.toast.as_ref().map(|t| t.text.as_str())
    }
    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.store.settings.theme.min(THEMES.len() - 1)]
    }
    pub fn scroll_minutes(&self) -> f32 {
        self.scroll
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
        if self.dirty && self.canvas.w > 0 && self.canvas.h > 0 {
            self.render_frame();
            self.dirty = false;
        }
        (&self.canvas.px, self.canvas.w, self.canvas.h)
    }

    pub fn cursor(&self) -> Cursor {
        if let Some(d) = self.drag {
            return match d {
                Drag::ResizeTop { .. } | Drag::ResizeBottom { .. } => Cursor::SizeNS,
                Drag::Move { moved: true, .. } => Cursor::Move,
                _ => Cursor::Arrow,
            };
        }
        match self.hover {
            Hit::Chevron
            | Hit::Icon(_)
            | Hit::Button(_)
            | Hit::PanelRow(_)
            | Hit::DayPrev
            | Hit::DayNext
            | Hit::DayBack
            | Hit::DayNew => Cursor::Hand,
            Hit::Event {
                part: EventPart::Delete,
                ..
            } => Cursor::Hand,
            Hit::Event {
                part: EventPart::Top | EventPart::Bottom,
                ..
            } => Cursor::SizeNS,
            Hit::Event {
                id,
                part: EventPart::Body,
            } => {
                if self.edit.as_ref().is_some_and(|e| e.id == id) {
                    Cursor::IBeam
                } else {
                    Cursor::Arrow
                }
            }
            _ => Cursor::Arrow,
        }
    }

    // ----- geometry -----

    pub fn day_geom(&self) -> DayGeom {
        let l = &self.layout;
        let g = l.grid();
        let title_h = l.d(140.0);
        let title_size = l.d(84.0);
        let title_baseline = g.y0 + title_h / 2.0 + self.text.cap(title_size) / 2.0;
        let arrow = l.d(90.0);
        let prev = Rect::xywh(g.x0, g.y0 + (title_h - arrow) / 2.0, arrow, arrow);
        let date_x = prev.x1 + l.d(30.0);
        let date_w = self.text.width(&self.selected.long_label(), title_size);
        let next = Rect::xywh(date_x + date_w + l.d(30.0), prev.y0, arrow, arrow);
        let bh = l.d(90.45);
        let bw = l.d(432.025);
        let gap = l.d(52.866);
        let by0 = g.y0 + (title_h - bh) / 2.0;
        let back_btn = Rect::new(g.x1 - bw, by0, g.x1, by0 + bh);
        let new_btn = Rect::new(back_btn.x0 - gap - bw, by0, back_btn.x0 - gap, by0 + bh);
        let timeline = Rect::new(
            g.x0,
            g.y0 + title_h + l.d(20.0),
            g.x1,
            g.y1.max(g.y0 + title_h + l.d(21.0)),
        );
        let hour_h = (timeline.h() / VISIBLE_HOURS).max(0.5);
        DayGeom {
            title_baseline,
            title_size,
            prev,
            next,
            date_x,
            new_btn,
            back_btn,
            timeline,
            area_x0: timeline.x0 + l.d(210.0),
            area_x1: timeline.x1 - l.d(40.0),
            hour_h,
        }
    }

    fn max_scroll(&self) -> f32 {
        DAY_MINUTES as f32 - VISIBLE_HOURS * 60.0
    }

    pub fn min_to_y(&self, g: &DayGeom, m: f32) -> f32 {
        g.timeline.y0 + (m - self.scroll) * g.hour_h / 60.0
    }

    pub fn y_to_min(&self, g: &DayGeom, y: f32) -> f32 {
        (self.scroll + (y - g.timeline.y0) * 60.0 / g.hour_h).clamp(0.0, DAY_MINUTES as f32)
    }

    /// Rectangles of the selected day's events, in `events_on` order.
    pub fn event_rects(&self, g: &DayGeom) -> Vec<(u64, Rect)> {
        let l = &self.layout;
        let evs = self.store.events_on(self.selected);
        let cols = layout_columns(evs);
        let w = (g.area_x1 - g.area_x0).max(1.0);
        evs.iter()
            .zip(cols)
            .map(|(e, (c, n))| {
                let cw = w / n as f32;
                let x0 = g.area_x0 + cw * c as f32 + l.d(6.0);
                let x1 = (x0 + cw - l.d(12.0)).max(x0 + 1.0);
                let y0 = self.min_to_y(g, e.start as f32) + 1.0;
                let y1 = (self.min_to_y(g, e.end as f32) - 1.0).max(y0 + 1.0);
                (e.id, Rect::new(x0, y0, x1, y1))
            })
            .collect()
    }

    /// The "×" delete button of a selected event, if the event is big enough.
    pub fn delete_rect(&self, r: Rect) -> Option<Rect> {
        let l = &self.layout;
        let size = l.d(56.0);
        if r.h() >= l.d(66.0) && r.w() >= l.d(180.0) {
            Some(Rect::xywh(
                r.x1 - size - l.d(8.0),
                r.y0 + l.d(6.0),
                size,
                size,
            ))
        } else {
            None
        }
    }

    pub fn panel_geom(&self) -> Option<PanelGeom> {
        let p = self.panel?;
        let l = &self.layout;
        let b = l.button(p.index());
        let width = l.d(match p {
            Panel::Notifications => 1100.0,
            Panel::Themes => 560.0,
            Panel::Settings => 720.0,
        });
        let x1 = b.x1;
        let x0 = x1 - width;
        let pad = l.d(20.0);
        let row_h = l.d(96.0);
        let top = b.y1 + l.d(28.0);
        let mut y = top + pad;
        let mut title = None;
        let mut rows = Vec::new();
        let mut push = |y: &mut f32, kind: PanelRow| {
            rows.push((Rect::new(x0 + pad, *y, x1 - pad, *y + row_h), kind));
            *y += row_h;
        };
        match p {
            Panel::Notifications => {
                title = Some(("Upcoming", y + l.d(62.0)));
                y += l.d(90.0);
                let ups = self.store.upcoming(self.today, self.now_min, 8);
                if ups.is_empty() {
                    push(&mut y, PanelRow::Empty);
                }
                for e in ups {
                    push(
                        &mut y,
                        PanelRow::Upcoming {
                            id: e.id,
                            date: e.date,
                        },
                    );
                }
            }
            Panel::Themes => {
                for i in 0..THEMES.len() {
                    push(&mut y, PanelRow::Theme(i));
                }
            }
            Panel::Settings => {
                for i in 0..SETTING_LABELS.len() {
                    push(&mut y, PanelRow::Toggle(i));
                }
            }
        }
        Some(PanelGeom {
            rect: Rect::new(x0, top, x1, y + pad),
            title,
            rows,
        })
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        let l = &self.layout;
        if let Some(pg) = self.panel_geom() {
            if pg.rect.contains(x, y) {
                for (i, (r, kind)) in pg.rows.iter().enumerate() {
                    if r.contains(x, y) && *kind != PanelRow::Empty {
                        return Hit::PanelRow(i);
                    }
                }
                return Hit::PanelBody;
            }
        }
        if l.chevron_hit().contains(x, y) {
            return Hit::Chevron;
        }
        for icon in [IconKind::Home, IconKind::Star, IconKind::Refresh] {
            if l.icon_hit(icon).contains(x, y) {
                return Hit::Icon(icon);
            }
        }
        for i in 0..3 {
            if l.button(i).contains(x, y) {
                return Hit::Button(i);
            }
        }
        if y < l.grid().y0 {
            return Hit::Header;
        }
        match self.view {
            View::Year => match l.cell_at(x, y) {
                Some((row, col)) => match Date::new(self.year, row as u8 + 1, col as u8 + 1) {
                    Some(d) => Hit::Day(d),
                    None => Hit::EmptyCell,
                },
                None => Hit::None,
            },
            View::Day => self.hit_day(x, y),
        }
    }

    fn hit_day(&self, x: f32, y: f32) -> Hit {
        let g = self.day_geom();
        if g.prev.contains(x, y) {
            return Hit::DayPrev;
        }
        if g.next.contains(x, y) {
            return Hit::DayNext;
        }
        if g.back_btn.contains(x, y) {
            return Hit::DayBack;
        }
        if g.new_btn.contains(x, y) {
            return Hit::DayNew;
        }
        if !g.timeline.contains(x, y) {
            return Hit::None;
        }
        let rects = self.event_rects(&g);
        let edge = self.layout.d(14.0).max(4.0);
        // The selected event is drawn last (on top), so test it first.
        let ordered = rects
            .iter()
            .filter(|(id, _)| Some(*id) == self.sel_event)
            .chain(
                rects
                    .iter()
                    .rev()
                    .filter(|(id, _)| Some(*id) != self.sel_event),
            );
        for &(id, r) in ordered {
            if Some(id) == self.sel_event {
                if let Some(dr) = self.delete_rect(r) {
                    if dr.contains(x, y) {
                        return Hit::Event {
                            id,
                            part: EventPart::Delete,
                        };
                    }
                }
            }
            if r.contains(x, y) {
                let part = if r.h() > edge * 3.0 && y < r.y0 + edge {
                    EventPart::Top
                } else if r.h() > edge * 3.0 && y >= r.y1 - edge {
                    EventPart::Bottom
                } else {
                    EventPart::Body
                };
                return Hit::Event { id, part };
            }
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
                self.scroll = self.scroll.clamp(0.0, self.max_scroll());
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
                // Another window took the mouse (for example Alt+Tab). Keep
                // a move or resize as it is, but drop an unfinished new event.
                if let Some(drag) = self.drag {
                    if matches!(drag, Drag::Create { .. }) {
                        self.drag = None;
                    } else {
                        self.finish_drag();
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
                    r.repaint = e.field.insert(c);
                }
            }
            Input::Paste(s) => {
                if let Some(e) = self.edit.as_mut() {
                    r.repaint = e.field.insert_str(&s);
                }
            }
            Input::Tick { today, minute, ms } => {
                self.now_ms = ms;
                let minute = minute.min(DAY_MINUTES - 1);
                if today != self.today {
                    self.today = today;
                    r.repaint = true;
                }
                if minute != self.now_min {
                    self.now_min = minute;
                    if (self.view == View::Day && self.selected == self.today)
                        || self.panel == Some(Panel::Notifications)
                    {
                        r.repaint = true;
                    }
                }
                if let Some(t) = &self.toast {
                    if ms >= t.until_ms {
                        self.toast = None;
                        r.repaint = true;
                    }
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

    fn mouse_down(&mut self, x: f32, y: f32, button: Button, double: bool, r: &mut Response) {
        let hit = self.hit(x, y);
        // An open panel takes the click; a click outside closes it.
        if self.panel.is_some() {
            match hit {
                Hit::PanelRow(i) => {
                    if button == Button::Left {
                        self.activate_panel_row(i);
                    }
                }
                Hit::PanelBody => {}
                Hit::Button(i) if button == Button::Left => self.toggle_panel(i),
                _ => self.panel = None,
            }
            return;
        }
        // A click anywhere except on the event being edited commits the edit.
        if let Some(e) = &self.edit {
            let same = matches!(hit, Hit::Event { id, part: EventPart::Body } if id == e.id);
            if !same {
                self.commit_edit();
            }
        }
        if button == Button::Right {
            match hit {
                Hit::Chevron => self.step(-1),
                Hit::Day(d) => self.select(d),
                _ => {}
            }
            return;
        }
        match hit {
            Hit::None | Hit::Header | Hit::EmptyCell | Hit::PanelBody | Hit::PanelRow(_) => {
                self.sel_event = None;
            }
            Hit::Chevron => self.step(1),
            Hit::Icon(IconKind::Home) => self.go_today(),
            Hit::Icon(IconKind::Star) => self.toggle_star(),
            Hit::Icon(IconKind::Refresh) => self.reload(),
            Hit::Button(i) => self.toggle_panel(i),
            Hit::Day(d) => {
                self.select(d);
                if double {
                    self.open_day(d);
                }
            }
            Hit::DayPrev => self.change_day(-1),
            Hit::DayNext => self.change_day(1),
            Hit::DayBack => self.back_to_year(),
            Hit::DayNew => self.new_event(),
            Hit::Event { id, part } => match part {
                EventPart::Delete => self.delete_event(id),
                EventPart::Top => {
                    self.sel_event = Some(id);
                    self.drag = Some(Drag::ResizeTop { id });
                    r.capture = Some(true);
                }
                EventPart::Bottom => {
                    self.sel_event = Some(id);
                    self.drag = Some(Drag::ResizeBottom { id });
                    r.capture = Some(true);
                }
                EventPart::Body => {
                    if double {
                        self.start_edit(id, false);
                    } else if self.edit.as_ref().is_some_and(|e| e.id == id) {
                        self.place_caret(id, x);
                    } else {
                        self.sel_event = Some(id);
                        let g = self.day_geom();
                        if let Some(e) = self.store.get(id) {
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
                if double {
                    let start = snap_down(m, 30.0).min(DAY_MINUTES - 60);
                    self.create_event(start, start + 60);
                } else {
                    let a = snap_down(m, 15.0);
                    self.drag = Some(Drag::Create {
                        anchor: a,
                        current: a,
                        start_y: y,
                        moved: false,
                    });
                    r.capture = Some(true);
                }
            }
        }
    }

    fn drag_to(&mut self, y: f32) {
        let Some(drag) = self.drag else {
            return;
        };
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
                    self.store.set_times(id, start, start + duration);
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
                if let Some(end) = self.store.get(id).map(|e| e.end) {
                    let start = snap_round(m, 15.0).min(end - MIN_DURATION);
                    self.store.set_times(id, start, end);
                }
            }
            Drag::ResizeBottom { id } => {
                if let Some(start) = self.store.get(id).map(|e| e.start) {
                    let end = snap_round(m, 15.0).clamp(start + MIN_DURATION, DAY_MINUTES);
                    self.store.set_times(id, start, end);
                }
            }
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
                if moved {
                    let start = anchor.min(current);
                    let end = anchor.max(current).max(start + MIN_DURATION);
                    self.create_event(start, end);
                }
            }
            Drag::Move { moved, .. } => {
                if moved {
                    self.persist();
                }
            }
            Drag::ResizeTop { .. } | Drag::ResizeBottom { .. } => self.persist(),
        }
    }

    fn wheel(&mut self, x: f32, y: f32, notches: f32) -> bool {
        if self.panel.is_some() || !notches.is_finite() {
            return false;
        }
        let over_timeline = self.view == View::Day && self.day_geom().timeline.contains(x, y);
        if over_timeline {
            self.scroll_by(-notches * 60.0);
            if self.drag.is_some() {
                self.drag_to(y);
            }
            return true;
        }
        if self.drag.is_some() {
            return false;
        }
        self.wheel_acc += notches;
        let steps = self.wheel_acc.trunc();
        if steps == 0.0 {
            return false;
        }
        self.wheel_acc -= steps;
        // Wheel up goes back in time.
        self.step(-(steps as i32));
        true
    }

    fn key(&mut self, key: Key, mods: Mods) -> bool {
        if self.edit.is_some() {
            match key {
                Key::Enter | Key::Tab => self.commit_edit(),
                Key::Escape => self.cancel_edit(),
                _ => {
                    let Some(e) = self.edit.as_mut() else {
                        return false;
                    };
                    let f = &mut e.field;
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
        if key == Key::Escape && self.panel.is_some() {
            self.panel = None;
            return true;
        }
        if mods.ctrl && key == Key::Char('N') {
            self.panel = None;
            if self.view == View::Year {
                self.open_day(self.selected);
            }
            self.new_event();
            return true;
        }
        match self.view {
            View::Year => match key {
                Key::Left => self.select(self.selected.add_days(-1)),
                Key::Right => self.select(self.selected.add_days(1)),
                Key::Up => self.select(self.selected.add_months(-1)),
                Key::Down => self.select(self.selected.add_months(1)),
                Key::PageUp => self.step(-1),
                Key::PageDown => self.step(1),
                Key::Home => self.go_today(),
                Key::Enter => self.open_day(self.selected),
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
                Key::Up => self.scroll_by(-60.0),
                Key::Down => self.scroll_by(60.0),
                Key::PageUp => self.scroll_by(-360.0),
                Key::PageDown => self.scroll_by(360.0),
                Key::Home => self.go_today(),
                Key::Delete | Key::Backspace => match self.sel_event {
                    Some(id) => self.delete_event(id),
                    None => return false,
                },
                Key::Enter => match self.sel_event {
                    Some(id) => self.start_edit(id, false),
                    None => return false,
                },
                _ => return false,
            },
        }
        true
    }

    // ----- actions -----

    fn select(&mut self, d: Date) {
        self.selected = d;
        self.year = d.year;
    }

    /// Chevron / wheel step: a year in the year view, a day in the day view.
    fn step(&mut self, n: i32) {
        match self.view {
            View::Year => {
                let y =
                    (self.year as i64 + n as i64).clamp(MIN_YEAR as i64, MAX_YEAR as i64) as i32;
                self.year = y;
                self.selected = self.selected.with_year(y);
            }
            View::Day => self.change_day(n as i64),
        }
    }

    fn go_today(&mut self) {
        self.commit_edit();
        self.drag = None;
        self.panel = None;
        self.view = View::Year;
        self.sel_event = None;
        self.select(self.today);
    }

    fn open_day(&mut self, d: Date) {
        self.commit_edit();
        self.panel = None;
        self.view = View::Day;
        self.select(d);
        self.sel_event = None;
        self.scroll = self.default_scroll(d);
    }

    fn back_to_year(&mut self) {
        self.commit_edit();
        self.drag = None;
        self.view = View::Year;
        self.sel_event = None;
    }

    fn change_day(&mut self, n: i64) {
        self.commit_edit();
        self.drag = None;
        let d = self.selected.add_days(n);
        self.select(d);
        self.sel_event = None;
        self.scroll = self.default_scroll(d);
    }

    fn default_scroll(&self, d: Date) -> f32 {
        let m = match self.store.events_on(d).first() {
            Some(e) => e.start as f32 - 60.0,
            None if d == self.today => self.now_min as f32 - 120.0,
            None => 7.0 * 60.0,
        };
        ((m / 60.0).floor() * 60.0).clamp(0.0, self.max_scroll())
    }

    fn scroll_by(&mut self, minutes: f32) {
        self.scroll = (self.scroll + minutes).clamp(0.0, self.max_scroll());
    }

    fn ensure_visible(&mut self, start: u16, end: u16) {
        let span = VISIBLE_HOURS * 60.0;
        let (s, e) = (start as f32, end as f32);
        if s < self.scroll {
            self.scroll = s - 30.0;
        } else if e > self.scroll + span {
            self.scroll = (e - span + 30.0).min(s - 30.0);
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    fn toggle_panel(&mut self, i: usize) {
        self.commit_edit();
        let p = Panel::from_index(i);
        self.panel = if self.panel == Some(p) { None } else { Some(p) };
    }

    fn activate_panel_row(&mut self, i: usize) {
        let Some(pg) = self.panel_geom() else {
            return;
        };
        let Some(&(_, kind)) = pg.rows.get(i) else {
            return;
        };
        match kind {
            PanelRow::Upcoming { id, date } => {
                self.open_day(date);
                self.sel_event = Some(id);
                if let Some((s, e)) = self.store.get(id).map(|e| (e.start, e.end)) {
                    self.ensure_visible(s, e);
                }
            }
            PanelRow::Empty => {}
            PanelRow::Theme(t) => {
                self.store.settings.theme = t.min(THEMES.len() - 1);
                self.persist();
            }
            PanelRow::Toggle(t) => {
                let s = &mut self.store.settings;
                match t {
                    0 => s.clock24 = !s.clock24,
                    1 => s.shade_weekends = !s.shade_weekends,
                    _ => s.show_counter = !s.show_counter,
                }
                self.persist();
            }
        }
    }

    fn toggle_star(&mut self) {
        let on = self.store.toggle_star(self.selected);
        self.persist();
        let label = format!("{} {}", self.selected.short_label(), self.selected.year);
        self.show_toast(if on {
            format!("Starred {label}")
        } else {
            format!("Star removed from {label}")
        });
    }

    fn reload(&mut self) {
        self.commit_edit();
        self.drag = None;
        if self.store.path().is_none() {
            self.show_toast("No data file to reload");
            return;
        }
        match self.store.reload() {
            Ok(()) => {
                if self
                    .sel_event
                    .is_some_and(|id| self.store.get(id).is_none())
                {
                    self.sel_event = None;
                }
                self.show_toast("Reloaded");
            }
            Err(e) => self.show_toast(format!("Could not reload: {e}")),
        }
    }

    fn new_event(&mut self) {
        if self.view != View::Day {
            return;
        }
        let start = if self.selected == self.today {
            (snap_down(self.now_min as f32, 60.0) + 60).min(DAY_MINUTES - 60)
        } else {
            9 * 60
        };
        self.create_event(start, start + 60);
    }

    fn create_event(&mut self, start: u16, end: u16) {
        let id = self.store.add(self.selected, start, end, "");
        self.persist();
        self.ensure_visible(start, end);
        self.start_edit(id, true);
    }

    fn start_edit(&mut self, id: u64, is_new: bool) {
        self.commit_edit();
        let Some(title) = self.store.get(id).map(|e| e.title.clone()) else {
            return;
        };
        self.sel_event = Some(id);
        self.edit = Some(Edit {
            id,
            field: TextEdit::new(&title),
            is_new,
        });
    }

    fn place_caret(&mut self, id: u64, x: f32) {
        let g = self.day_geom();
        let Some(r) = self
            .event_rects(&g)
            .into_iter()
            .find(|(i, _)| *i == id)
            .map(|(_, r)| r)
        else {
            return;
        };
        let Some(e) = self.edit.as_ref() else {
            return;
        };
        let size = render::event_title_size(&self.layout);
        let offset = render::edit_scroll(
            &self.text,
            &e.field,
            size,
            render::edit_width(&self.layout, r),
        );
        let x0 = r.x0 + self.layout.d(16.0);
        let idx = self.text.index_at(&e.field.text, size, x - x0 + offset);
        if let Some(e) = self.edit.as_mut() {
            e.field.set_caret(idx);
        }
    }

    fn commit_edit(&mut self) {
        let Some(e) = self.edit.take() else {
            return;
        };
        let typed = e.field.text.trim();
        let title = if !typed.is_empty() {
            typed.to_string()
        } else if e.is_new {
            "New event".to_string()
        } else {
            match self.store.get(e.id) {
                Some(ev) => ev.title.clone(),
                None => return,
            }
        };
        if self.store.set_title(e.id, &title) {
            self.persist();
        }
    }

    fn cancel_edit(&mut self) {
        let Some(e) = self.edit.take() else {
            return;
        };
        if e.is_new {
            self.store.remove(e.id);
            if self.sel_event == Some(e.id) {
                self.sel_event = None;
            }
            self.persist();
        }
    }

    fn delete_event(&mut self, id: u64) {
        if self.edit.as_ref().is_some_and(|e| e.id == id) {
            self.edit = None;
        }
        if let Some(
            Drag::Move { id: d, .. } | Drag::ResizeTop { id: d } | Drag::ResizeBottom { id: d },
        ) = self.drag
        {
            if d == id {
                self.drag = None;
            }
        }
        if self.store.remove(id).is_some() {
            self.persist();
            self.show_toast("Event deleted");
        }
        if self.sel_event == Some(id) {
            self.sel_event = None;
        }
    }

    fn persist(&mut self) {
        if let Err(e) = self.store.save() {
            self.show_toast(format!("Could not save: {e}"));
        }
    }
}

#[cfg(test)]
mod tests;
