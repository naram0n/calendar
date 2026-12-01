use super::*;
use crate::input::{Button, Input, Key, Mods};

fn today() -> Date {
    Date::new(2026, 12, 1).unwrap()
}

fn app_at(w: usize, h: usize) -> App {
    let mut a = App::new(Store::in_memory(), today(), 10 * 60, w, h);
    a.handle(Input::Tick {
        today: today(),
        minute: 600,
        ms: 1000,
    });
    a
}

fn app() -> App {
    app_at(1920, 1080)
}

fn down(a: &mut App, x: f32, y: f32, double: bool) -> Response {
    a.handle(Input::MouseDown {
        x,
        y,
        button: Button::Left,
        double,
    })
}

fn up(a: &mut App, x: f32, y: f32) -> Response {
    a.handle(Input::MouseUp {
        x,
        y,
        button: Button::Left,
    })
}

fn click(a: &mut App, x: f32, y: f32) {
    down(a, x, y, false);
    up(a, x, y);
}

fn double_click(a: &mut App, x: f32, y: f32) {
    click(a, x, y);
    down(a, x, y, true);
    up(a, x, y);
}

fn key(a: &mut App, k: Key) {
    a.handle(Input::Key {
        key: k,
        mods: Mods::default(),
    });
}

fn type_text(a: &mut App, s: &str) {
    for c in s.chars() {
        a.handle(Input::Char(c));
    }
}

fn center(r: Rect) -> (f32, f32) {
    (r.cx(), r.cy())
}

fn cell_center(a: &App, d: Date) -> (f32, f32) {
    let (xs, ys) = a.layout().grid_lines();
    let (r, c) = (d.month as usize - 1, d.day as usize - 1);
    ((xs[c] + xs[c + 1]) / 2.0, (ys[r] + ys[r + 1]) / 2.0)
}

fn render_ok(a: &mut App) {
    let (px, w, h) = a.frame();
    assert_eq!(px.len(), w * h);
}

fn timeline_y(a: &App, minutes: f32) -> f32 {
    let g = a.day_geom();
    a.min_to_y(&g, minutes)
}

fn timeline_x(a: &App) -> f32 {
    let g = a.day_geom();
    (g.area_x0 + g.area_x1) / 2.0
}

#[test]
fn starts_on_today_and_renders_mockup_colors() {
    let mut a = app();
    assert_eq!(a.view(), View::Year);
    assert_eq!(a.year(), 2026);
    assert_eq!(a.selected(), today());
    render_ok(&mut a);
    let (px, w, _) = a.frame();
    // Top-left: dark backdrop #5b5b5b. Below the header: surface #b3b3b3.
    assert_eq!(px[5 * w + 5], 0x5B5B5B);
    assert_eq!(px[540 * w + 30], 0xB3B3B3);
    // Toolbar strip right of the curve, above the buttons: #949494.
    assert_eq!(px[140 * w + 1900], 0x949494);
}

#[test]
fn chevron_steps_years() {
    let mut a = app();
    let (x, y) = center(a.layout().chevron_hit());
    click(&mut a, x, y);
    assert_eq!(a.year(), 2027);
    assert_eq!(a.selected(), Date::new(2027, 12, 1).unwrap());
    a.handle(Input::MouseDown {
        x,
        y,
        button: Button::Right,
        double: false,
    });
    assert_eq!(a.year(), 2026);
    key(&mut a, Key::PageDown);
    key(&mut a, Key::PageDown);
    assert_eq!(a.year(), 2028);
    key(&mut a, Key::PageUp);
    assert_eq!(a.year(), 2027);
}

#[test]
fn leap_day_is_clamped_when_changing_year() {
    let mut a = app();
    for _ in 0..2 {
        key(&mut a, Key::PageDown);
    }
    let leap = Date::new(2028, 2, 29).unwrap();
    let (x, y) = cell_center(&a, leap);
    click(&mut a, x, y);
    assert_eq!(a.selected(), leap);
    key(&mut a, Key::PageDown);
    assert_eq!(a.selected(), Date::new(2029, 2, 28).unwrap());
}

