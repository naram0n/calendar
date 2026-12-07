use super::*;
use crate::input::{Button, Input, Key, Mods};
use crate::layout::IconKind;

fn today() -> Date {
    Date::new(2027, 6, 16).unwrap()
}

fn app_at(w: usize, h: usize) -> App {
    let mut a = App::new(Store::in_memory(), today(), 12 * 60, w, h);
    a.handle(Input::Tick {
        today: today(),
        minute: 12 * 60,
        ms: 1000,
    });
    a
}

fn app() -> App {
    app_at(1920, 1080)
}

fn d(m: u8, day: u8) -> Date {
    Date::new(2027, m, day).unwrap()
}

fn down(a: &mut App, x: f32, y: f32, double: bool) -> Response {
    a.handle(Input::MouseMove { x, y });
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

fn ctrl(a: &mut App, k: Key) {
    a.handle(Input::Key {
        key: k,
        mods: Mods {
            ctrl: true,
            shift: false,
        },
    });
}

fn type_text(a: &mut App, s: &str) {
    for c in s.chars() {
        a.handle(Input::Char(c));
    }
}

/// Replaces the text of the field being edited and presses Enter.
fn retype(a: &mut App, s: &str) {
    for _ in 0..300 {
        key(a, Key::Backspace);
    }
    type_text(a, s);
    key(a, Key::Enter);
}

fn wheel(a: &mut App, x: f32, y: f32, notches: f32) -> Response {
    a.handle(Input::Wheel { x, y, notches })
}

fn cell_center(a: &App, day: Date) -> (f32, f32) {
    let (xs, ys) = a.layout().grid_lines();
    let (r, c) = (day.month as usize - 1, day.day as usize - 1);
    ((xs[c] + xs[c + 1]) / 2.0, (ys[r] + ys[r + 1]) / 2.0)
}

fn icon(a: &mut App, k: IconKind) {
    let r = a.layout().icon_hit(k);
    click(a, r.cx(), r.cy());
}

/// Opens the special types menu with the ">" before the date.
fn types_menu(a: &mut App) {
    let r = a.menu_chevron_rect().expect("chevron");
    click(a, r.cx(), r.cy());
}

fn button(a: &mut App, i: usize) {
    let r = a.layout().button(i);
    click(a, r.cx(), r.cy());
}

/// Click area of `hit` in the open picker or panel.
fn hit_rect(a: &App, hit: Hit) -> Rect {
    let mut areas = Vec::new();
    if let Some(ui) = a.picker_ui() {
        areas.extend(ui.hits);
    }
    if let Some(ui) = a.panel_ui() {
        areas.extend(ui.hits);
    }
    areas
        .into_iter()
        .find(|(_, h)| *h == hit)
        .unwrap_or_else(|| panic!("no area for {hit:?}"))
        .0
}

fn click_hit(a: &mut App, hit: Hit) {
    let r = hit_rect(a, hit);
    assert_eq!(a.hit(r.cx(), r.cy()), hit, "{hit:?} is not on top");
    click(a, r.cx(), r.cy());
}

fn render_ok(a: &mut App) {
    let (px, w, h) = a.frame();
    assert_eq!(px.len(), w * h);
}

fn timeline_y(a: &App, minutes: f32) -> f32 {
    let g = a.day_geom();
    a.min_to_y(&g, minutes)
}

/// A point in the free left part of the timeline.
fn timeline_x(a: &App) -> f32 {
    a.day_geom().grid.x0 + a.layout().d(100.0)
}

fn add(a: &mut App, day: Date, start: u16, end: u16, title: &str) -> u64 {
    let mut e = Event::new(day, start, end);
    e.title = title.into();
    a.store_mut().add_event(e)
}

fn boxes(a: &App) -> Vec<EvBox> {
    let g = a.day_geom();
    a.event_boxes(&g)
}

fn box_of(a: &App, id: u64) -> EvBox {
    boxes(a)
        .into_iter()
        .find(|b| b.id == id)
        .expect("event on screen")
}

#[test]
fn starts_on_today_and_draws_the_three_backgrounds() {
    let mut a = app();
    assert_eq!(
        (a.mode(), a.view(), a.selected()),
        (Mode::Home, View::Year, today())
    );
    assert_eq!(a.button_label(0), "Notifications");
    let (px, w, h) = a.frame();
    assert_eq!(px[5 * w + 5], 0x5B5B5B, "back");
    assert_eq!(px[(h - 5) * w + 5], 0xB3B3B3, "front");
    let mid = a.layout().toolbar();
    let (px, w, _) = a.frame();
    assert_eq!(px[(mid.y0 as usize + 4) * w + w - 5], 0x949494, "middle");
}

#[test]
fn past_days_are_shaded_and_weekends_follow_the_setting() {
    let mut a = app();
    a.handle(Input::MouseLeave);
    let pick = |a: &mut App, day: Date| {
        let (x, y) = cell_center(a, day);
        let (px, w, _) = a.frame();
        px[(y as usize) * w + x as usize - 8]
    };
    let past = pick(&mut a, d(6, 14)); // Monday
    let future = pick(&mut a, d(6, 22)); // Tuesday
    let weekend = pick(&mut a, d(6, 26)); // Saturday
    assert_eq!(future, 0xB3B3B3);
    assert!(past < future, "{past:06x}");
    assert_eq!(weekend, 0x868686, "25% darker than the background");
    a.store_mut().settings.shade_weekends = false;
    a.invalidate();
    assert_eq!(pick(&mut a, d(6, 26)), 0xB3B3B3);
    // A weekend with a type shows the type color, not the shade.
    a.store_mut().settings.shade_weekends = true;
    a.invalidate();
    assert_eq!(pick(&mut a, d(6, 19)) & 0xFF_FFFF, 0xB88C8C); // Juneteenth, Saturday
}

#[test]
fn wheel_scrolls_days_not_years() {
    let mut a = app();
    let (x, y) = cell_center(&a, d(3, 3));
    assert!(wheel(&mut a, x, y, -1.0).repaint);
    assert_eq!(a.selected(), d(6, 17));
    wheel(&mut a, x, y, 2.0);
    assert_eq!(a.selected(), d(6, 15));
    // Fine wheels add up to whole steps.
    assert!(!wheel(&mut a, x, y, -0.5).repaint);
    wheel(&mut a, x, y, -0.5);
    assert_eq!(a.selected(), d(6, 16));
    wheel(&mut a, x, y, f32::NAN);
    assert_eq!(a.selected(), d(6, 16));
    // Across the end of the year.
    let mut a = App::new(Store::in_memory(), d(12, 31), 0, 1920, 1080);
    wheel(&mut a, x, y, -1.0);
    assert_eq!(a.selected(), Date::new(2028, 1, 1).unwrap());
    // Day view: the wheel changes the day too.
    key(&mut a, Key::Enter);
    assert_eq!(a.view(), View::Day);
    let g = a.day_geom();
    wheel(&mut a, g.grid.cx(), g.grid.cy(), 3.0);
    assert_eq!(a.selected(), d(12, 29));
}

#[test]
fn keyboard_moves_the_selection() {
    let mut a = app();
    key(&mut a, Key::Right);
    assert_eq!(a.selected(), d(6, 17));
    key(&mut a, Key::Down);
    assert_eq!(a.selected(), d(7, 17));
    key(&mut a, Key::PageDown);
    assert_eq!(a.selected(), Date::new(2028, 7, 17).unwrap());
    key(&mut a, Key::Home);
    assert_eq!(a.selected(), today());
    let mut a = App::new(
        Store::in_memory(),
        Date::new(2028, 2, 29).unwrap(),
        0,
        800,
        450,
    );
    key(&mut a, Key::PageUp);
    assert_eq!(a.selected(), Date::new(2027, 2, 28).unwrap());
    let mut a = App::new(
        Store::in_memory(),
        Date::new(9999, 12, 31).unwrap(),
        0,
        800,
        450,
    );
    key(&mut a, Key::PageDown);
    key(&mut a, Key::Right);
    assert_eq!(a.selected(), Date::new(9999, 12, 31).unwrap());
}

#[test]
fn mode_icons_change_the_view_and_the_first_button() {
    let mut a = app();
    // Home has Add/Edit as a fourth button.
    assert_eq!(
        (a.buttons(), a.button_label(3)),
        (&[0, 1, 2, 3][..], "Add/Edit")
    );
    icon(&mut a, IconKind::Refresh);
    assert_eq!(
        (a.mode(), a.button_label(0), a.title_text()),
        (Mode::Habit, "Update chart", "Habit 1".to_string())
    );
    key(&mut a, Key::Right);
    icon(&mut a, IconKind::Star);
    assert_eq!((a.mode(), a.selected()), (Mode::Home, d(6, 17)));
    // Home again goes back to today.
    icon(&mut a, IconKind::Star);
    assert_eq!(a.selected(), today());
    render_ok(&mut a);
}

#[test]
fn title_opens_the_types_menu_and_day_title_returns() {
    let mut a = app();
    let (x, y) = a.layout().date_origin();
    // The date and the ">" before it are one click area for the types menu.
    click(&mut a, x + 40.0, y - 40.0);
    assert_eq!(
        (a.view(), a.panel()),
        (View::Year, Some(Panel::SpecialMenu))
    );
    click_hit(&mut a, Hit::MenuTitle);
    assert_eq!(a.panel(), None);
    types_menu(&mut a);
    assert_eq!(a.panel(), Some(Panel::SpecialMenu));
    key(&mut a, Key::Escape);
    key(&mut a, Key::Enter);
    assert_eq!(a.view(), View::Day);
    click(&mut a, x + 40.0, y - 40.0);
    assert_eq!(a.view(), View::Year);
    let (cx, cy) = cell_center(&a, d(2, 3));
    double_click(&mut a, cx, cy);
    assert_eq!((a.view(), a.selected()), (View::Day, d(2, 3)));
    key(&mut a, Key::Escape);
    assert_eq!(a.view(), View::Year);
    // Right click selects only.
    a.handle(Input::MouseDown {
        x: cx,
        y: cy + 200.0,
        button: Button::Right,
        double: false,
    });
    assert_eq!(a.view(), View::Year);
    assert_ne!(a.selected(), d(2, 3));
}

#[test]
fn menu_title_opens_and_closes_the_drop_down() {
    let mut a = app();
    icon(&mut a, IconKind::Star);
    types_menu(&mut a);
    assert_eq!(a.panel(), Some(Panel::SpecialMenu));
    click_hit(&mut a, Hit::MenuTitle);
    assert_eq!(a.panel(), None);
    icon(&mut a, IconKind::Refresh);
    types_menu(&mut a);
    assert_eq!(a.panel(), Some(Panel::HabitMenu));
    // A click outside closes it.
    click(&mut a, 1900.0, 1070.0);
    assert_eq!(a.panel(), None);
}

#[test]
fn special_menu_rows_toggle_recolor_rename_delete_and_add() {
    let mut a = app();
    icon(&mut a, IconKind::Star);
    types_menu(&mut a);
    let first = a.store().types[0].id;
    click_hit(&mut a, Hit::RowCheck(0));
    assert!(!a.store().types[0].visible);
    click_hit(&mut a, Hit::RowCheck(0));
    assert!(a.store().types[0].visible);
    // Color picker: a swatch, then the hex field.
    click_hit(&mut a, Hit::RowSwatch(1));
    assert!(a.picker_open());
    click_hit(&mut a, Hit::PickerSwatch(3));
    assert!(!a.picker_open());
    assert_eq!(a.store().types[1].color, PICKER_COLORS[3]);
    click_hit(&mut a, Hit::RowSwatch(1));
    let hex_field = Hit::Field(Field::Hex(ColorTarget::Type(a.store().types[1].id)));
    click_hit(&mut a, hex_field);
    retype(&mut a, "#123abc");
    assert_eq!(a.store().types[1].color, 0x123ABC);
    click_hit(&mut a, hex_field);
    retype(&mut a, "nope");
    assert_eq!(a.store().types[1].color, 0x123ABC);
    assert!(a.toast_text().is_some());
    key(&mut a, Key::Escape);
    assert!(!a.picker_open());
    assert_eq!(a.panel(), Some(Panel::SpecialMenu));
    // Rename with a double click.
    let r = hit_rect(&a, Hit::Row(2));
    double_click(&mut a, r.cx(), r.cy());
    assert_eq!(
        a.editing_field(),
        Some(Field::TypeName(a.store().types[2].id))
    );
    retype(&mut a, "  Days off  ");
    assert_eq!(a.store().types[2].name, "Days off");
    // An empty name keeps the old one.
    double_click(&mut a, r.cx(), r.cy());
    retype(&mut a, "   ");
    assert_eq!(a.store().types[2].name, "Days off");
    // Delete; events of that type keep its color.
    let e = add(&mut a, d(7, 1), 0, 1440, "Fourth");
    a.store_mut().update_event(e, |e| e.kind = Some(first));
    let color = a.store().types[0].color;
    click_hit(&mut a, Hit::RowDelete(0));
    assert!(a.store().type_index(first).is_none());
    let ev = a.store().event(e).unwrap();
    assert_eq!((ev.kind, ev.color), (None, Some(color)));
    // Add.
    let n = a.store().types.len();
    click_hit(&mut a, Hit::AddNew);
    assert_eq!(a.store().types.len(), n + 1);
    type_text(&mut a, "x");
    key(&mut a, Key::Enter);
    assert_eq!(a.store().types[n].name, "New typex");
    render_ok(&mut a);
}

#[test]
fn rows_reorder_with_the_handle() {
    let mut a = app();
    icon(&mut a, IconKind::Star);
    types_menu(&mut a);
    let ids: Vec<u32> = a.store().types.iter().map(|t| t.id).collect();
    let r = hit_rect(&a, Hit::RowHandle(0));
    let pitch = a.layout().d(100.5);
    down(&mut a, r.cx(), r.cy(), false);
    assert_eq!(a.cursor(), Cursor::Move);
    a.handle(Input::MouseMove {
        x: r.cx(),
        y: r.cy() + pitch * 2.0,
    });
    render_ok(&mut a);
    up(&mut a, r.cx(), r.cy() + pitch * 2.0);
    let now: Vec<u32> = a.store().types.iter().map(|t| t.id).collect();
    assert_eq!(now[2], ids[0]);
    assert_eq!(now[0], ids[1]);
    // Capture lost: no change.
    let r = hit_rect(&a, Hit::RowHandle(0));
    down(&mut a, r.cx(), r.cy(), false);
    a.handle(Input::MouseMove {
        x: r.cx(),
        y: r.cy() + pitch * 3.0,
    });
    a.handle(Input::CaptureLost);
    assert_eq!(
        a.store().types.iter().map(|t| t.id).collect::<Vec<_>>(),
        now
    );
    // Far drags clamp to the list.
    let r = hit_rect(&a, Hit::RowHandle(1));
    down(&mut a, r.cx(), r.cy(), false);
    a.handle(Input::MouseMove {
        x: r.cx(),
        y: r.cy() - pitch * 50.0,
    });
    up(&mut a, r.cx(), r.cy() - pitch * 50.0);
    assert_eq!(a.store().types[0].id, now[1]);
}

#[test]
fn long_lists_scroll_with_the_wheel() {
    let mut a = app_at(1280, 720);
    for i in 0..20 {
        a.store_mut().add_type(&format!("Type {i}"));
    }
    icon(&mut a, IconKind::Star);
    types_menu(&mut a);
    let ui = a.panel_ui().unwrap();
    assert!(ui.rect.y1 <= 720.0, "panel fits the window");
    let shown = ui
        .hits
        .iter()
        .filter(|(_, h)| matches!(h, Hit::RowCheck(_)))
        .count();
    let last = a.store().types.len() - 1;
    assert!(shown < last + 1);
    let r = ui.rect;
    let before = a.selected();
    assert!(wheel(&mut a, r.cx(), r.cy(), -1.0).repaint);
    assert_eq!(
        a.selected(),
        before,
        "the wheel scrolls the list, not the days"
    );
    assert!(hit_rect(&a, Hit::RowCheck(1)).y0 < hit_rect(&a, Hit::RowCheck(2)).y0);
    assert!(a
        .panel_ui()
        .unwrap()
        .hits
        .iter()
        .all(|(_, h)| *h != Hit::RowCheck(0)));
    for _ in 0..50 {
        wheel(&mut a, r.cx(), r.cy(), -1.0);
    }
    assert!(a
        .panel_ui()
        .unwrap()
        .hits
        .iter()
        .any(|(_, h)| *h == Hit::RowCheck(last)));
    render_ok(&mut a);
}

fn pixel(a: &mut App, x: f32, y: f32) -> u32 {
    let (px, w, _) = a.frame();
    px[y as usize * w + x as usize] & 0xFF_FFFF
}

#[test]
fn card_tilt_is_random_looking_but_fixed_per_day() {
    let tilts: Vec<f32> = (0..60)
        .map(|i| render::card_tilt(today().add_days(i)))
        .collect();
    assert!(tilts.contains(&1.0) && tilts.contains(&-1.0));
    assert!(
        tilts.windows(2).any(|w| w[0] == w[1]),
        "not just every other day"
    );
    assert_eq!(render::card_tilt(today()), render::card_tilt(today()));
}

#[test]
fn selected_card_keeps_the_habit_color() {
    let mut a = app();
    icon(&mut a, IconKind::Refresh);
    assert_eq!(a.mode(), Mode::Habit);
    // One visible habit fills the whole card.
    a.store_mut().habits[1].visible = false;
    let habit = a.store().habits[0].clone();
    a.store_mut().set_mark(habit.id, today(), Some(Mark::Yes));
    a.invalidate();
    let (x, y) = cell_center(&a, today());
    assert_eq!(a.selected(), today());
    assert_eq!(pixel(&mut a, x, y), habit.color);
}

#[test]
fn several_types_on_one_day_show_as_bands() {
    let mut a = app();
    icon(&mut a, IconKind::Star);
    let day = Date::new(2027, 8, 10).unwrap(); // a future Tuesday, no holiday
    for kind in [2, 4] {
        let mut e = Event::new(day, 60, 120);
        e.kind = Some(kind);
        a.store_mut().add_event(e);
    }
    a.invalidate();
    let (xs, ys) = a.layout().grid_lines();
    let (x, y0, y1) = ((xs[9] + xs[10]) / 2.0, ys[7], ys[8]);
    let color = |k: u32| a.store().types[a.store().type_index(k).unwrap()].color;
    let (top, bottom) = (color(2), color(4));
    assert_eq!(pixel(&mut a, x, y0 + (y1 - y0) * 0.3), top);
    assert_eq!(pixel(&mut a, x, y0 + (y1 - y0) * 0.7), bottom);
    // An event with no type adds a band of its own color.
    let mut e = Event::new(day, 300, 360);
    e.color = Some(0x123456);
    a.store_mut().add_event(e);
    a.invalidate();
    assert_eq!(pixel(&mut a, x, y0 + (y1 - y0) * 0.9), 0x123456);
}

#[test]
fn event_form_type_list_fits_and_scrolls() {
    let mut a = app_at(1280, 720);
    let mut last = 0;
    for i in 0..20 {
        last = a.store_mut().add_type(&format!("Type {i}"));
    }
    icon(&mut a, IconKind::Star);
    button(&mut a, 3);
    assert!(matches!(a.panel(), Some(Panel::EventForm(_))));
    let has = |a: &App, k: Option<u32>| {
        a.panel_ui()
            .unwrap()
            .hits
            .iter()
            .any(|(_, h)| *h == Hit::FormType(k))
    };
    let ui = a.panel_ui().unwrap();
    assert!(ui.rect.y1 <= 720.0, "form fits the window");
    assert!(has(&a, None) && !has(&a, Some(last)));
    let r = hit_rect(&a, Hit::FormType(None));
    assert!(wheel(&mut a, r.cx(), r.cy(), -1.0).repaint);
    assert!(!has(&a, None), "the wheel scrolls the type list");
    for _ in 0..50 {
        wheel(&mut a, r.cx(), r.cy(), -1.0);
    }
    assert!(has(&a, Some(last)));
    // At the end, one notch back up scrolls at once.
    assert!(wheel(&mut a, r.cx(), r.cy(), 1.0).repaint);
    render_ok(&mut a);
}

#[test]
fn large_block_text_stays_inside_the_block() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let mut e = Event::new(today(), 5 * 60 + 30, 13 * 60 + 45);
    e.location = "A long location name that has to wrap".into();
    a.store_mut().add_event(e);
    let boxes = a.event_boxes(&a.day_geom());
    let b = boxes
        .iter()
        .find(|b| a.is_large_block(b.rect))
        .expect("large block");
    let (lines, _) = a.large_block_lines(b);
    let size = a.layout().d(31.0);
    let ev = a.store().event(b.id).unwrap().clone();
    let time = format!("Time : {}", a.time_label(&ev, b.seg));
    assert!(
        a.text.width(&time, size) > b.rect.w(),
        "case reproduces: one line is too wide"
    );
    assert!(lines.iter().any(|(s, _)| s.contains("5:30AM")));
    for (s, _) in &lines {
        assert!(a.text.width(s, size) <= b.rect.w(), "{s:?} overflows");
    }
}

