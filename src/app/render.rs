//! Drawing of the header, year grid, day timeline, panels and toasts.

use super::{App, Drag, Hit, PanelRow, View, SETTING_LABELS};
use crate::canvas::{with_alpha, Canvas, Rect};
use crate::date::{
    days_in_month, days_in_year, format_hour, format_time, Date, MONTH_SHORT, WEEKDAY_SHORT,
};
use crate::icons;
use crate::layout::{IconKind, Layout, BUTTON_LABELS};
use crate::raster::Path;
use crate::store::Event;
use crate::text::{Align, Text};
use crate::textedit::TextEdit;
use crate::theme::{Theme, THEMES};

const DAY_NUMBERS: [&str; 31] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17",
    "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
];

pub(super) fn event_title_size(l: &Layout) -> f32 {
    l.d(42.0)
}

/// Width available for the title text inside an event block.
pub(super) fn edit_width(l: &Layout, r: Rect) -> f32 {
    (r.w() - l.d(32.0) - l.d(72.0)).max(l.d(20.0))
}

/// Horizontal text offset that keeps the caret visible.
pub(super) fn edit_scroll(t: &Text, f: &TextEdit, size: f32, avail: f32) -> f32 {
    let caret = t.caret_x(&f.text, f.caret, size);
    (caret - avail + 2.0).max(0.0)
}

/// Draws a pill button like the mockup's header buttons.
#[allow(clippy::too_many_arguments)]
fn pill(
    c: &mut Canvas,
    t: &mut Text,
    l: &Layout,
    th: &Theme,
    r: Rect,
    label: &str,
    active: bool,
    hover: bool,
) {
    let radius = r.h() / 2.0;
    if active {
        c.fill_round_rect(r, radius, th.ink);
    } else if hover {
        c.fill_round_rect(r, radius, th.hover);
    }
    c.stroke_round_rect(r, radius, l.d(2.0).max(1.0), th.ink);
    let size = t.fit(label, l.button_text_size(), r.w() - l.d(50.0));
    let color = if active { th.surface } else { th.ink };
    t.draw_centered(c, label, r, size, color);
}

fn hover_disc(c: &mut Canvas, th: &Theme, r: Rect) {
    c.fill_circle(r.cx(), r.cy(), r.w().min(r.h()) * 0.45, th.hover);
}

impl App {
    pub(super) fn render_frame(&mut self) {
        let th = *self.theme();
        let l = self.layout;
        self.canvas.reset_clip();
        self.canvas.clear(th.backdrop);
        self.draw_header(&th, &l);
        match self.view {
            View::Year => self.draw_year(&th, &l),
            View::Day => self.draw_day(&th, &l),
        }
        self.draw_panel(&th, &l);
        self.draw_toast(&th, &l);
    }

