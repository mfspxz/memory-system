//! The donor's `when.py`, ported line-faithfully: the user's
//! own time words ("back in March", "last summer", "two months
//! ago") turned into the span of days they point at, in code —
//! never by a model, never from the wall clock (`today` is a
//! caller-supplied date, so a benchmark replays a scenario's
//! own day).
//!
//! Rules (donor docstring, preserved):
//! * A month or season by name is the most recent one that has
//!   ENDED; one still running is last year's ("this March" is
//!   the current year's, or nothing if still ahead).
//! * Seasons are northern-hemisphere (spring Mar–May, summer
//!   Jun–Aug, autumn Sep–Nov, winter Dec–Feb; winter 2025 is
//!   Dec 2024 – Feb 2025).
//! * early / mid / late (or "the end of") narrow a span to its
//!   first, middle or last third.
//! * "N days/weeks ago" is that day ±1 / ±3 days; "N months
//!   ago" ±15 days; "N years ago" ±91 days. "a few" is 3,
//!   "a couple of" is 2.
//! * A span that reaches today is NOW: `Span::point` returns
//!   `None` for it.
//! * Anything unrecognized resolves to `None`.
//!
//! The donor's acceptance cases (backend/tests/
//! test_memory_when.py) are this module's unit tests.

use crate::date::{month_len, month_span, shift_month, Date};

/// Where in the span to ask "as things stood then" (the
/// donor's `PICK`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Mid,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: Date,
    pub end: Date,
}

impl Span {
    /// The day to search as of, or `None` when the span
    /// reaches today.
    pub fn point(&self, today: Date, pick: Pick) -> Option<Date> {
        if self.end >= today {
            return None;
        }
        if pick == Pick::End {
            return Some(self.end);
        }
        // The middle of a calendar month, by convention, is
        // its 15th.
        if self.start.d == 1
            && self.start.m == self.end.m
            && self.start.y == self.end.y
            && self.end.add_days(1).map(|d| d.d) == Some(1)
        {
            return Date::new(self.start.y, self.start.m, 15);
        }
        let half = (self.end.days() - self.start.days()) / 2;
        self.start.add_days(half)
    }

    pub fn third(&self, which: usize) -> Option<Span> {
        let n = self.end.days() - self.start.days() + 1;
        Some(Span {
            start: self.start.add_days(n * which as i64 / 3)?,
            end: self.start.add_days(n * (which as i64 + 1) / 3 - 1)?,
        })
    }
}

fn day(y: i32, m: u32, d: u32) -> Option<Span> {
    let dt = Date::new(y, m, d)?;
    Some(Span { start: dt, end: dt })
}

fn month(y: i32, m: u32) -> Option<Span> {
    let (start, end) = month_span(y, m)?;
    Some(Span { start, end })
}

/// The span of `n` consecutive months starting at (y, m).
fn months_from(y: i32, m: u32, n: i64) -> Option<Span> {
    let (sy, sm) = (y, m);
    let (ey, em) = shift_month(y, m, n - 1);
    Some(Span {
        start: Date::new(sy, sm, 1)?,
        end: Date::new(ey, em, month_len(ey, em))?,
    })
}

fn year_span(y: i32) -> Option<Span> {
    Some(Span {
        start: Date::new(y, 1, 1)?,
        end: Date::new(y, 12, 31)?,
    })
}

fn season_start_month(name: &str) -> Option<u32> {
    match name {
        "spring" => Some(3),
        "summer" => Some(6),
        "autumn" | "fall" => Some(9),
        "winter" => Some(12),
        _ => None,
    }
}

fn season(y: i32, name: &str) -> Option<Span> {
    months_from(y, season_start_month(name)?, 3)
}

/// The most recent instance that has ended.
fn latest<F: Fn(i32) -> Option<Span>>(make: F, today: Date) -> Option<Span> {
    let mut y = today.y;
    loop {
        if let Some(span) = make(y) {
            if span.end < today {
                return Some(span);
            }
        }
        y -= 1;
        if y < today.y - 2 {
            return None;
        }
    }
}

/// The instance in the current year; the one still running if
/// it began last year.
fn this<F: Fn(i32) -> Option<Span>>(make: F, today: Date) -> Option<Span> {
    for y in [today.y, today.y - 1] {
        if let Some(span) = make(y) {
            if span.start <= today && (span.start.y == today.y || span.end >= today) {
                return Some(span);
            }
        }
    }
    None
}