#[test]
fn add_edit_in_special_view_makes_a_typed_all_day_event() {
    let mut a = app();
    icon(&mut a, IconKind::Star);
    button(&mut a, 3);
    let Some(Panel::EventForm(id)) = a.panel() else {
        panic!("form")
    };
    assert_eq!(a.editing_field(), Some(Field::Title(id)));
    // Untouched: closing removes it.
    key(&mut a, Key::Escape);
    key(&mut a, Key::Escape);
    assert!(a.store().event(id).is_none());
    assert_eq!(a.panel(), None);
    button(&mut a, 3);
    let Some(Panel::EventForm(id)) = a.panel() else {
        panic!("form")
    };
    type_text(&mut a, "Sam");
    key(&mut a, Key::Enter);
    let birthdays = a
        .store()
        .types
        .iter()
        .find(|t| t.name == "Birthdays")
        .unwrap()
        .id;
    click_hit(&mut a, Hit::FormType(Some(birthdays)));
    key(&mut a, Key::Escape);
    let e = a.store().event(id).unwrap();
    assert_eq!(
        (e.title.as_str(), e.kind, e.start, e.end),
        ("Sam", Some(birthdays), 0, DAY_MINUTES)
    );
    let evs = a.store().events_on(today());
    assert_eq!(a.store().special_colors(&evs).next(), Some(0x6590A6));
    // Again on the same day: the existing event opens.
    button(&mut a, 3);
    assert_eq!(a.panel(), Some(Panel::EventForm(id)));
    render_ok(&mut a);
}

