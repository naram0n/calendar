//! United States federal holidays (actual dates, not the observed weekday).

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
    fn rules_by_year() {
        assert_eq!(federal_holiday(d(2020, 6, 19)), None);
        assert!(federal_holiday(d(1985, 1, 21)).is_none());
        assert!(federal_holiday(d(2026, 5, 25)).is_some()); // Memorial Day 2026
        assert!(federal_holiday(d(2026, 11, 26)).is_some()); // Thanksgiving 2026
    }
}
