//! Proleptic Gregorian calendar dates.

use std::fmt;

/// First year the app can show.
pub const MIN_YEAR: i32 = 1;
/// Last year the app can show.
pub const MAX_YEAR: i32 = 9999;

pub const MONTH_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
pub const MONTH_LONG: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
/// Weekday labels, Monday first.
pub const WEEKDAY_SHORT: [&str; 7] = ["M", "Tu", "W", "Th", "F", "Sa", "Su"];
pub const WEEKDAY_LONG: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Number of days in `month` (1..=12). Returns 0 for an invalid month.
pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

pub fn days_in_year(year: i32) -> u16 {
    if is_leap_year(year) {
        366
    } else {
        365
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl Date {
    /// Makes a date. Returns `None` if the date does not exist or is out of range.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Date> {
        if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
            return None;
        }
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    pub fn min() -> Date {
        Date {
            year: MIN_YEAR,
            month: 1,
            day: 1,
        }
    }

    pub fn max() -> Date {
        Date {
            year: MAX_YEAR,
            month: 12,
            day: 31,
        }
    }

    /// Days since 1970-01-01 (H. Hinnant's `days_from_civil`).
    pub fn to_days(self) -> i64 {
        let m = self.month as i64;
        let d = self.day as i64;
        let y = self.year as i64 - (if m <= 2 { 1 } else { 0 });
        let era = (if y >= 0 { y } else { y - 399 }) / 400;
        let yoe = y - era * 400;
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Inverse of [`Date::to_days`]. The result is clamped to the app range.
    pub fn from_days(days: i64) -> Date {
        let days = days.clamp(Date::min().to_days(), Date::max().to_days());
        let z = days + 719_468;
        let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u8;
        let year = (yoe + era * 400 + (if month <= 2 { 1 } else { 0 })) as i32;
        Date { year, month, day }
    }

    /// Day of week, 0 = Monday ... 6 = Sunday.
    pub fn weekday(self) -> usize {
        // 1970-01-01 was a Thursday (index 3).
        (self.to_days() + 3).rem_euclid(7) as usize
    }

    pub fn is_weekend(self) -> bool {
        self.weekday() >= 5
    }

    /// Day of the year, 1-based.
    pub fn ordinal(self) -> u16 {
        let jan1 = Date {
            year: self.year,
            month: 1,
            day: 1,
        };
        (self.to_days() - jan1.to_days() + 1) as u16
    }

    pub fn add_days(self, n: i64) -> Date {
        Date::from_days(self.to_days().saturating_add(n))
    }

    /// Same month and day in `year`; the day is clamped (Feb 29 -> Feb 28).
    pub fn with_year(self, year: i32) -> Date {
        let year = year.clamp(MIN_YEAR, MAX_YEAR);
        let day = self.day.min(days_in_month(year, self.month));
        Date {
            year,
            month: self.month,
            day,
        }
    }

    /// Moves by whole months; the day is clamped to the target month length.
    pub fn add_months(self, n: i32) -> Date {
        let index = self.year as i64 * 12 + (self.month as i64 - 1) + n as i64;
        let min = MIN_YEAR as i64 * 12;
        let max = MAX_YEAR as i64 * 12 + 11;
        let index = index.clamp(min, max);
        let year = (index / 12) as i32;
        let month = (index % 12 + 1) as u8;
        let day = self.day.min(days_in_month(year, month));
        Date { year, month, day }
    }

    /// Parses `YYYY-MM-DD`.
    pub fn parse_iso(s: &str) -> Option<Date> {
        let mut parts = s.trim().split('-');
        let y = parts.next()?.parse::<i32>().ok()?;
        let m = parts.next()?.parse::<u8>().ok()?;
        let d = parts.next()?.parse::<u8>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Date::new(y, m, d)
    }

    /// "Friday 1 January 2027"
    pub fn long_label(self) -> String {
        format!(
            "{} {} {} {}",
            WEEKDAY_LONG[self.weekday()],
            self.day,
            MONTH_LONG[(self.month - 1) as usize],
            self.year
        )
    }

    /// "1 Jan"
    pub fn short_label(self) -> String {
        format!("{} {}", self.day, MONTH_SHORT[(self.month - 1) as usize])
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Formats minutes after midnight (0..=1440) as a clock time.
pub fn format_time(minutes: u16, clock24: bool) -> String {
    let minutes = minutes.min(1440);
    let h = minutes / 60;
    let m = minutes % 60;
    if clock24 {
        format!("{:02}:{:02}", h, m)
    } else {
        let (h12, suffix) = match h {
            0 | 24 => (12, "AM"),
            1..=11 => (h, "AM"),
            12 => (12, "PM"),
            _ => (h - 12, "PM"),
        };
        format!("{}:{:02}{}", h12, m, suffix)
    }
}

/// "6/16/27"
pub fn format_mdy_short(d: Date) -> String {
    format!("{}/{}/{:02}", d.month, d.day, d.year.rem_euclid(100))
}

/// "6/16/2027"
pub fn format_mdy_long(d: Date) -> String {
    format!("{}/{}/{}", d.month, d.day, d.year)
}

/// Parses a clock time: "9", "930", "9:30", "09:30", "21:15", "9pm",
/// "9:30 AM", "12am". Returns minutes after midnight (0..=1439).
pub fn parse_time(s: &str) -> Option<u16> {
    let t = s.trim().to_ascii_lowercase().replace(' ', "");
    let (body, ampm) = if let Some(b) = t.strip_suffix("am") {
        (b.to_string(), Some(false))
    } else if let Some(b) = t.strip_suffix("pm") {
        (b.to_string(), Some(true))
    } else {
        (t.clone(), None)
    };
    if body.is_empty() || body.len() > 5 {
        return None;
    }
    let (h, m): (u16, u16) = if let Some((a, b)) = body.split_once(':') {
        if b.len() != 2 || a.is_empty() || a.len() > 2 {
            return None;
        }
        (a.parse().ok()?, b.parse().ok()?)
    } else {
        if !body.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        match body.len() {
            1 | 2 => (body.parse().ok()?, 0),
            3 | 4 => {
                let v: u16 = body.parse().ok()?;
                (v / 100, v % 100)
            }
            _ => return None,
        }
    };
    if m > 59 {
        return None;
    }
    let h = match ampm {
        Some(pm) => {
            if h == 0 || h > 12 {
                return None;
            }
            (h % 12) + if pm { 12 } else { 0 }
        }
        None => h,
    };
    if h > 23 {
        return None;
    }
    Some(h * 60 + m)
}

/// Parses "6/16/27", "6/16/2027" or "2027-06-16". Two-digit years are
/// 2000-2099.
pub fn parse_date(s: &str) -> Option<Date> {
    let t = s.trim();
    if t.contains('-') {
        return Date::parse_iso(t);
    }
    let mut p = t.split('/');
    let m = p.next()?.trim().parse::<u8>().ok()?;
    let d = p.next()?.trim().parse::<u8>().ok()?;
    let ys = p.next()?.trim();
    if p.next().is_some() {
        return None;
    }
    let y = ys.parse::<i32>().ok()?;
    let y = if ys.len() <= 2 { 2000 + y } else { y };
    Date::new(y, m, d)
}

/// Short hour label for the timeline gutter.
pub fn format_hour(hour: u16, clock24: bool) -> String {
    if clock24 {
        format!("{:02}:00", hour)
    } else {
        match hour {
            0 | 24 => "12 AM".to_string(),
            1..=11 => format!("{} AM", hour),
            12 => "12 PM".to_string(),
            _ => format!("{} PM", hour - 12),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_every_day_in_range_samples() {
        let start = Date::new(1, 1, 1).unwrap().to_days();
        let end = Date::new(9999, 12, 31).unwrap().to_days();
        let mut prev: Option<Date> = None;
        let mut z = start;
        while z <= end {
            let d = Date::from_days(z);
            assert_eq!(d.to_days(), z);
            assert!(Date::new(d.year, d.month, d.day).is_some());
            if let Some(p) = prev {
                assert!(p < d);
            }
            prev = Some(d);
            z += if (z - start) < 800 || (end - z) < 800 {
                1
            } else {
                37
            };
        }
    }

    #[test]
    fn known_weekdays() {
        assert_eq!(Date::new(1970, 1, 1).unwrap().weekday(), 3);
        assert_eq!(Date::new(2027, 1, 1).unwrap().weekday(), 4); // Friday (mockup)
        assert_eq!(Date::new(2026, 12, 1).unwrap().weekday(), 1); // Tuesday
        assert_eq!(Date::new(2000, 2, 29).unwrap().weekday(), 1);
        assert_eq!(Date::new(1, 1, 1).unwrap().weekday(), 0); // Monday
    }

    #[test]
    fn mockup_weekends_2027() {
        // The mockup shades Jan 2-3, Feb 6-7, Dec 4-5 of 2027.
        for (m, d) in [(1, 2), (1, 3), (2, 6), (2, 7), (12, 4), (12, 5)] {
            assert!(Date::new(2027, m, d).unwrap().is_weekend());
        }
        assert!(!Date::new(2027, 1, 1).unwrap().is_weekend());
    }

    #[test]
    fn leap_rules() {
        assert!(is_leap_year(2000));
        assert!(!is_leap_year(1900));
        assert!(is_leap_year(2028));
        assert!(!is_leap_year(2027));
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(2027, 2), 28);
        assert_eq!(days_in_month(2027, 13), 0);
        assert_eq!(days_in_year(2028), 366);
    }

    #[test]
    fn ordinal_and_moves() {
        assert_eq!(Date::new(2027, 1, 1).unwrap().ordinal(), 1);
        assert_eq!(Date::new(2027, 12, 31).unwrap().ordinal(), 365);
        assert_eq!(Date::new(2028, 12, 31).unwrap().ordinal(), 366);
        let leap = Date::new(2028, 2, 29).unwrap();
        assert_eq!(leap.with_year(2027), Date::new(2027, 2, 28).unwrap());
        assert_eq!(
            Date::new(2027, 1, 31).unwrap().add_months(1),
            Date::new(2027, 2, 28).unwrap()
        );
        assert_eq!(
            Date::new(2027, 1, 15).unwrap().add_months(-1),
            Date::new(2026, 12, 15).unwrap()
        );
        assert_eq!(Date::max().add_days(10), Date::max());
        assert_eq!(Date::min().add_days(-10), Date::min());
        assert_eq!(Date::min().add_months(-5), Date::min());
        assert_eq!(Date::max().add_months(5).year, MAX_YEAR);
    }

    #[test]
    fn iso_parse() {
        assert_eq!(Date::parse_iso("2027-03-09"), Date::new(2027, 3, 9));
        assert_eq!(Date::parse_iso("2027-02-30"), None);
        assert_eq!(Date::parse_iso("x"), None);
        assert_eq!(Date::parse_iso("2027-1-1-1"), None);
        assert_eq!(Date::new(2027, 3, 9).unwrap().to_string(), "2027-03-09");
    }

    #[test]
    fn parse_times_and_dates() {
        for (s, v) in [
            ("9", 540),
            ("09:30", 570),
            ("930", 570),
            ("21:15", 1275),
            ("9pm", 1260),
            ("9:30 AM", 570),
            ("12am", 0),
            ("12:00PM", 720),
            ("0", 0),
            ("23:59", 1439),
        ] {
            assert_eq!(parse_time(s), Some(v), "{s}");
        }
        for s in [
            "", "24:00", "13pm", "0am", "9:5", "abc", "12:60", "123456", ":30", "9:300",
        ] {
            assert_eq!(parse_time(s), None, "{s}");
        }
        assert_eq!(parse_date("6/16/27"), Date::new(2027, 6, 16));
        assert_eq!(parse_date(" 6/16/2027 "), Date::new(2027, 6, 16));
        assert_eq!(parse_date("2027-06-16"), Date::new(2027, 6, 16));
        assert_eq!(parse_date("2/30/27"), None);
        assert_eq!(parse_date("6/16"), None);
        assert_eq!(parse_date("6/16/27/1"), None);
    }

    #[test]
    fn time_labels() {
        assert_eq!(format_time(0, true), "00:00");
        assert_eq!(format_time(1440, true), "24:00");
        assert_eq!(format_time(0, false), "12:00AM");
        assert_eq!(format_time(12 * 60 + 5, false), "12:05PM");
        assert_eq!(format_time(13 * 60, false), "1:00PM");
        let d = Date::new(2027, 6, 16).unwrap();
        assert_eq!(format_mdy_short(d), "6/16/27");
        assert_eq!(format_mdy_long(d), "6/16/2027");
        assert_eq!(format_mdy_short(Date::new(2005, 1, 2).unwrap()), "1/2/05");
        assert_eq!(format_hour(0, false), "12 AM");
        assert_eq!(format_hour(15, false), "3 PM");
        assert_eq!(format_hour(9, true), "09:00");
    }
}
