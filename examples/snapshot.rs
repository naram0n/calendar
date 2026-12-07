//! Renders preview images of the UI without a window.
//!
//! `cargo run --release --example snapshot -- [out_dir]` writes PPM images
//! (any image viewer or `magick` can open them).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use yearview::app::{App, Hit};
use yearview::date::Date;
use yearview::input::{Button, Input, Key, Mods};
use yearview::layout::IconKind;
use yearview::store::{Event, Mark, Store};

fn save(app: &mut App, dir: &Path, name: &str) {
    let (px, w, h) = app.frame();
    let mut out = Vec::with_capacity(w * h * 3 + 32);
    write!(out, "P6\n{} {}\n255\n", w, h).unwrap();
    for &p in px {
        out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
    }
    let path = dir.join(format!("{name}.ppm"));
    fs::write(&path, out).unwrap();
    println!("{}", path.display());
}

fn click(app: &mut App, x: f32, y: f32, double: bool) {
    app.handle(Input::MouseMove { x, y });
    app.handle(Input::MouseDown {
        x,
        y,
        button: Button::Left,
        double,
    });
    app.handle(Input::MouseUp {
        x,
        y,
        button: Button::Left,
    });
}

/// Clicks the first area (panel, picker or screen) that reports `hit`.
fn click_hit(app: &mut App, hit: Hit, double: bool) {
    let mut areas = Vec::new();
    if let Some(ui) = app.picker_ui() {
        areas.extend(ui.hits);
    }
    if let Some(ui) = app.panel_ui() {
        areas.extend(ui.hits);
    }
    let (r, _) = areas
        .into_iter()
        .find(|(_, h)| *h == hit)
        .unwrap_or_else(|| panic!("no {hit:?}"));
    click(app, r.cx(), r.cy(), double);
}

fn key(app: &mut App, key: Key) {
    app.handle(Input::Key {
        key,
        mods: Mods::default(),
    });
}

fn icon(app: &mut App, k: IconKind) {
    let r = app.layout().icon_hit(k);
    click(app, r.cx(), r.cy(), false);
}

fn button(app: &mut App, i: usize) {
    let r = app.layout().button(i);
    click(app, r.cx(), r.cy(), false);
}

fn ev(
    s: &mut Store,
    d: Date,
    start: u16,
    end: u16,
    title: &str,
    f: impl FnOnce(&mut Event),
) -> u64 {
    let mut e = Event::new(d, start, end);
    e.title = title.to_string();
    f(&mut e);
    s.add_event(e)
}

/// The data behind the mockups (year 2027).
fn sample_store() -> Store {
    let mut s = Store::in_memory();
    let d = |m, day| Date::new(2027, m, day).unwrap();
    let day = d(6, 16);
    ev(&mut s, day, 0, 1440, "Event title", |e| {
        e.location = "10005 Wall street New York, NY".into();
        e.notify = true;
        e.notify_at = 9 * 60;
    });
    ev(&mut s, day, 0, 60, "1hr event title", |_| {});
    ev(&mut s, day, 120, 150, "30 minute event title", |_| {});
    ev(&mut s, day, 240, 269, "Short call", |_| {});
    ev(&mut s, d(6, 18), 9 * 60, 10 * 60, "Dentist", |_| {});
    ev(&mut s, d(6, 21), 18 * 60, 21 * 60, "Dinner", |e| {
        e.kind = Some(5)
    });
    // Special types (ids from the default list).
    for (m, dd, kind, title) in [
        (2, 12, 2, "Sam"),
        (3, 14, 2, "Alex"),
        (6, 19, 2, "Mom"),
        (9, 11, 2, "Jo"),
        (1, 18, 4, "Rent"),
        (2, 18, 4, "Rent"),
        (3, 18, 4, "Rent"),
        (4, 15, 4, "Taxes"),
        (6, 14, 5, "Spring cup"),
        (6, 15, 5, "Spring cup"),
        (5, 15, 8, "Victoria Day"),
        (10, 31, 8, "Day of the Dead"),
    ] {
        ev(&mut s, d(m, dd), 0, 1440, title, |e| e.kind = Some(kind));
    }
    // Habit marks like the habit chart mockup.
    let (h, h2) = (s.habits[0].id, s.habits[1].id);
    let mut k = d(1, 1);
    while k < d(6, 16) {
        // Habit 2: weekdays from March.
        if k >= d(3, 1) && k.weekday() < 5 {
            s.set_mark(h2, k, Some(Mark::Yes));
        }
        let m = match (k.month, k.day) {
            (2, 3) | (3, 4) | (4, 6) | (4, 12) | (2, 26) => Mark::Sorta,
            (2, 6..=21) => Mark::No,
            _ => Mark::Yes,
        };
        s.set_mark(h, k, Some(m));
        k = k.add_days(1);
    }
    s.set_mark(h, d(7, 1), Some(Mark::Yes));
    s
}

fn app(store: Store, w: usize, h: usize) -> App {
    let today = Date::new(2027, 6, 16).unwrap();
    let mut a = App::new(store, today, 12 * 60, w, h);
    a.handle(Input::Tick {
        today,
        minute: 12 * 60,
        ms: 10_000,
    });
    settle(&mut a);
    a
}

