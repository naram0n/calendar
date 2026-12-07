//! Events, special-day types, habits, themes and settings, saved as one
//! UTF-8 text file (`yearview 2` format, see [`Store::serialize`]).
//! Version 1 files (Year View 0.1) load and are upgraded on the next save.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::date::Date;
use crate::holidays::{holidays_in, HolidayGroup};
use crate::theme::{default_themes, hex, parse_hex, Rgb, Theme, DEFAULT_EVENT_COLOR};

pub const DAY_MINUTES: u16 = 1440;
pub const MIN_DURATION: u16 = 15;
pub const MAX_TEXT_CHARS: usize = 200;
/// Longest multi-day event, in days.
pub const MAX_SPAN_DAYS: i64 = 366;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub id: u64,
    pub start_date: Date,
    /// Same as `start_date` for a one-day event.
    pub end_date: Date,
    /// Minutes after midnight on `start_date`.
    pub start: u16,
    /// Minutes after midnight on `end_date` (1..=1440).
    pub end: u16,
    pub title: String,
    /// Empty: no location.
    pub location: String,
    pub notify: bool,
    /// Notification time, minutes after midnight on `start_date`.
    pub notify_at: u16,
    /// Own color. `None`: use the type color, or the default color.
    pub color: Option<Rgb>,
    /// Special-day type id.
    pub kind: Option<u32>,
    /// Name of the built-in holiday this event is (empty: none). Deleting
    /// it skips that holiday in every year.
    pub holiday: String,
}

impl Event {
    /// A one-day event with default fields.
    pub fn new(date: Date, start: u16, end: u16) -> Event {
        Event {
            id: 0,
            start_date: date,
            end_date: date,
            start,
            end,
            title: String::new(),
            location: String::new(),
            notify: false,
            notify_at: start,
            color: None,
            kind: None,
            holiday: String::new(),
        }
    }

    pub fn is_multiday(&self) -> bool {
        self.end_date > self.start_date
    }

    pub fn covers(&self, d: Date) -> bool {
        self.start_date <= d && d <= self.end_date
    }

    /// The minutes of `d` that this event takes, if any.
    pub fn segment_on(&self, d: Date) -> Option<(u16, u16)> {
        if !self.covers(d) {
            return None;
        }
        let s = if d == self.start_date { self.start } else { 0 };
        let e = if d == self.end_date {
            self.end
        } else {
            DAY_MINUTES
        };
        Some((s, e.max(s + 1)))
    }

    /// Makes every field valid (dates in order, times in range, text clean).
    pub fn normalize(&mut self) {
        if self.end_date < self.start_date {
            std::mem::swap(&mut self.start_date, &mut self.end_date);
        }
        if self.end_date.to_days() - self.start_date.to_days() > MAX_SPAN_DAYS {
            self.end_date = self.start_date.add_days(MAX_SPAN_DAYS);
        }
        self.start = self.start.min(DAY_MINUTES - 1);
        self.end = self.end.clamp(1, DAY_MINUTES);
        if !self.is_multiday() {
            let (s, e) = clamp_range(self.start, self.end);
            self.start = s;
            self.end = e;
        }
        self.notify_at = self.notify_at.min(DAY_MINUTES - 1);
        self.title = clean_text(&self.title);
        self.location = clean_text(&self.location);
        self.color = self.color.map(|c| c & 0xFF_FFFF);
    }
}

/// What a special type holds besides the events given it by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    User,
    /// Also gets this built-in holiday list, as all-day events.
    Holidays(HolidayGroup),
}

