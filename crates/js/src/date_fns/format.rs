use std::{collections::HashMap, sync::LazyLock};

use cargohold_contracts::{Error, Result};
use serde::Deserialize;

use super::{SECOND, fields, get_day_of_year, get_iso_week, get_quarter, week_of, whole};
use crate::{Js, get_date, get_day, get_timezone_offset};

type Names = HashMap<String, Vec<String>>;

#[derive(Deserialize)]
struct Ordinals(Vec<String>, String, HashMap<String, Vec<u16>>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Locale {
    week: [f64; 2],
    dates: [String; 4],
    times: [String; 4],
    both: [String; 4],
    eras: Names,
    quarters: Names,
    months: Names,
    days: Names,
    periods: Names,
    ordinals: Vec<Ordinals>,
    #[serde(default)]
    digits: String,
    #[serde(default)]
    is_french: bool,
}

static LOCALES: LazyLock<HashMap<String, Locale>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("locales.json")).expect("the list of languages is valid")
});

impl Locale {
    fn named(name: impl Js) -> &'static Self {
        let own = LOCALES.get(&name.to_text());
        own.unwrap_or_else(|| &LOCALES["enUS"])
    }

    fn long_pattern(&self, token: &str) -> String {
        let dates = token.len() - token.trim_start_matches('P').len();
        let times = token.len() - dates;
        let own = |patterns: &[String; 4], length: usize| patterns[length.clamp(1, 4) - 1].clone();
        match (dates, times) {
            (0, times) => own(&self.times, times),
            (dates, 0) => own(&self.dates, dates),
            (dates, times) => own(&self.both, dates)
                .replace("{{date}}", &own(&self.dates, dates))
                .replace("{{time}}", &own(&self.times, times)),
        }
    }

    fn ordinal(&self, unit: &str, number: f64) -> String {
        let known = self.ordinals.iter();
        let mut known = known.filter(|Ordinals(units, ..)| units.iter().any(|own| own == unit));
        let Some(Ordinals(_, usual, others)) = known.next() else {
            return number.to_string();
        };
        let place = match unit {
            "year" => number % 100.0,
            _ => number,
        } as u16;
        let mut others = others.iter();
        let form = others.find(|(_, numbers)| numbers.contains(&place));
        let form = form.map_or(usual, |(form, _)| form);
        let number = number.to_string();
        let digits = number.chars().map(|digit| {
            let own = digit.to_digit(10);
            own.and_then(|own| self.digits.chars().nth(own as usize))
                .unwrap_or(digit)
        });
        form.replace("{}", &digits.collect::<String>())
    }
}

fn name(names: &Names, at: f64, width: &str, is_alone: bool) -> String {
    let alone = names.get(&format!("standalone {width}"));
    let own = alone.filter(|_| is_alone).or_else(|| names.get(width));
    let name = own.and_then(|names| names.get(at as usize));
    name.cloned().unwrap_or_default()
}

fn width(length: usize) -> &'static str {
    match length {
        ..=3 => "abbreviated",
        5 => "narrow",
        _ => "wide",
    }
}

fn weekday_width(length: usize) -> &'static str {
    match length {
        6 => "short",
        length => width(length),
    }
}

pub fn first_day(locale: impl Js) -> f64 {
    Locale::named(locale).week[0]
}

pub fn format_iso(date: f64) -> Result<String> {
    check(date)?;
    let [year, month, day, hours, minutes, seconds, _] = fields(date);
    let zone = match get_timezone_offset(date) {
        0.0 => "Z".into(),
        offset => zone(offset, ":"),
    };
    Ok(format!(
        "{}-{:02}-{day:02}T{hours:02}:{minutes:02}:{seconds:02}{zone}",
        padded(year, 4),
        month + 1.0
    ))
}

fn check(date: f64) -> Result<()> {
    match date.is_nan() {
        true => Err(Error::internal("Invalid time value").with_name("RangeError")),
        false => Ok(()),
    }
}

pub fn format(date: f64, pattern: impl Js) -> Result<String> {
    format_in(date, pattern, "enUS")
}