#[test]
fn habit_chart_marks_with_the_dialog_and_keys() {
    let mut a = app();
    icon(&mut a, IconKind::Refresh);
    let h = a.active_habit().unwrap();
    button(&mut a, 0);
    assert_eq!(a.panel(), Some(Panel::UpdateChart));
    click_hit(&mut a, Hit::ChartMark(Mark::Yes));
    assert_eq!(a.store().mark(h, today()), Some(Mark::Yes));
    click_hit(&mut a, Hit::ChartMark(Mark::Yes));
    assert_eq!(a.store().mark(h, today()), None);
    click_hit(&mut a, Hit::ChartMark(Mark::Sorta));
    click_hit(&mut a, Hit::ChartClose);
    assert_eq!(a.panel(), None);
    assert_eq!(a.store().mark(h, today()), Some(Mark::Sorta));
    key(&mut a, Key::Right);
    key(&mut a, Key::Char('N'));
    assert_eq!(a.store().mark(h, d(6, 17)), Some(Mark::No));
    key(&mut a, Key::Char('Y'));
    assert_eq!(a.store().mark(h, d(6, 17)), Some(Mark::Yes));
    key(&mut a, Key::Delete);
    assert_eq!(a.store().mark(h, d(6, 17)), None);
    // Enter and double click open the dialog in habit mode.
    key(&mut a, Key::Enter);
    assert_eq!(a.panel(), Some(Panel::UpdateChart));
    key(&mut a, Key::Escape);
    let (x, y) = cell_center(&a, d(1, 9));
    double_click(&mut a, x, y);
    assert_eq!(
        (a.panel(), a.selected(), a.view()),
        (Some(Panel::UpdateChart), d(1, 9), View::Year)
    );
    render_ok(&mut a);
}

