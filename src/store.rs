//! Events, starred days and settings, saved as one UTF-8 text file.
//!
//! File format (one record per line, unknown lines are kept out):
//!
//! ```text
//! yearview 1
//! set theme gray
//! set clock24 1
//! star 2027-01-05
//! event 2027-01-05 540 630 Dentist\tappointment
//! ```
//!
//! Times are minutes after midnight. Titles escape `\\`, `\n`, `\r`, `\t`.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::date::Date;
use crate::theme::{theme_index, THEMES};

pub const DAY_MINUTES: u16 = 1440;
pub const MIN_DURATION: u16 = 15;
pub const MAX_TITLE_CHARS: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub id: u64,
    pub date: Date,
    /// Minutes after midnight, `start < end <= 1440`.
    pub start: u16,
    pub end: u16,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub theme: usize,
    pub clock24: bool,
    pub shade_weekends: bool,
    pub show_counter: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: 0,
            clock24: true,
            shade_weekends: true,
            show_counter: true,
        }
    }
}

#[derive(Default, Debug)]
pub struct Store {
    /// Sorted by (date, start, end, id).
    events: Vec<Event>,
    pub stars: BTreeSet<Date>,
    pub settings: Settings,
    next_id: u64,
    path: Option<PathBuf>,
}

fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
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