    fn draw_header(&mut self, th: &Theme, l: &Layout) {
        let hover = self.hover;
        let panel = self.panel.map(|p| p.index());
        let shown = self.selected;
        let year_label = shown.year.to_string();
        let counter = format!("{}/{}", shown.ordinal(), days_in_year(shown.year));
        let starred = self.store.stars.contains(&shown);
        let show_counter = self.store.settings.show_counter;
        let (c, t) = (&mut self.canvas, &mut self.text);
        let lw = l.d(2.0).max(1.0);

        // Toolbar strip, then the light surface with the tab curve.
        c.fill_rect(l.toolbar(), th.toolbar);
        let m = |x: f32, y: f32| (l.lx(x), l.y(y));
        let bottom = l.y(476.436);
        let mut p = Path::new();
        let (x, y) = m(0.0, 178.265);
        p.move_to(x, y);
        let seg = |p: &mut Path, a: (f32, f32), b: (f32, f32), e: (f32, f32)| {
            let (a, b, e) = (m(a.0, a.1), m(b.0, b.1), m(e.0, e.1));
            p.cubic_to(a.0, a.1, b.0, b.1, e.0, e.1);
        };
        seg(
            &mut p,
            (17.665, 172.571),
            (36.506, 169.496),
            (56.066, 169.496),
        );
        let (x, y) = m(1222.97, 169.496);
        p.line_to(x, y);
        seg(
            &mut p,
            (1302.657, 169.496),
            (1387.868, 231.73),
            (1446.675, 332.879),
        );
        seg(
            &mut p,
            (1489.286, 406.171),
            (1567.004, 476.436),
            (1708.382, 476.436),
        );
        p.line_to(l.lx(1708.382), bottom + 2.0);
        p.line_to(0.0, bottom + 2.0);
        p.close();
        c.fill_path(&p, th.surface);
        c.fill_rect(Rect::new(0.0, bottom, l.w, l.h), th.surface);

        // Chevron, year and day counter.
        if hover == Hit::Chevron {
            hover_disc(c, th, l.chevron_hit());
        }
        let mut p = Path::new();
        icons::chevron(&mut p, l.lx(115.487), l.y(345.715), l.s, 1.0);
        c.fill_path(&p, th.ink);
        let (yx, yb) = l.year_origin();
        let yw = t.draw(c, &year_label, yx, yb, l.year_size(), th.ink);
        if show_counter {
            t.draw(
                c,
                &counter,
                yx + yw + l.counter_gap(),
                l.counter_baseline(),
                l.counter_size(),
                th.muted,
            );
        }

        // Icons.
        for icon in [IconKind::Home, IconKind::Star, IconKind::Refresh] {
            if hover == Hit::Icon(icon) {
                hover_disc(c, th, l.icon_hit(icon));
            }
            let map = |x: f32, y: f32| (l.rx(x), l.y(y));
            let mut p = Path::new();
            match icon {
                IconKind::Home => {
                    icons::home(&mut p, &map);
                    c.fill_path(&p, th.ink);
                }
                IconKind::Star => {
                    icons::star(&mut p, &map);
                    if starred {
                        c.fill_path(&p, th.ink);
                    } else {
                        let mut s = Path::new();
                        s.stroke_of(&p, lw);
                        c.fill_path(&s, th.ink);
                    }
                }
                IconKind::Refresh => {
                    icons::refresh(&mut p, &map);
                    let mut s = Path::new();
                    s.stroke_of(&p, lw);
                    c.fill_path(&s, th.ink);
                }
            }
        }

        // Pill buttons.
        for (i, label) in BUTTON_LABELS.iter().enumerate() {
            pill(
                c,
                t,
                l,
                th,
                l.button(i),
                label,
                panel == Some(i),
                hover == Hit::Button(i),
            );
        }
    }