#[test]
fn select_and_open_day() {
    let mut a = app();
    let d = Date::new(2026, 3, 14).unwrap();
    let (x, y) = cell_center(&a, d);
    click(&mut a, x, y);
    assert_eq!(a.selected(), d);
    assert_eq!(a.view(), View::Year);
    // Empty cells (Feb 30) do nothing.
    let (ex, ey) = {
        let (xs, ys) = a.layout().grid_lines();
        ((xs[29] + xs[30]) / 2.0, (ys[1] + ys[2]) / 2.0)
    };
    click(&mut a, ex, ey);
    assert_eq!(a.selected(), d);
    double_click(&mut a, x, y);
    assert_eq!(a.view(), View::Day);
    render_ok(&mut a);
    key(&mut a, Key::Escape);
    assert_eq!(a.view(), View::Year);
}

#[test]
fn home_returns_to_today() {
    let mut a = app();
    key(&mut a, Key::PageDown);
    key(&mut a, Key::Right);
    key(&mut a, Key::Enter);
    assert_eq!(a.view(), View::Day);
    let (x, y) = center(a.layout().icon_hit(IconKind::Home));
    click(&mut a, x, y);
    assert_eq!(a.view(), View::Year);
    assert_eq!(a.selected(), today());
    assert_eq!(a.year(), 2026);
}

#[test]
fn star_toggles_selected_day() {
    let mut a = app();
    let (x, y) = center(a.layout().icon_hit(IconKind::Star));
    click(&mut a, x, y);
    assert!(a.store().stars.contains(&today()));
    assert!(a.toast_text().unwrap().starts_with("Starred"));
    render_ok(&mut a);
    click(&mut a, x, y);
    assert!(a.store().stars.is_empty());
}

#[test]
fn refresh_without_file_reports() {
    let mut a = app();
    let (x, y) = center(a.layout().icon_hit(IconKind::Refresh));
    click(&mut a, x, y);
    assert_eq!(a.toast_text(), Some("No data file to reload"));
}

#[test]
fn toast_expires_on_tick() {
    let mut a = app();
    a.show_toast("hello");
    let r = a.handle(Input::Tick {
        today: today(),
        minute: 600,
        ms: 2000,
    });
    assert!(a.toast_text().is_some());
    assert!(!r.repaint);
    let r = a.handle(Input::Tick {
        today: today(),
        minute: 600,
        ms: 10_000,
    });
    assert!(a.toast_text().is_none());
    assert!(r.repaint);
}

#[test]
fn panels_open_close_and_apply() {
    let mut a = app();
    for i in 0..3 {
        let (x, y) = center(a.layout().button(i));
        click(&mut a, x, y);
        assert_eq!(a.panel(), Some(Panel::from_index(i)));
        render_ok(&mut a);
    }
    // Same button again closes.
    let (x, y) = center(a.layout().button(2));
    click(&mut a, x, y);
    assert_eq!(a.panel(), None);

    // Themes: pick "Dark".
    let (x, y) = center(a.layout().button(1));
    click(&mut a, x, y);
    let pg = a.panel_geom().unwrap();
    let (rx, ry) = center(pg.rows[2].0);
    click(&mut a, rx, ry);
    assert_eq!(a.store().settings.theme, 2);
    assert_eq!(a.panel(), Some(Panel::Themes));
    render_ok(&mut a);
    // Click outside closes and does not select a day.
    let before = a.selected();
    let (cx, cy) = cell_center(&a, Date::new(2026, 6, 6).unwrap());
    click(&mut a, cx, cy);
    assert_eq!(a.panel(), None);
    assert_eq!(a.selected(), before);

    // Settings toggles.
    let (x, y) = center(a.layout().button(2));
    click(&mut a, x, y);
    let pg = a.panel_geom().unwrap();
    for (i, (r, _)) in pg.rows.iter().enumerate() {
        let (rx, ry) = center(*r);
        click(&mut a, rx, ry);
        let s = &a.store().settings;
        let flipped = [!s.clock24, !s.shade_weekends, !s.show_counter];
        assert!(flipped[i], "setting {i} toggled off");
    }
    render_ok(&mut a);
    key(&mut a, Key::Escape);
    assert_eq!(a.panel(), None);
}