/// Removes control characters and limits the length of a title.
pub fn clean_title(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TITLE_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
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

impl Store {
    /// An empty store that never touches the disk.
    pub fn in_memory() -> Store {
        Store {
            next_id: 1,
            ..Store::default()
        }
    }

    /// Loads from `path`. A missing file gives an empty store.
    pub fn open(path: PathBuf) -> io::Result<Store> {
        let mut store = Store::in_memory();
        match fs::read(&path) {
            Ok(bytes) => store.parse(&String::from_utf8_lossy(&bytes)),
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
        let fresh = Store::open(path)?;
        *self = fresh;
        Ok(())
    }

    pub fn parse(&mut self, text: &str) {
        self.events.clear();
        self.stars.clear();
        self.settings = Settings::default();
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
            match kind {
                "set" => {
                    let (k, v) = rest.split_once(' ').unwrap_or((rest, ""));
                    let flag = v.trim() == "1";
                    match k {
                        "theme" => self.settings.theme = theme_index(v.trim()),
                        "clock24" => self.settings.clock24 = flag,
                        "shade_weekends" => self.settings.shade_weekends = flag,
                        "show_counter" => self.settings.show_counter = flag,
                        _ => {}
                    }
                }
                "star" => {
                    if let Some(d) = Date::parse_iso(rest) {
                        self.stars.insert(d);
                    }
                }
                "event" => {
                    let mut f = rest.splitn(4, ' ');
                    let date = f.next().and_then(Date::parse_iso);
                    let start = f.next().and_then(|v| v.parse::<u16>().ok());
                    let end = f.next().and_then(|v| v.parse::<u16>().ok());
                    let title = clean_title(&unescape(f.next().unwrap_or("")));
                    if let (Some(date), Some(start), Some(end)) = (date, start, end) {
                        if start < end && end <= DAY_MINUTES {
                            let id = self.next_id;
                            self.next_id += 1;
                            self.events.push(Event {
                                id,
                                date,
                                start,
                                end,
                                title,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        self.sort();
    }

    pub fn serialize(&self) -> String {
        let mut o = String::from("yearview 1\n");
        let s = &self.settings;
        let theme = THEMES.get(s.theme).map(|t| t.id).unwrap_or("gray");
        o.push_str(&format!("set theme {}\n", theme));
        o.push_str(&format!("set clock24 {}\n", s.clock24 as u8));
        o.push_str(&format!("set shade_weekends {}\n", s.shade_weekends as u8));
        o.push_str(&format!("set show_counter {}\n", s.show_counter as u8));
        for d in &self.stars {
            o.push_str(&format!("star {}\n", d));
        }
        for e in &self.events {
            o.push_str(&format!(
                "event {} {} {} {}\n",
                e.date,
                e.start,
                e.end,
                escape(&e.title)
            ));
        }
        o
    }

    /// Writes the file atomically (temp file, then rename).
    pub fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("txt.tmp");
        fs::write(&tmp, self.serialize())?;
        fs::rename(&tmp, path)
    }

    fn sort(&mut self) {
        self.events.sort_by_key(|e| (e.date, e.start, e.end, e.id));
    }

    fn range_for(&self, date: Date) -> std::ops::Range<usize> {
        let lo = self.events.partition_point(|e| e.date < date);
        let hi = self.events.partition_point(|e| e.date <= date);
        lo..hi
    }

    /// Events on `date`, sorted by start time.
    pub fn events_on(&self, date: Date) -> &[Event] {
        &self.events[self.range_for(date)]
    }

    pub fn count_on(&self, date: Date) -> usize {
        self.range_for(date).len()
    }

    pub fn all_events(&self) -> &[Event] {
        &self.events
    }

    pub fn get(&self, id: u64) -> Option<&Event> {
        self.events.iter().find(|e| e.id == id)
    }

    /// Adds an event and returns its id. Times are clamped to a valid range.
    pub fn add(&mut self, date: Date, start: u16, end: u16, title: &str) -> u64 {
        let (start, end) = clamp_range(start, end);
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.events.push(Event {
            id,
            date,
            start,
            end,
            title: clean_title(title),
        });
        self.sort();
        id
    }

    /// Changes the times of an event. Returns false if the id is unknown.
    pub fn set_times(&mut self, id: u64, start: u16, end: u16) -> bool {
        let (start, end) = clamp_range(start, end);
        let Some(e) = self.events.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        e.start = start;
        e.end = end;
        self.sort();
        true
    }

    pub fn set_title(&mut self, id: u64, title: &str) -> bool {
        match self.events.iter_mut().find(|e| e.id == id) {
            Some(e) => {
                e.title = clean_title(title);
                true
            }
            None => false,
        }
    }

    pub fn remove(&mut self, id: u64) -> Option<Event> {
        let i = self.events.iter().position(|e| e.id == id)?;
        Some(self.events.remove(i))
    }

    /// Toggles the star on `date`. Returns the new state.
    pub fn toggle_star(&mut self, date: Date) -> bool {
        if self.stars.remove(&date) {
            false
        } else {
            self.stars.insert(date);
            true
        }
    }

    /// Events that have not ended at (`date`, `minute`), soonest first.
    pub fn upcoming(&self, date: Date, minute: u16, limit: usize) -> Vec<&Event> {
        let lo = self.events.partition_point(|e| e.date < date);
        self.events[lo..]
            .iter()
            .filter(|e| e.date > date || e.end > minute)
            .take(limit)
            .collect()
    }
}

/// Makes `start < end <= 1440` with at least `MIN_DURATION` minutes.
pub fn clamp_range(start: u16, end: u16) -> (u16, u16) {
    let start = start.min(DAY_MINUTES - MIN_DURATION);
    let end = end.clamp(start + MIN_DURATION, DAY_MINUTES);
    (start, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn round_trip() {
        let mut s = Store::in_memory();
        s.settings.theme = 2;
        s.settings.clock24 = false;
        s.add(d(2027, 1, 5), 540, 630, "Dentist\tvisit \\ ok");
        s.add(d(2027, 1, 5), 480, 500, "Early");
        s.add(d(2026, 12, 31), 0, 1440, "All day");
        s.toggle_star(d(2027, 3, 1));
        let text = s.serialize();
        let mut t = Store::in_memory();
        t.parse(&text);
        assert_eq!(t.settings, s.settings);
        assert_eq!(t.stars, s.stars);
        let titles: Vec<_> = t.all_events().iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["All day", "Early", "Dentist visit \\ ok"]);
        assert_eq!(t.serialize(), text);
    }

    #[test]
    fn rejects_bad_lines() {
        let mut s = Store::in_memory();
        s.parse(
            "yearview 1\nevent 2027-02-30 1 2 x\nevent 2027-01-01 600 500 x\nevent 2027-01-01 0 1441 x\n\
             event 2027-01-01 a b c\nevent\nstar nope\nset theme neon\nset\ngarbage line\n\
             event 2027-01-01 60 120\nevent 2027-01-01 60 120 ok title\r\n",
        );
        assert_eq!(s.all_events().len(), 2);
        assert_eq!(s.settings.theme, 0);
        assert!(s.stars.is_empty());
    }

    #[test]
    fn queries_and_edits() {
        let mut s = Store::in_memory();
        let a = s.add(d(2027, 1, 5), 600, 660, "A");
        let b = s.add(d(2027, 1, 5), 540, 560, "B");
        let c = s.add(d(2027, 1, 6), 60, 120, "C");
        assert_eq!(s.count_on(d(2027, 1, 5)), 2);
        assert_eq!(s.events_on(d(2027, 1, 5))[0].id, b);
        assert_eq!(s.count_on(d(2027, 1, 7)), 0);
        assert!(s.set_times(b, 700, 720));
        assert_eq!(s.events_on(d(2027, 1, 5))[0].id, a);
        assert!(s.set_title(a, "  new\ntitle  "));
        assert_eq!(s.get(a).unwrap().title, "new title");
        let up: Vec<u64> = s
            .upcoming(d(2027, 1, 5), 690, 10)
            .iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(up, [b, c]);
        assert!(s.remove(c).is_some());
        assert!(s.remove(c).is_none());
        assert!(!s.set_times(c, 0, 10));
        assert!(s.toggle_star(d(2027, 1, 1)));
        assert!(!s.toggle_star(d(2027, 1, 1)));
    }

    #[test]
    fn range_clamping() {
        assert_eq!(clamp_range(0, 0), (0, 15));
        assert_eq!(clamp_range(1439, 1440), (1425, 1440));
        assert_eq!(clamp_range(500, 2000), (500, 1440));
        let long: String = "x".repeat(500);
        assert_eq!(clean_title(&long).chars().count(), MAX_TITLE_CHARS);
    }

    #[test]
    fn file_save_and_reload() {
        let dir = std::env::temp_dir().join(format!("yearview-test-{}", std::process::id()));
        let path = dir.join("sub").join("yearview.txt");
        let _ = fs::remove_dir_all(&dir);
        let mut s = Store::open(path.clone()).unwrap();
        assert!(s.all_events().is_empty());
        s.add(d(2027, 4, 1), 60, 90, "Saved");
        s.save().unwrap();
        let t = Store::open(path.clone()).unwrap();
        assert_eq!(t.all_events()[0].title, "Saved");
        s.add(d(2027, 4, 2), 60, 90, "Unsaved");
        s.reload().unwrap();
        assert_eq!(s.all_events().len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