    #[allow(clippy::needless_range_loop)]
    fn draw_year(&mut self, th: &Theme, l: &Layout) {
        let (xs, ys) = l.grid_lines();
        let year = self.year;
        let sel = self.selected;
        let today = self.today;
        let hover = self.hover;
        let shade = self.store.settings.shade_weekends;
        let lw = l.line();
        let half = (lw / 2.0).floor();
        let store = &self.store;
        let (c, t) = (&mut self.canvas, &mut self.text);
        let cell = |row: usize, col: usize| Rect::new(xs[col], ys[row], xs[col + 1], ys[row + 1]);

        // Cell backgrounds.
        for row in 0..12 {
            let month = row as u8 + 1;
            for col in 0..days_in_month(year, month) as usize {
                let d = Date {
                    year,
                    month,
                    day: col as u8 + 1,
                };
                let r = cell(row, col);
                if d == sel {
                    c.fill_rect(r, th.selected);
                } else if shade && d.is_weekend() {
                    c.fill_rect(r, th.weekend);
                }
                if hover == Hit::Day(d) && d != sel {
                    c.fill_rect(r, th.hover);
                }
            }
        }

        // Grid lines.
        for &y in &ys {
            c.fill_rect(
                Rect::new(xs[0] - half, y - half, xs[31] - half + lw, y - half + lw),
                th.line,
            );
        }
        for &x in &xs {
            c.fill_rect(
                Rect::new(x - half, ys[0] - half, x - half + lw, ys[12] - half + lw),
                th.line,
            );
        }

        // Labels and markers.
        let size = l.d(36.0);
        let cap = t.cap(size);
        for row in 0..12 {
            let month = row as u8 + 1;
            for col in 0..days_in_month(year, month) as usize {
                let d = Date {
                    year,
                    month,
                    day: col as u8 + 1,
                };
                let r = cell(row, col);
                t.draw(
                    c,
                    WEEKDAY_SHORT[d.weekday()],
                    r.x0 + l.d(7.0),
                    r.y0 + l.d(29.67),
                    size,
                    th.ink,
                );
                let num = DAY_NUMBERS[col];
                let base = r.y1 - l.d(11.0);
                if d == today {
                    let nx = r.x1 - l.d(11.0);
                    let w = t.width(num, size);
                    let pad = l.d(6.0);
                    let badge = Rect::new(nx - w - pad, base - cap - pad, nx + pad, base + pad);
                    c.fill_round_rect(badge, l.d(8.0), th.today_bg);
                    t.draw_aligned(c, num, nx, base, size, th.today_fg, Align::Right);
                } else {
                    t.draw_aligned(c, num, r.x1 - l.d(6.2), base, size, th.ink, Align::Right);
                }
                if store.stars.contains(&d) {
                    let mut p = Path::new();
                    icons::small_star(
                        &mut p,
                        r.x1 - l.d(19.0),
                        r.y0 + l.d(20.0),
                        l.d(12.5).max(3.0),
                    );
                    c.fill_path(&p, th.accent);
                }
                let n = store.count_on(d).min(3);
                for i in 0..n {
                    let cx = r.x0 + l.d(16.0) + i as f32 * l.d(18.0);
                    c.fill_circle(cx, r.y0 + l.d(62.0), l.d(6.0).max(1.5), th.accent);
                }
            }
            let msize = l.d(63.5);
            let base = (ys[row] + ys[row + 1]) / 2.0 + t.cap(msize) / 2.0;
            t.draw_aligned(
                c,
                MONTH_SHORT[row],
                l.month_label_x(),
                base,
                msize,
                th.ink,
                Align::Center,
            );
        }

        // Selected day outline.
        if sel.year == year {
            let (row, col) = (sel.month as usize - 1, sel.day as usize - 1);
            let r = cell(row, col);
            let w = (l.d(5.0)).round().max(2.0);
            let outer = Rect::new(r.x0 - half, r.y0 - half, r.x1 - half + lw, r.y1 - half + lw);
            c.stroke_rect(outer, w, th.accent);
        }
    }