impl Rule {
    fn id(self) -> &'static str {
        match self {
            Rule::User => "user",
            Rule::Holidays(HolidayGroup::Federal) => "federal",
            Rule::Holidays(HolidayGroup::World) => "world",
            Rule::Holidays(HolidayGroup::Pseudo) => "pseudo",
        }
    }
    /// `None` for the old "weekends" type: weekends are now the
    /// `shade_weekends` setting, so that type is dropped on load.
    fn parse(s: &str) -> Option<Rule> {
        Some(match s {
            "weekends" => return None,
            "federal" => Rule::Holidays(HolidayGroup::Federal),
            "world" => Rule::Holidays(HolidayGroup::World),
            "pseudo" => Rule::Holidays(HolidayGroup::Pseudo),
            _ => Rule::User,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecialType {
    pub id: u32,
    pub name: String,
    pub color: Rgb,
    pub visible: bool,
    pub rule: Rule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Habit {
    pub id: u32,
    pub name: String,
    pub color: Rgb,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Yes,
    No,
    Sorta,
}

impl Mark {
    fn code(self) -> &'static str {
        match self {
            Mark::Yes => "y",
            Mark::No => "n",
            Mark::Sorta => "s",
        }
    }
    fn parse(s: &str) -> Option<Mark> {
        match s {
            "y" => Some(Mark::Yes),
            "n" => Some(Mark::No),
            "s" => Some(Mark::Sorta),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Show the day counter (167/365) in place of the clock.
    pub day_counter: bool,
    /// 24-hour clock.
    pub military: bool,
    pub shade_weekends: bool,
    pub close_to_tray: bool,
    pub no_animations: bool,
    pub notifications: bool,
    /// Active theme id.
    pub theme: u32,
    /// Habit that "Update chart" and the Y/N/S keys change.
    pub habit: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            day_counter: false,
            military: false,
            shade_weekends: true,
            close_to_tray: false,
            no_animations: false,
            notifications: true,
            theme: 1,
            habit: 1,
        }
    }
}

pub const SETTING_LABELS: [&str; 6] = [
    "Day counter",
    "Military time",
    "Shade weekends",
    "Close to tray",
    "Remove animations",
    "Notifications",
];

impl Settings {
    pub fn flag(&self, i: usize) -> bool {
        match i {
            0 => self.day_counter,
            1 => self.military,
            2 => self.shade_weekends,
            3 => self.close_to_tray,
            4 => self.no_animations,
            _ => self.notifications,
        }
    }
    pub fn toggle(&mut self, i: usize) {
        match i {
            0 => self.day_counter = !self.day_counter,
            1 => self.military = !self.military,
            2 => self.shade_weekends = !self.shade_weekends,
            3 => self.close_to_tray = !self.close_to_tray,
            4 => self.no_animations = !self.no_animations,
            _ => self.notifications = !self.notifications,
        }
    }
}

pub fn default_types() -> Vec<SpecialType> {
    let t = |id, name: &str, color, rule| SpecialType {
        id,
        name: name.to_string(),
        color,
        visible: true,
        rule,
    };
    vec![
        t(
            1,
            "Federal Holiday",
            0xB88C8C,
            Rule::Holidays(HolidayGroup::Federal),
        ),
        t(2, "Birthdays", 0x6590A6, Rule::User),
        t(4, "Bills & Due Dates", 0x9C65A6, Rule::User),
        t(5, "Events", 0xFFFFFF, Rule::User),
        t(
            8,
            "World Holidays",
            0x344AC2,
            Rule::Holidays(HolidayGroup::World),
        ),
        t(
            6,
            "Pseudo-holidays",
            0xCED164,
            Rule::Holidays(HolidayGroup::Pseudo),
        ),
    ]
}

pub fn default_habits() -> Vec<Habit> {
    let h = |id, name: &str, color| Habit {
        id,
        name: name.to_string(),
        color,
        visible: true,
    };
    vec![h(1, "Habit 1", 0xB88C8C), h(2, "Habit 2", 0x6590A6)]
}

#[derive(Debug)]
pub struct Store {
    /// Sorted by (start_date, start, id).
    events: Vec<Event>,
    pub types: Vec<SpecialType>,
    pub habits: Vec<Habit>,
    pub marks: BTreeMap<(u32, Date), Mark>,
    pub themes: Vec<Theme>,
    pub settings: Settings,
    next_event: u64,
    next_item: u32,
    path: Option<PathBuf>,
    /// Modified time of the file when last read or written (`None`: no file).
    stamp: Option<SystemTime>,
    /// Years whose built-in holidays were added, and holidays deleted by
    /// the user (never added again).
    seeded: BTreeSet<i32>,
    skipped: BTreeSet<String>,
    /// Bytes of the file when last read or written, to tell a real outside
    /// edit from a file that was only touched (sync, backup, antivirus).
    saved: Vec<u8>,
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Default for Store {
    fn default() -> Self {
        Store::in_memory()
    }
}

fn escape(s: &str, space: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            ' ' if space => o.push_str("\\s"),
            c => o.push(c),
        }
    }
    o
}

fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => o.push('\n'),
                Some('r') => o.push('\r'),
                Some('t') => o.push('\t'),
                Some('s') => o.push(' '),
                Some('\\') => o.push('\\'),
                Some(other) => {
                    o.push('\\');
                    o.push(other);
                }
                None => o.push('\\'),
            }
        } else {
            o.push(c);
        }
    }
    o
}

/// Removes control characters and limits the length.
pub fn clean_text(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TEXT_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Makes `start < end <= 1440` with at least `MIN_DURATION` minutes.
pub fn clamp_range(start: u16, end: u16) -> (u16, u16) {
    let start = start.min(DAY_MINUTES - MIN_DURATION);
    let end = end.clamp(start + MIN_DURATION, DAY_MINUTES);
    (start, end)
}

/// Default data file: `%APPDATA%\YearView\yearview.txt` on Windows,
/// `$XDG_DATA_HOME/yearview/yearview.txt` or `~/.local/share/...` elsewhere.
pub fn default_path() -> Option<PathBuf> {
    if cfg!(windows) {
        let base = std::env::var_os("APPDATA")?;
        return Some(PathBuf::from(base).join("YearView").join("yearview.txt"));
    }
    if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        return Some(PathBuf::from(x).join("yearview").join("yearview.txt"));
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".local/share/yearview/yearview.txt"))
}

/// Moves item `from` to index `to` (both clamped).
pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from >= v.len() {
        return;
    }
    let item = v.remove(from);
    let to = to.min(v.len());
    v.insert(to, item);
}

impl Store {
    /// A store with the default themes, types and habit, never saved.
    pub fn in_memory() -> Store {
        Store {
            events: Vec::new(),
            types: default_types(),
            habits: default_habits(),
            marks: BTreeMap::new(),
            themes: default_themes(),
            settings: Settings::default(),
            next_event: 1,
            next_item: 100,
            path: None,
            stamp: None,
            seeded: BTreeSet::new(),
            skipped: BTreeSet::new(),
            saved: Vec::new(),
        }
    }