#[test]
fn create_edit_and_delete_event_by_drag() {
    let mut a = app();
    key(&mut a, Key::Enter);
    assert_eq!(a.view(), View::Day);
    let x = timeline_x(&a);
    let y0 = timeline_y(&a, 9.0 * 60.0 + 2.0);
    let y1 = timeline_y(&a, 10.0 * 60.0 + 31.0);
    let r = down(&mut a, x, y0, false);
    assert_eq!(r.capture, Some(true));
    a.handle(Input::MouseMove {
        x,
        y: (y0 + y1) / 2.0,
    });
    a.handle(Input::MouseMove { x, y: y1 });
    render_ok(&mut a);
    let r = up(&mut a, x, y1);
    assert_eq!(r.capture, Some(false));
    assert!(a.is_editing());
    let ev = a.store().events_on(today())[0].clone();
    assert_eq!((ev.start, ev.end), (540, 630));
    type_text(&mut a, "Planning");
    a.handle(Input::Paste(" call\n".to_string()));
    key(&mut a, Key::Backspace);
    render_ok(&mut a);
    key(&mut a, Key::Enter);
    assert!(!a.is_editing());
    assert_eq!(a.store().events_on(today())[0].title, "Planning call");
    assert_eq!(a.selected_event(), Some(ev.id));
    key(&mut a, Key::Delete);
    assert!(a.store().events_on(today()).is_empty());
}

#[test]
fn click_without_drag_creates_nothing() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let x = timeline_x(&a);
    let y = timeline_y(&a, 600.0);
    click(&mut a, x, y);
    assert!(a.store().events_on(today()).is_empty());
}

#[test]
fn double_click_creates_and_escape_cancels() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let x = timeline_x(&a);
    let y = timeline_y(&a, 14.0 * 60.0 + 40.0);
    double_click(&mut a, x, y);
    assert!(a.is_editing());
    let ev = a.store().events_on(today())[0].clone();
    assert_eq!((ev.start, ev.end), (870, 930));
    key(&mut a, Key::Escape);
    assert!(a.store().events_on(today()).is_empty());
    assert!(!a.is_editing());
}

#[test]
fn empty_new_event_gets_default_title() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let (x, y) = center(a.day_geom().new_btn);
    click(&mut a, x, y);
    assert!(a.is_editing());
    // Today at 10:00 -> next full hour.
    let ev = a.store().events_on(today())[0].clone();
    assert_eq!((ev.start, ev.end), (660, 720));
    key(&mut a, Key::Enter);
    assert_eq!(a.store().events_on(today())[0].title, "New event");
}

#[test]
fn move_resize_and_delete_button() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let id = a.store.add(today(), 600, 690, "Block");
    let g = a.day_geom();
    let r = a.event_rects(&g)[0].1;
    // Move down by one hour.
    let (x, y) = (r.cx(), r.cy());
    down(&mut a, x, y, false);
    let dy = timeline_y(&a, 660.0) - timeline_y(&a, 600.0);
    a.handle(Input::MouseMove { x, y: y + dy });
    up(&mut a, x, y + dy);
    let e = a.store().get(id).unwrap().clone();
    assert_eq!((e.start, e.end), (660, 750));
    assert_eq!(a.selected_event(), Some(id));
    // Resize the bottom edge to 13:00.
    let g = a.day_geom();
    let r = a.event_rects(&g)[0].1;
    let by = r.y1 - 2.0;
    assert_eq!(
        a.hit(r.cx(), by),
        Hit::Event {
            id,
            part: EventPart::Bottom
        }
    );
    down(&mut a, r.cx(), by, false);
    assert_eq!(a.cursor(), Cursor::SizeNS);
    let ny = timeline_y(&a, 780.0);
    a.handle(Input::MouseMove { x: r.cx(), y: ny });
    up(&mut a, r.cx(), ny);
    assert_eq!(a.store().get(id).unwrap().end, 780);
    // Resize the top edge cannot pass the end.
    let g = a.day_geom();
    let r = a.event_rects(&g)[0].1;
    down(&mut a, r.cx(), r.y0 + 2.0, false);
    a.handle(Input::MouseMove {
        x: r.cx(),
        y: r.y1 + 500.0,
    });
    up(&mut a, r.cx(), r.y1 + 500.0);
    let e = a.store().get(id).unwrap().clone();
    assert_eq!(e.end - e.start, MIN_DURATION);
    // Delete with the "×" button (event is selected; make it tall first).
    a.store.set_times(id, 600, 720);
    let g = a.day_geom();
    let r = a.event_rects(&g)[0].1;
    let dr = a.delete_rect(r).expect("tall event shows delete button");
    a.handle(Input::MouseMove {
        x: dr.cx(),
        y: dr.cy(),
    });
    assert_eq!(a.cursor(), Cursor::Hand);
    render_ok(&mut a);
    click(&mut a, dr.cx(), dr.cy());
    assert!(a.store().get(id).is_none());
}