pub fn format_in(date: f64, pattern: impl Js, locale: impl Js) -> Result<String> {
    check(date)?;
    let pattern = &pattern.to_text();
    let locale = Locale::named(locale);
    let mut long = String::new();
    for token in tokens(pattern, true) {
        match token.chars().next() {
            Some('P' | 'p') => long.push_str(&locale.long_pattern(token)),
            _ => long.push_str(token),
        }
    }
    let mut text = String::new();
    let tokens = tokens(&long, false);
    let has_month = tokens.iter().any(|token| matches!(*token, "MMM" | "MMMM"));
    let is_plain = locale.is_french && has_month && get_date(date) != 1.0;
    for token in tokens {
        let token = if is_plain && token == "do" {
            "d"
        } else {
            token
        };
        let first = token.chars().next().unwrap_or_default();
        match first {
            '\'' if token == "''" => text.push('\''),
            '\'' if token.len() > 1 => {
                let inner = &token[1..];
                let inner = inner.strip_suffix('\'').unwrap_or(inner);
                text.push_str(&inner.replace("''", "'"));
            }
            '\'' => {}
            first if first.is_ascii_alphabetic() => {
                text.push_str(&part(date, first, token, locale).ok_or_else(|| {
                    Error::internal(match first {
                        'D' | 'Y' => {
                            let own = token.to_ascii_lowercase();
                            let of = if first == 'Y' { "years" } else { "days of the month" };
                            format!(
                                "Use `{own}` instead of `{token}` (in `{pattern}`) for formatting {of} to the input `{date}`; see: https://github.com/date-fns/date-fns/blob/master/docs/unicodeTokens.md"
                            )
                        }
                        _ => format!(
                            "Format string contains an unescaped latin alphabet character `{first}`"
                        ),
                    })
                    .with_name("RangeError")
                })?);
            }
            _ => text.push_str(token),
        }
    }
    Ok(text)
}

fn tokens(pattern: &str, is_long: bool) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut rest = pattern;
    while let Some(first) = rest.chars().next() {
        let run = |letter: char, from: usize| {
            let text = &rest[from..];
            from + (text.len() - text.trim_start_matches(letter).len())
        };
        let next = rest[first.len_utf8()..].chars().next();
        let length = match first {
            '\'' => quoted(rest),
            'P' if is_long => run('p', run('P', 0)),
            'p' if is_long => run('p', 0),
            _ if is_long => first.len_utf8(),
            _ if next == Some('o') && "yYQqMLwIdDecihHKkms".contains(first) => 2,
            _ if first.is_ascii_alphanumeric() || first == '_' => run(first, 0),
            _ => first.len_utf8(),
        };
        let (token, others) = rest.split_at(length);
        if !matches!(first, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
            tokens.push(token);
        }
        rest = others;
    }
    tokens
}

fn quoted(text: &str) -> usize {
    let inner = &text[1..];
    if inner.starts_with('\'') && !inner[1..].starts_with('\'') {
        return 2;
    }
    let mut at = 0;
    while let Some(found) = inner[at..].find('\'') {
        at += found;
        if !inner[at + 1..].starts_with('\'') {
            return at + 2;
        }
        at += 2;
    }
    text.len()
}