    fn draw_day(&mut self, th: &Theme, l: &Layout) {
        let g = self.day_geom();
        let rects = self.event_rects(&g);
        let events: Vec<Event> = self.store.events_on(self.selected).to_vec();
        let clock24 = self.store.settings.clock24;
        let hover = self.hover;
        let sel = self.sel_event;
        let editing = self.edit.as_ref().map(|e| (e.id, e.field.clone()));
        let ghost = match self.drag {
            Some(Drag::Create {
                anchor,
                current,
                moved: true,
                ..
            }) => {
                let s = anchor.min(current);
                Some((s, anchor.max(current).max(s + 15)))
            }
            _ => None,
        };
        let label = self.selected.long_label();
        let now = if self.selected == self.today {
            Some(self.now_min)
        } else {
            None
        };
        let scroll = self.scroll;
        let y_of = |m: f32| g.timeline.y0 + (m - scroll) * g.hour_h / 60.0;
        let deletes: Vec<Option<Rect>> = rects.iter().map(|&(_, r)| self.delete_rect(r)).collect();
        let (c, t) = (&mut self.canvas, &mut self.text);
        let lw = l.line();

        // Title row.
        for (r, h, dir) in [(g.prev, Hit::DayPrev, -1.0), (g.next, Hit::DayNext, 1.0)] {
            if hover == h {
                hover_disc(c, th, r);
            }
            let mut p = Path::new();
            icons::chevron(&mut p, r.cx(), r.cy(), l.s, dir);
            c.fill_path(&p, th.ink);
        }
        t.draw(c, &label, g.date_x, g.title_baseline, g.title_size, th.ink);
        pill(
            c,
            t,
            l,
            th,
            g.new_btn,
            "New event",
            false,
            hover == Hit::DayNew,
        );
        pill(
            c,
            t,
            l,
            th,
            g.back_btn,
            "Year",
            false,
            hover == Hit::DayBack,
        );

        // Timeline frame and hour lines.
        let tl = g.timeline;
        c.stroke_rect(tl, lw, th.line);
        let inner = tl.inset(lw);
        c.set_clip(inner);
        let hsize = l.d(38.0);
        let hcap = t.cap(hsize);
        let first = (scroll / 60.0).floor().max(0.0) as u16;
        for hour in first..=24 {
            let y = y_of(hour as f32 * 60.0).round();
            if y > tl.y1 + hcap {
                break;
            }
            c.fill_rect(Rect::new(tl.x0 + l.d(150.0), y, g.area_x1, y + lw), th.line);
            if hour < 24 {
                let yh = y_of(hour as f32 * 60.0 + 30.0).round();
                c.fill_rect(Rect::new(g.area_x0, yh, g.area_x1, yh + lw), th.faint);
                if y > tl.y0 + hcap && y + hcap < inner.y1 {
                    let txt = format_hour(hour, clock24);
                    t.draw_aligned(
                        c,
                        &txt,
                        tl.x0 + l.d(130.0),
                        y + hcap / 2.0,
                        hsize,
                        th.ink2,
                        Align::Right,
                    );
                }
            }
        }

        // Events: others first, the selected one last (on top).
        let tsize = event_title_size(l);
        let tcap = t.cap(tsize);
        let ssize = l.d(34.0);
        let scap = t.cap(ssize);
        let order = (0..events.len())
            .filter(|&i| Some(events[i].id) != sel)
            .chain((0..events.len()).filter(|&i| Some(events[i].id) == sel));
        for i in order {
            let e = &events[i];
            let (_, r) = rects[i];
            let selected = sel == Some(e.id);
            let radius = l.d(10.0).min(r.h() / 2.0);
            c.fill_round_rect(r, radius, th.event_bg);
            if hover
                == (Hit::Event {
                    id: e.id,
                    part: super::EventPart::Body,
                })
                && !selected
            {
                c.fill_round_rect(r, radius, th.hover);
            }
            if selected {
                c.stroke_round_rect(r, radius, l.d(5.0).max(2.0), th.accent);
            } else {
                c.stroke_round_rect(r, radius, lw, th.line);
            }

            c.set_clip(r.intersect(&inner));
            let x0 = r.x0 + l.d(16.0);
            let top_pad = l.d(14.0);
            let base = if r.h() >= top_pad * 2.0 + tcap {
                r.y0 + top_pad + tcap
            } else {
                r.cy() + tcap / 2.0
            };
            let avail = edit_width(l, r);
            match &editing {
                Some((id, field)) if *id == e.id => {
                    let off = edit_scroll(t, field, tsize, avail);
                    t.draw(c, &field.text, x0 - off, base, tsize, th.event_fg);
                    let cx = x0 - off + t.caret_x(&field.text, field.caret, tsize);
                    let cw = l.d(4.0).max(1.0).round();
                    c.fill_rect(
                        Rect::new(cx, base - tcap * 1.25, cx + cw, base + tcap * 0.3),
                        th.accent,
                    );
                }
                _ => {
                    let title = if e.title.is_empty() {
                        "Untitled"
                    } else {
                        e.title.as_str()
                    };
                    let shown = t.ellipsize(title, tsize, avail);
                    t.draw(c, &shown, x0, base, tsize, th.event_fg);
                }
            }
            let line2 = base + l.d(16.0) + scap;
            if line2 + l.d(8.0) <= r.y1 {
                let range = format!(
                    "{} \u{2013} {}",
                    format_time(e.start, clock24),
                    format_time(e.end, clock24)
                );
                t.draw(c, &range, x0, line2, ssize, th.ink2);
            }
            if selected {
                if let Some(dr) = deletes[i] {
                    if hover
                        == (Hit::Event {
                            id: e.id,
                            part: super::EventPart::Delete,
                        })
                    {
                        c.fill_round_rect(dr, dr.h() / 2.0, th.hover);
                    }
                    t.draw_centered(c, "\u{00D7}", dr, l.d(64.0), th.event_fg);
                }
            }
            c.set_clip(inner);
        }

        // New event preview while dragging.
        if let Some((s, e)) = ghost {
            let r = Rect::new(
                g.area_x0 + l.d(6.0),
                y_of(s as f32),
                g.area_x1 - l.d(6.0),
                y_of(e as f32),
            );
            c.fill_round_rect(r, l.d(10.0), with_alpha(th.accent, 0x28));
            c.stroke_round_rect(r, l.d(10.0), l.d(4.0).max(1.0), th.accent);
            let range = format!(
                "{} \u{2013} {}",
                format_time(s, clock24),
                format_time(e, clock24)
            );
            c.set_clip(r.intersect(&inner));
            t.draw(
                c,
                &range,
                r.x0 + l.d(16.0),
                r.y0 + l.d(14.0) + scap,
                ssize,
                th.ink,
            );
            c.set_clip(inner);
        }

        // Current time.
        if let Some(m) = now {
            let y = y_of(m as f32);
            let thick = l.d(4.0).max(2.0).round();
            c.fill_rect(
                Rect::new(g.area_x0, y - thick / 2.0, g.area_x1, y + thick / 2.0),
                th.accent,
            );
            c.fill_circle(g.area_x0, y, l.d(10.0).max(3.0), th.accent);
        }

        // Scroll position.
        let track = Rect::new(
            tl.x1 - l.d(24.0),
            tl.y0 + l.d(10.0),
            tl.x1 - l.d(12.0),
            tl.y1 - l.d(10.0),
        );
        if track.h() > 0.0 {
            let frac = super::VISIBLE_HOURS * 60.0 / 1440.0;
            let ty0 = track.y0 + track.h() * scroll / 1440.0;
            let thumb = Rect::new(track.x0, ty0, track.x1, ty0 + track.h() * frac);
            c.fill_round_rect(thumb, track.w() / 2.0, th.faint);
        }

        if events.is_empty() && ghost.is_none() {
            let hint = Rect::new(g.area_x0, tl.y0 + l.d(20.0), g.area_x1, tl.y0 + l.d(120.0));
            t.draw_centered(
                c,
                "Drag on the timeline to add an event",
                hint,
                l.d(44.0),
                th.ink2,
            );
        }
        c.reset_clip();
    }

