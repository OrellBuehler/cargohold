use super::{DAY, HOUR, MINUTE, SECOND};
use crate::{
    Js, View, get_utc_date, get_utc_day, get_utc_full_year, get_utc_hours, get_utc_milliseconds,
    get_utc_minutes, get_utc_month, get_utc_seconds, set_full_year, set_hours, set_utc_full_year,
    time_of,
};

pub fn parse_iso(text: impl Js) -> f64 {
    match text.view() {
        View::Text(text) => parsed(&text).unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

fn parsed(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.split(['T', ' ']).collect();
    let (date, time) = match parts[..] {
        [_, _, _, ..] => return None,
        [first, ..] if first.contains(':') => return None,
        [first, ..] if first.contains(['Z', 'z']) => {
            text.split_at(text.find(['Z', 'z', ' ']).unwrap_or(text.len()))
        }
        [first, time] => (first, time),
        [first, ..] => (first, ""),
        [] => return None,
    };
    let day = day_of(date)?;
    let zone = time.find(['Z', '+', '-']);
    let (clock, zone) = time.split_at(zone.unwrap_or(time.len()));
    let clock = match clock {
        "" => 0.0,
        clock => clock_of(clock)?,
    };
    let time = day + clock;
    if zone.is_empty() {
        let [year, month, date] = [
            get_utc_full_year(time),
            get_utc_month(time),
            get_utc_date(time),
        ];
        let clock = [
            get_utc_hours(time),
            get_utc_minutes(time),
            get_utc_seconds(time),
            get_utc_milliseconds(time),
        ];
        return Some(set_hours(set_full_year(0.0, [year, month, date]), clock));
    }
    Some(time_of(time + zone_of(zone)?))
}

fn digits(text: &str, count: usize) -> Option<(f64, &str)> {
    let digits = text.get(..count)?;
    let is_number = digits.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| Some((digits.parse().ok()?, &text[count..])))?
}

fn year_of(text: &str) -> Option<(f64, &str)> {
    let (sign, rest, extra) = match text.as_bytes().first()? {
        b'+' => (1.0, &text[1..], 2),
        b'-' => (-1.0, &text[1..], 2),
        _ => (1.0, text, 0),
    };
    if let Some((year, rest)) = digits(rest, 4 + extra) {
        return Some((sign * year, rest));
    }
    let (century, rest) = digits(rest, 2 + extra)?;
    rest.is_empty().then_some((sign * century * 100.0, rest))
}

fn day_of(text: &str) -> Option<f64> {
    let (year, rest) = year_of(text)?;
    let rest = rest.strip_prefix('-').unwrap_or(rest);
    let is_leap = year % 400.0 == 0.0 || (year % 4.0 == 0.0 && year % 100.0 != 0.0);
    let start = |month: f64, day: f64| {
        let start = set_utc_full_year(0.0, [year, month, day]);
        (!start.is_nan()).then_some(start)
    };
    if let Some(week) = rest.strip_prefix('W') {
        let (week, rest) = digits(week, 2)?;
        let day = match rest.strip_prefix('-').unwrap_or(rest) {
            "" if rest.is_empty() => 1.0,
            rest => digits(rest, 1).filter(|(_, rest)| rest.is_empty())?.0,
        };
        let is_known = (1.0..=53.0).contains(&week) && (1.0..=7.0).contains(&day);
        let fourth = start(0.0, 4.0)?;
        let weekday = (get_utc_day(fourth) + 6.0) % 7.0 + 1.0;
        return is_known.then_some(fourth + ((week - 1.0) * 7.0 + day - weekday) * DAY);
    }
    if rest.len() == 3 {
        let (day, _) = digits(rest, 3)?;
        let last = if is_leap { 366.0 } else { 365.0 };
        return (1.0..=last).contains(&day).then(|| start(0.0, day))?;
    }
    if rest.is_empty() {
        return start(0.0, 1.0);
    }
    let (month, rest) = digits(rest, 2)?;
    let day = match rest.strip_prefix('-').unwrap_or(rest) {
        "" if rest.is_empty() => 1.0,
        rest => digits(rest, 2).filter(|(_, rest)| rest.is_empty())?.0,
    };
    let last = match month as i64 {
        2 if is_leap => 29.0,
        2 => 28.0,
        4 | 6 | 9 | 11 => 30.0,
        1..=12 => 31.0,
        _ => return None,
    };
    (1.0..=last)
        .contains(&day)
        .then(|| start(month - 1.0, day))?
}

fn clock_of(text: &str) -> Option<f64> {
    let mut units = [0.0; 3];
    let mut rest = text;
    for (at, unit) in units.iter_mut().enumerate() {
        if rest.is_empty() && at > 0 {
            break;
        }
        let own = match at {
            0 => rest,
            _ => rest.strip_prefix(':').unwrap_or(rest),
        };
        let (_, after) = digits(own, 2)?;
        let fraction = match after.starts_with(['.', ',']) {
            true => {
                let end = after[1..].find(|letter: char| !letter.is_ascii_digit());
                end.map_or(after.len(), |end| end + 1)
            }
            false => 0,
        };
        let (number, after) = own.split_at(2 + fraction);
        *unit = number.replace(',', ".").parse().ok()?;
        rest = after;
    }
    let [hours, minutes, seconds] = units;
    let is_known = match hours == 24.0 {
        true => minutes == 0.0 && seconds == 0.0,
        false => hours < 25.0 && minutes < 60.0 && seconds < 60.0,
    };
    (rest.is_empty() && is_known).then_some(hours * HOUR + minutes * MINUTE + seconds * SECOND)
}

fn zone_of(text: &str) -> Option<f64> {
    if text == "Z" {
        return Some(0.0);
    }
    let sign = if text.starts_with('+') { -1.0 } else { 1.0 };
    let known = || {
        let (hours, rest) = digits(&text[1..], 2)?;
        let rest = rest.strip_prefix(':').unwrap_or(rest);
        match rest {
            "" => Some((hours, 0.0)),
            rest => {
                let (minutes, rest) = digits(rest, 2)?;
                rest.is_empty().then_some((hours, minutes))
            }
        }
    };
    match known() {
        None => Some(0.0),
        Some((_, minutes)) if minutes > 59.0 => None,
        Some((hours, minutes)) => Some(sign * (hours * HOUR + minutes * MINUTE)),
    }
}
