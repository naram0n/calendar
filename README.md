# Year View

A free, open-source calendar for Windows (x64 and x86). It has two views only:

- **Year view**: all 365 days on one screen, in a 31 × 12 grid. Each square is one day.
- **Day view**: a 24-hour timeline for one day, with events.

The app is written in Rust. It uses **no external crates**: only the Rust standard library and the Win32 API. All text uses the [Optician Sans](https://optician-sans.com) font, which is built into the program.

![Year view](docs/year-view.png)

![Day view](docs/day-view.png)

## Download

Get `yearview-windows-x64.exe` (or `-x86.exe` for 32-bit Windows) from the **Releases** page, or from the artifacts of the latest **build** workflow run. The program is one file. It needs no installer and no runtime.

## Controls

### Year view

| Action | Mouse | Keyboard |
| --- | --- | --- |
| Select a day | Click the square | Arrow keys (←/→ one day, ↑/↓ one month) |
| Open the day view | Double-click the square | Enter |
| Next year | Click **>** · wheel down | Page Down |
| Previous year | Right-click **>** · wheel up | Page Up |
| Go to today | Home icon | Home |
| Star the selected day | Star icon (click again to remove) | |
| Reload the data file | Refresh icon | |
| Upcoming events | **Notifications** (click an event to open it) | |
| Change the colors | **Themes**: Gray (mockup), Light, Dark | |
| Options | **Settings**: 24-hour clock, shade weekends, day counter | |
| Close a panel | Click outside it | Esc |

The number after the year (for example `1/365`) is the day of the year of the selected day. Today has a dark badge. A dot shows each event (up to three). A small star shows a starred day.

### Day view

| Action | Mouse | Keyboard |
| --- | --- | --- |
| Make an event | Drag on the timeline · double-click empty time · **New event** | Ctrl+N |
| Name the event | Type, then click outside | Enter saves · Esc cancels a new event |
| Rename | Double-click the event | Enter (event selected) |
| Move | Drag the event (15-minute steps) | |
| Change start or end | Drag the top or bottom edge | |
| Delete | **×** on the selected event | Delete |
| Scroll the timeline | Mouse wheel | ↑ / ↓ · Page Up / Page Down |
| Previous or next day | **<** / **>** next to the date · **>** at the top | ← / → |
| Back to the year view | **Year** | Esc |

Events next to each other in time show side by side. A line shows the current time on today's date.

![Themes](docs/themes.png)

## Data

The app saves all data after each change to one UTF-8 text file:

```
%APPDATA%\YearView\yearview.txt
```

The save is atomic (write to a temporary file, then rename), so a crash cannot leave a half-written file. You can edit the file in a text editor or keep it in a synced folder; click the refresh icon to load changes. Format:

```
yearview 1
set theme gray
set clock24 1
star 2027-01-01
event 2027-01-04 540 630 Team planning
```

`540 630` are the start and end in minutes after midnight (09:00 to 10:30).

## Build from source

You need Rust 1.77 or newer (<https://rustup.rs>).

```
cargo build --release
```

The program is `target\release\yearview.exe`. For 32-bit Windows:

```
rustup target add i686-pc-windows-msvc
cargo build --release --target i686-pc-windows-msvc
```

## Tests

```
cargo test
```

The tests cover date math, the font reader, the rasterizer, the data file, text editing, layout and every UI action. On Linux or macOS, this command also runs the Win32 window procedure end to end against test doubles of the Win32 functions:

```
cargo test --features win32-check
```

To make preview images without Windows:

```
cargo run --release --example snapshot -- out
```

## How it works

| File | Job |
| --- | --- |
| `src/date.rs` | Gregorian calendar math (years 1 to 9999) |
| `src/font.rs` | Reads the OpenType/CFF font (cmap, hmtx, Type 2 charstrings) |
| `src/raster.rs` | Anti-aliased polygon rasterizer, paths, strokes |
| `src/canvas.rs` | 32-bit pixel buffer with clipping and alpha blending |
| `src/text.rs` | Text layout and a glyph bitmap cache |
| `src/layout.rs` | Positions from the 3840 × 2160 mockup, scaled to the window |
| `src/icons.rs` | Icon shapes from the mockup |
| `src/store.rs` | Events, stars, settings and the data file |
| `src/app/` | App state, input, and drawing of all views |
| `src/win32.rs` | The window: raw Win32 calls, message loop, screen copy |

The app draws each frame in software into one pixel buffer, then copies it to the window with one `StretchDIBits` call. It draws only after a change (input, resize, or a new minute). A full frame takes about 3 ms at 1920 × 1080 and about 10 ms at 3840 × 2160. The window is per-monitor DPI aware, so text stays sharp on high-DPI screens.

## License

The code is under [CC0 1.0 Universal](LICENSE) (public domain dedication). The Optician Sans font keeps its own license, the SIL Open Font License 1.1 (see [assets/OFL.txt](assets/OFL.txt)).
