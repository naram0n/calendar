//! Built-in holidays: United States federal holidays (actual dates, not the
//! observed weekday), well-known world holidays and a few pseudo-holidays.

use crate::date::{days_in_month, Date};

/// The `n`-th (1-based) `weekday` (0 = Monday) of a month.
fn nth_weekday(year: i32, month: u8, weekday: usize, n: u8) -> Option<Date> {
    let first = Date::new(year, month, 1)?;
    let offset = (weekday + 7 - first.weekday()) % 7;
    let day = 1 + offset as u8 + 7 * (n - 1);
    Date::new(year, month, day)
}

fn last_weekday(year: i32, month: u8, weekday: usize) -> Option<Date> {
    let last = Date::new(year, month, days_in_month(year, month))?;
    let back = (last.weekday() + 7 - weekday) % 7;
    Some(last.add_days(-(back as i64)))
}

/// Name of the federal holiday on `d`, if any.
pub fn federal_holiday(d: Date) -> Option<&'static str> {
    let y = d.year;
    let fixed = |m: u8, day: u8| d.month == m && d.day == day;
    let is = |x: Option<Date>| x == Some(d);
    const MON: usize = 0;
    const THU: usize = 3;
    if fixed(1, 1) {
        Some("New Year's Day")
    } else if y >= 1986 && is(nth_weekday(y, 1, MON, 3)) {
        Some("Martin Luther King Jr. Day")
    } else if is(nth_weekday(y, 2, MON, 3)) {
        Some("Washington's Birthday")
    } else if is(last_weekday(y, 5, MON)) {
        Some("Memorial Day")
    } else if y >= 2021 && fixed(6, 19) {
        Some("Juneteenth")
    } else if fixed(7, 4) {
        Some("Independence Day")
    } else if is(nth_weekday(y, 9, MON, 1)) {
        Some("Labor Day")
    } else if is(nth_weekday(y, 10, MON, 2)) {
        Some("Columbus Day")
    } else if fixed(11, 11) {
        Some("Veterans Day")
    } else if is(nth_weekday(y, 11, THU, 4)) {
        Some("Thanksgiving Day")
    } else if fixed(12, 25) {
        Some("Christmas Day")
    } else {
        None
    }
}

/// Which built-in list a holiday comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolidayGroup {
    Federal,
    World,
    Pseudo,
}

/// Easter Sunday (Gregorian; the Meeus/Jones/Butcher algorithm).
pub fn easter(year: i32) -> Option<Date> {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let (d, e) = (b / 4, b % 4);
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    Date::new(year, (n / 31) as u8, (n % 31 + 1) as u8)
}

const WORLD: [(u8, u8, &str); 10] = [
    (2, 14, "Valentine's Day"),
    (3, 8, "International Women's Day"),
    (3, 17, "St. Patrick's Day"),
    (4, 1, "April Fools' Day"),
    (4, 22, "Earth Day"),
    (5, 1, "International Workers' Day"),
    (10, 31, "Halloween"),
    (12, 24, "Christmas Eve"),
    (12, 26, "Boxing Day"),
    (12, 31, "New Year's Eve"),
];

const PSEUDO: [(u8, u8, &str); 6] = [
    (2, 9, "National Pizza Day"),
    (3, 14, "Pi Day"),
    (5, 4, "Star Wars Day"),
    (6, 8, "National Best Friends Day"),
    (8, 1, "National Girlfriend Day"),
    (10, 3, "National Boyfriend Day"),
];

/// Every built-in holiday of `year`: group, name (also its key) and date,
/// in date order within each group.
pub fn holidays_in(year: i32) -> Vec<(HolidayGroup, &'static str, Date)> {
    use HolidayGroup::*;
    let mut v = Vec::new();
    let Some(first) = Date::new(year, 1, 1) else {
        return v;
    };
    // Counted, not "until the year changes": dates stop at 9999-12-31.
    for k in 0..crate::date::days_in_year(year) as i64 {
        let d = first.add_days(k);
        if let Some(name) = federal_holiday(d) {
            v.push((Federal, name, d));
        }
    }
    let fixed = |list: &[(u8, u8, &'static str)], g| {
        list.iter()
            .filter_map(move |&(m, day, name)| Some((g, name, Date::new(year, m, day)?)))
            .collect::<Vec<_>>()
    };
    v.extend(fixed(&WORLD, World));
    if let Some(e) = easter(year) {
        v.push((World, "Good Friday", e.add_days(-2)));
        v.push((World, "Easter Sunday", e));
    }
    const SUN: usize = 6;
    if let Some(m) = nth_weekday(year, 5, SUN, 2) {
        v.push((World, "Mother's Day", m));
    }
    if let Some(f) = nth_weekday(year, 6, SUN, 3) {
        v.push((World, "Father's Day", f));
    }
    v.extend(fixed(&PSEUDO, Pseudo));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn holidays_2027() {
        let expect = [
            (1, 1),
            (1, 18),
            (2, 15),
            (5, 31),
            (6, 19),
            (7, 4),
            (9, 6),
            (10, 11),
            (11, 11),
            (11, 25),
            (12, 25),
        ];
        let mut found = Vec::new();
        let mut x = d(2027, 1, 1);
        while x.year == 2027 {
            if federal_holiday(x).is_some() {
                found.push((x.month, x.day));
            }
            x = x.add_days(1);
        }
        assert_eq!(found, expect);
        assert_eq!(federal_holiday(d(2027, 11, 25)), Some("Thanksgiving Day"));
    }

    #[test]
    fn world_and_pseudo_holidays() {
        assert_eq!(easter(2027), Some(d(2027, 3, 28)));
        assert_eq!(easter(2026), Some(d(2026, 4, 5)));
        assert_eq!(easter(2000), Some(d(2000, 4, 23)));
        assert_eq!(easter(2038), Some(d(2038, 4, 25)));
        let all = holidays_in(2027);
        let find = |n: &str| all.iter().find(|h| h.1 == n).map(|h| (h.0, h.2));
        assert_eq!(
            find("Good Friday"),
            Some((HolidayGroup::World, d(2027, 3, 26)))
        );
        assert_eq!(
            find("Mother's Day"),
            Some((HolidayGroup::World, d(2027, 5, 9)))
        );
        assert_eq!(
            find("Father's Day"),
            Some((HolidayGroup::World, d(2027, 6, 20)))
        );
        assert_eq!(
            find("Juneteenth"),
            Some((HolidayGroup::Federal, d(2027, 6, 19)))
        );
        assert_eq!(find("Pi Day"), Some((HolidayGroup::Pseudo, d(2027, 3, 14))));
        // Names are keys: no two holidays share one.
        let mut names: Vec<&str> = all.iter().map(|h| h.1).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        assert_eq!(all.len(), 11 + 14 + 6);
        // The last year ends (dates stop at 9999-12-31).
        assert!(!holidays_in(9999).is_empty());
    }

    #[test]
    fn rules_by_year() {
        assert_eq!(federal_holiday(d(2020, 6, 19)), None);
        assert!(federal_holiday(d(1985, 1, 21)).is_none());
        assert!(federal_holiday(d(2026, 5, 25)).is_some()); // Memorial Day 2026
        assert!(federal_holiday(d(2026, 11, 26)).is_some()); // Thanksgiving 2026
    }
}
