const DAY: i64 = 86_400_000;
const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const ZONES: [(&str, i64); 12] = [
    ("ut", 0),
    ("utc", 0),
    ("z", 0),
    ("gmt", 0),
    ("cdt", -5),
    ("cst", -6),
    ("edt", -4),
    ("est", -5),
    ("mdt", -6),
    ("mst", -7),
    ("pdt", -7),
    ("pst", -8),
];

pub fn parse_date(text: &str) -> Option<i64> {
    let text = text.split('\0').next()?;
    let milliseconds = parse_iso(text).or_else(|| parse_loose(text))?;
    (milliseconds.abs() <= 100_000_000 * DAY).then_some(milliseconds)
}

fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn milliseconds(date: [i64; 3], time: [i64; 4], offset: i64) -> Option<i64> {
    let [year, month, day] = date;
    let [hour, minute, second, fraction] = time;
    let is_midnight = hour == 24 && minute == 0 && second == 0 && fraction == 0;
    let is_valid = year.abs() < 400_000
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && (hour < 24 || is_midnight)
        && minute < 60
        && second < 60;
    is_valid.then(|| {
        days(year, month, day) * DAY
            + ((hour * 60 + minute - offset) * 60 + second) * 1000
            + fraction
    })
}

fn digits(text: &mut &str, count: usize) -> Option<i64> {
    let (number, rest) = text.split_at_checked(count)?;
    let number = number
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| number.parse().ok())??;
    *text = rest;
    Some(number)
}

fn short_number(digits: &str) -> Option<i64> {
    let digits = digits.trim_start_matches('0');
    match digits.len() {
        0 => Some(0),
        1..=9 => digits.parse().ok(),
        _ => None,
    }
}

fn skip(text: &mut &str, symbol: char) -> bool {
    match text.strip_prefix(symbol) {
        Some(rest) => {
            *text = rest;
            true
        }
        None => false,
    }
}

fn fraction(digits: &str) -> i64 {
    digits
        .bytes()
        .chain(*b"00")
        .take(3)
        .fold(0, |sum, digit| sum * 10 + i64::from(digit - b'0'))
}