fn part(date: f64, first: char, token: &str, locale: &Locale) -> Option<String> {
    let [year, month, day, hours, minutes, seconds, milliseconds] = fields(date);
    let (length, is_ordinal) = match token.len() {
        2 if token.ends_with('o') => (1, true),
        length => (length, false),
    };
    let number = |unit: &str, number: f64| match is_ordinal {
        true => locale.ordinal(unit, number),
        false => padded(number, length),
    };
    let positive = |year: f64| if year > 0.0 { year } else { 1.0 - year };
    let weekday =
        |is_alone: bool| name(&locale.days, get_day(date), weekday_width(length), is_alone);
    let local_day = (get_day(date) - locale.week[0] + 7.0) % 7.0 + 1.0;
    let offset = get_timezone_offset(date);
    Some(match first {
        'G' => {
            let is_after = f64::from(u8::from(year > 0.0));
            name(&locale.eras, is_after, width(length), false)
        }
        'y' if token == "yy" => padded(positive(year) % 100.0, 2),
        'y' => number("year", positive(year)),
        'Y' if matches!(length, 2 | 4) => return None,
        'Y' => number("year", positive(own_week(date, locale).1)),
        'R' => padded(week_of(date, 1.0, 4.0).1, length),
        'u' => padded(year, length),
        'Q' | 'q' if is_ordinal || length < 3 => number("quarter", get_quarter(date)),
        'Q' | 'q' => {
            let quarter = get_quarter(date) - 1.0;
            name(&locale.quarters, quarter, width(length), first == 'q')
        }
        'M' | 'L' if is_ordinal || length < 3 => number("month", month + 1.0),
        'M' | 'L' => name(&locale.months, month, width(length), first == 'L'),
        'w' => number("week", own_week(date, locale).0),
        'I' => number("week", get_iso_week(date)),
        'd' => number("date", day),
        'D' if !is_ordinal && length < 3 => return None,
        'D' => number("dayOfYear", get_day_of_year(date)),
        'E' => weekday(false),
        'e' | 'c' if is_ordinal || length < 3 => number("day", local_day),
        'i' if is_ordinal || length < 3 => number("day", (get_day(date) + 6.0) % 7.0 + 1.0),
        'e' | 'c' | 'i' => weekday(first == 'c'),
        'a' | 'b' | 'B' => {
            let at = period(hours, first);
            let text = name(&locale.periods, at, width(length), false);
            match length {
                3 if first != 'B' => text.to_lowercase(),
                _ => text,
            }
        }
        'h' => number("hour", (hours + 11.0) % 12.0 + 1.0),
        'H' => number("hour", hours),
        'K' => number("hour", hours % 12.0),
        'k' => number("hour", (hours + 23.0) % 24.0 + 1.0),
        'm' => number("minute", minutes),
        's' => number("second", seconds),
        'S' => {
            let digits = 10f64.powi(length as i32 - 3);
            padded((milliseconds * digits).trunc(), length)
        }
        'X' if offset == 0.0 => "Z".into(),
        'X' | 'x' if length == 1 && offset % 60.0 == 0.0 => zone(offset, "")[..3].into(),
        'X' | 'x' if matches!(length, 1 | 2 | 4) => zone(offset, ""),
        'X' | 'x' => zone(offset, ":"),
        'O' | 'z' if length > 3 => format!("GMT{}", zone(offset, ":")),
        'O' | 'z' => {
            let sign = if offset > 0.0 { '-' } else { '+' };
            let (hours, minutes) = ((offset.abs() / 60.0).trunc(), offset.abs() % 60.0);
            match minutes == 0.0 {
                true => format!("GMT{sign}{hours}"),
                false => format!("GMT{sign}{hours}:{minutes:02}"),
            }
        }
        't' => padded(whole(date / SECOND), length),
        'T' => padded(date, length),
        _ => return None,
    })
}

fn period(hours: f64, kind: char) -> f64 {
    match (kind, hours as i64) {
        ('b', 0) => 2.0,
        ('b', 12) => 3.0,
        ('B', 17..) => 6.0,
        ('B', 12..) => 5.0,
        ('B', 4..) => 4.0,
        ('B', _) => 7.0,
        (_, 12..) => 1.0,
        _ => 0.0,
    }
}

fn own_week(date: f64, locale: &Locale) -> (f64, f64) {
    week_of(date, locale.week[0], locale.week[1])
}

fn zone(offset: f64, between: &str) -> String {
    let sign = if offset > 0.0 { '-' } else { '+' };
    let (hours, minutes) = ((offset.abs() / 60.0).trunc(), offset.abs() % 60.0);
    format!("{sign}{hours:02}{between}{minutes:02}")
}

fn padded(number: f64, length: usize) -> String {
    let sign = if number < 0.0 { "-" } else { "" };
    format!("{sign}{:0>length$}", number.abs())
}