    /// Loads from `path`. A missing file gives the defaults.
    pub fn open(path: PathBuf) -> io::Result<Store> {
        let mut store = Store::in_memory();
        store.stamp = modified(&path);
        match fs::read(&path) {
            Ok(bytes) => {
                store.parse(&String::from_utf8_lossy(&bytes));
                store.saved = bytes;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        store.path = Some(path);
        Ok(store)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Re-reads the file. Keeps the current data if reading fails.
    pub fn reload(&mut self) -> io::Result<()> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        *self = Store::open(path)?;
        Ok(())
    }

    fn take_item_id(&mut self) -> u32 {
        let id = self.next_item;
        self.next_item += 1;
        id
    }

    pub fn parse(&mut self, text: &str) {
        let mut version = 1;
        let mut themes: Vec<Theme> = Vec::new();
        let mut types: Vec<SpecialType> = Vec::new();
        let mut habits: Vec<Habit> = Vec::new();
        let mut v1_theme: Option<&str> = None;
        self.events.clear();
        self.marks.clear();
        self.seeded.clear();
        self.skipped.clear();
        self.settings = Settings::default();
        let mut max_item = 0u32;
        let mut max_event = 0u64;
        let mut event_ids: std::collections::HashSet<u64> = Default::default();
        let mut pending_events: Vec<Event> = Vec::new();

        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
            match kind {
                "yearview" => version = rest.trim().parse().unwrap_or(1),
                "set" => {
                    let (k, v) = rest.split_once(' ').unwrap_or((rest, ""));
                    let v = v.trim();
                    let flag = v == "1";
                    let s = &mut self.settings;
                    match k {
                        "day_counter" => s.day_counter = flag,
                        "military" | "clock24" => s.military = flag,
                        "shade_weekends" => s.shade_weekends = flag,
                        "close_to_tray" => s.close_to_tray = flag,
                        "no_animations" => s.no_animations = flag,
                        "notifications" => s.notifications = flag,
                        "habit" => s.habit = v.parse().unwrap_or(1),
                        "theme" => match v.parse::<u32>() {
                            Ok(id) => s.theme = id,
                            Err(_) => {
                                v1_theme = Some(match v {
                                    "light" => "light",
                                    "dark" => "dark",
                                    _ => "gray",
                                })
                            }
                        },
                        _ => {}
                    }
                }
                "theme" => {
                    let f: Vec<&str> = rest.splitn(8, ' ').collect();
                    if f.len() == 8 {
                        let id = f[0].parse::<u32>().ok();
                        let mut colors = [0u32; 6];
                        let mut ok = id.is_some();
                        for (i, slot) in colors.iter_mut().enumerate() {
                            match parse_hex(f[1 + i]) {
                                Some(c) => *slot = c,
                                None => ok = false,
                            }
                        }
                        if let (true, Some(id)) = (ok, id) {
                            if !themes.iter().any(|t| t.id == id) {
                                max_item = max_item.max(id);
                                themes.push(Theme {
                                    id,
                                    name: clean_text(&unescape(f[7])),
                                    colors,
                                });
                            }
                        }
                    }
                }
                "type" => {
                    let f: Vec<&str> = rest.splitn(5, ' ').collect();
                    if f.len() == 5 {
                        if let (Ok(id), Some(color), Some(mut rule)) =
                            (f[0].parse::<u32>(), parse_hex(f[3]), Rule::parse(f[1]))
                        {
                            // Files from before world and pseudo lists: the
                            // default types with these ids get them.
                            rule = match (rule, id) {
                                (Rule::User, 8) => Rule::Holidays(HolidayGroup::World),
                                (Rule::User, 6) => Rule::Holidays(HolidayGroup::Pseudo),
                                _ => rule,
                            };
                            if !types.iter().any(|t| t.id == id) {
                                max_item = max_item.max(id);
                                types.push(SpecialType {
                                    id,
                                    name: clean_text(&unescape(f[4])),
                                    color,
                                    visible: f[2] == "1",
                                    rule,
                                });
                            }
                        }
                    }
                }
                "habit" => {
                    let f: Vec<&str> = rest.splitn(4, ' ').collect();
                    if f.len() == 4 {
                        if let (Ok(id), Some(color)) = (f[0].parse::<u32>(), parse_hex(f[2])) {
                            if !habits.iter().any(|h| h.id == id) {
                                max_item = max_item.max(id);
                                habits.push(Habit {
                                    id,
                                    name: clean_text(&unescape(f[3])),
                                    color,
                                    visible: f[1] == "1",
                                });
                            }
                        }
                    }
                }
                "mark" => {
                    let f: Vec<&str> = rest.split(' ').collect();
                    if f.len() == 3 {
                        if let (Ok(h), Some(d), Some(m)) = (
                            f[0].parse::<u32>(),
                            Date::parse_iso(f[1]),
                            Mark::parse(f[2]),
                        ) {
                            self.marks.insert((h, d), m);
                        }
                    }
                }
                "event" => {
                    if let Some(e) = parse_event(rest) {
                        pending_events.push(e);
                    }
                }
                "seeded" => {
                    let years = rest.split(' ').filter_map(|y| y.parse::<i32>().ok());
                    self.seeded.extend(years);
                }
                "skip" => {
                    self.skipped.insert(unescape(rest));
                }
                _ => {}
            }
        }

        // Version 1 files have no lists: keep the defaults. Lists found under a
        // missing or mistyped header are still version 2 data.
        if version >= 2 || !themes.is_empty() || !types.is_empty() || !habits.is_empty() {
            self.themes = themes;
            self.types = types;
            self.habits = habits;
        } else {
            self.themes = default_themes();
            self.types = default_types();
            self.habits = default_habits();
            if let Some(v) = v1_theme {
                self.settings.theme = match v {
                    "light" => 2,
                    "dark" => 3,
                    _ => 1,
                };
            }
        }
        if self.themes.is_empty() {
            self.themes = default_themes();
        }
        max_item = max_item
            .max(self.themes.iter().map(|t| t.id).max().unwrap_or(0))
            .max(self.types.iter().map(|t| t.id).max().unwrap_or(0))
            .max(self.habits.iter().map(|h| h.id).max().unwrap_or(0));
        self.next_item = max_item.max(99) + 1;
        if !self.themes.iter().any(|t| t.id == self.settings.theme) {
            self.settings.theme = self.themes[0].id;
        }
        if !self.habits.iter().any(|h| h.id == self.settings.habit) {
            self.settings.habit = self.habits.first().map(|h| h.id).unwrap_or(0);
        }
        let habit_ids: Vec<u32> = self.habits.iter().map(|h| h.id).collect();
        self.marks.retain(|(h, _), _| habit_ids.contains(h));

        for e in &pending_events {
            max_event = max_event.max(e.id);
        }
        self.next_event = max_event + 1;
        for mut e in pending_events {
            if e.id == 0 || !event_ids.insert(e.id) {
                e.id = self.next_event;
                self.next_event += 1;
                event_ids.insert(e.id);
            }
            if e.kind
                .is_some_and(|k| !self.types.iter().any(|t| t.id == k))
            {
                e.kind = None;
            }
            e.normalize();
            self.events.push(e);
        }
        self.sort();
    }

    pub fn serialize(&self) -> String {
        let mut o = String::from("yearview 2\n");
        let s = &self.settings;
        let b = |v: bool| v as u8;
        o.push_str(&format!("set day_counter {}\n", b(s.day_counter)));
        o.push_str(&format!("set military {}\n", b(s.military)));
        o.push_str(&format!("set shade_weekends {}\n", b(s.shade_weekends)));
        o.push_str(&format!("set close_to_tray {}\n", b(s.close_to_tray)));
        o.push_str(&format!("set no_animations {}\n", b(s.no_animations)));
        o.push_str(&format!("set notifications {}\n", b(s.notifications)));
        o.push_str(&format!("set theme {}\n", s.theme));
        o.push_str(&format!("set habit {}\n", s.habit));
        for t in &self.themes {
            let c: Vec<String> = t.colors.iter().map(|&c| hex(c)).collect();
            o.push_str(&format!(
                "theme {} {} {}\n",
                t.id,
                c.join(" "),
                escape(&t.name, false)
            ));
        }
        for t in &self.types {
            o.push_str(&format!(
                "type {} {} {} {} {}\n",
                t.id,
                t.rule.id(),
                b(t.visible),
                hex(t.color),
                escape(&t.name, false)
            ));
        }
        for h in &self.habits {
            o.push_str(&format!(
                "habit {} {} {} {}\n",
                h.id,
                b(h.visible),
                hex(h.color),
                escape(&h.name, false)
            ));
        }
        for ((h, d), m) in &self.marks {
            o.push_str(&format!("mark {} {} {}\n", h, d, m.code()));
        }
        if !self.seeded.is_empty() {
            let years: Vec<String> = self.seeded.iter().map(|y| y.to_string()).collect();
            o.push_str(&format!("seeded {}\n", years.join(" ")));
        }
        for k in &self.skipped {
            o.push_str(&format!("skip {}\n", escape(k, false)));
        }
        for e in &self.events {
            o.push_str(&format!(
                "event id={} start={} end={} from={} to={} notify={} at={} color={} kind={} loc={} title={}\n",
                e.id,
                e.start_date,
                e.end_date,
                e.start,
                e.end,
                b(e.notify),
                e.notify_at,
                e.color.map(hex).unwrap_or_else(|| "-".into()),
                e.kind.map(|k| k.to_string()).unwrap_or_else(|| "-".into()),
                escape(&e.location, true),
                escape(&e.title, true),
            ));
            if !e.holiday.is_empty() {
                o.pop();
                o.push_str(&format!(" hol={}\n", escape(&e.holiday, true)));
            }
        }
        o
    }

    /// Writes the file atomically (temp file, flushed to disk, then rename).
    /// Refuses if the file's contents changed on disk since it was read, so
    /// edits made outside this app (text editor, sync, a second copy) are
    /// never overwritten. A missing file, or one only touched with the same
    /// contents, is simply written.
    pub fn save(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(t) = modified(path) {
            if Some(t) != self.stamp && fs::read(path).ok().as_ref() != Some(&self.saved) {
                return Err(io::Error::other(
                    "the file changed on disk, press F5 to load it",
                ));
            }
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("txt.tmp");
        let text = self.serialize().into_bytes();
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&text)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        self.stamp = modified(path);
        self.saved = text;
        Ok(())
    }

    fn sort(&mut self) {
        self.events.sort_by_key(|e| (e.start_date, e.start, e.id));
    }

    // ----- events -----

    pub fn all_events(&self) -> &[Event] {
        &self.events
    }

    pub fn event(&self, id: u64) -> Option<&Event> {
        self.events.iter().find(|e| e.id == id)
    }

    /// Events that take any time on `d`, ordered by their start on `d`.
    pub fn events_on(&self, d: Date) -> Vec<&Event> {
        let lo_day = d.add_days(-MAX_SPAN_DAYS);
        let lo = self.events.partition_point(|e| e.start_date < lo_day);
        let hi = self.events.partition_point(|e| e.start_date <= d);
        let mut v: Vec<&Event> = self.events[lo..hi]
            .iter()
            .filter(|e| e.end_date >= d)
            .collect();
        v.sort_by_key(|e| (e.segment_on(d).map(|s| s.0).unwrap_or(0), e.id));
        v
    }

    /// Adds an event (fields are normalized) and returns its id.
    pub fn add_event(&mut self, mut e: Event) -> u64 {
        e.id = self.next_event;
        self.next_event += 1;
        if e.kind.is_some_and(|k| self.type_index(k).is_none()) {
            e.kind = None;
        }
        e.normalize();
        let id = e.id;
        self.events.push(e);
        self.sort();
        id
    }

    /// Changes an event; the result is normalized. False if `id` is unknown.
    pub fn update_event(&mut self, id: u64, f: impl FnOnce(&mut Event)) -> bool {
        let Some(e) = self.events.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        f(e);
        e.id = id;
        e.normalize();
        self.sort();
        true
    }

    /// Removes an event. A built-in holiday goes from every year and is
    /// not added again.
    pub fn remove_event(&mut self, id: u64) -> Option<Event> {
        let i = self.events.iter().position(|e| e.id == id)?;
        let e = self.events.remove(i);
        if !e.holiday.is_empty() {
            self.events.retain(|x| x.holiday != e.holiday);
            self.skipped.insert(e.holiday.clone());
        }
        Some(e)
    }

    /// Adds the built-in holidays of `year` as all-day events, once per
    /// year. Holidays deleted before, and lists no type takes, are left
    /// out. True if the store changed.
    pub fn seed_year(&mut self, year: i32) -> bool {
        if !self.seeded.insert(year) {
            return false;
        }
        for (group, name, d) in holidays_in(year) {
            let rule = Rule::Holidays(group);
            let Some(kind) = self.types.iter().find(|t| t.rule == rule).map(|t| t.id) else {
                continue;
            };
            if self.skipped.contains(name) {
                continue;
            }
            let mut e = Event::new(d, 0, DAY_MINUTES);
            e.title = name.into();
            e.kind = Some(kind);
            e.holiday = name.into();
            e.id = self.next_event;
            self.next_event += 1;
            self.events.push(e);
        }
        self.sort();
        true
    }

    /// Display color of an event.
    pub fn event_color(&self, e: &Event) -> Rgb {
        if let Some(c) = e.color {
            return c;
        }
        e.kind
            .and_then(|k| self.type_index(k))
            .map(|i| self.types[i].color)
            .unwrap_or(DEFAULT_EVENT_COLOR)
    }

    /// Events not yet ended at (`date`, `minute`), soonest first.
    pub fn upcoming(&self, date: Date, minute: u16, limit: usize) -> Vec<&Event> {
        let lo = self
            .events
            .partition_point(|e| e.start_date < date.add_days(-MAX_SPAN_DAYS));
        let mut v: Vec<&Event> = self.events[lo..]
            .iter()
            .filter(|e| e.end_date > date || (e.end_date == date && e.end > minute))
            .collect();
        v.sort_by_key(|e| (e.start_date, e.start, e.id));
        v.truncate(limit);
        v
    }

    /// Events starting on `date` whose notification time has come by `minute`
    /// and that have not ended yet. Catches up after sleep or a late start;
    /// the caller fires each one once.
    pub fn due_notifications(&self, date: Date, minute: u16) -> Vec<&Event> {
        let lo = self.events.partition_point(|e| e.start_date < date);
        let hi = self.events.partition_point(|e| e.start_date <= date);
        self.events[lo..hi]
            .iter()
            .filter(|e| e.notify && e.notify_at <= minute)
            .filter(|e| e.end_date > date || e.end > minute)
            .collect()
    }

    // ----- special types -----

    pub fn type_index(&self, id: u32) -> Option<usize> {
        self.types.iter().position(|t| t.id == id)
    }

    pub fn add_type(&mut self, name: &str) -> u32 {
        let id = self.take_item_id();
        let palette = [0x6FA66A, 0xE0A458, 0x3F8F6B, 0xA66565, 0x6590A6, 0x9C65A6];
        let color = palette[self.types.len() % palette.len()];
        self.types.push(SpecialType {
            id,
            name: clean_text(name),
            color,
            visible: true,
            rule: Rule::User,
        });
        id
    }

    /// Removes a type; its events keep their own color but lose the type.
    pub fn remove_type(&mut self, id: u32) {
        let Some(i) = self.type_index(id) else {
            return;
        };
        let color = self.types[i].color;
        self.types.remove(i);
        for e in self.events.iter_mut().filter(|e| e.kind == Some(id)) {
            e.kind = None;
            e.color.get_or_insert(color);
        }
    }

    /// Colors of every visible type with an event among `day_events` (one
    /// day's events), in list order.
    pub fn special_colors<'a>(
        &'a self,
        day_events: &'a [&'a Event],
    ) -> impl Iterator<Item = Rgb> + 'a {
        let has = move |id| day_events.iter().any(|e| e.kind == Some(id));
        self.types
            .iter()
            .filter(move |t| t.visible && has(t.id))
            .map(|t| t.color)
    }

    // ----- habits -----

    pub fn habit_index(&self, id: u32) -> Option<usize> {
        self.habits.iter().position(|h| h.id == id)
    }

    pub fn add_habit(&mut self, name: &str) -> u32 {
        let id = self.take_item_id();
        let palette = [0xB88C8C, 0x6590A6, 0x6FA66A, 0xCED164, 0x9C65A6, 0xE0A458];
        let color = palette[self.habits.len() % palette.len()];
        self.habits.push(Habit {
            id,
            name: clean_text(name),
            color,
            visible: true,
        });
        if self.habit_index(self.settings.habit).is_none() {
            self.settings.habit = id;
        }
        id
    }

    pub fn remove_habit(&mut self, id: u32) {
        if let Some(i) = self.habit_index(id) {
            self.habits.remove(i);
            self.marks.retain(|(h, _), _| *h != id);
            if self.settings.habit == id {
                self.settings.habit = self.habits.first().map(|h| h.id).unwrap_or(0);
            }
        }
    }

    pub fn mark(&self, habit: u32, d: Date) -> Option<Mark> {
        self.marks.get(&(habit, d)).copied()
    }

    pub fn set_mark(&mut self, habit: u32, d: Date, m: Option<Mark>) {
        match m {
            Some(m) => {
                self.marks.insert((habit, d), m);
            }
            None => {
                self.marks.remove(&(habit, d));
            }
        }
    }

    // ----- themes -----

    pub fn theme_index(&self, id: u32) -> Option<usize> {
        self.themes.iter().position(|t| t.id == id)
    }

    pub fn active_theme(&self) -> &Theme {
        let i = self.theme_index(self.settings.theme).unwrap_or(0);
        &self.themes[i.min(self.themes.len() - 1)]
    }

    /// Copies the active theme as a new theme and returns its id.
    pub fn add_theme(&mut self, name: &str) -> u32 {
        let id = self.take_item_id();
        let colors = self.active_theme().colors;
        self.themes.push(Theme {
            id,
            name: clean_text(name),
            colors,
        });
        id
    }

    /// Removes a theme. The last theme cannot be removed.
    pub fn remove_theme(&mut self, id: u32) -> bool {
        if self.themes.len() <= 1 {
            return false;
        }
        let Some(i) = self.theme_index(id) else {
            return false;
        };
        self.themes.remove(i);
        if self.settings.theme == id {
            self.settings.theme = self.themes[0].id;
        }
        true
    }
}