#[test]
fn habit_menu_works_like_the_special_menu() {
    let mut a = app();
    a.store_mut().remove_habit(2);
    icon(&mut a, IconKind::Refresh);
    types_menu(&mut a);
    assert_eq!(a.panel(), Some(Panel::HabitMenu));
    click_hit(&mut a, Hit::AddNew);
    retype(&mut a, "Read");
    let read = a.store().habits[1].id;
    assert_eq!(
        (a.store().habits[1].name.as_str(), a.active_habit()),
        ("Read", Some(read))
    );
    // A row click picks the habit that "Update chart" changes.
    click_hit(&mut a, Hit::Row(0));
    assert_eq!(a.active_habit(), Some(a.store().habits[0].id));
    click_hit(&mut a, Hit::RowCheck(1));
    assert!(!a.store().habits[1].visible);
    click_hit(&mut a, Hit::RowSwatch(1));
    click_hit(&mut a, Hit::PickerSwatch(0));
    assert_eq!(a.store().habits[1].color, PICKER_COLORS[0]);
    // The dialog only marks; habits are picked in the habit list.
    click_hit(&mut a, Hit::Row(1));
    assert_eq!(a.active_habit(), Some(read));
    key(&mut a, Key::Escape);
    button(&mut a, 0);
    let ui = a.panel_ui().unwrap();
    let (w, h) = (a.layout().w, a.layout().h);
    assert!(
        (ui.rect.cx() - w / 2.0).abs() < 1.0 && (ui.rect.cy() - h / 2.0).abs() < 1.0,
        "centered"
    );
    key(&mut a, Key::Char('Y'));
    key(&mut a, Key::Escape);
    key(&mut a, Key::Char('Y'));
    assert_eq!(a.store().mark(read, today()), Some(Mark::Yes));
    // Delete all habits: marks go, keys report.
    types_menu(&mut a);
    click_hit(&mut a, Hit::RowDelete(1));
    click_hit(&mut a, Hit::RowDelete(0));
    assert!(a.store().habits.is_empty());
    assert!(a.store().marks.is_empty());
    key(&mut a, Key::Escape);
    key(&mut a, Key::Char('S'));
    assert_eq!(a.toast_text(), Some("Add a habit first"));
    button(&mut a, 0);
    render_ok(&mut a);
}