#[test]
fn double_click_event_edits_title_and_click_outside_commits() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let id = a.store.add(today(), 600, 720, "Old");
    let g = a.day_geom();
    let r = a.event_rects(&g)[0].1;
    double_click(&mut a, r.cx(), r.cy());
    assert_eq!(a.edit_text(), Some("Old"));
    key(&mut a, Key::Home);
    type_text(&mut a, "Very ");
    // Clicking inside the edited event keeps editing.
    click(&mut a, r.x0 + 30.0, r.cy());
    assert!(a.is_editing());
    // Clicking the empty timeline commits.
    let y = timeline_y(&a, 16.0 * 60.0);
    let x = timeline_x(&a);
    click(&mut a, x, y);
    assert!(!a.is_editing());
    assert_eq!(a.store().get(id).unwrap().title, "Very Old");
    // Clearing a title restores the old one.
    let g = a.day_geom();
    let r = a.event_rects(&g)[0].1;
    double_click(&mut a, r.cx(), r.cy());
    for _ in 0..20 {
        key(&mut a, Key::Backspace);
    }
    key(&mut a, Key::Enter);
    assert_eq!(a.store().get(id).unwrap().title, "Very Old");
}

#[test]
fn overlapping_events_get_columns() {
    let d = today();
    let mk = |id, s, e| Event {
        id,
        date: d,
        start: s,
        end: e,
        title: String::new(),
    };
    let evs = [
        mk(1, 540, 600),
        mk(2, 550, 620),
        mk(3, 610, 660),
        mk(4, 700, 760),
    ];
    let cols = layout_columns(&evs);
    assert_eq!(cols, vec![(0, 2), (1, 2), (0, 2), (0, 1)]);
    assert!(layout_columns(&[]).is_empty());
}

#[test]
fn keyboard_navigation() {
    let mut a = app();
    key(&mut a, Key::Right);
    assert_eq!(a.selected(), Date::new(2026, 12, 2).unwrap());
    key(&mut a, Key::Down);
    assert_eq!(a.selected(), Date::new(2027, 1, 2).unwrap());
    assert_eq!(a.year(), 2027);
    key(&mut a, Key::Up);
    key(&mut a, Key::Left);
    assert_eq!(a.selected(), today());
    key(&mut a, Key::Enter);
    key(&mut a, Key::Right);
    assert_eq!(a.selected(), Date::new(2026, 12, 2).unwrap());
    assert_eq!(a.view(), View::Day);
    let s = a.scroll_minutes();
    key(&mut a, Key::Down);
    assert_eq!(a.scroll_minutes(), s + 60.0);
    a.handle(Input::Key {
        key: Key::Char('N'),
        mods: Mods {
            ctrl: true,
            shift: false,
        },
    });
    assert!(a.is_editing());
    type_text(&mut a, "Ctrl N");
    key(&mut a, Key::Tab);
    assert_eq!(a.store().events_on(a.selected())[0].title, "Ctrl N");
}

#[test]
fn wheel_changes_year_or_scrolls() {
    let mut a = app();
    let (x, y) = cell_center(&a, today());
    a.handle(Input::Wheel {
        x,
        y,
        notches: -1.0,
    });
    assert_eq!(a.year(), 2027);
    a.handle(Input::Wheel { x, y, notches: 0.5 });
    assert_eq!(a.year(), 2027);
    a.handle(Input::Wheel { x, y, notches: 0.5 });
    assert_eq!(a.year(), 2026);
    key(&mut a, Key::Enter);
    let s = a.scroll_minutes();
    let y = timeline_y(&a, s + 120.0);
    a.handle(Input::Wheel {
        x: timeline_x(&a),
        y,
        notches: -2.0,
    });
    assert_eq!(a.scroll_minutes(), (s + 120.0).min(720.0));
    for _ in 0..50 {
        a.handle(Input::Wheel {
            x: timeline_x(&a),
            y,
            notches: -1.0,
        });
    }
    assert_eq!(a.scroll_minutes(), 720.0);
    a.handle(Input::Wheel {
        x: timeline_x(&a),
        y,
        notches: f32::NAN,
    });
    assert_eq!(a.scroll_minutes(), 720.0);
}