/// Lets animations finish (moves the clock one second on).
fn settle(a: &mut App) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static CLOCK: AtomicU64 = AtomicU64::new(100_000);
    let ms = CLOCK.fetch_add(1000, Ordering::Relaxed);
    a.handle(Input::Frame { ms });
    a.set_now_ms(ms);
}

fn main() {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "snapshots".to_string()),
    );
    fs::create_dir_all(&dir).unwrap();

    // 1. Home: the Artboard A state (no data).
    let mut a = app(Store::in_memory(), 1920, 1080);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "01_home");

    // 2. Habit chart (Artboard 2).
    let mut a = app(sample_store(), 1920, 1080);
    icon(&mut a, IconKind::Refresh);
    a.handle(Input::MouseLeave);
    settle(&mut a);
    save(&mut a, &dir, "02_habit_chart");
    button(&mut a, 0);
    settle(&mut a);
    save(&mut a, &dir, "03_update_chart");
    key(&mut a, Key::Escape);
    let r = a.menu_chevron_rect().unwrap();
    click(&mut a, r.cx(), r.cy(), false);
    settle(&mut a);
    save(&mut a, &dir, "04_habit_menu");
    key(&mut a, Key::Escape);

    // 3. Home (special types, events, weekends) with the types menu (Artboard 4).
    icon(&mut a, IconKind::Star);
    settle(&mut a);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "05_special_view");
    let r2 = a.menu_chevron_rect().unwrap();
    click(&mut a, r2.cx(), r2.cy(), false);
    settle(&mut a);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "06_special_menu");
    key(&mut a, Key::Escape);

    // 4. Home with data, settings, themes, theme editor, color picker (Artboard 5).
    icon(&mut a, IconKind::Star);
    settle(&mut a);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "07_home_with_data");
    button(&mut a, 0);
    settle(&mut a);
    save(&mut a, &dir, "08_notifications");
    button(&mut a, 2);
    settle(&mut a);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "09_settings");
    button(&mut a, 1);
    settle(&mut a);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "10_themes");
    click_hit(&mut a, Hit::RowEdit(0), false);
    settle(&mut a);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "11_theme_editor");
    click_hit(&mut a, Hit::EditorSwatch(4), false);
    save(&mut a, &dir, "12_color_picker");
    key(&mut a, Key::Escape);
    key(&mut a, Key::Escape);
    key(&mut a, Key::Escape);

    // 5. Day view with the event form (Artboard 7).
    key(&mut a, Key::Enter);
    settle(&mut a);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "13_day_view");
    let g = a.day_geom();
    let b = a.event_boxes(&g)[0].clone();
    click(&mut a, b.rect.cx(), b.rect.y1 - 40.0, true);
    settle(&mut a);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "14_day_view_form");
    key(&mut a, Key::Escape);
    // Drag to create.
    let g = a.day_geom();
    let x = g.grid.x0 + 60.0;
    let (y0, y1) = (a.min_to_y(&g, 18.0 * 60.0), a.min_to_y(&g, 19.5 * 60.0));
    a.handle(Input::MouseDown {
        x,
        y: y0,
        button: Button::Left,
        double: false,
    });
    a.handle(Input::MouseMove { x, y: y1 });
    save(&mut a, &dir, "15_day_view_drag_create");
    a.handle(Input::MouseUp {
        x,
        y: y1,
        button: Button::Left,
    });
    for c in "Gym".chars() {
        a.handle(Input::Char(c));
    }
    settle(&mut a);
    save(&mut a, &dir, "16_new_event_form");

    // 6. Other themes.
    for (id, name) in [
        (2, "17_light"),
        (3, "18_dark"),
        (4, "19_vampire"),
        (9, "20_gameboy"),
        (7, "24_amoled"),
    ] {
        let mut s = sample_store();
        s.settings.theme = id;
        let mut b = app(s, 1920, 1080);
        b.handle(Input::MouseLeave);
        save(&mut b, &dir, name);
        if id == 3 {
            key(&mut b, Key::Enter);
            save(&mut b, &dir, &format!("{name}_day"));
        }
    }

    // 7. Other window shapes.
    for (w, h, name) in [
        (1366, 768, "21_size_1366x768"),
        (2560, 1080, "22_size_ultrawide"),
        (1280, 1024, "23_size_5x4"),
    ] {
        let mut b = app(sample_store(), w, h);
        b.handle(Input::MouseLeave);
        save(&mut b, &dir, name);
    }

    // 8. Full-frame render time.
    for (w, h) in [(3840, 2160), (1920, 1080)] {
        let mut b = app(sample_store(), w, h);
        b.frame();
        let n = 20;
        let start = std::time::Instant::now();
        for i in 0..n {
            b.handle(Input::MouseMove {
                x: 300.0 + i as f32 * 50.0,
                y: h as f32 * 0.5,
            });
            b.handle(Input::Resize { w, h });
            b.frame();
        }
        println!(
            "{w}x{h} full frame: {:.2} ms",
            start.elapsed().as_secs_f64() * 1000.0 / n as f64
        );
    }
}