#[test]
fn themes_pick_edit_add_and_delete() {
    let mut a = app();
    button(&mut a, 1);
    assert_eq!(a.panel(), Some(Panel::Themes));
    click_hit(&mut a, Hit::Row(2));
    assert_eq!(a.store().settings.theme, 3);
    assert_eq!(a.palette().front & 0xFF_FFFF, 0x1B1C20);
    click_hit(&mut a, Hit::RowEdit(0));
    assert_eq!(a.panel(), Some(Panel::ThemeEditor(1)));
    click_hit(&mut a, Hit::EditorRadio);
    assert_eq!(a.store().settings.theme, 1);
    click_hit(&mut a, Hit::EditorSwatch(5));
    click_hit(&mut a, Hit::PickerSwatch(15));
    assert_eq!(a.store().themes[0].colors[5], 0x000000);
    click_hit(&mut a, Hit::Field(Field::Hex(ColorTarget::ThemeSlot(1, 4))));
    retype(&mut a, "abcdef");
    assert_eq!(a.store().themes[0].colors[4], 0xABCDEF);
    click_hit(&mut a, Hit::EditorName);
    retype(&mut a, "Mine");
    assert_eq!(a.store().themes[0].name, "Mine");
    key(&mut a, Key::Escape);
    assert_eq!(a.panel(), Some(Panel::Themes));
    click_hit(&mut a, Hit::AddNew);
    let Some(Panel::ThemeEditor(new)) = a.panel() else {
        panic!("editor")
    };
    assert_eq!(a.store().settings.theme, new);
    assert_eq!(a.editing_field(), Some(Field::ThemeName(new)));
    key(&mut a, Key::Enter);
    click_hit(&mut a, Hit::EditorDelete);
    assert!(a.store().theme_index(new).is_none());
    assert_eq!(a.panel(), Some(Panel::Themes));
    // The last theme stays.
    while a.store().themes.len() > 1 {
        let id = a.store().themes[0].id;
        a.store_mut().remove_theme(id);
    }
    let last = a.store().themes[0].id;
    click_hit(&mut a, Hit::RowEdit(0));
    click_hit(&mut a, Hit::EditorDelete);
    assert_eq!(a.store().themes.len(), 1);
    assert_eq!(a.panel(), Some(Panel::ThemeEditor(last)));
    assert!(a.toast_text().is_some());
    // The Themes button closes the editor too.
    button(&mut a, 1);
    assert_eq!(a.panel(), None);
}

#[test]
fn settings_toggle_each_flag() {
    let mut a = app();
    button(&mut a, 2);
    for i in 0..6 {
        let before = a.store().settings.flag(i);
        click_hit(&mut a, Hit::Row(i));
        assert_eq!(a.store().settings.flag(i), !before, "setting {i}");
        render_ok(&mut a);
    }
    // "Remove animations" (now on) stops frames.
    assert!(a.store().settings.no_animations);
    a.set_now_ms(5000);
    button(&mut a, 0);
    assert!(!a.wants_frames());
    assert_eq!(a.panel_progress(), 1.0);
    key(&mut a, Key::Escape);
    a.store_mut().settings.no_animations = false;
    button(&mut a, 0);
    assert!(a.wants_frames());
    assert!(a.panel_progress() < 0.01);
    a.handle(Input::Frame {
        ms: 5000 + PANEL_ANIM_MS + CARD_ANIM_MS,
    });
    assert!(!a.wants_frames());
    assert_eq!(a.panel_progress(), 1.0);
}

#[test]
fn day_counter_and_military_time_change_the_header() {
    let mut a = app();
    a.store_mut().settings.day_counter = true;
    a.store_mut().settings.military = true;
    a.invalidate();
    render_ok(&mut a);
    assert_eq!(
        a.time_label(&Event::new(today(), 0, 60), (0, 60)),
        "1HR (00:00-01:00)"
    );
    a.store_mut().settings.military = false;
    assert_eq!(
        a.time_label(&Event::new(today(), 0, 90), (0, 90)),
        "1HR 30MIN (12:00AM-1:30AM)"
    );
    assert_eq!(
        a.time_label(&Event::new(today(), 0, 1440), (0, 1440)),
        "All day"
    );
}

#[test]
fn click_on_empty_timeline_adds_an_hour_and_opens_the_form() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let x = timeline_x(&a);
    let yy = timeline_y(&a, 14.0 * 60.0 + 20.0);
    click(&mut a, x, yy);
    let Some(Panel::EventForm(id)) = a.panel() else {
        panic!("form")
    };
    let e = a.store().event(id).unwrap();
    assert_eq!((e.start, e.end), (14 * 60, 15 * 60));
    assert_eq!(a.editing_field(), Some(Field::Title(id)));
    type_text(&mut a, "Meet");
    key(&mut a, Key::Enter);
    key(&mut a, Key::Escape);
    assert_eq!(a.panel(), None);
    assert_eq!(a.store().event(id).unwrap().title, "Meet");
    // A click at 23:40 still fits the day.
    let yy = timeline_y(&a, 23.0 * 60.0 + 40.0);
    click(&mut a, x, yy);
    let Some(Panel::EventForm(id2)) = a.panel() else {
        panic!("form")
    };
    assert_eq!(
        a.store().event(id2).map(|e| (e.start, e.end)),
        Some((23 * 60, 24 * 60))
    );
    // Untouched and closed: removed.
    key(&mut a, Key::Escape);
    key(&mut a, Key::Escape);
    assert!(a.store().event(id2).is_none());
}

#[test]
fn drag_creates_then_move_resize_and_delete() {
    let mut a = app();
    key(&mut a, Key::Enter);
    let x = timeline_x(&a);
    let yy = timeline_y(&a, 9.0 * 60.0 + 2.0);
    down(&mut a, x, yy, false);
    a.handle(Input::MouseMove {
        x,
        y: timeline_y(&a, 10.0 * 60.0 + 25.0),
    });
    render_ok(&mut a);
    let yy = timeline_y(&a, 10.0 * 60.0 + 25.0);
    up(&mut a, x, yy);
    let Some(Panel::EventForm(id)) = a.panel() else {
        panic!("form")
    };
    assert_eq!(
        a.store().event(id).map(|e| (e.start, e.end)),
        Some((9 * 60, 10 * 60 + 30))
    );
    // Dragged events stay even without a title.
    key(&mut a, Key::Escape);
    key(&mut a, Key::Escape);
    assert!(a.store().event(id).is_some());
    // Move by one hour.
    let b = box_of(&a, id);
    let (bx, by) = (b.rect.cx(), b.rect.cy());
    down(&mut a, bx, by, false);
    a.handle(Input::MouseMove {
        x: bx,
        y: by + a.day_geom().row_h,
    });
    let yy = by + a.day_geom().row_h;
    up(&mut a, bx, yy);
    assert_eq!(
        a.store().event(id).map(|e| (e.start, e.end)),
        Some((10 * 60, 11 * 60 + 30))
    );
    // Resize the bottom edge to 12:00.
    let b = box_of(&a, id);
    let edge = b.rect.y1 - 2.0;
    assert_eq!(
        a.hit(bx, edge),
        Hit::Event {
            id,
            part: EventPart::Bottom
        }
    );
    down(&mut a, bx, edge, false);
    assert_eq!(a.cursor(), Cursor::SizeNS);
    a.handle(Input::MouseMove {
        x: bx,
        y: timeline_y(&a, 12.0 * 60.0),
    });
    let yy = timeline_y(&a, 12.0 * 60.0);
    up(&mut a, bx, yy);
    assert_eq!(
        a.store().event(id).map(|e| (e.start, e.end)),
        Some((10 * 60, 12 * 60))
    );
    // The top edge cannot pass the end.
    let b = box_of(&a, id);
    down(&mut a, bx, b.rect.y0 + 2.0, false);
    a.handle(Input::MouseMove {
        x: bx,
        y: timeline_y(&a, 20.0 * 60.0),
    });
    let yy = timeline_y(&a, 20.0 * 60.0);
    up(&mut a, bx, yy);
    assert_eq!(
        a.store().event(id).map(|e| (e.start, e.end)),
        Some((12 * 60 - MIN_DURATION, 12 * 60))
    );
    // 15 minutes: a circle, removed with the Delete key.
    assert!(box_of(&a, id).circle);
    key(&mut a, Key::Delete);
    assert!(a.store().event(id).is_none());
    assert_eq!(a.toast_text(), Some("Event deleted"));
    // Delete with the cross (one-hour and half-hour blocks).
    for len in [60, 30] {
        let id = add(&mut a, today(), 6 * 60, 6 * 60 + len, "Cross");
        let (del, _) = a.event_parts(&box_of(&a, id));
        let del = del.expect("delete cross");
        assert_eq!(
            a.hit(del.cx(), del.cy()),
            Hit::Event {
                id,
                part: EventPart::Delete
            }
        );
        click(&mut a, del.cx(), del.cy());
        assert!(a.store().event(id).is_none());
    }
}

