//! A calendar date with civil arithmetic (Howard Hinnant's
//! days-from-civil), the only date type the read pipeline uses.
//! The store never reads a wall clock: every date enters as a
//! caller-supplied `YYYY-MM-DD` string or a day count.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn month_len(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

impl Date {
    /// Validated constructor. Years outside 1..=9999 are refused
    /// (the donor's `datetime.date` range; phrases that would
    /// leave it resolve to nothing, as in the donor).
    pub fn new(y: i32, m: u32, d: u32) -> Option<Date> {
        if !(1..=9999).contains(&y) || !(1..=12).contains(&m) {
            return None;
        }
        if d < 1 || d > month_len(y, m) {
            return None;
        }
        Some(Date { y, m, d })
    }

    /// Days since 1970-01-01 (civil-from-days inverse).
    pub fn days(self) -> i64 {
        let y = if self.m <= 2 { self.y - 1 } else { self.y } as i64;
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400; // [0, 399]
        let mp = if self.m > 2 { self.m - 3 } else { self.m + 9 } as i64; // [0,11]
        let doy = (153 * mp + 2) / 5 + self.d as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    pub fn from_days(z: i64) -> Option<Date> {
        let z = z + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097; // [0, 146096]
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
        let mp = (5 * doy + 2) / 153; // [0, 11]
        let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
        let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
        Date::new((if m <= 2 { y + 1 } else { y }) as i32, m as u32, d as u32)
    }

    pub fn add_days(self, n: i64) -> Option<Date> {
        Date::from_days(self.days() + n)
    }

    /// Weekday, Monday = 0 .. Sunday = 6 (the donor's
    /// `date.weekday()`).
    pub fn weekday_mon0(self) -> i64 {
        (self.days() + 3).rem_euclid(7)
    }

    /// Epoch milliseconds at the start of this day (UTC).
    pub fn to_ms(self) -> i64 {
        self.days() * 86_400_000
    }

    /// Strict `YYYY-MM-DD` parse.
    pub fn parse(s: &str) -> Option<Date> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let num = |lo: usize, hi: usize| -> Option<i64> {
            let mut v: i64 = 0;
            for &c in &b[lo..hi] {
                if !c.is_ascii_digit() {
                    return None;
                }
                v = v * 10 + (c - b'0') as i64;
            }
            Some(v)
        };
        Date::new(num(0, 4)? as i32, num(5, 7)? as u32, num(8, 10)? as u32)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

/// The first day of the month `n` months after `(y, m)`
/// (the donor's `_months_from` helper shape).
pub fn month_span(y: i32, m: u32) -> Option<(Date, Date)> {
    let first = Date::new(y, m, 1)?;
    let last = Date::new(y, m, month_len(y, m))?;
    Some((first, last))
}

/// Shift a (year, month) pair by `n` months.
pub fn shift_month(y: i32, m: u32, n: i64) -> (i32, u32) {
    let total = y as i64 * 12 + (m as i64 - 1) + n;
    let (yy, mm) = (total.div_euclid(12), total.rem_euclid(12));
    (yy as i32, (mm + 1) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip_and_known_days() {
        assert_eq!(Date::new(1970, 1, 1).unwrap().days(), 0);
        assert_eq!(Date::new(2026, 10, 3).unwrap().days(), 20729);
        for s in ["2024-02-29", "2025-12-31", "1999-01-01", "2026-03-01"] {
            let d = Date::parse(s).unwrap();
            assert_eq!(Date::from_days(d.days()).unwrap(), d);
            assert_eq!(d.to_string(), s);
        }
        assert!(Date::new(2025, 2, 29).is_none());
        assert!(Date::new(10000, 1, 1).is_none());
        // 2026-10-05 was a Monday.
        assert_eq!(Date::parse("2026-10-05").unwrap().weekday_mon0(), 0);
        assert_eq!(Date::parse("2026-10-03").unwrap().weekday_mon0(), 5);
    }
}
