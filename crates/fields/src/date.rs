use std::ops::RangeInclusive;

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
    let mut reader = Reader {
        tokens: tokens(text),
        ..Reader::default()
    };
    if !reader.read_iso()? {
        reader.read_loose()?;
    }
    let milliseconds = reader.milliseconds()?;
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Token {
    Number {
        value: i64,
        length: usize,
    },
    Symbol(char),
    Month(i64),
    HalfOfDay(i64),
    Zone {
        hours: i64,
        length: usize,
    },
    T,
    Word,
    Space,
    Other,
    #[default]
    End,
}

impl Token {
    fn number(self, digits: usize) -> Option<i64> {
        match self {
            Self::Number { value, length } if length == digits => Some(value),
            _ => None,
        }
    }

    fn sign(self) -> Option<i64> {
        match self {
            Self::Symbol('+') => Some(1),
            Self::Symbol('-') => Some(-1),
            _ => None,
        }
    }

    fn fraction(self) -> Option<i64> {
        let Self::Number { value, length } = self else {
            return None;
        };
        Some(match length {
            1 => value * 100,
            2 => value * 10,
            _ => value / 10_i64.pow(length.min(9) as u32 - 3),
        })
    }
}

fn is_space(letter: char) -> bool {
    let is_other = matches!(letter, '\u{85}' | '\u{2028}' | '\u{2029}');
    letter.is_whitespace() && !is_other || letter == '\u{feff}'
}

fn is_letter(letter: char) -> bool {
    letter >= 'A' && !is_space(letter)
}

fn number(digits: &str) -> Token {
    let significant = digits.trim_start_matches('0');
    let significant = &significant[..significant.len().min(9)];
    Token::Number {
        value: significant.parse().unwrap_or(0),
        length: digits.len(),
    }
}

fn word(word: &str) -> Token {
    let word = word.to_ascii_lowercase();
    if let Some(index) = MONTHS.iter().position(|month| word.starts_with(month)) {
        return Token::Month(index as i64 + 1);
    }
    if let Some((name, hours)) = ZONES.iter().find(|(name, _)| *name == word) {
        return Token::Zone {
            hours: *hours,
            length: name.len(),
        };
    }
    match word.as_str() {
        "am" => Token::HalfOfDay(0),
        "pm" => Token::HalfOfDay(12),
        "t" => Token::T,
        _ => Token::Word,
    }
}

