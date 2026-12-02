//! Drawing of the header, the year grid (home, special view, habit chart),
//! the day timeline, panels and toasts.

use super::{
    duration_label, App, Drag, EvBox, EventPart, Hit, Item, Mode, Panel, Ui, View, CARD_ANGLE,
};
use crate::canvas::{rgb, Canvas, Color, Rect};
use crate::date::{
    days_in_month, days_in_year, format_mdy_short, format_time, Date, MONTH_SHORT, WEEKDAY_SHORT,
};
use crate::icons;
use crate::layout::{IconKind, Layout};
use crate::raster::{pt, Path, Pt};
use crate::store::{Event, Mark, MIN_DURATION};
use crate::text::{Align, Text};
use crate::theme::{Palette, Rgb};

const DAY_NUMBERS: [&str; 31] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17",
    "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
];

/// Draws a ring (circle outline).
fn ring(c: &mut Canvas, cx: f32, cy: f32, r: f32, width: f32, color: Color) {
    let mut circle = Path::new();
    circle.circle(cx, cy, r);
    let mut p = Path::new();
    p.stroke_of(&circle, width);
    c.fill_path(&p, color);
}

/// Filled check box with a check mark, or an empty outline.
fn check_box(c: &mut Canvas, l: &Layout, pal: &Palette, r: Rect, on: bool) {
    let radius = r.w() * 0.26;
    if on {
        c.fill_round_rect(r, radius, pal.text);
        let mut p = Path::new();
        icons::check(&mut p, r.x0, r.y0, r.w(), (r.w() * 0.13).max(1.2));
        c.fill_path(&p, pal.on_text);
    } else {
        c.stroke_round_rect(r, radius, (l.d(4.0)).max(1.0), pal.text);
    }
}

/// Header pill button.
#[allow(clippy::too_many_arguments)]
fn pill(
    c: &mut Canvas,
    t: &mut Text,
    l: &Layout,
    pal: &Palette,
    r: Rect,
    label: &str,
    active: bool,
    hover: bool,
) {
    let radius = r.h() / 2.0;
    if active {
        c.fill_round_rect(r, radius, pal.text);
    } else if hover {
        c.fill_round_rect(r, radius, pal.hover);
    }
    c.stroke_round_rect(r, radius, l.line(), pal.text);
    let size = t.fit(label, l.button_text_size(), r.w() - l.d(60.0));
    t.draw_centered(c, label, r, size, if active { pal.front } else { pal.text });
}

fn hover_disc(c: &mut Canvas, pal: &Palette, r: Rect) {
    c.fill_circle(r.cx(), r.cy(), r.w().min(r.h()) * 0.45, pal.hover);
}

/// Rotates a local point about (cx, cy).
fn rot(cx: f32, cy: f32, sin: f32, cos: f32, x: f32, y: f32) -> (f32, f32) {
    (cx + x * cos - y * sin, cy + x * sin + y * cos)
}

impl App {
    pub(super) fn render_frame(&mut self) {
        let pal = self.palette();
        let l = self.layout;
        self.canvas.reset_clip();
        self.canvas.clear(pal.back);
        self.draw_header(&pal, &l);
        match self.view {
            View::Year => self.draw_year(&pal, &l),
            View::Day => self.draw_day(&pal, &l),
        }
        if let Some(ui) = self.panel_ui() {
            let p = self.panel_progress();
            let r = ui.rect;
            let reveal = Rect::new(
                r.x0 - l.d(4.0),
                r.y0 - l.d(4.0),
                r.x1 + l.d(20.0),
                r.y0 + (r.h() + l.d(20.0)) * p,
            );
            self.draw_ui(&ui, &pal, &l, reveal);
        }
        if let Some(ui) = self.picker_ui() {
            self.draw_ui(&ui, &pal, &l, Rect::new(0.0, 0.0, l.w, l.h));
        }
        self.draw_toast(&pal, &l);
        self.canvas.reset_clip();
    }

