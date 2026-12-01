//! Renders preview images of the UI without a window.
//!
//! `cargo run --release --example snapshot -- [out_dir]` writes PPM images
//! (any image viewer or `magick` can open them).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use yearview::app::App;
use yearview::date::Date;
use yearview::input::{Button, Input, Key, Mods};
use yearview::store::Store;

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

fn key(app: &mut App, key: Key) {
    app.handle(Input::Key {
        key,
        mods: Mods::default(),
    });
}

fn sample_store(year: i32) -> Store {
    let mut s = Store::in_memory();
    let d = |m, day| Date::new(year, m, day).unwrap();
    s.add(d(1, 4), 9 * 60, 10 * 60 + 30, "Team planning");
    s.add(d(1, 4), 10 * 60, 11 * 60, "Design review");
    s.add(d(1, 4), 12 * 60 + 30, 13 * 60 + 15, "Lunch with Sam");
    s.add(d(1, 4), 15 * 60, 17 * 60, "Mockups: day view");
    s.add(d(1, 12), 8 * 60, 9 * 60, "Dentist");
    s.add(d(2, 14), 19 * 60, 22 * 60, "Dinner");
    s.add(d(3, 3), 9 * 60, 10 * 60, "Taxes");
    s.add(d(3, 3), 11 * 60, 12 * 60, "Call bank");
    s.add(d(3, 3), 14 * 60, 15 * 60, "Gym");
    s.add(d(3, 3), 16 * 60, 17 * 60, "Read");
    s.add(d(7, 16), 0, 1440, "Holiday");
    s.toggle_star(d(1, 1));
    s.toggle_star(d(4, 22));
    s.toggle_star(d(12, 25));
    s
}

fn main() {
    let dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "snapshots".to_string()),
    );
    fs::create_dir_all(&dir).unwrap();
    let today = Date::new(2027, 1, 4).unwrap();
    let tick = Input::Tick {
        today,
        minute: 11 * 60 + 20,
        ms: 1,
    };

    // 1. The mockup state: 2027, Jan 1 selected, no data.
    let mut a = App::new(
        Store::in_memory(),
        Date::new(2026, 12, 1).unwrap(),
        600,
        1920,
        1080,
    );
    a.handle(Input::Tick {
        today: Date::new(2026, 12, 1).unwrap(),
        minute: 600,
        ms: 1,
    });
    key(&mut a, Key::PageDown);
    let (xs, ys) = a.layout().grid_lines();
    click(&mut a, (xs[0] + xs[1]) / 2.0, (ys[0] + ys[1]) / 2.0, false);
    a.handle(Input::MouseLeave);
    save(&mut a, &dir, "01_year_mockup_state");

    // 2. Year view with events, stars, today and hover.
    let mut a = App::new(sample_store(2027), today, 11 * 60 + 20, 1920, 1080);
    a.handle(tick.clone());
    let (xs, ys) = a.layout().grid_lines();
    a.handle(Input::MouseMove {
        x: (xs[9] + xs[10]) / 2.0,
        y: (ys[5] + ys[6]) / 2.0,
    });
    save(&mut a, &dir, "02_year_with_data");

    // 3. Panels.
    for (i, name) in [
        (0, "03_panel_notifications"),
        (1, "04_panel_themes"),
        (2, "05_panel_settings"),
    ] {
        let r = a.layout().button(i);
        click(&mut a, r.cx(), r.cy(), false);
        let pg = a.panel_geom().unwrap();
        let row = pg.rows[0].0;
        a.handle(Input::MouseMove {
            x: row.cx(),
            y: row.cy(),
        });
        save(&mut a, &dir, name);
        key(&mut a, Key::Escape);
    }

    // 4. Day view with overlapping events and an edit in progress.
    key(&mut a, Key::Enter);
    let g = a.day_geom();
    let rects = a.event_rects(&g);
    let r = rects[0].1;
    click(&mut a, r.cx(), r.cy(), false);
    a.handle(Input::MouseMove {
        x: r.cx(),
        y: r.cy(),
    });
    save(&mut a, &dir, "06_day_view");
    let r = rects[3].1;
    click(&mut a, r.cx(), r.cy(), true);
    for c in " (v2)".chars() {
        a.handle(Input::Char(c));
    }
    save(&mut a, &dir, "07_day_view_editing");
    key(&mut a, Key::Enter);

    // 5. Drag to create.
    let g = a.day_geom();
    let x = (g.area_x0 + g.area_x1) / 2.0;
    let y0 = a.min_to_y(&g, 18.0 * 60.0);
    let y1 = a.min_to_y(&g, 19.0 * 60.0 + 30.0);
    a.handle(Input::MouseDown {
        x,
        y: y0,
        button: Button::Left,
        double: false,
    });
    a.handle(Input::MouseMove { x, y: y1 });
    save(&mut a, &dir, "08_day_view_drag_create");
    a.handle(Input::MouseUp {
        x,
        y: y1,
        button: Button::Left,
    });
    key(&mut a, Key::Escape);

    // 6. Themes.
    for (t, name) in [(1, "09_year_light"), (2, "10_year_dark")] {
        let mut b = App::new(sample_store(2027), today, 11 * 60 + 20, 1920, 1080);
        b.handle(tick.clone());
        let r = b.layout().button(1);
        click(&mut b, r.cx(), r.cy(), false);
        let row = b.panel_geom().unwrap().rows[t].0;
        click(&mut b, row.cx(), row.cy(), false);
        key(&mut b, Key::Escape);
        save(&mut b, &dir, name);
        key(&mut b, Key::Enter);
        save(&mut b, &dir, &format!("{name}_day"));
    }

    // 7. Other window shapes.
    for (w, h, name) in [
        (1366, 768, "11_size_1366x768"),
        (2560, 1080, "12_size_ultrawide"),
        (1280, 1024, "13_size_5x4"),
    ] {
        let mut b = App::new(sample_store(2027), today, 11 * 60 + 20, w, h);
        b.handle(tick.clone());
        save(&mut b, &dir, name);
    }

    // 8. 4K render time.
    let mut b = App::new(sample_store(2027), today, 11 * 60 + 20, 3840, 2160);
    b.handle(tick.clone());
    b.frame();
    let start = std::time::Instant::now();
    let n = 20;
    for i in 0..n {
        b.handle(Input::MouseMove {
            x: 400.0 + i as f32 * 120.0,
            y: 800.0,
        });
        b.handle(Input::Resize { w: 3840, h: 2160 });
        b.frame();
    }
    println!(
        "4K full frame: {:.2} ms",
        start.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
    let mut b = App::new(sample_store(2027), today, 11 * 60 + 20, 1920, 1080);
    b.handle(tick);
    b.frame();
    let start = std::time::Instant::now();
    for i in 0..n {
        b.handle(Input::MouseMove {
            x: 200.0 + i as f32 * 60.0,
            y: 400.0,
        });
        b.handle(Input::Resize { w: 1920, h: 1080 });
        b.frame();
    }
    println!(
        "1080p full frame: {:.2} ms",
        start.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
}