fn rel<F: Fn(i32) -> Option<Span>>(word: &str, make: F, today: Date) -> Option<Span> {
    if word == "last" {
        latest(make, today)
    } else {
        this(make, today)
    }
}

fn holiday(new_year: bool, y: i32) -> Option<Span> {
    if new_year {
        Some(Span {
            start: Date::new(y, 12, 31)?,
            end: Date::new(y + 1, 1, 2)?,
        })
    } else {
        Some(Span {
            start: Date::new(y, 12, 24)?,
            end: Date::new(y, 12, 26)?,
        })
    }
}

fn ago(n: i64, unit: &str, today: Date) -> Option<Span> {
    let (anchor, tol) = match unit {
        "day" => (today.add_days(-n)?, 1),
        "week" => (today.add_days(-7 * n)?, 3),
        "month" | "year" => {
            let months = n * if unit == "year" { 12 } else { 1 };
            let (y, m) = shift_month(today.y, today.m, -months);
            let d = today.d.min(month_len(y, m));
            (
                Date::new(y, m, d)?,
                if unit == "year" { 91 } else { 15 },
            )
        }
        _ => return None,
    };
    Some(Span {
        start: anchor.add_days(-tol)?,
        end: anchor.add_days(tol)?,
    })
}

// ── text scanning ───────────────────────────────────────────────────────────

/// One whitespace-delimited word of the normalized text, with
/// its byte offset (the donor's regex match positions, for
/// the early/mid/late prefix read).
struct Word {
    text: String,
    start: usize,
}

fn words(normalized: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut cur: Option<(usize, String)> = None;
    for (i, c) in normalized.char_indices() {
        if c == ' ' {
            if let Some((s, t)) = cur.take() {
                out.push(Word { text: t, start: s });
            }
        } else {
            match &mut cur {
                Some((_, t)) => t.push(c),
                None => cur = Some((i, c.to_string())),
            }
        }
    }
    if let Some((s, t)) = cur.take() {
        out.push(Word { text: t, start: s });
    }
    out
}

/// A word stripped of the punctuation the donor's `\b` treats
/// as boundaries.
fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
}

fn month_of(word: &str) -> Option<u32> {
    match bare(word) {
        "january" | "jan" => Some(1),
        "february" | "feb" => Some(2),
        "march" | "mar" => Some(3),
        "april" | "apr" => Some(4),
        "may" => Some(5),
        "june" | "jun" => Some(6),
        "july" | "jul" => Some(7),
        "august" | "aug" => Some(8),
        "september" | "sept" | "sep" => Some(9),
        "october" | "oct" => Some(10),
        "november" | "nov" => Some(11),
        "december" | "dec" => Some(12),
        _ => None,
    }
}

fn season_of(word: &str) -> Option<&'static str> {
    match bare(word) {
        "spring" => Some("spring"),
        "summer" => Some("summer"),
        "autumn" => Some("autumn"),
        "fall" => Some("fall"),
        "winter" => Some("winter"),
        _ => None,
    }
}

fn year_of(word: &str) -> Option<i32> {
    let w = bare(word);
    if w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit()) && (w.starts_with("19") || w.starts_with("20")) {
        w.parse().ok()
    } else {
        None
    }
}

/// A day-of-month token: 1–2 digits with an optional ordinal
/// suffix ("14", "14th"). A longer digit run is not a day.
fn day_of(word: &str) -> Option<u32> {
    let w = bare(word);
    let digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 2 {
        return None;
    }
    let rest = &w[digits.len()..];
    if !(rest.is_empty() || matches!(rest, "st" | "nd" | "rd" | "th")) {
        return None;
    }
    digits.parse().ok()
}

fn number_of(word: &str) -> Option<i64> {
    let w = bare(word);
    if !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()) {
        return w.parse().ok();
    }
    match w {
        "zero" => Some(0),
        "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "nine" => Some(9),
        "ten" => Some(10),
        "eleven" => Some(11),
        "twelve" => Some(12),
        "a" | "an" => Some(1),
        "few" => Some(3),
        "several" => Some(4),
        _ => None,
    }
}