    // ----- header -----

    fn draw_header(&mut self, pal: &Palette, l: &Layout) {
        let hover = self.hover;
        let mode = self.mode;
        let view = self.view;
        let menu_open = matches!(self.panel, Some(Panel::SpecialMenu | Panel::HabitMenu));
        let title_hover = matches!(hover, Hit::Title | Hit::MenuTitle);
        let title_rect = self.title_rect();
        let date_label = format_mdy_short(self.selected);
        let clock = if self.store.settings.day_counter {
            format!(
                "{}/{}",
                self.selected.ordinal(),
                days_in_year(self.selected.year)
            )
        } else {
            format_time(self.now_min, self.store.settings.military)
        };
        let mode_title = self.mode_title();
        let labels: Vec<&'static str> = (0..3).map(|i| self.button_label(i)).collect();
        let active = [
            matches!(self.panel, Some(Panel::Notifications | Panel::UpdateChart))
                || (mode == Mode::Special && matches!(self.panel, Some(Panel::EventForm(_)))),
            matches!(self.panel, Some(Panel::Themes | Panel::ThemeEditor(_))),
            self.panel == Some(Panel::Settings),
        ];
        let (c, t) = (&mut self.canvas, &mut self.text);

        // Middle band, then the front surface with the tab curve.
        c.fill_rect(l.toolbar(), pal.middle);
        let m = |x: f32, y: f32| (l.lx(x), l.y(y));
        let bottom = l.y(474.621);
        let mut p = Path::new();
        let (x, y) = m(0.0, 176.45);
        p.move_to(x, y);
        let seg = |p: &mut Path, a: (f32, f32), b: (f32, f32), e: (f32, f32)| {
            let (a, b, e) = (m(a.0, a.1), m(b.0, b.1), m(e.0, e.1));
            p.cubic_to(a.0, a.1, b.0, b.1, e.0, e.1);
        };
        seg(
            &mut p,
            (17.665, 170.756),
            (36.506, 167.68),
            (56.066, 167.68),
        );
        let (x, y) = m(1222.97, 167.68);
        p.line_to(x, y);
        seg(
            &mut p,
            (1302.657, 167.68),
            (1387.868, 229.914),
            (1446.675, 331.063),
        );
        seg(
            &mut p,
            (1489.286, 404.356),
            (1567.004, 474.621),
            (1708.382, 474.621),
        );
        p.line_to(l.lx(1708.382), bottom + 2.0);
        p.line_to(0.0, bottom + 2.0);
        p.close();
        c.fill_path(&p, pal.front);
        c.fill_rect(Rect::new(0.0, bottom, l.w, l.h), pal.front);

        // Title and clock.
        if title_hover {
            c.fill_round_rect(title_rect, l.d(24.0), pal.hover);
        }
        if view == View::Day || mode == Mode::Home {
            let (x, base) = l.date_origin();
            t.draw(c, &date_label, x, base, l.date_size(), pal.text);
            if view == View::Year {
                let (x, base) = l.clock_origin();
                t.draw(c, &clock, x, base, l.clock_size(), pal.muted);
            }
        } else {
            if !menu_open {
                let (cx, cy) = l.mode_chevron();
                let mut p = Path::new();
                icons::chevron_rotated(&mut p, cx, cy, l.s, 0.0);
                c.fill_path(&p, pal.text);
            }
            let (x, base) = l.mode_title_origin();
            t.draw(c, mode_title, x, base, l.mode_title_size(), pal.text);
            let (x, base) = l.mode_clock_origin();
            t.draw(c, &clock, x, base, l.clock_size(), pal.muted);
        }

        // Mode icons: the active one is filled (or bold).
        for (icon, im) in [
            (IconKind::Home, Mode::Home),
            (IconKind::Star, Mode::Special),
            (IconKind::Refresh, Mode::Habit),
        ] {
            if hover == Hit::Mode(im) {
                hover_disc(c, pal, l.icon_hit(icon));
            }
            let map = |x: f32, y: f32| (l.rx(x), l.y(y));
            let mut p = Path::new();
            match icon {
                IconKind::Home => icons::home(&mut p, &map),
                IconKind::Star => icons::star(&mut p, &map),
                IconKind::Refresh => icons::refresh(&mut p, &map),
            }
            let on = mode == im;
            if on && icon != IconKind::Refresh {
                c.fill_path(&p, pal.text);
            } else {
                let w = if on { l.d(6.0) } else { l.d(2.0) };
                let mut s = Path::new();
                s.stroke_of(&p, w.max(1.0));
                c.fill_path(&s, pal.text);
            }
        }

        for (i, label) in labels.iter().enumerate() {
            pill(
                c,
                t,
                l,
                pal,
                l.button(i),
                label,
                active[i],
                hover == Hit::Button(i),
            );
        }
    }