fn in_parentheses(text: &str) -> usize {
    let mut depth = 0;
    let end = text.find(|letter| {
        depth += match letter {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        depth == 0
    });
    end.map_or(text.len(), |end| end + 1)
}

fn tokens(text: &str) -> Vec<Token> {
    let mut rest = text.split('\0').next().unwrap_or_default();
    let mut tokens = Vec::new();
    while let Some(first) = rest.chars().next() {
        let length = |is_part: fn(char) -> bool| {
            rest.find(|letter: char| !is_part(letter))
                .unwrap_or(rest.len())
        };
        let (token, length) = match first {
            '0'..='9' => {
                let length = length(|letter| letter.is_ascii_digit());
                (number(&rest[..length]), length)
            }
            ':' | '-' | '+' | '.' | ')' => (Token::Symbol(first), 1),
            '(' => (Token::Other, in_parentheses(rest)),
            _ if is_letter(first) => {
                let length = length(is_letter);
                (word(&rest[..length]), length)
            }
            _ if is_space(first) => (Token::Space, first.len_utf8()),
            _ => (Token::Other, first.len_utf8()),
        };
        tokens.push(token);
        rest = &rest[length..];
    }
    tokens
}

#[derive(Default)]
struct Reader {
    tokens: Vec<Token>,
    position: usize,
    is_iso: bool,
    date: Vec<i64>,
    month: Option<i64>,
    time: Vec<i64>,
    half_of_day: Option<i64>,
    sign: Option<i64>,
    zone_hour: Option<i64>,
    zone_minute: Option<i64>,
}

impl Reader {
    fn peek(&self) -> Token {
        self.tokens.get(self.position).copied().unwrap_or_default()
    }

    fn next(&mut self) -> Token {
        let token = self.peek();
        self.position += 1;
        token
    }

    fn skip(&mut self, symbol: char) -> bool {
        let is_next = self.peek() == Token::Symbol(symbol);
        self.position += usize::from(is_next);
        is_next
    }

    fn take(&mut self, digits: usize, range: RangeInclusive<i64>) -> Option<i64> {
        let number = self.peek().number(digits);
        let number = number.filter(|number| range.contains(number))?;
        self.position += 1;
        Some(number)
    }

    fn read_iso(&mut self) -> Option<bool> {
        let sign = self.peek().sign();
        self.position += usize::from(sign.is_some());
        let digits = if sign.is_some() { 6 } else { 4 };
        match self.take(digits, 0..=i64::MAX) {
            Some(0) if sign == Some(-1) => return Some(false),
            Some(year) => self.date.push(sign.unwrap_or(1) * year),
            None => return Some(false),
        }
        for most in [12, 31] {
            if !self.skip('-') {
                break;
            }
            match self.take(2, 1..=most) {
                Some(part) => self.date.push(part),
                None => return Some(false),
            }
        }
        match self.peek() {
            Token::T => {
                self.position += 1;
                self.read_iso_time()?;
            }
            Token::End => self.set_zone(0),
            _ => return Some(false),
        }
        self.is_iso = true;
        Some(true)
    }

    fn read_iso_time(&mut self) -> Option<()> {
        let hour = self.take(2, 0..=24)?;
        let most = if hour == 24 { 0 } else { 59 };
        self.time.push(hour);
        if !self.skip(':') {
            return None;
        }
        let minute = self.take(2, 0..=most)?;
        self.time.push(minute);
        if self.skip(':') {
            let second = self.take(2, 0..=most)?;
            self.time.push(second);
            if self.skip('.') {
                let fraction = self.next();
                if hour == 24 && !matches!(fraction, Token::Number { value: 0, .. }) {
                    return None;
                }
                self.time.push(fraction.fraction()?);
            }
        }
        if let Token::Zone { length: 1, .. } = self.peek() {
            self.position += 1;
            self.set_zone(0);
        } else if let Some(sign) = self.peek().sign() {
            self.position += 1;
            self.sign = Some(sign);
            let (hour, minute) = match self.take(4, 0..=2359) {
                Some(both) => (both / 100, both % 100),
                None => {
                    let hour = self.take(2, 0..=23)?;
                    (hour, self.skip(':').then(|| self.take(2, 0..=59))??)
                }
            };
            self.zone_hour = Some(hour);
            self.zone_minute = Some(minute).filter(|minute| *minute < 60);
            self.zone_minute?;
        }
        (self.peek() == Token::End).then_some(())
    }

    fn read_loose(&mut self) -> Option<()> {
        let mut has_number = !self.date.is_empty();
        loop {
            match self.next() {
                Token::End => return Some(()),
                Token::Number { value, .. } => {
                    has_number = true;
                    self.read_number(value)?;
                }
                Token::HalfOfDay(hours) if !self.time.is_empty() => self.half_of_day = Some(hours),
                Token::Month(month) => {
                    self.month = Some(month);
                    self.skip('-');
                }
                Token::Zone { hours, .. } if has_number => self.set_zone(hours),
                Token::HalfOfDay(_) | Token::Zone { .. } | Token::T | Token::Word => {
                    if has_number || matches!(self.peek(), Token::Number { .. }) {
                        return None;
                    }
                }
                Token::Symbol(symbol @ ('+' | '-')) if self.expects_offset() => {
                    self.sign = Token::Symbol(symbol).sign();
                    has_number = true;
                    self.read_offset()?;
                }
                Token::Symbol('+' | '-' | ')') if has_number => return None,
                Token::Symbol(_) | Token::Space | Token::Other => {}
            }
        }
    }

    fn read_number(&mut self, number: i64) -> Option<()> {
        if self.skip(':') {
            if self.skip(':') {
                if !self.time.is_empty() {
                    return None;
                }
                self.time.extend([number, 0]);
            } else {
                self.add_time(number)?;
                self.skip('.');
            }
        } else if self.skip('.') && self.expects_time(number) {
            self.add_time(number)?;
            let fraction = self.next().fraction()?;
            self.finish_time(fraction);
        } else if self.zone_hour.is_some() && self.zone_minute.is_none() && number < 60 {
            self.zone_minute = Some(number);
        } else if self.expects_time(number) {
            self.finish_time(number);
            let is_separated = self.peek().sign().is_some()
                || matches!(
                    self.peek(),
                    Token::End | Token::Space | Token::Zone { length: 1, .. }
                );
            return is_separated.then_some(());
        } else {
            if self.date.len() == 3 {
                return None;
            }
            self.date.push(number);
            self.skip('-');
        }
        Some(())
    }

    fn read_offset(&mut self) -> Option<()> {
        let (number, length) = match self.peek() {
            Token::Number { value, length } => {
                self.position += 1;
                (value, length)
            }
            _ => (0, 0),
        };
        (self.zone_hour, self.zone_minute) = match length {
            _ if self.peek() == Token::Symbol(':') => (Some(number), None),
            1 | 2 => (Some(number), Some(0)),
            3 | 4 => (Some(number / 100), Some(number % 100)),
            _ => return None,
        };
        Some(())
    }

    fn set_zone(&mut self, hours: i64) {
        self.sign = Some(if hours < 0 { -1 } else { 1 });
        self.zone_hour = Some(hours.abs());
        self.zone_minute = Some(0);
    }

    fn expects_offset(&self) -> bool {
        let is_utc = self.zone_hour == Some(0) && self.zone_minute == Some(0);
        is_utc || !self.time.is_empty()
    }

    fn expects_time(&self, number: i64) -> bool {
        match self.time.len() {
            1 | 2 => number < 60,
            3 => number < 1000,
            _ => false,
        }
    }

    fn add_time(&mut self, number: i64) -> Option<()> {
        (self.time.len() < 4).then(|| self.time.push(number))
    }

    fn finish_time(&mut self, number: i64) {
        self.time.push(number);
        self.time.resize(4, 0);
    }

    fn day(&self) -> Option<i64> {
        let is_day = |number: i64| (1..=31).contains(&number);
        let mut date = self.date.clone();
        let count = date.len();
        if count == 0 {
            return None;
        }
        date.resize(3, 1);
        let (year, month, day) = match self.month {
            Some(month) if is_day(date[0]) => (date[1], month, date[0]),
            Some(month) => (date[0], month, date[1]),
            None if self.is_iso || !is_day(date[0]) => (date[0], date[1], date[2]),
            None => (date[2], date[0], date[1]),
        };
        let year = match year {
            0..=49 if !self.is_iso => year + 2000,
            50..=99 if !self.is_iso => year + 1900,
            _ => year,
        };
        let is_valid = year.abs() < 400_000 && (1..=12).contains(&month) && is_day(day);
        is_valid.then(|| days(year, month, day))
    }

    fn milliseconds(&self) -> Option<i64> {
        let mut time = self.time.clone();
        time.resize(4, 0);
        if let Some(hours) = self.half_of_day {
            if time[0] > 12 {
                return None;
            }
            time[0] = time[0] % 12 + hours;
        }
        let is_midnight = time == [24, 0, 0, 0];
        let is_time = time[0] < 24 && time[1] < 60 && time[2] < 60 && time[3] < 1000;
        if !is_time && !is_midnight {
            return None;
        }
        let zone = self.zone_hour.unwrap_or(0) * 3600 + self.zone_minute.unwrap_or(0) * 60;
        let zone = i64::from(i32::try_from(zone as u32).ok()?) * self.sign.unwrap_or(0);
        let seconds = (time[0] * 60 + time[1]) * 60 + time[2] - zone;
        Some(self.day()? * DAY + seconds * 1000 + time[3])
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::js_date_string;

    use super::*;

    #[test]
    fn dates_are_read_like_javascript() {
        for (text, expected) in [
            ("2024", "2024-01-01T00:00:00.000Z"),
            ("2024-02-29\0T10:20", "2024-02-29T00:00:00.000Z"),
            ("1.-5", "2001-01-05T00:00:00.000Z"),
            ("2024-00:20:30", "2024-01-01T00:20:30.000Z"),
            ("2024 10::20", "2024-01-01T10:00:20.000Z"),
            ("Aug 99", "1999-08-01T00:00:00.000Z"),
            ("_ 2024", "2024-01-01T00:00:00.000Z"),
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
            "2024-00",
            "2024é",
            "é2024",
            " 2024-02-29T10:20",
            "2024 10:20:30x",
            "\u{0}2024",
            "[object Object]",
        ] {
            assert_eq!(parse_date(text), None, "{text}");
        }
    }
}