#[test]
fn short_events_are_circles_and_large_blocks_toggle_notification() {
    let mut a = app();
    let big = add(&mut a, today(), 0, 1440, "All day");
    let short = add(&mut a, today(), 240, 269, "Quick");
    key(&mut a, Key::Enter);
    let bs = box_of(&a, short);
    assert!(bs.circle);
    assert_eq!(
        a.hit(bs.rect.cx(), bs.rect.cy()),
        Hit::Event {
            id: short,
            part: EventPart::Body
        }
    );
    let bb = box_of(&a, big);
    assert!(!bb.circle && a.is_large_block(bb.rect));
    assert!(bs.rect.x0 >= bb.rect.x1, "lanes do not overlap");
    let (_, notify) = a.event_parts(&bb);
    let n = notify.expect("notification box");
    click(&mut a, n.cx(), n.cy());
    assert!(a.store().event(big).unwrap().notify);
    click(&mut a, n.cx(), n.cy());
    assert!(!a.store().event(big).unwrap().notify);
    // Double click opens the form; Delete removes the selected event.
    double_click(&mut a, bs.rect.cx(), bs.rect.cy());
    assert_eq!(a.panel(), Some(Panel::EventForm(short)));
    key(&mut a, Key::Escape);
    assert_eq!(a.selected_event(), Some(short));
    key(&mut a, Key::Delete);
    assert!(a.store().event(short).is_none());
    render_ok(&mut a);
}

#[test]
fn event_form_fields_parse_and_check() {
    let mut a = app();
    let id = add(&mut a, today(), 9 * 60, 10 * 60, "Work");
    key(&mut a, Key::Enter);
    let b = box_of(&a, id);
    double_click(&mut a, b.rect.cx(), b.rect.cy());
    assert_eq!(a.panel(), Some(Panel::EventForm(id)));
    let ev = |a: &App| a.store().event(id).unwrap().clone();
    click_hit(&mut a, Hit::Field(Field::StartTime(id)));
    retype(&mut a, "1:15pm");
    assert_eq!(
        (ev(&a).start, ev(&a).end),
        (13 * 60 + 15, 14 * 60 + 15),
        "length kept when start passes end"
    );
    click_hit(&mut a, Hit::Field(Field::EndTime(id)));
    retype(&mut a, "14:45");
    assert_eq!(ev(&a).end, 14 * 60 + 45);
    click_hit(&mut a, Hit::Field(Field::EndTime(id)));
    retype(&mut a, "25:00");
    assert_eq!(ev(&a).end, 14 * 60 + 45);
    assert!(a.toast_text().unwrap().contains("time"));
    // The wheel over a time steps 15 minutes.
    let r = hit_rect(&a, Hit::Field(Field::StartTime(id)));
    wheel(&mut a, r.cx(), r.cy(), 1.0);
    assert_eq!((ev(&a).start, ev(&a).end), (13 * 60, 14 * 60 + 30));
    // All day: 0:00 to 24:00, and back to 9:00 to 10:00.
    click_hit(&mut a, Hit::Check(FormCheck::AllDay));
    assert_eq!((ev(&a).start, ev(&a).end), (0, DAY_MINUTES));
    click_hit(&mut a, Hit::Check(FormCheck::AllDay));
    assert_eq!((ev(&a).start, ev(&a).end), (540, 600));
    click_hit(&mut a, Hit::Field(Field::StartTime(id)));
    retype(&mut a, "13:00");
    click_hit(&mut a, Hit::Field(Field::EndTime(id)));
    retype(&mut a, "14:30");
    // Dates and multiday.
    click_hit(&mut a, Hit::Check(FormCheck::Multiday));
    assert!(ev(&a).is_multiday());
    assert_eq!(ev(&a).end_date, d(6, 17));
    click_hit(&mut a, Hit::Field(Field::EndDate(id)));
    retype(&mut a, "6/20/27");
    assert_eq!(ev(&a).end_date, d(6, 20));
    click_hit(&mut a, Hit::Field(Field::StartDate(id)));
    retype(&mut a, "2027-06-18");
    assert_eq!((ev(&a).start_date, ev(&a).end_date), (d(6, 18), d(6, 22)));
    click_hit(&mut a, Hit::Check(FormCheck::Multiday));
    assert!(!ev(&a).is_multiday());
    // Location and its "None" box.
    click_hit(&mut a, Hit::Check(FormCheck::NoLocation));
    assert_eq!(a.editing_field(), Some(Field::Location(id)));
    type_text(&mut a, "Office");
    key(&mut a, Key::Enter);
    assert_eq!(ev(&a).location, "Office");
    click_hit(&mut a, Hit::Check(FormCheck::NoLocation));
    assert_eq!(ev(&a).location, "");
    // Notification.
    click_hit(&mut a, Hit::Check(FormCheck::Notify));
    assert!(ev(&a).notify);
    click_hit(&mut a, Hit::Field(Field::NotifyAt(id)));
    retype(&mut a, "8:05am");
    assert_eq!(ev(&a).notify_at, 8 * 60 + 5);
    // Own color clears the type; a type clears the own color.
    click_hit(&mut a, Hit::FormType(Some(2)));
    assert_eq!((ev(&a).kind, ev(&a).color), (Some(2), None));
    click_hit(&mut a, Hit::FormColor);
    click_hit(&mut a, Hit::PickerSwatch(9));
    assert_eq!((ev(&a).kind, ev(&a).color), (None, Some(PICKER_COLORS[9])));
    click_hit(&mut a, Hit::FormType(None));
    assert_eq!((ev(&a).kind, ev(&a).color), (None, None));
    render_ok(&mut a);
    // A click on the timeline closes the form and acts there.
    let x = timeline_x(&a);
    let yy = timeline_y(&a, 3.0 * 60.0);
    click(&mut a, x, yy);
    assert!(matches!(a.panel(), Some(Panel::EventForm(n)) if n != id));
}