enum Found {
    No,
    /// A pattern matched textually. The span is `None` when
    /// the matched phrase names no real time (the donor
    /// returns the match with a `None` span and the caller
    /// resolves to nothing — it does NOT fall through to
    /// later patterns).
    Hit(Option<Span>, usize),
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// ISO dates and months are matched on the raw string, as in
/// the donor (they are the first two patterns tried).
fn iso_period(text: &str) -> Found {
    let b = text.as_bytes();
    let digit = |i: usize| i < b.len() && b[i].is_ascii_digit();
    let boundary_before = |i: usize| i == 0 || !is_word_char(text[..i].chars().next_back().unwrap());
    // \d{4}-\d{2}-\d{2}
    let mut i = 0;
    while i + 10 <= b.len() {
        if digit(i) && digit(i + 1) && digit(i + 2) && digit(i + 3)
            && b[i + 4] == b'-'
            && digit(i + 5) && digit(i + 6)
            && b[i + 7] == b'-'
            && digit(i + 8) && digit(i + 9)
            && boundary_before(i)
            && (i + 10 == b.len() || !is_word_char(text[i + 10..].chars().next().unwrap()))
        {
            let y: i32 = text[i..i + 4].parse().unwrap();
            let m: u32 = text[i + 5..i + 7].parse().unwrap();
            let d: u32 = text[i + 8..i + 10].parse().unwrap();
            return Found::Hit(day(y, m, d), i);
        }
        i += 1;
    }
    // \d{4}-\d{2}\b(?!-)
    let mut i = 0;
    while i + 7 <= b.len() {
        if digit(i) && digit(i + 1) && digit(i + 2) && digit(i + 3)
            && b[i + 4] == b'-'
            && digit(i + 5) && digit(i + 6)
            && boundary_before(i)
            && (i + 7 == b.len()
                || (!is_word_char(text[i + 7..].chars().next().unwrap()) && b[i + 7] != b'-'))
        {
            let y: i32 = text[i..i + 4].parse().unwrap();
            let m: u32 = text[i + 5..i + 7].parse().unwrap();
            if (1..=12).contains(&m) {
                return Found::Hit(month(y, m), i);
            }
            // An out-of-range month does not return in the
            // donor; the search continues to later patterns.
            break;
        }
        i += 1;
    }
    Found::No
}

fn period(text: &str, today: Date, bare_ok: bool) -> Found {
    match iso_period(text) {
        Found::No => {}
        hit => return hit,
    }
    let ws = words(text);
    let w = |i: usize| -> &str {
        ws.get(i).map(|x| bare(&x.text)).unwrap_or("")
    };
    let raw = |i: usize| -> &str { ws.get(i).map(|x| x.text.as_str()).unwrap_or("") };

    // Month-day, then day-month (the donor tries each form
    // over the whole text in turn), with optional year.
    for i in 0..ws.len() {
        if let Some(mo) = month_of(raw(i)) {
            if let Some(d) = ws.get(i + 1).and_then(|x| day_of(&x.text)) {
                let y = ws.get(i + 2).and_then(|x| year_of(&x.text));
                let span = match y {
                    Some(y) => day(y, mo, d),
                    None => latest(|yy| day(yy, mo, d), today),
                };
                return Found::Hit(span, ws[i].start);
            }
        }
    }
    for i in 0..ws.len() {
        if let Some(d) = day_of(raw(i)) {
            let mut j = i + 1;
            if w(j) == "of" {
                j += 1;
            }
            if let Some(mo) = ws.get(j).and_then(|x| month_of(&x.text)) {
                let y = ws.get(j + 1).and_then(|x| year_of(&x.text));
                let span = match y {
                    Some(y) => day(y, mo, d),
                    None => latest(|yy| day(yy, mo, d), today),
                };
                return Found::Hit(span, ws[i].start);
            }
        }
    }
    // Month + year.
    for i in 0..ws.len() {
        if let Some(mo) = month_of(raw(i)) {
            if let Some(y) = ws.get(i + 1).and_then(|x| year_of(&x.text)) {
                return Found::Hit(month(y, mo), ws[i].start);
            }
        }
    }
    // Season + year.
    for i in 0..ws.len() {
        if let Some(name) = season_of(raw(i)) {
            let mut j = i + 1;
            if w(j) == "of" {
                j += 1;
            }
            if let Some(y) = ws.get(j).and_then(|x| year_of(&x.text)) {
                let yy = if name == "winter" { y - 1 } else { y };
                return Found::Hit(season(yy, name), ws[i].start);
            }
        }
    }
    // Holidays.
    for i in 0..ws.len() {
        // A possessive rides on the holiday word itself
        // ("New Year's Eve"): compare with "'s" stripped.
        let hw = |j: usize| -> &str {
            let b = w(j);
            b.strip_suffix("'s").unwrap_or(b)
        };
        let (new_year, len) = if hw(i) == "christmas" || hw(i) == "xmas" {
            (false, 1)
        } else if hw(i) == "new" && hw(i + 1) == "year" {
            (true, 2)
        } else {
            continue;
        };
        let rel_word = if i > 0 && (w(i - 1) == "last" || w(i - 1) == "this") {
            Some(w(i - 1))
        } else {
            None
        };
        let mut j = i + len;
        if w(j) == "eve" || w(j) == "day" {
            j += 1;
        }
        let span = if let Some(y) = ws.get(j).and_then(|x| year_of(&x.text)) {
            holiday(new_year, y - new_year as i32)
        } else if let Some(r) = rel_word {
            rel(r, |yy| holiday(new_year, yy), today)
        } else {
            latest(|yy| holiday(new_year, yy), today)
        };
        let cut = if rel_word.is_some() { ws[i - 1].start } else { ws[i].start };
        return Found::Hit(span, cut);
    }
    // "N units ago" (longest count phrase first, as the
    // donor's alternation is length-sorted).
    for i in 0..ws.len() {
        let (n, len) = if w(i) == "a" && w(i + 1) == "couple" && w(i + 2) == "of" {
            (Some(2), 3)
        } else if w(i) == "couple" && w(i + 1) == "of" {
            (Some(2), 2)
        } else if w(i) == "a" && w(i + 1) == "few" {
            (Some(3), 2)
        } else {
            (number_of(raw(i)), 1)
        };
        if let Some(n) = n {
            let unit_word = w(i + len);
            let unit = unit_word.strip_suffix('s').unwrap_or(unit_word);
            if matches!(unit, "day" | "week" | "month" | "year") && w(i + len + 1) == "ago" {
                return Found::Hit(ago(n, unit, today), ws[i].start);
            }
        }
    }
    // "earlier this year|month".
    for i in 0..ws.len() {
        if w(i) == "earlier" && w(i + 1) == "this" && (w(i + 2) == "year" || w(i + 2) == "month") {
            let unit = w(i + 2);
            let first = if unit == "year" {
                Date::new(today.y, 1, 1)
            } else {
                Date::new(today.y, today.m, 1)
            };
            let span = (|| {
                let first = first?;
                let mut end = month_span(today.y, today.m)?.0.add_days(-1)?;
                if unit == "month" || end < first {
                    end = today.add_days(-1)?;
                }
                if end >= first {
                    Some(Span { start: first, end })
                } else {
                    None
                }
            })();
            return Found::Hit(span, ws[i].start);
        }
    }
    // "(last|this) (week|month|year)".
    for i in 0..ws.len() {
        if (w(i) == "last" || w(i) == "this") && matches!(w(i + 1), "week" | "month" | "year") {
            let (word, unit) = (w(i), w(i + 1));
            let span = match unit {
                "year" => year_span(today.y - (word == "last") as i32),
                "month" => {
                    let (y, m) = shift_month(today.y, today.m, if word == "last" { -1 } else { 0 });
                    month(y, m)
                }
                _ => (|| {
                    let back = today.weekday_mon0() + if word == "last" { 7 } else { 0 };
                    let monday = today.add_days(-back)?;
                    Some(Span {
                        start: monday,
                        end: monday.add_days(6)?,
                    })
                })(),
            };
            return Found::Hit(span, ws[i].start);
        }
    }
    // "(last|this) season", "(last|this) month".
    for i in 0..ws.len() {
        if w(i) == "last" || w(i) == "this" {
            if let Some(name) = season_of(raw(i + 1)) {
                return Found::Hit(rel(w(i), |yy| season(yy, name), today), ws[i].start);
            }
            if let Some(mo) = month_of(raw(i + 1)) {
                return Found::Hit(rel(w(i), |yy| month(yy, mo), today), ws[i].start);
            }
        }
    }
    // "yesterday".
    for i in 0..ws.len() {
        if w(i) == "yesterday" {
            let y = today.add_days(-1);
            return Found::Hit(y.map(|d| Span { start: d, end: d }), ws[i].start);
        }
    }
    // "back in (the)? season".
    for i in 0..ws.len() {
        if w(i) == "back" && w(i + 1) == "in" {
            let mut j = i + 2;
            if w(j) == "the" {
                j += 1;
            }
            if let Some(name) = ws.get(j).and_then(|x| season_of(&x.text)) {
                return Found::Hit(latest(|yy| season(yy, name), today), ws[i].start);
            }
        }
    }
    // Licensed month, then licensed year (the donor searches
    // each over the whole text in turn): a bare month or year
    // counts only behind a licence ("in March", "early
    // March", "the end of March") — or anywhere when
    // `bare_ok` (the whole text is a `when` argument, not a
    // question).
    for i in 0..ws.len() {
        // Hyphenated "mid-March": one whitespace word carrying
        // its own licence; the cut sits at the month part, so
        // the prefix still reads "mid-" for the third pass.
        let word = raw(i);
        let hyphen_month = if word.contains('-') {
            word.split('-').last().and_then(month_of)
        } else {
            None
        };
        if let Some(mo) = month_of(word).or(hyphen_month) {
            let lic = licence_before(&ws, i, hyphen_month.is_some());
            if bare_ok || lic {
                let cut = if hyphen_month.is_some() {
                    ws[i].start + word.len() - word.split('-').last().map(|p| p.len()).unwrap_or(0)
                } else {
                    ws[i].start
                };
                return Found::Hit(latest(|yy| month(yy, mo), today), cut);
            }
        }
    }
    for i in 0..ws.len() {
        if let Some(y) = year_of(raw(i)) {
            let lic = licence_before(&ws, i, false);
            if bare_ok || lic {
                return Found::Hit(year_span(y), ws[i].start);
            }
        }
    }
    // Present words.
    for i in 0..ws.len() {
        let now_phrase = matches!(w(i), "nowadays" | "currently" | "today" | "now")
            || (w(i) == "right" && w(i + 1) == "now")
            || (w(i) == "these" && w(i + 1) == "days")
            || (w(i) == "at" && w(i + 1) == "the" && w(i + 2) == "moment")
            || (w(i) == "at" && w(i + 1) == "present");
        if now_phrase {
            return Found::Hit(
                Some(Span {
                    start: today,
                    end: today,
                }),
                ws[i].start,
            );
        }
    }
    Found::No
}

/// Was there a licence phrase immediately before word `i`?
/// The donor's `_LICENCE`: (in|during|around|as of|throughout)
/// (the)? | (early|mid|late) | (the)? (end|start|beginning|
/// middle) of (the)?.
fn licence_before(ws: &[Word], i: usize, hyphenated: bool) -> bool {
    if hyphenated {
        return true; // "mid-March": the licence is inside the word
    }
    let w = |j: isize| -> &str {
        if j < 0 {
            ""
        } else {
            ws.get(j as usize).map(|x| bare(&x.text)).unwrap_or("")
        }
    };
    let i = i as isize;
    let prev = w(i - 1);
    if matches!(prev, "early" | "mid" | "late") {
        return true;
    }
    // (in|during|around|throughout) (the)?
    let head = if prev == "the" { w(i - 2) } else { prev };
    if matches!(head, "in" | "during" | "around" | "throughout") {
        return true;
    }
    // as of (the)?
    if (prev == "the" && w(i - 2) == "of" && w(i - 3) == "as")
        || (prev == "of" && w(i - 2) == "as")
    {
        return true;
    }
    // (the)? (end|start|beginning|middle) of (the)?
    let of_idx = if prev == "the" { i - 2 } else { i - 1 };
    if w(of_idx) == "of" {
        let kw = w(of_idx - 1);
        if matches!(kw, "end" | "start" | "beginning" | "middle") {
            return true;
        }
    }
    false
}

/// The early/mid/late read on the text before a phrase: the
/// donor's `_THIRD`, a suffix search (not anchored at the
/// start of the prefix — "…swimming toward the end of July"
/// narrows). Returns the third index (0, 1, 2).
fn third_of(prefix: &str) -> Option<usize> {
    let ws = words(prefix);
    let mut toks: Vec<&str> = ws.iter().map(|x| bare(&x.text).trim_end_matches('-')).collect();
    // Trailing (in)? (the)? after the third phrase.
    if toks.last() == Some(&"the") {
        toks.pop();
    }
    if toks.last() == Some(&"in") {
        toks.pop();
    }
    let n = toks.len();
    if n >= 2 {
        match (toks[n - 2], toks[n - 1]) {
            ("start", "of") | ("beginning", "of") => return Some(0),
            ("middle", "of") => return Some(1),
            ("end", "of") => return Some(2),
            _ => {}
        }
    }
    match toks.last() {
        Some(&"early") => Some(0),
        Some(&"mid") => Some(1),
        Some(&"late") => Some(2),
        _ => None,
    }
}

/// The span a time phrase inside `text` points at, or `None`.
/// Works on a phrase ("last summer") and on a whole question
/// containing one. `bare` lets a lone month or year count —
/// safe when the whole text is a time, not in a question.
pub fn resolve(text: &str, today: Date, bare: bool) -> Option<Span> {
    let normalized: String = text
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if normalized.is_empty() {
        return None;
    }
    let (span, cut) = match period(&normalized, today, bare) {
        Found::No => return None,
        Found::Hit(span, cut) => (span?, cut),
    };
    let mut span = span;
    if let Some(which) = third_of(&normalized[..cut]) {
        if span.end.days() - span.start.days() >= 6 {
            span = span.third(which)?;
        }
    }
    Some(span)
}

/// The donor's `as_of_for` for the query-only path: the words
/// inside the query win; a span that reaches today means
/// "as things stand now" (`None`).
pub fn as_of_for_query(query: &str, today: Date, pick: Pick) -> Option<Date> {
    let span = resolve(query, today, false)?;
    span.point(today, pick)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn span(phrase: &str, today: &str) -> Option<(String, String)> {
        resolve(phrase, d(today), false).map(|s| (s.start.to_string(), s.end.to_string()))
    }

    /// The donor's parametrized resolve cases
    /// (test_memory_when.py), verbatim.
    #[test]
    fn donor_resolve_cases() {
        let cases: &[(&str, &str, &str, &str)] = &[
            ("back in March", "2026-10-03", "2026-03-01", "2026-03-31"),
            ("in March", "2026-02-10", "2025-03-01", "2025-03-31"),
            ("in March", "2026-03-20", "2025-03-01", "2025-03-31"),
            ("in October", "2026-10-01", "2025-10-01", "2025-10-31"),
            ("last March", "2026-10-03", "2026-03-01", "2026-03-31"),
            ("in january", "2026-10-03", "2026-01-01", "2026-01-31"),
            ("last December", "2026-01-10", "2025-12-01", "2025-12-31"),
            ("last December", "2026-12-15", "2025-12-01", "2025-12-31"),
            ("this March", "2026-10-03", "2026-03-01", "2026-03-31"),
            ("last summer", "2026-10-03", "2026-06-01", "2026-08-31"),
            ("this summer", "2026-10-03", "2026-06-01", "2026-08-31"),
            ("last summer", "2026-07-15", "2025-06-01", "2025-08-31"),
            ("last summer", "2026-01-10", "2025-06-01", "2025-08-31"),
            ("last winter", "2026-10-03", "2025-12-01", "2026-02-28"),
            ("last winter", "2026-01-10", "2024-12-01", "2025-02-28"),
            ("this winter", "2026-01-10", "2025-12-01", "2026-02-28"),
            ("in spring 2025", "2026-10-03", "2025-03-01", "2025-05-31"),
            ("winter 2025", "2026-10-03", "2024-12-01", "2025-02-28"),
            ("back in the summer", "2026-10-03", "2026-06-01", "2026-08-31"),
            ("around Christmas", "2026-10-03", "2025-12-24", "2025-12-26"),
            ("around Christmas", "2026-01-10", "2025-12-24", "2025-12-26"),
            ("last Christmas", "2026-12-30", "2026-12-24", "2026-12-26"),
            ("at New Year", "2026-01-10", "2025-12-31", "2026-01-02"),
            ("Christmas 2023", "2026-10-03", "2023-12-24", "2023-12-26"),
            ("last month", "2026-10-03", "2026-09-01", "2026-09-30"),
            ("last month", "2026-01-05", "2025-12-01", "2025-12-31"),
            ("last year", "2026-10-03", "2025-01-01", "2025-12-31"),
            ("last week", "2026-10-05", "2026-09-28", "2026-10-04"),
            ("yesterday", "2026-03-01", "2026-02-28", "2026-02-28"),
            ("two months ago", "2026-10-03", "2026-07-19", "2026-08-18"),
            ("two months ago", "2026-01-20", "2025-11-05", "2025-12-05"),
            ("2 months ago", "2026-04-30", "2026-02-13", "2026-03-15"),
            ("a few weeks ago", "2026-10-03", "2026-09-09", "2026-09-15"),
            ("a couple of weeks ago", "2026-10-03", "2026-09-16", "2026-09-22"),
            ("3 days ago", "2026-10-03", "2026-09-29", "2026-10-01"),
            ("a year ago", "2026-10-03", "2025-07-04", "2026-01-02"),
            ("earlier this year", "2026-10-03", "2026-01-01", "2026-09-30"),
            ("earlier this year", "2026-01-20", "2026-01-01", "2026-01-19"),
            ("2025-03-14", "2026-10-03", "2025-03-14", "2025-03-14"),
            ("2025-03", "2026-10-03", "2025-03-01", "2025-03-31"),
            ("March 14th", "2026-10-03", "2026-03-14", "2026-03-14"),
            ("14 March 2025", "2026-10-03", "2025-03-14", "2025-03-14"),
            ("29 February", "2026-10-03", "2024-02-29", "2024-02-29"),
            ("in 2024", "2026-10-03", "2024-01-01", "2024-12-31"),
            ("toward the end of July", "2026-10-03", "2026-07-21", "2026-07-31"),
            ("early March", "2026-10-03", "2026-03-01", "2026-03-10"),
            ("mid-March", "2026-10-03", "2026-03-11", "2026-03-20"),
            ("the end of last year", "2026-10-03", "2025-09-01", "2025-12-31"),
        ];
        for (phrase, today, start, end) in cases {
            assert_eq!(
                span(phrase, today),
                Some((start.to_string(), end.to_string())),
                "phrase={phrase:?} today={today}"
            );
        }
    }

    #[test]
    fn donor_negative_cases() {
        for (phrase, today) in [
            ("back then", "2026-10-03"),
            ("a while ago", "2026-10-03"),
            ("", "2026-10-03"),
            ("what do I use", "2026-10-03"),
            ("I may use it", "2026-10-03"),
            ("in the summer", "2026-10-03"),
            ("this summer", "2026-04-01"),
            ("this March", "2026-02-01"),
            ("2025-13-40", "2026-10-03"),
            ("31 February", "2026-10-03"),
            ("99999 years ago", "2026-10-03"),
            ("0000-01", "2026-10-03"),
        ] {
            assert_eq!(span(phrase, today), None, "phrase={phrase:?}");
        }
    }

    #[test]
    fn donor_point_and_bare_cases() {
        let today = d("2026-10-03");
        for phrase in ["these days", "currently", "right now", "this month", "this year", "this week", "today"] {
            let s = resolve(phrase, today, false).expect(phrase);
            assert_eq!(s.point(today, Pick::Mid), None, "phrase={phrase}");
        }
        let s = resolve("back in March", today, false).unwrap();
        assert_eq!(s.point(today, Pick::Mid), Some(d("2026-03-15")));
        assert_eq!(s.point(today, Pick::End), Some(d("2026-03-31")));
        // A lone month counts only in the `when` argument.
        let today = d("2026-10-01");
        assert_eq!(resolve("November", today, false), None);
        assert_eq!(resolve("November", today, true).unwrap().start, d("2025-11-01"));
        assert_eq!(resolve("in the summer", today, true), None);
        // The middle of a month is its 15th.
        let today = d("2026-10-03");
        for phrase in ["in February", "in March", "last month", "in 2025-04"] {
            assert_eq!(resolve(phrase, today, false).unwrap().point(today, Pick::Mid).unwrap().d, 15, "{phrase}");
        }
    }

    #[test]
    fn donor_question_cases() {
        let today = d("2026-09-20");
        assert_eq!(
            as_of_for_query("Where were we living back in October?", today, Pick::Mid),
            Some(d("2025-10-15"))
        );
        assert_eq!(
            as_of_for_query("What phone was I using around Christmas?", today, Pick::Mid),
            Some(d("2025-12-25"))
        );
        assert_eq!(
            as_of_for_query("Which day was I swimming toward the end of July?", today, Pick::Mid),
            Some(d("2026-07-26"))
        );
        assert_eq!(as_of_for_query("What do I use these days?", today, Pick::Mid), None);
        assert_eq!(as_of_for_query("What was November like", today, Pick::Mid), None);
    }
}