    // ----- year grid -----

    /// Events of each day of `year` (index: ordinal - 1).
    fn year_events(&self, year: i32) -> Vec<Vec<&Event>> {
        let n = days_in_year(year) as usize;
        let mut out: Vec<Vec<&Event>> = vec![Vec::new(); n];
        let (first, last) = (Date::new(year, 1, 1), Date::new(year, 12, 31));
        let (Some(first), Some(last)) = (first, last) else {
            return out;
        };
        for e in self.store.all_events() {
            if e.start_date > last || e.end_date < first {
                continue;
            }
            let s = e.start_date.max(first);
            let en = e.end_date.min(last);
            for k in s.to_days()..=en.to_days() {
                let d = Date::from_days(k);
                if e.segment_on(d).is_some() {
                    out[d.ordinal() as usize - 1].push(e);
                }
            }
        }
        out
    }

    /// Solid background of a day cell (before the past shade).
    fn cell_fill(&self, pal: &Palette, d: Date, day_events: &[&Event]) -> Color {
        match self.mode {
            Mode::Home => {
                if self.store.settings.shade_weekends && d.is_weekend() {
                    pal.weekend
                } else {
                    pal.front
                }
            }
            Mode::Special => self
                .store
                .special_color(d, day_events)
                .map(rgb)
                .unwrap_or(pal.front),
            Mode::Habit => pal.front,
        }
    }

