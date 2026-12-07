# Year View

A free, open-source calendar for Windows (x64 and x86). It has two views only:

- **Year view**: all days of the year on one screen, in a 31 × 12 grid. Each square is one day. The year view has two modes: **Home** and **Habit chart**.
- **Day view**: a 24-hour timeline for one day, with events.

US federal holidays, well-known world holidays and a few fun pseudo-holidays are built in. Birthdays, bills and your own events get their own colors, and a habit chart tracks daily habits.

The app is written in Rust. It uses **no external crates**: only the Rust standard library and the Win32 API. All text uses the [Optician Sans](https://optician-sans.com) font, which is built into the program.

![Year view](docs/year-view.png)

![Day view](docs/day-view.png)

## Download

Get `yearview-windows-x64.exe` (or `-x86.exe` for 32-bit Windows) from the **Releases** page, or from the artifacts of the latest **build** workflow run. The program is one file. It needs no installer and no runtime.

## Controls

### Year view (all modes)

| Action | Mouse | Keyboard |
| --- | --- | --- |
| Select a day | Click the square | ← / → one day · ↑ / ↓ one month |
| Next or previous day | Mouse wheel (down = next day) | |
| Next or previous year | | Page Down / Page Up |
| Open the day view | Double-click the square | Enter |
| Go to today | Star icon (click it again in Home mode) | Home |
| Home mode | Star icon | |
| Habit chart | Refresh icon | |
| Change the colors | **Themes** | |
| Options | **Settings** | |
| Reload the data file | | F5 |
| Close a panel | Click outside it | Esc |

The selected day shows as a tilted card. Days before today have a dark shade.

### Home mode

The date shows the selected day. Under it is the time (or the day counter, for example `167/365`). **Notifications** lists the next events; click one to open it.

![Types menu](docs/types-menu.png)

Each day also gets the color of its special type, and an event with no type adds its own color. When several colors apply to one day, the cell splits into horizontal bands: types in list order, then events with no type.

| Action | How |
| --- | --- |
| Open or close the type list | Click the date (or the **>** before it) |
| Show or hide a type | Check box |
| Change the color | Click the color square, then pick a color or type a hex value (`#B88C8C`) |
| Rename | Double-click the name |
| Change the order | Drag the **⠿** handle |
| Delete a type | Red **×** (events of that type keep its color) |
| Add a type | **Add new type** |
| Give a day a type | **Add/Edit**: makes an all-day event on the selected day (or opens the one that is there), then pick the type |

Holidays are built in as all-day events, so they also show in the day view:

- **Federal Holiday**: US federal holidays.
- **World Holidays**: Valentine's Day, International Women's Day, St. Patrick's Day, April Fools' Day, Good Friday, Easter Sunday, Earth Day, International Workers' Day, Mother's Day, Father's Day, Halloween, Christmas Eve, Boxing Day and New Year's Eve.
- **Pseudo-holidays**: a few fun days (National Pizza Day, Pi Day, Star Wars Day, National Best Friends Day, National Girlfriend Day, National Boyfriend Day).

The app adds them once for each year you look at. Delete one (red **×** in the day view) and it is gone from every year and does not come back. Delete or uncheck a whole type to remove or hide its list. Weekends are not a type: the **Shade weekends** setting shades them. Files from older versions lose their Weekends type on load.

### Habit chart

![Habit chart](docs/habit-chart.png)

Each day shows the mark of each visible habit: **Yes** fills the square, **Sorta** fills half (a triangle), **No** leaves it empty. More than one visible habit splits the square into strips.

| Action | How |
| --- | --- |
| Mark the selected day | **Update chart** · double-click the day · Enter, then **Yes**, **No** or **Sorta** (click the mark again to clear it) |
| Mark with keys | Y, N, S · Delete clears |
| Pick the habit to mark | Click its row in the habit list |
| Open the habit list | Click the habit name (the title with **>**). A name too long to fit scrolls like a ticker |

The habit list works like the special type list (show, color, rename, order, delete, add).

### Day view

| Action | Mouse | Keyboard |
| --- | --- | --- |
| Make a one-hour event | Click empty time | Ctrl+N |
| Make an event of any length | Drag on empty time (15-minute steps) | |
| Edit an event | Double-click it | Enter (event selected) |
| Move | Drag the event | |
| Change start or end | Drag the top or bottom edge | |
| Delete | **×** on the event | Delete |
| Turn the notification on or off | **Notification?** box on a large event | |
| Next or previous day | Mouse wheel | ← / → |
| Back to the year view | Click the date | Esc |

Events at the same time show side by side. Events shorter than 30 minutes show as a circle with their length in minutes. A line shows the current time on today's date.

### Add/Edit event

| Field | Input |
| --- | --- |
| Title | Text |
| All day | Check box: 0:00 to 24:00 (unchecking gives 9:00 to 10:00) |
| Start and end time | `9:30`, `930`, `21:15`, `9pm`, `9:30 AM` · mouse wheel: 15-minute steps |
| Dates | `6/16/27`, `6/16/2027`, `2027-06-16` · mouse wheel: one day |
| Multiday | Check box: the event continues on the next days |
| Location | Text · **None** clears it |
| Notification | Check box and time of the notification (on the start day) |
| Color | Click the square for an own color, or select a type |

Enter saves a field. Esc cancels the field, then closes the form. A new event that you did not change is removed when the form closes.

### Settings

| Setting | Result |
| --- | --- |
| Time > Day counter | Shows the day of the year (`167/365`) in place of the time |
| Military time | 24-hour clock (`13:00`) |
| Shade weekends | Weekend squares in Home 25% darker than the front background (25% lighter when it is black, as in AMOLED Black) |
| Close to tray | The close button hides the window in the notification area. Double-click the tray icon to open it; right-click it for **Exit** |
| Remove animations | No drop-down and card animations |
| Notifications | Windows notifications at the notification time of each event |

### Themes

![Themes](docs/themes.png)

Click a theme to use it. Click the pencil to edit it: six colors (month labels, text and icons, grid, front, middle and back background). Click a color to change it. **Add new theme** copies the current colors. The red **×** deletes a theme (the last theme stays). Drag the **⠿** handle to change the order.

## Data

The app saves all data after each change to one UTF-8 text file:

```
%APPDATA%\YearView\yearview.txt
```

The save is atomic (write to a temporary file, then rename), so a crash cannot leave a half-written file. You can edit the file in a text editor or keep it in a synced folder; press F5 to load changes. Format (version 2):

```
yearview 2
set day_counter 0
set military 0
set shade_weekends 1
set close_to_tray 0
set no_animations 0
set notifications 1
set theme 1
set habit 1
theme 1 #000000 #000000 #000000 #B3B3B3 #949494 #5B5B5B Development Gray
type 1 federal 1 #B88C8C Federal Holiday
type 2 user 1 #6590A6 Birthdays
habit 1 1 #B88C8C Habit 1
mark 1 2027-06-15 y
event id=1 start=2027-06-16 end=2027-06-16 from=540 to=600 notify=1 at=530 color=- kind=2 loc=Room\s4 title=Team\splanning
```

- `theme`: id, then month label, text, grid, front, middle and back colors, then the name.
- `type`: id, rule (`user`, or the built-in list it gets: `federal`, `world` or `pseudo`), visible (1/0), color, name.
- `seeded`: years whose built-in holidays were added. `skip`: a built-in holiday the user deleted (never added again).
- `habit`: id, visible, color, name. `mark`: habit id, date, `y` (yes), `n` (no) or `s` (sorta).
- `event`: `from` and `to` are minutes after midnight (540 = 09:00). `at` is the notification time. `color` is `-` when the event uses its type color. `hol` (optional) names the built-in holiday the event is. In `loc`, `title` and `hol`, `\s` is a space and `\\` is a backslash.

Version 1 files (`yearview 1`) still load.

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

The tests cover date math, US federal holidays, the font reader, the rasterizer, the data file, text editing, layout and every UI action. On Linux or macOS, this command also runs the Win32 window procedure end to end (window, tray icon, notifications, close to tray) against test doubles of the Win32 functions:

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
| `src/date.rs` | Gregorian calendar math (years 1 to 9999), date and time input |
| `src/holidays.rs` | Built-in holidays: US federal, world (with Easter) and pseudo-holidays |
| `src/font.rs` | Reads the bundled font: a table of glyph outlines (`assets/font.bin`) |
| `src/raster.rs` | Anti-aliased polygon rasterizer, paths, strokes |
| `src/canvas.rs` | 32-bit pixel buffer with clipping and alpha blending |
| `src/text.rs` | Text layout, wrapping, rotated text and a glyph bitmap cache |
| `src/layout.rs` | Positions from the 3840 × 2160 mockup, scaled to the window |
| `src/icons.rs` | Icon shapes from the mockup |
| `src/theme.rs` | Themes and the colors made from them |
| `src/store.rs` | Events, special types, habits, themes, settings and the data file |
| `src/app/` | App state, input, panels and drawing of all views |
| `src/win32.rs` | The window, tray icon and notifications: raw Win32 calls, message loop, screen copy |

The app draws each frame in software into one pixel buffer, then copies it to the window with one `StretchDIBits` call. It draws only after a change (input, resize, a new minute, or an animation frame). A full frame takes about 3 ms at 1920 × 1080 and about 9 ms at 3840 × 2160. The window is per-monitor DPI aware, so text stays sharp on high-DPI screens.

## To do

- [ ] Finalize the name
- [ ] Scrollbars
- [ ] Clearer exit and delete icons
- [ ] UI updating

## License

The code is under [CC0 1.0 Universal](LICENSE) (public domain dedication). The Optician Sans font keeps its own license, the SIL Open Font License 1.1 (see [assets/OFL.txt](assets/OFL.txt)).