#[test]
fn deleting_the_event_in_the_form_closes_it() {
    let mut a = app();
    let id = add(&mut a, today(), 9 * 60, 11 * 60, "Work");
    key(&mut a, Key::Enter);
    let b = box_of(&a, id);
    double_click(&mut a, b.rect.cx(), b.rect.cy());
    click_hit(&mut a, Hit::Field(Field::Title(id)));
    let (del, _) = a.event_parts(&box_of(&a, id));
    let del = del.unwrap();
    click(&mut a, del.cx(), del.cy());
    assert!(a.store().event(id).is_none());
    assert_eq!(a.panel(), None);
    assert!(!a.is_editing());
    render_ok(&mut a);
}

#[test]
fn ctrl_n_adds_an_event_now() {
    let mut a = app();
    ctrl(&mut a, Key::Char('N'));
    assert_eq!(a.view(), View::Day);
    let Some(Panel::EventForm(id)) = a.panel() else {
        panic!("form")
    };
    assert_eq!(
        a.store().event(id).map(|e| (e.start, e.end)),
        Some((13 * 60, 14 * 60))
    );
}

#[test]
fn notifications_fire_once_and_obey_the_setting() {
    let mut a = app();
    let id = add(&mut a, today(), 13 * 60, 14 * 60, "Call");
    a.store_mut().update_event(id, |e| {
        e.notify = true;
        e.notify_at = 12 * 60 + 50;
        e.location = "Desk".into();
    });
    let tick = |a: &mut App, minute: u16| {
        a.handle(Input::Tick {
            today: today(),
            minute,
            ms: 2000,
        })
    };
    tick(&mut a, 12 * 60 + 49);
    assert!(a.take_notifications().is_empty());
    tick(&mut a, 12 * 60 + 50);
    tick(&mut a, 12 * 60 + 50);
    assert_eq!(
        a.take_notifications(),
        vec![("Call".to_string(), "1:00PM - 2:00PM, Desk".to_string())]
    );
    tick(&mut a, 12 * 60 + 50);
    assert!(a.take_notifications().is_empty());
    let id2 = add(&mut a, today(), 15 * 60, 16 * 60, "");
    a.store_mut().update_event(id2, |e| {
        e.notify = true;
        e.notify_at = 12 * 60 + 51;
    });
    a.store_mut().settings.notifications = false;
    tick(&mut a, 12 * 60 + 51);
    assert!(a.take_notifications().is_empty());
    assert!(a.tray_wanted() == a.close_to_tray());
}

#[test]
fn a_restart_does_not_repeat_old_reminders() {
    let mut store = Store::in_memory();
    for (title, at) in [("Old", 12 * 60), ("Recent", 13 * 60 + 55)] {
        let mut e = Event::new(today(), 12 * 60, 16 * 60);
        e.title = title.into();
        e.notify = true;
        e.notify_at = at;
        store.add_event(e);
    }
    // Started at 14:00: the 12:00 reminder was shown before the restart,
    // the 13:55 one may have been missed.
    let mut a = App::new(store, today(), 14 * 60, 1920, 1080);
    a.handle(Input::Tick {
        today: today(),
        minute: 14 * 60,
        ms: 1000,
    });
    let titles: Vec<String> = a.take_notifications().into_iter().map(|n| n.0).collect();
    assert_eq!(titles, ["Recent"]);
    // Later checks catch up on everything (e.g. after sleep).
    let id = add(&mut a, today(), 15 * 60, 16 * 60, "Later");
    a.store_mut().update_event(id, |e| {
        e.notify = true;
        e.notify_at = 14 * 60 + 5;
    });
    a.handle(Input::Tick {
        today: today(),
        minute: 14 * 60 + 40,
        ms: 2000,
    });
    let titles: Vec<String> = a.take_notifications().into_iter().map(|n| n.0).collect();
    assert_eq!(titles, ["Later"]);
}

#[test]
fn notification_list_opens_the_event() {
    let mut a = app();
    let id = add(&mut a, d(6, 17), 9 * 60, 10 * 60, "Later");
    add(&mut a, d(6, 1), 9 * 60, 10 * 60, "Past");
    button(&mut a, 0);
    assert_eq!(a.panel(), Some(Panel::Notifications));
    render_ok(&mut a);
    click_hit(&mut a, Hit::Row(0));
    assert_eq!(
        (a.view(), a.selected(), a.selected_event(), a.panel()),
        (View::Day, d(6, 17), Some(id), None)
    );
}

#[test]
fn panels_switch_and_close() {
    let mut a = app();
    button(&mut a, 2);
    assert_eq!(a.panel(), Some(Panel::Settings));
    button(&mut a, 1);
    assert_eq!(a.panel(), Some(Panel::Themes));
    button(&mut a, 1);
    assert_eq!(a.panel(), None);
    button(&mut a, 0);
    icon(&mut a, IconKind::Star);
    assert_eq!(a.panel(), None);
    // Clicks inside a panel never reach the grid below.
    button(&mut a, 2);
    let r = a.panel_ui().unwrap().rect;
    let before = a.selected();
    click(&mut a, r.x0 + 3.0, r.y1 - 3.0);
    assert_eq!((a.panel(), a.selected()), (Some(Panel::Settings), before));
}

#[test]
fn hit_areas_stay_inside_their_panels() {
    let mut a = app();
    let id = add(&mut a, today(), 9 * 60, 10 * 60, "x");
    let check = |a: &App| {
        let ui = a.panel_ui().expect("panel");
        for (r, h) in &ui.hits {
            let inside = r.x0 >= ui.rect.x0 - 1.0
                && r.x1 <= ui.rect.x1 + 1.0
                && r.y0 >= ui.rect.y0 - 1.0
                && r.y1 <= ui.rect.y1 + 1.0;
            assert!(
                inside,
                "{h:?} {r:?} outside {:?} in {:?}",
                ui.rect,
                a.panel()
            );
        }
    };
    for i in 0..4 {
        button(&mut a, i);
        check(&a);
    }
    button(&mut a, 1);
    click_hit(&mut a, Hit::RowEdit(0));
    check(&a);
    key(&mut a, Key::Escape);
    key(&mut a, Key::Escape);
    icon(&mut a, IconKind::Star);
    types_menu(&mut a);
    check(&a);
    icon(&mut a, IconKind::Refresh);
    types_menu(&mut a);
    check(&a);
    button(&mut a, 0);
    check(&a);
    icon(&mut a, IconKind::Star);
    key(&mut a, Key::Enter);
    let b = box_of(&a, id);
    double_click(&mut a, b.rect.cx(), b.rect.cy());
    check(&a);
}