    #[allow(clippy::needless_range_loop)]
    fn draw_year(&mut self, pal: &Palette, l: &Layout) {
        let (xs, ys) = l.grid_lines();
        let year = self.selected.year;
        let sel = self.selected;
        let today = self.today;
        let hover = self.hover;
        let mode = self.mode;
        let per_day = self.year_events(year);
        let habits: Vec<(u32, Rgb)> = self
            .store
            .habits
            .iter()
            .filter(|h| h.visible)
            .map(|h| (h.id, h.color))
            .collect();
        let cell = |row: usize, col: usize| Rect::new(xs[col], ys[row], xs[col + 1], ys[row + 1]);

        // Backgrounds and marks for every day.
        let mut fills: Vec<(Rect, Color)> = Vec::with_capacity(372);
        let mut tris: Vec<(Path, Color)> = Vec::new();
        let mut dots: Vec<(f32, f32, Color)> = Vec::new();
        let mut sel_fill = pal.front;
        for row in 0..12 {
            let month = row as u8 + 1;
            for col in 0..days_in_month(year, month) as usize {
                let Some(d) = Date::new(year, month, col as u8 + 1) else {
                    continue;
                };
                let r = cell(row, col);
                let evs = &per_day[d.ordinal() as usize - 1];
                let fill = self.cell_fill(pal, d, evs);
                if d == sel {
                    sel_fill = fill;
                }
                if fill != pal.front {
                    fills.push((r, fill));
                }
                match mode {
                    Mode::Habit if !habits.is_empty() => {
                        let n = habits.len() as f32;
                        for (i, &(hid, color)) in habits.iter().enumerate() {
                            let x0 = (r.x0 + r.w() * i as f32 / n).round();
                            let x1 = (r.x0 + r.w() * (i + 1) as f32 / n).round();
                            match self.store.mark(hid, d) {
                                Some(Mark::Yes) => {
                                    fills.push((Rect::new(x0, r.y0, x1, r.y1), rgb(color)))
                                }
                                Some(Mark::Sorta) => {
                                    let mut p = Path::new();
                                    p.polygon(&[pt(x0, r.y1), pt(x0, r.y0), pt(x1, r.y0)]);
                                    tris.push((p, rgb(color)));
                                }
                                _ => {}
                            }
                        }
                    }
                    Mode::Home => {
                        for (i, e) in evs.iter().take(3).enumerate() {
                            let cx = r.x0 + l.d(16.0) + i as f32 * l.d(20.0);
                            dots.push((cx, r.y0 + l.d(58.0), rgb(self.store.event_color(e))));
                        }
                    }
                    _ => {}
                }
            }
        }
        let past_end = if mode != Mode::Habit && today.year >= year {
            if today.year > year {
                Some((12usize, 0usize))
            } else {
                Some((today.month as usize - 1, today.day as usize - 1))
            }
        } else {
            None
        };
        let lw = l.line();
        let half = (lw / 2.0).floor();
        let store_days = |row: usize| days_in_month(year, row as u8 + 1) as usize;
        let (c, t) = (&mut self.canvas, &mut self.text);
        for (r, color) in &fills {
            c.fill_rect(*r, *color);
        }
        for (p, color) in &tris {
            c.fill_path(p, *color);
        }
        // Days before today.
        if let Some((prow, pcol)) = past_end {
            for row in 0..prow.min(12) {
                c.fill_rect(
                    Rect::new(xs[0], ys[row], xs[store_days(row)], ys[row + 1]),
                    pal.past,
                );
            }
            if prow < 12 && pcol > 0 {
                c.fill_rect(Rect::new(xs[0], ys[prow], xs[pcol], ys[prow + 1]), pal.past);
            }
        }
        if let Hit::Day(d) = hover {
            if d.year == year && d != sel {
                c.fill_rect(cell(d.month as usize - 1, d.day as usize - 1), pal.hover);
            }
        }

        // Grid lines.
        for &y in &ys {
            c.fill_rect(
                Rect::new(xs[0] - half, y - half, xs[31] - half + lw, y - half + lw),
                pal.grid,
            );
        }
        for &x in &xs {
            c.fill_rect(
                Rect::new(x - half, ys[0] - half, x - half + lw, ys[12] - half + lw),
                pal.grid,
            );
        }

        // Labels and event dots.
        let size = l.d(36.0);
        for row in 0..12 {
            let month = row as u8 + 1;
            for col in 0..days_in_month(year, month) as usize {
                let Some(d) = Date::new(year, month, col as u8 + 1) else {
                    continue;
                };
                let r = cell(row, col);
                t.draw(
                    c,
                    WEEKDAY_SHORT[d.weekday()],
                    r.x0 + l.d(7.0),
                    r.y0 + l.d(29.67),
                    size,
                    pal.text,
                );
                t.draw_aligned(
                    c,
                    DAY_NUMBERS[col],
                    r.x1 - l.d(6.2),
                    r.y1 - l.d(11.0),
                    size,
                    pal.text,
                    Align::Right,
                );
            }
            let msize = l.d(63.5);
            let base = (ys[row] + ys[row + 1]) / 2.0 + t.cap(msize) / 2.0;
            t.draw_aligned(
                c,
                MONTH_SHORT[row],
                l.month_label_x(),
                base,
                msize,
                pal.month,
                Align::Center,
            );
        }
        let dot_r = l.d(7.0).max(1.5);
        for (cx, cy, color) in dots {
            c.fill_circle(cx, cy, dot_r, color);
            ring(c, cx, cy, dot_r, lw.min(dot_r * 0.5), pal.text);
        }

        // Today's outline when another day is selected.
        if today.year == year && today != sel {
            let r = cell(today.month as usize - 1, today.day as usize - 1);
            let w = l.d(6.0).round().max(2.0);
            c.stroke_rect(
                Rect::new(r.x0 - half, r.y0 - half, r.x1 - half + lw, r.y1 - half + lw),
                w,
                pal.text,
            );
        }

        // The selected day: a tilted card.
        let r = cell(sel.month as usize - 1, sel.day as usize - 1);
        let p = self.card_progress();
        self.draw_card(pal, l, r, sel, sel_fill, p);
    }