#[test]
fn notifications_list_upcoming_and_open_day() {
    let mut a = app();
    let later = Date::new(2026, 12, 3).unwrap();
    let id = a.store.add(later, 480, 540, "Dentist");
    a.store.add(today(), 60, 120, "Already over");
    let (x, y) = center(a.layout().button(0));
    click(&mut a, x, y);
    let pg = a.panel_geom().unwrap();
    assert_eq!(pg.rows.len(), 1);
    render_ok(&mut a);
    let (rx, ry) = center(pg.rows[0].0);
    click(&mut a, rx, ry);
    assert_eq!(a.view(), View::Day);
    assert_eq!(a.selected(), later);
    assert_eq!(a.selected_event(), Some(id));
    assert_eq!(a.panel(), None);
}

#[test]
fn renders_at_many_sizes_and_states() {
    for &(w, h) in &[
        (1920, 1080),
        (3840, 2160),
        (1280, 1024),
        (2560, 1080),
        (300, 200),
        (40, 30),
        (1, 1),
        (0, 0),
    ] {
        let mut a = app_at(w, h);
        a.store.add(today(), 600, 615, "Short");
        a.store.add(
            today(),
            600,
            700,
            "Overlap with a long title that will not fit",
        );
        a.store.toggle_star(today());
        render_ok(&mut a);
        for t in 0..3 {
            a.store.settings.theme = t;
            a.panel = Some(Panel::from_index(t));
            a.dirty = true;
            render_ok(&mut a);
        }
        a.panel = None;
        key(&mut a, Key::Enter);
        render_ok(&mut a);
        a.show_toast("A toast with a fairly long message to check clipping");
        render_ok(&mut a);
        a.handle(Input::Resize {
            w: w / 2 + 1,
            h: h / 2 + 1,
        });
        render_ok(&mut a);
    }
}

#[test]
fn hover_and_cursor() {
    let mut a = app();
    let (x, y) = center(a.layout().button(1));
    let r = a.handle(Input::MouseMove { x, y });
    assert!(r.repaint);
    assert_eq!(a.cursor(), Cursor::Hand);
    let r = a.handle(Input::MouseMove { x: x + 1.0, y });
    assert!(!r.repaint, "same target: no repaint");
    a.handle(Input::MouseLeave);
    assert_eq!(a.cursor(), Cursor::Arrow);
}

#[test]
fn capture_lost_ends_drag() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let id = a.store.add(today(), 600, 660, "x");
    let g = a.day_geom();
    let r = a.event_rects(&g)[0].1;
    down(&mut a, r.cx(), r.cy(), false);
    let dy = timeline_y(&a, 720.0) - timeline_y(&a, 600.0);
    a.handle(Input::MouseMove {
        x: r.cx(),
        y: r.cy() + dy,
    });
    a.handle(Input::CaptureLost);
    assert_eq!(a.store().get(id).unwrap().start, 720);
    // No drag remains: moving the mouse does not move the event.
    a.handle(Input::MouseMove {
        x: r.cx(),
        y: r.cy(),
    });
    assert_eq!(a.store().get(id).unwrap().start, 720);
    // An unfinished new event is dropped.
    let x = timeline_x(&a);
    let (y0, y1) = (timeline_y(&a, 900.0), timeline_y(&a, 960.0));
    down(&mut a, x, y0, false);
    a.handle(Input::MouseMove { x, y: y1 });
    a.handle(Input::CaptureLost);
    up(&mut a, x, y1);
    assert_eq!(a.store().events_on(today()).len(), 1);
    assert!(!a.is_editing());
}

#[test]
fn date_rollover_moves_today() {
    let mut a = app();
    let next = Date::new(2026, 12, 2).unwrap();
    let r = a.handle(Input::Tick {
        today: next,
        minute: 0,
        ms: 5000,
    });
    assert!(r.repaint);
    let (x, y) = center(a.layout().icon_hit(IconKind::Home));
    click(&mut a, x, y);
    assert_eq!(a.selected(), next);
}

#[test]
fn year_limits() {
    let mut a = App::new(
        Store::in_memory(),
        Date::new(9999, 12, 31).unwrap(),
        0,
        800,
        450,
    );
    key(&mut a, Key::PageDown);
    assert_eq!(a.year(), 9999);
    key(&mut a, Key::Right);
    assert_eq!(a.selected(), Date::max());
    key(&mut a, Key::Enter);
    key(&mut a, Key::Right);
    assert_eq!(a.selected(), Date::max());
    render_ok(&mut a);
    let mut b = App::new(Store::in_memory(), Date::min(), 0, 800, 450);
    key(&mut b, Key::PageUp);
    key(&mut b, Key::Left);
    assert_eq!(b.selected(), Date::min());
    render_ok(&mut b);
}