fn parse_iso(text: &str) -> Option<i64> {
    let mut text = text.trim();
    let year = if skip(&mut text, '-') {
        -digits(&mut text, 6)?
    } else if skip(&mut text, '+') {
        digits(&mut text, 6)?
    } else {
        digits(&mut text, 4)?
    };
    let mut date = [year, 1, 1];
    for part in &mut date[1..] {
        if !skip(&mut text, '-') {
            break;
        }
        *part = digits(&mut text, 2)?;
    }
    let mut time = [0; 4];
    let mut offset = 0;
    if skip(&mut text, 'T') || skip(&mut text, 't') {
        time[0] = digits(&mut text, 2)?;
        if !skip(&mut text, ':') {
            return None;
        }
        time[1] = digits(&mut text, 2)?;
        if skip(&mut text, ':') {
            time[2] = digits(&mut text, 2)?;
            if skip(&mut text, '.') {
                let rest = text.trim_start_matches(|symbol: char| symbol.is_ascii_digit());
                let number = &text[..text.len() - rest.len()];
                if number.is_empty() {
                    return None;
                }
                time[3] = fraction(number);
                text = rest;
            }
        }
        if !(skip(&mut text, 'Z') || skip(&mut text, 'z')) {
            let sign = match text.chars().next() {
                Some('+') => 1,
                Some('-') => -1,
                _ => 0,
            };
            if sign != 0 {
                text = &text[1..];
                let hours = digits(&mut text, 2)?;
                skip(&mut text, ':');
                offset = sign * (hours * 60 + digits(&mut text, 2)?);
            }
        }
    }
    if text.is_empty() {
        milliseconds(date, time, offset)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token<'a> {
    Number(&'a str),
    Word(&'a str),
    Symbol(char),
    Space,
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = text;
    let mut depth = 0;
    while let Some(first) = rest.chars().next() {
        let length = |is_part: fn(char) -> bool| {
            rest.find(|symbol: char| !is_part(symbol))
                .unwrap_or(rest.len())
        };
        let (token, length) = if first.is_ascii_digit() {
            let length = length(|symbol| symbol.is_ascii_digit());
            (Token::Number(&rest[..length]), length)
        } else if first.is_ascii_alphabetic() {
            let length = length(|symbol| symbol.is_ascii_alphabetic());
            (Token::Word(&rest[..length]), length)
        } else if first.is_whitespace() {
            (Token::Space, length(char::is_whitespace))
        } else {
            (Token::Symbol(first), first.len_utf8())
        };
        rest = &rest[length..];
        match token {
            Token::Symbol('(') => depth += 1,
            Token::Symbol(')') if depth > 0 => depth -= 1,
            token if depth == 0 => tokens.push(token),
            _ => {}
        }
    }
    tokens
}

fn parse_loose(text: &str) -> Option<i64> {
    let tokens = tokens(text);
    let mut position = 0;
    let mut date = Vec::new();
    let mut month = None;
    let mut time = Vec::new();
    let mut is_time_done = false;
    let mut afternoon = None;
    let mut zone: Option<i64> = None;
    let mut has_number = false;

    while let Some(token) = tokens.get(position).copied() {
        position += 1;
        let next = tokens.get(position).copied();
        match token {
            Token::Number(digits) => {
                has_number = true;
                let number = short_number(digits)?;
                if next == Some(Token::Symbol(':')) && !is_time_done && time.len() < 2 {
                    position += 1;
                    time.push(number);
                } else if !time.is_empty() && !is_time_done {
                    time.push(number);
                    is_time_done = true;
                    if next == Some(Token::Symbol('.')) {
                        let Some(Token::Number(digits)) = tokens.get(position + 1) else {
                            return None;
                        };
                        position += 2;
                        time.resize(3, 0);
                        time.push(fraction(digits));
                    }
                } else {
                    date.push(number);
                    if next == Some(Token::Symbol('-')) {
                        position += 1;
                    }
                }
            }
            Token::Word(word) => {
                let word = word.to_ascii_lowercase();
                let named = |name: &&str| word.starts_with(*name);
                if let Some(index) = MONTHS.iter().position(named) {
                    month = Some(index as i64 + 1);
                    if next == Some(Token::Symbol('-')) {
                        position += 1;
                    }
                } else if (word == "am" || word == "pm") && !time.is_empty() {
                    afternoon = Some(word == "pm");
                } else if let Some((_, hours)) = ZONES.iter().find(|(name, _)| *name == word)
                    && has_number
                {
                    zone = Some(hours * 60);
                } else if has_number || matches!(next, Some(Token::Number(_))) {
                    return None;
                }
            }
            Token::Symbol(sign @ ('+' | '-')) if zone == Some(0) || !time.is_empty() => {
                let Some(Token::Number(digits)) = next else {
                    return None;
                };
                position += 1;
                let number = short_number(digits)?;
                let minutes = match (digits.len(), tokens.get(position), tokens.get(position + 1)) {
                    (1 | 2, Some(Token::Symbol(':')), Some(Token::Number(minutes))) => {
                        position += 2;
                        number * 60 + short_number(minutes)?
                    }
                    (1 | 2, _, _) => number * 60,
                    (3 | 4, _, _) => number / 100 * 60 + number % 100,
                    _ => return None,
                };
                zone = Some(if sign == '-' { -minutes } else { minutes });
            }
            Token::Symbol('+' | '-' | ')') if has_number => return None,
            Token::Symbol(_) | Token::Space => {}
        }
    }

    if date.is_empty() || date.len() > 3 {
        return None;
    }
    let is_day = |number: i64| (1..=31).contains(&number);
    let count = date.len();
    date.resize(3, 1);
    let (year, month, day) = match month {
        None if !is_day(date[0]) => (date[0], date[1], date[2]),
        None => (date[2], date[0], date[1]),
        Some(month) if count == 1 => (1, month, date[0]),
        Some(month) if !is_day(date[0]) => (date[0], month, date[1]),
        Some(month) => (date[1], month, date[0]),
    };
    let year = match year {
        0..=49 => year + 2000,
        50..=99 => year + 1900,
        _ => year,
    };
    time.resize(4, 0);
    if let Some(is_afternoon) = afternoon {
        if !(1..=12).contains(&time[0]) {
            return None;
        }
        time[0] = time[0] % 12 + if is_afternoon { 12 } else { 0 };
    }
    let time = [time[0], time[1], time[2], time[3]];
    milliseconds([year, month, day], time, zone.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::js_date_string;

    use super::*;

    #[test]
    fn dates_are_read_like_javascript() {
        for (text, expected) in [
            ("2024", "2024-01-01T00:00:00.000Z"),
            ("2024-02", "2024-02-01T00:00:00.000Z"),
            ("2024-02-29", "2024-02-29T00:00:00.000Z"),
            ("2023-02-31", "2023-03-03T00:00:00.000Z"),
            ("2024-02-29T10:20", "2024-02-29T10:20:00.000Z"),
            ("2024-02-29T10:20:30.5Z", "2024-02-29T10:20:30.500Z"),
            (
                "2024-02-29T10:20:30.123456+02:00",
                "2024-02-29T08:20:30.123Z",
            ),
            ("2024-02-29T10:20:30+0200", "2024-02-29T08:20:30.000Z"),
            ("2024-02-29T24:00:00Z", "2024-03-01T00:00:00.000Z"),
            ("-000001-01-01T00:00:00Z", "-000001-01-01T00:00:00.000Z"),
            ("+010000-01-01T00:00:00Z", "+010000-01-01T00:00:00.000Z"),
            ("2024-02-29 10:20:30", "2024-02-29T10:20:30.000Z"),
            ("2024-2-9", "2024-02-09T00:00:00.000Z"),
            ("2024/02/29", "2024-02-29T00:00:00.000Z"),
            ("12/25/2026", "2026-12-25T00:00:00.000Z"),
            ("12/25/26 5:07 pm", "2026-12-25T17:07:00.000Z"),
            ("Dec 25, 2026", "2026-12-25T00:00:00.000Z"),
            (
                "25 December 2026 10:00 GMT+0100",
                "2026-12-25T09:00:00.000Z",
            ),
            ("Wed, 09 Aug 1995 00:00:00 GMT", "1995-08-09T00:00:00.000Z"),
            (
                "Fri Dec 25 2026 16:00:00 GMT+0100 (Central European Standard Time)",
                "2026-12-25T15:00:00.000Z",
            ),
            ("Aug 9, 1995 10:00 PST", "1995-08-09T18:00:00.000Z"),
            ("Dec 25", "2001-12-25T00:00:00.000Z"),
            ("5", "2001-05-01T00:00:00.000Z"),
            ("2024-02-29\0T10:20:30.000Z", "2024-02-29T00:00:00.000Z"),
        ] {
            let date = parse_date(text).map(js_date_string);
            assert_eq!(date.as_deref(), Some(expected), "{text}");
        }
        for text in [
            "",
            "tomorrow",
            "2024-13-01",
            "2024-02-29T",
            "2024-02-29T25:00",
            "2024-02-29T10",
            "2024-02-29T10:20:30 Z",
            "20240229",
            "99999999999999999999 1 1",
            "1 1 999999999",
            "2024-01-01 10:00 +999999999:999999999",
            "10:20",
            "13/1/2020",
            "1700000000000",
            "2024-02-29 later",
            "[object Object]",
        ] {
            assert_eq!(parse_date(text), None, "{text}");
        }
    }
}