    fn draw_card(&mut self, pal: &Palette, l: &Layout, r: Rect, d: Date, fill: Color, p: f32) {
        let angle = CARD_ANGLE * p;
        let (sin, cos) = angle.sin_cos();
        let (cx, cy) = (r.cx(), r.cy());
        let (hw, hh) = (r.w() / 2.0, r.h() / 2.0);
        let corners = |ex: f32| -> Vec<Pt> {
            [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .iter()
                .map(|&(sx, sy)| {
                    let (x, y) = rot(cx, cy, sin, cos, sx * (hw + ex), sy * (hh + ex));
                    pt(x, y)
                })
                .collect()
        };
        let border = l.d(5.0).max(2.0);
        let c = &mut self.canvas;
        let mut outer = Path::new();
        outer.polygon(&corners(border));
        c.fill_path(&outer, pal.text);
        let mut inner = Path::new();
        inner.polygon(&corners(0.0));
        c.fill_path(&inner, fill);
        let grow = 1.0 + 0.4 * p;
        let size = l.d(36.0) * grow;
        let t = &mut self.text;
        let wd = WEEKDAY_SHORT[d.weekday()];
        let (x, y) = rot(
            cx,
            cy,
            sin,
            cos,
            -hw + l.d(4.0),
            -hh + l.d(30.0) * (0.4 + 0.6 * grow / 1.4) + l.d(4.0) * p,
        );
        t.draw_rotated(c, wd, x, y, size, angle, pal.text);
        let num = DAY_NUMBERS[d.day as usize - 1];
        let w = t.width(num, size);
        let (x, y) = rot(cx, cy, sin, cos, hw - l.d(9.0) - w, hh - l.d(8.0));
        t.draw_rotated(c, num, x, y, size, angle, pal.text);
    }

    // ----- day view -----

    fn draw_day(&mut self, pal: &Palette, l: &Layout) {
        let g = self.day_geom();
        let grid = g.grid;
        let boxes = self.event_boxes(&g);
        let mil = self.store.settings.military;
        let hover = self.hover;
        let sel = self.sel_event;
        let lw = l.line();
        let ghost = match self.drag {
            Some(Drag::Create {
                anchor,
                current,
                moved: true,
                ..
            }) => {
                let s = anchor.min(current);
                Some((s, anchor.max(current).max(s + MIN_DURATION)))
            }
            _ => None,
        };
        let now = (self.selected == self.today).then_some(self.now_min);
        // Text of each block, prepared before drawing.
        struct Block {
            b: EvBox,
            lines: Vec<(String, f32, f32)>,
            notify: Option<(f32, bool)>,
            del: Option<Rect>,
            fg: Color,
            large: bool,
        }
        let mut blocks = Vec::with_capacity(boxes.len());
        for b in boxes {
            let Some(e) = self.store.event(b.id) else {
                continue;
            };
            let fg = pal.text_on(b.color);
            let r = b.rect;
            let (del, _) = self.event_parts(&b);
            let title = if e.title.is_empty() {
                "Untitled".to_string()
            } else {
                e.title.clone()
            };
            let mut lines = Vec::new();
            let mut notify = None;
            if b.circle {
                let mins = (b.seg.1 - b.seg.0).to_string();
                lines.push((mins, r.cx(), l.d(19.7)));
            } else if self.is_large_block(r) {
                let (ls, nb) = self.large_block_lines(&b);
                for (s, base) in ls {
                    lines.push((s, base, l.d(31.0)));
                }
                notify = nb.map(|base| (base, e.notify));
            } else {
                let size = l.d(19.7);
                let max_w = r.w() - l.d(20.8) - l.d(70.0);
                if r.h() >= l.d(46.0) {
                    lines.push((
                        self.text.ellipsize(&title, size, max_w),
                        r.y0 + l.d(21.7),
                        size,
                    ));
                    let time = format!("Time : {}", self.time_label(e, b.seg));
                    lines.push((
                        self.text.ellipsize(&time, size, max_w + l.d(50.0)),
                        r.y0 + l.d(41.6),
                        size,
                    ));
                } else {
                    let base = r.cy() + self.text.cap(size) / 2.0;
                    lines.push((self.text.ellipsize(&title, size, max_w), base, size));
                }
            }
            let large = !b.circle && self.is_large_block(r);
            blocks.push(Block {
                b,
                lines,
                notify,
                del,
                fg,
                large,
            });
        }
        let hint = "Click empty to add, double-click to edit events";
        let (c, t) = (&mut self.canvas, &mut self.text);

        let (hx, hb) = l.day_hint();
        t.draw(c, hint, hx, hb, l.d(48.0), pal.text);

        // Hour rows.
        let lsize = l.d(30.0);
        let lcap = t.cap(lsize);
        for hour in 0..24u16 {
            let y0 = (grid.y0 + g.row_h * hour as f32).round();
            let y1 = (grid.y0 + g.row_h * (hour + 1) as f32).round();
            if hour % 2 == 1 {
                c.fill_rect(Rect::new(grid.x0, y0, grid.x1, y1), pal.weekend);
            }
            let label = format_time(hour * 60, mil);
            t.draw_aligned(
                c,
                &label,
                grid.x0 - l.d(16.0),
                (y0 + y1) / 2.0 + lcap / 2.0,
                lsize,
                pal.text,
                Align::Right,
            );
        }
        if hover == Hit::Timeline {
            if let Some((_, my)) = self.mouse {
                let m = ((my - grid.y0) / g.row_h).floor().clamp(0.0, 23.0);
                let y0 = (grid.y0 + g.row_h * m).round();
                let y1 = (grid.y0 + g.row_h * (m + 1.0)).round();
                c.fill_rect(Rect::new(grid.x0, y0, grid.x1, y1), pal.hover);
            }
        }
        let half = (lw / 2.0).floor();
        c.stroke_rect(
            Rect::new(
                grid.x0 - half,
                grid.y0 - half,
                grid.x1 - half + lw,
                grid.y1 - half + lw,
            ),
            lw,
            pal.grid,
        );

        // Events; the selected one last (on top).
        let inner = grid;
        let order = (0..blocks.len())
            .filter(|&i| Some(blocks[i].b.id) != sel)
            .chain((0..blocks.len()).filter(|&i| Some(blocks[i].b.id) == sel));
        for i in order {
            let bl = &blocks[i];
            let (b, r) = (&bl.b, bl.b.rect);
            let selected = sel == Some(b.id);
            let body_hover = matches!(hover, Hit::Event { id, .. } if id == b.id);
            let border = if selected { l.d(6.0).max(2.0) } else { lw };
            c.set_clip(inner.expand(l.d(8.0)));
            if b.circle {
                let rad = r.w() / 2.0;
                c.fill_circle(r.cx(), r.cy(), rad, rgb(b.color));
                if body_hover {
                    c.fill_circle(r.cx(), r.cy(), rad, pal.hover);
                }
                ring(c, r.cx(), r.cy(), rad, border, pal.text);
                if let Some((s, x, size)) = bl.lines.first() {
                    t.draw_aligned(
                        c,
                        s,
                        *x,
                        r.cy() + t.cap(*size) / 2.0,
                        *size,
                        bl.fg,
                        Align::Center,
                    );
                }
                continue;
            }
            c.fill_rect(r, rgb(b.color));
            if body_hover {
                c.fill_rect(r, pal.hover);
            }
            c.stroke_rect(
                Rect::new(
                    r.x0 - border / 2.0,
                    r.y0 - border / 2.0,
                    r.x1 + border / 2.0,
                    r.y1 + border / 2.0,
                ),
                border,
                pal.text,
            );
            c.set_clip(r.intersect(&inner));
            let large = bl.large;
            let x0 = r.x0 + if large { l.d(36.5) } else { l.d(20.8) };
            for (s, base, size) in &bl.lines {
                t.draw(c, s, x0, *base, *size, bl.fg);
            }
            if let Some((base, on)) = bl.notify {
                t.draw(c, "Notification?", x0, base, l.d(31.0), bl.fg);
                let s = l.d(24.0);
                let x1 = r.x1 - l.d(32.0);
                let bx = Rect::new(x1 - s, base - s * 0.8, x1, base + s * 0.2);
                if hover
                    == (Hit::Event {
                        id: b.id,
                        part: EventPart::Notify,
                    })
                {
                    c.fill_round_rect(bx.expand(l.d(6.0)), l.d(6.0), pal.hover);
                }
                let fake = Palette {
                    text: bl.fg,
                    on_text: rgb(b.color),
                    ..*pal
                };
                check_box(c, l, &fake, bx, on);
            }
            if let Some(dr) = bl.del {
                if hover
                    == (Hit::Event {
                        id: b.id,
                        part: EventPart::Delete,
                    })
                {
                    c.fill_round_rect(dr, dr.h() / 4.0, pal.hover);
                }
                let size = if large { l.d(14.7) } else { l.d(9.2) };
                let mut p = Path::new();
                icons::close_cross(&mut p, dr.cx(), dr.cy(), size, (size * 0.22).max(1.2));
                c.fill_path(&p, bl.fg);
            }
        }
        c.reset_clip();

        // New event preview while dragging.
        if let Some((s, e)) = ghost {
            let y0 = grid.y0 + s as f32 * g.row_h / 60.0;
            let y1 = grid.y0 + e as f32 * g.row_h / 60.0;
            let x0 = grid.x0 + l.d(459.7).min(grid.w() * 0.2);
            let r = Rect::new(x0, y0, (x0 + l.d(422.0)).min(grid.x1), y1);
            c.fill_rect(r, pal.hover);
            c.stroke_rect(r, l.d(4.0).max(1.0), pal.text);
            c.set_clip(r.intersect(&inner));
            let label = format!(
                "{} ({}-{})",
                duration_label(e - s),
                format_time(s, mil),
                format_time(e, mil)
            );
            t.draw(
                c,
                &label,
                r.x0 + l.d(20.0),
                r.y0 + l.d(36.0),
                l.d(28.0),
                pal.text,
            );
            c.reset_clip();
        }

        // Current time.
        if let Some(m) = now {
            let y = grid.y0 + m as f32 * g.row_h / 60.0;
            let thick = l.d(4.0).max(2.0).round();
            c.fill_rect(
                Rect::new(grid.x0, y - thick / 2.0, grid.x1, y + thick / 2.0),
                pal.delete,
            );
            c.fill_circle(grid.x0, y, l.d(10.0).max(3.0), pal.delete);
        }
    }

    // ----- panels -----

    fn draw_ui(&mut self, ui: &Ui, pal: &Palette, l: &Layout, base_clip: Rect) {
        let (c, t) = (&mut self.canvas, &mut self.text);
        c.set_clip(base_clip);
        for item in &ui.items {
            match item {
                Item::Panel { r, .. } => {
                    let radius = l.d(12.0);
                    let sh = Rect::new(
                        r.x0 + l.d(15.4),
                        r.y0 + l.d(14.2),
                        r.x1 + l.d(15.4),
                        r.y1 + l.d(14.2),
                    );
                    c.fill_round_rect(sh, radius, pal.shadow);
                    c.fill_round_rect(*r, radius, pal.front);
                    c.stroke_round_rect(*r, radius, l.line(), pal.text);
                }
                Item::Round { r, radius, color } => c.fill_round_rect(*r, *radius, *color),
                Item::Text {
                    s,
                    x,
                    base,
                    size,
                    color,
                    align,
                } => {
                    t.draw_aligned(c, s, *x, *base, *size, *color, *align);
                }
                Item::Caret { x, base, size } => {
                    let cap = t.cap(*size);
                    let w = l.d(4.0).max(1.0).round();
                    c.fill_rect(
                        Rect::new(*x, base - cap * 1.25, x + w, base + cap * 0.3),
                        pal.text,
                    );
                }
                Item::Check { r, on } => check_box(c, l, pal, *r, *on),
                Item::Radio { cx, cy, r, on } => {
                    let w = (*r * 0.24).max(1.0);
                    ring(c, *cx, *cy, *r - w / 2.0, w, pal.text);
                    if *on {
                        c.fill_circle(*cx, *cy, *r * 0.48, pal.text);
                    }
                }
                Item::Swatch { r, color, radius } => {
                    c.fill_round_rect(*r, *radius, rgb(*color));
                    c.stroke_round_rect(*r, *radius, l.line(), pal.text);
                }
                Item::Delete { cx, cy, s } => {
                    let mut p = Path::new();
                    icons::delete_cross(&mut p, *cx, *cy, *s);
                    c.fill_path(&p, pal.delete);
                }
                Item::Handle { cx, cy, s } => {
                    let mut p = Path::new();
                    icons::handle_dots(&mut p, *cx, *cy, *s);
                    c.fill_path(&p, pal.text);
                }
                Item::Pencil {
                    cx,
                    cy,
                    s,
                    vertical,
                } => {
                    let mut p = Path::new();
                    icons::pencil(&mut p, *cx, *cy, *s, *vertical);
                    c.fill_path(&p, pal.text);
                }
                Item::Chevron { cx, cy, s, angle } => {
                    let mut p = Path::new();
                    icons::chevron_rotated(&mut p, *cx, *cy, *s, *angle);
                    c.fill_path(&p, pal.text);
                }
                Item::Dashed { r, radius } => {
                    c.stroke_dashed_round_rect(
                        *r,
                        *radius,
                        l.line().max(l.d(3.0)),
                        l.d(14.0),
                        l.d(9.0),
                        pal.muted,
                    );
                }
                Item::Close { cx, cy, size } => {
                    let mut p = Path::new();
                    icons::close_cross(&mut p, *cx, *cy, *size, (l.d(4.0)).max(1.2));
                    c.fill_path(&p, pal.text);
                }
                Item::Insert { x0, x1, y } => {
                    c.fill_rect(Rect::new(*x0, y - l.d(3.0), *x1, y + l.d(3.0)), pal.text);
                }
                Item::Clip(r) => match r {
                    Some(r) => c.set_clip(r.intersect(&base_clip)),
                    None => c.set_clip(base_clip),
                },
            }
        }
        c.reset_clip();
    }

    fn draw_toast(&mut self, pal: &Palette, l: &Layout) {
        let Some(text) = self.toast.as_ref().map(|t| t.text.clone()) else {
            return;
        };
        let (c, t) = (&mut self.canvas, &mut self.text);
        let size = l.d(44.0);
        let max_w = l.w * 0.8;
        let shown = t.ellipsize(&text, size, max_w - l.d(80.0));
        let w = t.width(&shown, size) + l.d(80.0);
        let h = l.d(100.0);
        let r = Rect::xywh((l.w - w) / 2.0, l.h - l.d(60.0) - h, w, h);
        c.fill_round_rect(r, h / 2.0, pal.text);
        t.draw_centered(c, &shown, r, size, pal.front);
    }
}