    fn draw_panel(&mut self, th: &Theme, l: &Layout) {
        let Some(pg) = self.panel_geom() else {
            return;
        };
        let hover = self.hover;
        let settings = self.store.settings.clone();
        let clock24 = settings.clock24;
        // Text for each row, prepared before drawing.
        let rows: Vec<(Rect, PanelRow, String, String)> = pg
            .rows
            .iter()
            .map(|&(r, kind)| {
                let (a, b) = match kind {
                    PanelRow::Upcoming { id, date } => match self.store.get(id) {
                        Some(e) => (
                            format!("{}  {}", short_date(date), format_time(e.start, clock24)),
                            if e.title.is_empty() {
                                "Untitled".to_string()
                            } else {
                                e.title.clone()
                            },
                        ),
                        None => (String::new(), String::new()),
                    },
                    PanelRow::Empty => ("No upcoming events".to_string(), String::new()),
                    PanelRow::Theme(i) => (THEMES[i].name.to_string(), String::new()),
                    PanelRow::Toggle(i) => (SETTING_LABELS[i].to_string(), String::new()),
                };
                (r, kind, a, b)
            })
            .collect();
        let (c, t) = (&mut self.canvas, &mut self.text);
        let lw = l.d(2.0).max(1.0);
        let radius = l.d(24.0);
        let shadow = Rect::new(pg.rect.x0, pg.rect.y0, pg.rect.x1, pg.rect.y1);
        let off = l.d(10.0);
        c.fill_round_rect(
            Rect::new(
                shadow.x0 + off,
                shadow.y0 + off,
                shadow.x1 + off,
                shadow.y1 + off,
            ),
            radius,
            with_alpha(0x000000, 0x38),
        );
        c.fill_round_rect(pg.rect, radius, th.panel);
        c.stroke_round_rect(pg.rect, radius, lw, th.ink);
        if let Some((title, base)) = pg.title {
            t.draw(c, title, pg.rect.x0 + l.d(40.0), base, l.d(40.0), th.ink2);
        }
        let size = l.d(46.0);
        let cap = t.cap(size);
        for (i, (r, kind, a, b)) in rows.iter().enumerate() {
            if hover == Hit::PanelRow(i) {
                c.fill_round_rect(*r, l.d(14.0), th.hover);
            }
            let base = r.cy() + cap / 2.0;
            let x0 = r.x0 + l.d(20.0);
            match kind {
                PanelRow::Upcoming { .. } => {
                    let small = l.d(38.0);
                    t.draw(c, a, x0, base, small, th.ink2);
                    let tx = r.x0 + l.d(400.0);
                    let shown = t.ellipsize(b, size, r.x1 - tx - l.d(20.0));
                    t.draw(c, &shown, tx, base, size, th.ink);
                }
                PanelRow::Empty => {
                    t.draw(c, a, x0, base, size, th.ink2);
                }
                PanelRow::Theme(ti) => {
                    t.draw(c, a, x0, base, size, th.ink);
                    let (cx, cy) = (r.x1 - l.d(50.0), r.cy());
                    c.fill_circle(cx, cy, l.d(20.0), th.ink);
                    c.fill_circle(cx, cy, l.d(20.0) - lw * 1.5, th.panel);
                    if *ti == settings.theme {
                        c.fill_circle(cx, cy, l.d(11.0), th.ink);
                    }
                }
                PanelRow::Toggle(ti) => {
                    t.draw(c, a, x0, base, size, th.ink);
                    let on = match ti {
                        0 => settings.clock24,
                        1 => settings.shade_weekends,
                        _ => settings.show_counter,
                    };
                    let bs = l.d(44.0);
                    let bx = Rect::xywh(r.x1 - l.d(28.0) - bs, r.cy() - bs / 2.0, bs, bs);
                    if on {
                        c.fill_round_rect(bx, l.d(6.0), th.ink);
                        let mut p = Path::new();
                        icons::check(&mut p, bx.x0, bx.y0, bs, l.d(6.0).max(1.5));
                        c.fill_path(&p, th.panel);
                    } else {
                        c.stroke_round_rect(bx, l.d(6.0), lw * 1.5, th.ink);
                    }
                }
            }
        }
    }

    fn draw_toast(&mut self, th: &Theme, l: &Layout) {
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
        c.fill_round_rect(r, h / 2.0, th.ink);
        t.draw_centered(c, &shown, r, size, th.surface);
    }
}

/// "Tue 5 Jan"
fn short_date(d: Date) -> String {
    format!(
        "{} {}",
        &crate::date::WEEKDAY_LONG[d.weekday()][..3],
        d.short_label()
    )
}