#[test]
fn reload_reads_the_file_again() {
    let dir = std::env::temp_dir().join(format!("yearview-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("data.txt");
    let mut a = App::new(Store::open(path.clone()).unwrap(), today(), 0, 1280, 720);
    let id = add(&mut a, today(), 60, 120, "One");
    a.store_mut().save().unwrap();
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("title=One", "title=Two");
    std::fs::write(&path, text).unwrap();
    key(&mut a, Key::F5);
    assert_eq!(a.toast_text(), Some("Reloaded"));
    assert_eq!(a.store().event(id).unwrap().title, "Two");
    let _ = std::fs::remove_dir_all(&dir);
    let mut b = app();
    key(&mut b, Key::F5);
    assert_eq!(b.toast_text(), Some("No data file to reload"));
}

#[test]
fn toast_expires_and_today_rolls_over() {
    let mut a = app();
    a.show_toast("hi");
    a.handle(Input::Tick {
        today: today(),
        minute: 721,
        ms: 1000 + TOAST_MS + 1,
    });
    assert_eq!(a.toast_text(), None);
    let next = d(6, 17);
    assert!(
        a.handle(Input::Tick {
            today: next,
            minute: 0,
            ms: 9000
        })
        .repaint
    );
    key(&mut a, Key::Home);
    assert_eq!(a.selected(), next);
}

#[test]
fn hover_and_cursor_follow_the_mouse() {
    let mut a = app();
    let r = a.layout().button(1);
    a.handle(Input::MouseMove {
        x: r.cx(),
        y: r.cy(),
    });
    assert_eq!(a.cursor(), Cursor::Hand);
    button(&mut a, 1);
    let h = hit_rect(&a, Hit::RowHandle(0));
    a.handle(Input::MouseMove {
        x: h.cx(),
        y: h.cy(),
    });
    assert_eq!(a.cursor(), Cursor::Move);
    click_hit(&mut a, Hit::RowEdit(0));
    let f = hit_rect(&a, Hit::Field(Field::Hex(ColorTarget::ThemeSlot(1, 0))));
    a.handle(Input::MouseMove {
        x: f.cx(),
        y: f.cy(),
    });
    assert_eq!(a.cursor(), Cursor::IBeam);
    a.handle(Input::MouseLeave);
    assert_eq!(a.cursor(), Cursor::Arrow);
}

#[test]
fn renders_every_screen_at_many_sizes() {
    for (w, h) in [
        (0, 0),
        (1, 1),
        (40, 30),
        (320, 200),
        (960, 560),
        (1366, 768),
        (2560, 1080),
        (1280, 1024),
    ] {
        let mut a = app_at(w, h);
        let id = add(
            &mut a,
            today(),
            0,
            1440,
            "A long all day event title that is cut",
        );
        a.store_mut().update_event(id, |e| {
            e.location = "A very long place name that wraps over lines".into()
        });
        add(&mut a, today(), 60, 75, "Tiny");
        add(&mut a, today(), 60, 120, "Overlap");
        render_ok(&mut a);
        for m in [IconKind::Star, IconKind::Refresh, IconKind::Star] {
            icon(&mut a, m);
            render_ok(&mut a);
            for i in 0..3 {
                button(&mut a, i);
                render_ok(&mut a);
            }
            key(&mut a, Key::Escape);
        }
        key(&mut a, Key::Enter);
        render_ok(&mut a);
        a.handle(Input::Resize { w: w / 2, h: h / 2 });
        render_ok(&mut a);
    }
}

#[test]
fn lanes_and_labels() {
    assert_eq!(layout_columns(&[]), vec![]);
    assert_eq!(
        layout_columns(&[(0, 60), (30, 90), (60, 120), (200, 300)]),
        vec![(0, 2), (1, 2), (0, 2), (0, 1)]
    );
    assert_eq!(
        layout_columns(&[(0, 1440), (0, 60), (0, 30)]),
        vec![(0, 3), (1, 3), (2, 3)]
    );
    assert_eq!(duration_label(30), "30MIN");
    assert_eq!(duration_label(60), "1HR");
    assert_eq!(duration_label(150), "2HR 30MIN");
    assert_eq!(snap_round(37.0, 15.0), 30);
    assert_eq!(snap_down(44.0, 15.0), 30);
    assert_eq!(snap_round(5000.0, 15.0), DAY_MINUTES);
}

#[test]
fn long_habit_name_scrolls_like_a_ticker() {
    let mut a = app();
    icon(&mut a, IconKind::Refresh);
    assert_eq!(a.title_scroll(), None, "a short name fits");
    a.store_mut().habits[0].name = "Read twenty pages of a book every evening".into();
    a.set_now_ms(100);
    assert_eq!(a.title_scroll(), Some(0.0), "pauses at the start");
    assert!(a.wants_frames());
    a.set_now_ms(3000);
    let off = a.title_scroll().unwrap();
    assert!(off > 0.0, "{off}");
    render_ok(&mut a);
    // Ticker frames redraw only the title strip, and nothing while paused.
    a.handle(Input::Frame { ms: 3000 });
    let before = a.frame().0.to_vec();
    let r = a.handle(Input::Frame { ms: 3100 });
    assert!(!r.repaint && r.repaint_rect.is_some(), "{r:?}");
    let band = a.title_band().expand(1.0);
    let (px, w, _) = a.frame();
    let changed: Vec<usize> = (0..px.len()).filter(|&i| px[i] != before[i]).collect();
    assert!(!changed.is_empty(), "the title moved");
    for i in changed {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        assert!(
            band.contains(x, y),
            "pixel {x},{y} outside the strip changed"
        );
    }
    let mut b = app();
    icon(&mut b, IconKind::Refresh);
    b.store_mut().habits[0].name = a.store().habits[0].name.clone();
    b.handle(Input::Frame { ms: 1300 });
    b.frame();
    let r = b.handle(Input::Frame { ms: 1310 });
    assert_eq!(
        (r.repaint, r.repaint_rect),
        (false, None),
        "paused: no redraw"
    );
    types_menu(&mut a);
    assert_eq!(a.panel(), Some(Panel::HabitMenu));
    render_ok(&mut a);
    // Without animations it is cut instead, and no frames are asked for.
    a.store_mut().settings.no_animations = true;
    assert_eq!(a.title_scroll(), None);
    assert!(!a.wants_frames());
}

#[test]
fn holidays_are_in_the_day_view_from_the_start() {
    let mut a = app();
    let titles = |a: &App, day| -> Vec<String> {
        a.store()
            .events_on(day)
            .iter()
            .map(|e| e.title.clone())
            .collect()
    };
    assert_eq!(titles(&a, d(7, 4)), ["Independence Day"]);
    assert_eq!(
        titles(&a, Date::new(2028, 7, 4).unwrap()),
        ["Independence Day"]
    );
    // A later year gets its holidays when it is shown.
    assert!(titles(&a, Date::new(2031, 7, 4).unwrap()).is_empty());
    for _ in 0..4 {
        key(&mut a, Key::PageDown);
    }
    assert_eq!(a.selected().year, 2031);
    assert_eq!(
        titles(&a, Date::new(2031, 7, 4).unwrap()),
        ["Independence Day"]
    );
}