/// Parses an event line: `key=value` tokens (version 2) or the version 1
/// form `DATE START END TITLE`.
fn parse_event(rest: &str) -> Option<Event> {
    let first = rest.split(' ').next().unwrap_or("");
    if !first.contains('=') {
        let mut f = rest.splitn(4, ' ');
        let date = Date::parse_iso(f.next()?)?;
        let start = f.next()?.parse::<u16>().ok()?;
        let end = f.next()?.parse::<u16>().ok()?;
        if start >= end || end > DAY_MINUTES {
            return None;
        }
        let mut e = Event::new(date, start, end);
        e.title = unescape(f.next().unwrap_or(""));
        return Some(e);
    }
    let mut kv: HashMap<&str, String> = HashMap::new();
    for tok in rest.split(' ') {
        if let Some((k, v)) = tok.split_once('=') {
            kv.insert(k, unescape(v));
        }
    }
    let start_date = Date::parse_iso(kv.get("start")?)?;
    let end_date = kv
        .get("end")
        .and_then(|v| Date::parse_iso(v))
        .unwrap_or(start_date);
    let start = kv.get("from")?.parse::<u16>().ok()?;
    let end = kv.get("to")?.parse::<u16>().ok()?;
    if start > DAY_MINUTES || end > DAY_MINUTES || (start_date == end_date && start >= end) {
        return None;
    }
    let mut e = Event::new(start_date, start, end);
    e.end_date = end_date;
    e.id = kv.get("id").and_then(|v| v.parse().ok()).unwrap_or(0);
    e.notify = kv.get("notify").is_some_and(|v| v == "1");
    e.notify_at = kv.get("at").and_then(|v| v.parse().ok()).unwrap_or(start);
    e.color = kv.get("color").and_then(|v| parse_hex(v));
    e.kind = kv.get("kind").and_then(|v| v.parse().ok());
    e.location = kv.get("loc").cloned().unwrap_or_default();
    e.title = kv.get("title").cloned().unwrap_or_default();
    e.holiday = kv.get("hol").cloned().unwrap_or_default();
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::new(y, m, day).unwrap()
    }

    fn sample() -> Store {
        let mut s = Store::in_memory();
        s.settings.military = true;
        s.settings.theme = 3;
        let mut e = Event::new(d(2027, 6, 16), 0, 1440);
        e.title = "All day event".into();
        e.location = "10005 Wall Street\nNew York, NY".into();
        e.notify = true;
        e.notify_at = 720;
        e.kind = Some(2);
        s.add_event(e);
        let mut m = Event::new(d(2027, 6, 30), 1320, 120);
        m.end_date = d(2027, 7, 2);
        m.title = "Trip = fun \\ yes".into();
        m.color = Some(0x123456);
        s.add_event(m);
        s.add_event(Event::new(d(2027, 6, 16), 60, 90));
        let h = s.add_habit("Run");
        s.set_mark(1, d(2027, 6, 1), Some(Mark::Yes));
        s.set_mark(h, d(2027, 6, 2), Some(Mark::Sorta));
        s.add_type("Gym");
        s.add_theme("Mine");
        s
    }

    #[test]
    fn round_trip_v2() {
        let s = sample();
        let text = s.serialize();
        let mut t = Store::in_memory();
        t.parse(&text);
        assert_eq!(t.settings, s.settings);
        assert_eq!(t.types, s.types);
        assert_eq!(t.habits, s.habits);
        assert_eq!(t.themes, s.themes);
        assert_eq!(t.marks, s.marks);
        assert_eq!(t.all_events(), s.all_events());
        assert_eq!(t.serialize(), text);
        // New ids continue after the loaded ones.
        let id = t.add_type("x");
        assert!(id > s.types.iter().map(|t| t.id).max().unwrap());
    }

    #[test]
    fn reads_version_1_files() {
        let mut s = Store::in_memory();
        s.parse(
            "yearview 1\nset theme dark\nset clock24 1\nstar 2027-01-01\n\
             event 2027-01-05 540 630 Dentist\\tvisit\nevent 2027-02-30 1 2 bad\n",
        );
        assert_eq!(s.settings.theme, 3);
        assert!(s.settings.military);
        assert_eq!(s.themes.len(), 9);
        assert_eq!(s.types.len(), 6);
        assert_eq!(s.habits.len(), 2);
        let ev = s.all_events();
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].title, "Dentist visit");
        assert_eq!((ev[0].start, ev[0].end), (540, 630));
    }

    #[test]
    fn version_2_keeps_empty_lists_and_repairs_bad_ids() {
        let mut s = Store::in_memory();
        s.parse(
            "yearview 2\nset theme 77\nset habit 5\nevent id=4 start=2027-01-01 from=0 to=60 kind=9 title=a\n\
             event id=4 start=2027-01-02 from=0 to=60 title=b\nevent start=2027-01-03 from=60 to=0 title=bad\n\
             mark 3 2027-01-01 y\ntheme x 000000 000000 000000 000000 000000 000000 Broken\n",
        );
        assert!(s.types.is_empty());
        assert!(s.habits.is_empty());
        assert_eq!(s.themes.len(), 9, "no themes: defaults come back");
        assert_eq!(s.settings.theme, 1);
        assert_eq!(s.settings.habit, 0);
        assert!(s.marks.is_empty());
        let ev = s.all_events();
        assert_eq!(ev.len(), 2);
        assert_ne!(ev[0].id, ev[1].id);
        assert_eq!(ev[0].kind, None, "unknown type removed");
    }

    #[test]
    fn multiday_segments_and_queries() {
        let s = sample();
        let on = |m, day| {
            s.events_on(d(2027, m, day))
                .iter()
                .map(|e| e.title.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(on(6, 16), ["All day event", ""]);
        assert_eq!(on(7, 1), ["Trip = fun \\ yes"]);
        assert!(on(7, 3).is_empty());
        let trip = s.all_events().iter().find(|e| e.is_multiday()).unwrap();
        assert_eq!(trip.segment_on(d(2027, 6, 30)), Some((1320, 1440)));
        assert_eq!(trip.segment_on(d(2027, 7, 1)), Some((0, 1440)));
        assert_eq!(trip.segment_on(d(2027, 7, 2)), Some((0, 120)));
        let up = s.upcoming(d(2027, 6, 16), 100, 10);
        assert_eq!(up.len(), 2);
        assert!(s.due_notifications(d(2027, 6, 16), 719).is_empty());
        let due = s.due_notifications(d(2027, 6, 16), 720);
        assert_eq!(due.len(), 1);
        // Missed minute (sleep, late start): still due until the event ends.
        assert_eq!(s.due_notifications(d(2027, 6, 16), 721).len(), 1);
        let mut late = Event::new(d(2027, 6, 16), 600, 660);
        late.notify = true;
        late.notify_at = 590;
        let mut t = Store::in_memory();
        t.add_event(late);
        assert_eq!(t.due_notifications(d(2027, 6, 16), 659).len(), 1);
        assert!(t.due_notifications(d(2027, 6, 16), 660).is_empty(), "ended");
    }

    #[test]
    fn normalize_fixes_everything() {
        let mut e = Event::new(d(2027, 1, 5), 2000, 0);
        e.end_date = d(2026, 1, 1);
        e.title = "a\nb".into();
        e.notify_at = 5000;
        e.color = Some(0xFF00_0000 | 0x112233);
        e.normalize();
        assert!(e.start_date <= e.end_date);
        assert!(e.end_date.to_days() - e.start_date.to_days() <= MAX_SPAN_DAYS);
        assert_eq!(e.title, "a b");
        assert_eq!(e.notify_at, 1439);
        assert_eq!(e.color, Some(0x112233));
        let mut one = Event::new(d(2027, 1, 5), 1439, 10);
        one.normalize();
        assert_eq!((one.start, one.end), (1425, 1440));
    }

    #[test]
    fn types_habits_themes() {
        let mut s = sample();
        let gym = s.types.iter().find(|t| t.name == "Gym").unwrap().id;
        let mut e = Event::new(d(2027, 3, 3), 60, 120);
        e.kind = Some(gym);
        let id = s.add_event(e);
        let day = d(2027, 3, 3);
        let evs = s.events_on(day);
        assert_eq!(
            s.special_colors(&evs).next(),
            Some(s.types.last().unwrap().color)
        );
        // Federal holidays come as events; a hidden type does not apply.
        let jul4 = d(2027, 7, 4);
        assert!(s.special_colors(&s.events_on(jul4)).next().is_none());
        s.seed_year(2027);
        assert_eq!(s.special_colors(&s.events_on(jul4)).next(), Some(0xB88C8C));
        s.types[0].visible = false;
        assert_eq!(
            s.special_colors(&s.events_on(jul4)).next(),
            None,
            "weekends are not a type"
        );
        // Several types on one day: all of them, in list order.
        let mut b = Event::new(jul4, 60, 120);
        b.kind = Some(2);
        let b = s.add_event(b);
        s.types[0].visible = true;
        let evs = s.events_on(jul4);
        assert_eq!(
            s.special_colors(&evs).collect::<Vec<_>>(),
            [0xB88C8C, 0x6590A6]
        );
        s.remove_event(b);
        let color = s.types.last().unwrap().color;
        s.remove_type(gym);
        assert_eq!(s.event(id).unwrap().kind, None);
        assert_eq!(s.event(id).unwrap().color, Some(color));
        move_item(&mut s.types, 0, 99);
        assert_eq!(s.types.last().unwrap().id, 1);
        // Habits.
        let run = s.habits[1].id;
        s.settings.habit = run;
        s.remove_habit(run);
        assert_eq!(s.settings.habit, 1);
        assert!(s.marks.keys().all(|(h, _)| *h != run));
        // Themes: copy active, cannot delete the last.
        s.settings.theme = 5;
        let mine = s.add_theme("Copy");
        assert_eq!(s.themes.last().unwrap().colors, s.themes[4].colors);
        assert!(s.remove_theme(5));
        assert_eq!(s.settings.theme, s.themes[0].id);
        let ids: Vec<u32> = s.themes.iter().map(|t| t.id).collect();
        for t in ids {
            s.remove_theme(t);
        }
        assert_eq!(s.themes.len(), 1);
        let _ = mine;
    }

    #[test]
    fn file_save_and_reload() {
        let dir = std::env::temp_dir().join(format!("yearview-test-{}", std::process::id()));
        let path = dir.join("sub").join("yearview.txt");
        let _ = fs::remove_dir_all(&dir);
        let mut s = Store::open(path.clone()).unwrap();
        assert!(s.all_events().is_empty());
        s.add_event(Event::new(d(2027, 4, 1), 60, 90));
        s.save().unwrap();
        let t = Store::open(path.clone()).unwrap();
        assert_eq!(t.all_events().len(), 1);
        s.add_event(Event::new(d(2027, 4, 2), 60, 90));
        s.reload().unwrap();
        assert_eq!(s.all_events().len(), 1);
        s.save().unwrap();
        s.save().unwrap();
        // Changed outside the app: saving refuses, the outside edit survives.
        let outside = "yearview 2\nevent id=9 start=2027-05-01 from=60 to=90 title=outside\n";
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&path, outside).unwrap();
        s.add_event(Event::new(d(2027, 4, 3), 60, 90));
        assert!(s.save().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), outside);
        // After a reload saving works again.
        s.reload().unwrap();
        s.add_event(Event::new(d(2027, 4, 4), 60, 90));
        s.save().unwrap();
        assert_eq!(Store::open(path.clone()).unwrap().all_events().len(), 2);
        // Only touched (same bytes, new time): saving still works.
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&path, fs::read(&path).unwrap()).unwrap();
        s.add_event(Event::new(d(2027, 4, 5), 60, 90));
        s.save().unwrap();
        // Deleted or moved away: saving writes it again, nothing is lost.
        fs::remove_file(&path).unwrap();
        s.save().unwrap();
        assert_eq!(Store::open(path.clone()).unwrap().all_events().len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn built_in_holidays_are_all_day_events_and_stay_deleted() {
        let mut s = Store::in_memory();
        assert!(s.seed_year(2027));
        assert!(!s.seed_year(2027), "once per year");
        s.seed_year(2028);
        let on = |s: &Store, m, day| {
            s.events_on(d(2027, m, day))
                .iter()
                .map(|e| (e.title.clone(), e.start, e.end, e.kind))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            on(&s, 7, 4),
            [("Independence Day".into(), 0, DAY_MINUTES, Some(1))]
        );
        assert_eq!(
            on(&s, 3, 28),
            [("Easter Sunday".into(), 0, DAY_MINUTES, Some(8))]
        );
        assert_eq!(
            on(&s, 8, 1),
            [("National Girlfriend Day".into(), 0, DAY_MINUTES, Some(6))]
        );
        // Deleting one removes it from every year, and it is not added again.
        let pi = s.events_on(d(2027, 3, 14))[0].id;
        s.remove_event(pi);
        assert!(s.events_on(d(2028, 3, 14)).is_empty());
        s.seed_year(2029);
        assert!(s.events_on(d(2029, 3, 14)).is_empty());
        assert!(!s.events_on(d(2029, 2, 14)).is_empty());
        // Saved and loaded: years done and deleted holidays are kept.
        let text = s.serialize();
        assert!(
            text.contains(
                "seeded 2027 2028 2029
"
            ) && text.contains(
                "skip Pi Day
"
            )
        );
        assert!(text.contains(r"hol=Valentine's\sDay"));
        let mut t = Store::in_memory();
        t.parse(&text);
        assert_eq!(t.all_events(), s.all_events());
        assert!(!t.seed_year(2028));
        t.seed_year(2030);
        assert!(t.events_on(d(2030, 3, 14)).is_empty());
        // A list with no type (the type was deleted) is not added.
        let mut u = Store::in_memory();
        u.remove_type(6);
        u.seed_year(2027);
        assert!(u.events_on(d(2027, 8, 1)).is_empty());
        // Older files: the default World Holidays type (id 8) gets its list.
        let mut v = Store::in_memory();
        v.parse(
            "yearview 2
type 8 user 1 #344AC2 World Holidays
",
        );
        assert_eq!(v.types[0].rule, Rule::Holidays(HolidayGroup::World));
    }

    #[test]
    fn old_weekends_type_is_dropped_on_load() {
        let mut s = Store::in_memory();
        s.parse(
            "yearview 2\ntype 1 federal 1 #B88C8C Federal Holiday\n\
             type 3 weekends 1 #989898 Weekends\ntype 4 user 1 #9C65A6 Bills\n",
        );
        let ids: Vec<u32> = s.types.iter().map(|t| t.id).collect();
        assert_eq!(ids, [1, 4]);
        assert!(!s.serialize().contains("type 3"));
    }

    #[test]
    fn mistyped_header_keeps_custom_lists() {
        let mut s = Store::in_memory();
        s.parse("Yearview 2\ntype 120 user 1 6FA66A Gym\nhabit 130 1 B88C8C Run\nmark 130 2027-01-01 y\n");
        assert_eq!(s.types.len(), 1);
        assert_eq!(s.habits[0].name, "Run");
        assert_eq!(s.marks.len(), 1);
    }

    #[test]
    fn settings_flags() {
        let mut s = Settings::default();
        for i in 0..6 {
            let before = s.flag(i);
            s.toggle(i);
            assert_ne!(before, s.flag(i));
        }
        assert_eq!(clamp_range(0, 0), (0, 15));
        assert_eq!(clean_text(&"x".repeat(500)).chars().count(), MAX_TEXT_CHARS);
    }

    #[test]
    fn readme_sample_parses() {
        // Windows checkouts can have CRLF line ends.
        let readme = include_str!("../README.md").replace("\r\n", "\n");
        let start = readme
            .find("yearview 2\nset day_counter")
            .expect("sample in README");
        let end = start + readme[start..].find("```").unwrap();
        let mut s = Store::in_memory();
        s.parse(&readme[start..end]);
        assert_eq!(s.themes.len(), 1);
        assert_eq!(s.types.len(), 2);
        assert_eq!(s.types[0].rule, Rule::Holidays(HolidayGroup::Federal));
        assert_eq!(s.marks.len(), 1);
        let e = s.event(1).expect("event");
        assert_eq!(
            (e.title.as_str(), e.location.as_str(), e.kind, e.notify_at),
            ("Team planning", "Room 4", Some(2), 530)
        );
        assert_eq!(s.serialize(), readme[start..end]);
    }
}
