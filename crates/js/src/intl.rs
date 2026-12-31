use std::{collections::HashMap, sync::LazyLock};

use cargohold_contracts::{Error, Result, Value, js_number_to_string};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    Js,
    date::{fields, get_utc_day, offset_in},
    pattern,
    view::View,
};

const USUAL_LOCALE: &str = "en-US";
const DATE_COUNT: usize = 135;
const WEEKDAY_TIMES: usize = 14;
const THAI_ERA: &str = "พ.ศ.";
const KEPT_DATES: &str = "[[DateTimeFormat]]";
const KEPT_NUMBERS: &str = "[[NumberFormat]]";

#[derive(Deserialize)]
struct Data {
    currencies: HashMap<String, (String, String, usize)>,
    names: Vec<Vec<Option<String>>>,
    patterns: Vec<String>,
    lists: Vec<Vec<usize>>,
    symbols: Vec<HashMap<String, String>>,
    dates: Vec<Dates>,
    locales: HashMap<String, Locale>,
}

#[derive(Deserialize)]
struct Dates {
    cycles: [String; 3],
    dates: usize,
    joins: [usize; 4],
    months: Vec<usize>,
    periods: Vec<usize>,
    styles: usize,
    times: usize,
    weekdays: Vec<usize>,
    #[serde(default)]
    years: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Locale {
    currency: Digits,
    dates: Option<usize>,
    decimal: Digits,
    digits: Option<String>,
    #[serde(default)]
    has_english_euros: bool,
    nan: String,
    narrow: usize,
    percent: Digits,
    signs: [usize; 2],
    symbols: usize,
}

#[derive(Deserialize)]
struct Digits(usize, usize, String, String, usize, usize, usize);

static DATA: LazyLock<Data> = LazyLock::new(|| {
    serde_json::from_str(include_str!("intl/locales.json")).expect("the list of locales is valid")
});

fn found(tag: &str) -> Option<&'static Locale> {
    let mut tag = tag.split("-u-").next().unwrap_or_default();
    loop {
        let known = DATA.locales.iter();
        let mut known = known.filter(|(own, _)| own.eq_ignore_ascii_case(tag));
        if let Some((_, locale)) = known.next() {
            return Some(locale);
        }
        (tag, _) = tag.rsplit_once('-')?;
    }
}

pub fn is_known_locale(tag: &str) -> bool {
    !tag.contains("-u-") && found(tag).is_some()
}

pub fn has_known_dates(tag: &str) -> bool {
    !tag.contains("-u-") && found(tag).is_some_and(|locale| locale.dates.is_some())
}

pub fn is_known_currency(code: &str) -> bool {
    DATA.currencies.contains_key(code)
}

pub fn is_known_time_zone(name: &str) -> bool {
    TimeZone::get(name).is_ok()
}

impl Locale {
    fn named(tag: &impl Js) -> &'static Self {
        let own = found(&tag.to_text());
        own.unwrap_or_else(|| &DATA.locales["en"])
    }

    fn written(&self, digits: String) -> String {
        let Some(own) = &self.digits else {
            return digits;
        };
        let letters = digits.chars().map(|letter| {
            let digit = letter.to_digit(10);
            let digit = digit.and_then(|digit| own.chars().nth(digit as usize));
            digit.unwrap_or(letter)
        });
        letters.collect()
    }

    fn symbol(&self, code: &str, display: Display) -> String {
        let known = DATA.currencies.get(code);
        let (list, usual) = match display {
            Display::Code => return code.into(),
            Display::Narrow => (self.narrow, known.map(|(_, narrow, _)| narrow)),
            Display::Symbol => (self.symbols, known.map(|(symbol, ..)| symbol)),
        };
        let own = DATA.symbols[list].get(code).or(usual);
        own.cloned().unwrap_or_else(|| code.into())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
enum Display {
    Code,
    Narrow,
    Symbol,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
enum Unit {
    Currency,
    Decimal,
    Percent,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct NumberFormat {
    locale: String,
    unit: Unit,
    currency: String,
    display: Display,
    least: Option<usize>,
    most: Option<usize>,
    least_whole: usize,
    significant: Option<(usize, usize)>,
    is_grouped: bool,
    least_grouped: Option<usize>,
}

impl Default for NumberFormat {
    fn default() -> Self {
        Self::new(USUAL_LOCALE)
    }
}

impl NumberFormat {
    pub fn new(locale: impl Js) -> Self {
        Self {
            locale: locale.to_text(),
            unit: Unit::Decimal,
            currency: String::new(),
            display: Display::Symbol,
            least: None,
            most: None,
            least_whole: 1,
            significant: None,
            is_grouped: true,
            least_grouped: None,
        }
    }

    pub fn currency(mut self, code: impl Js) -> Self {
        self.unit = Unit::Currency;
        self.currency = code.to_text().to_ascii_uppercase();
        self
    }

    pub fn with_code(mut self) -> Self {
        self.display = Display::Code;
        self
    }

    pub fn with_narrow_symbol(mut self) -> Self {
        self.display = Display::Narrow;
        self
    }

    pub fn percent(mut self) -> Self {
        self.unit = Unit::Percent;
        self
    }

    pub fn min_digits(mut self, count: impl Js) -> Self {
        self.least = Some(count.to_number() as usize);
        self
    }

    pub fn max_digits(mut self, count: impl Js) -> Self {
        self.most = Some(count.to_number() as usize);
        self
    }

    pub fn min_whole_digits(mut self, count: impl Js) -> Self {
        self.least_whole = count.to_number() as usize;
        self
    }

    pub fn min_significant_digits(mut self, count: impl Js) -> Self {
        let (_, most) = self.significant.unwrap_or((1, 21));
        self.significant = Some((count.to_number() as usize, most));
        self
    }

    pub fn max_significant_digits(mut self, count: impl Js) -> Self {
        let (least, _) = self.significant.unwrap_or((1, 21));
        self.significant = Some((least, count.to_number() as usize));
        self
    }

    pub fn grouped(mut self) -> Self {
        self.least_grouped = Some(1);
        self
    }

    pub fn ungrouped(mut self) -> Self {
        self.is_grouped = false;
        self
    }

    pub fn kept(&self) -> Value {
        json!({ KEPT_NUMBERS: self })
    }

    pub fn shown(&self, value: impl Js) -> String {
        match value.is_number() {
            true => self.format(value),
            false => value.to_text(),
        }
    }

    pub fn format(&self, number: impl Js) -> String {
        let number = number.to_number();
        let locale = Locale::named(&self.locale);
        let is_english = locale.has_english_euros && self.currency == "EUR";
        let prices = if is_english {
            &DATA.locales["en"]
        } else {
            locale
        };
        let digits = match self.unit {
            Unit::Currency => &prices.currency,
            Unit::Decimal => &locale.decimal,
            Unit::Percent => &locale.percent,
        };
        let Digits(positive, negative, ..) = digits;
        let is_negative = number.is_sign_negative() && !number.is_nan();
        let symbol = match self.unit {
            Unit::Currency => locale.symbol(&self.currency, self.display),
            _ => String::new(),
        };
        let mut place = if is_negative { *negative } else { *positive };
        let is_first = DATA.patterns[place].find("{c}") < DATA.patterns[place].find("{n}");
        let next = match is_first {
            true => symbol.chars().next_back(),
            false => symbol.chars().next(),
        };
        let has_sign = next.is_some_and(is_symbol) || !number.is_finite();
        if has_sign && matches!(self.unit, Unit::Currency) {
            place = prices.signs[usize::from(is_negative)];
        }
        let number = match number {
            number if number.is_nan() => locale.nan.clone(),
            number if number.is_infinite() => "∞".into(),
            number => locale.written(self.digits(number.abs(), digits)),
        };
        let pattern = &DATA.patterns[place];
        pattern.replace("{n}", &number).replace("{c}", &symbol)
    }

    fn digits(&self, number: f64, digits: &Digits) -> String {
        let usual = match self.unit {
            Unit::Currency => {
                let known = DATA.currencies.get(&self.currency);
                let digits = known.map_or(2, |(.., digits)| *digits);
                (digits, digits)
            }
            Unit::Decimal => (0, 3),
            Unit::Percent => (0, 0),
        };
        let (least, most) = match (self.least, self.most) {
            (None, None) => usual,
            (Some(least), None) => (least, usual.1.max(least)),
            (None, Some(most)) => (usual.0.min(most), most),
            (Some(least), Some(most)) => (least, most.max(least)),
        };
        let text = js_number_to_string(number);
        let mut number = Number::new(&text);
        if matches!(self.unit, Unit::Percent) && !number.digits.is_empty() {
            number.point += 2;
        }
        let (least, most) = match self.significant {
            Some((least, most)) => {
                let most = most as i64 - number.point;
                number.round(most);
                (
                    usize::try_from(least as i64 - number.point).unwrap_or(0),
                    most,
                )
            }
            None => {
                number.round(most as i64);
                (least, most as i64)
            }
        };
        let (whole, part) = number.texts();
        let whole = format!("{whole:0>0$}", self.least_whole);
        let mut part: String = part
            .chars()
            .take(usize::try_from(most).unwrap_or(0))
            .collect();
        while part.len() > least && str::ends_with(&part, '0') {
            part.pop();
        }
        let part = format!("{part:0<least$}");
        let Digits(_, _, decimal, group, first, next, least_grouped) = digits;
        let mut text = String::new();
        let least_grouped = self.least_grouped.unwrap_or(*least_grouped);
        let is_grouped = self.is_grouped && whole.len() >= first + least_grouped;
        for (at, digit) in whole.chars().enumerate() {
            let left = whole.len() - at;
            if at > 0 && is_grouped && left >= *first && (left - first).is_multiple_of(*next) {
                text.push_str(group);
            }
            text.push(digit);
        }
        if !part.is_empty() {
            text.push_str(decimal);
            text.push_str(&part);
        }
        text
    }
}

fn is_symbol(letter: char) -> bool {
    pattern!(r"^\p{S}$", "u").test(letter.to_string())
}

struct Number {
    digits: Vec<u8>,
    point: i64,
}

impl Number {
    fn new(text: &str) -> Self {
        let (digits, exponent) = text.split_once('e').unwrap_or((text, "0"));
        let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
        let digits = format!("{whole}{part}");
        let zeros = digits.len() - digits.trim_start_matches('0').len();
        let exponent: i64 = exponent.parse().unwrap_or(0);
        let digits: Vec<u8> = digits[zeros..].bytes().map(|digit| digit - b'0').collect();
        let point = match digits.is_empty() {
            true => 1,
            false => whole.len() as i64 - zeros as i64 + exponent,
        };
        Self { digits, point }
    }

    fn round(&mut self, most: i64) {
        let kept = self.point + most;
        if kept < 0 {
            self.digits.clear();
        }
        let Ok(kept) = usize::try_from(kept) else {
            return;
        };
        if kept >= self.digits.len() {
            return;
        }
        let is_up = self.digits[kept] >= 5;
        self.digits.truncate(kept);
        if !is_up {
            return;
        }
        while let Some(last) = self.digits.pop() {
            if last < 9 {
                self.digits.push(last + 1);
                return;
            }
        }
        self.digits.push(1);
        self.point += 1;
    }

    fn texts(&self) -> (String, String) {
        let mut digits: String = self
            .digits
            .iter()
            .map(|digit| char::from(digit + b'0'))
            .collect();
        let point = match usize::try_from(self.point) {
            Ok(point) => point,
            Err(_) => {
                let zeros = usize::try_from(-self.point).unwrap_or(0);
                digits.insert_str(0, &"0".repeat(zeros));
                0
            }
        };
        let digits = format!("{digits:0<point$}");
        let (whole, part) = digits.split_at(point);
        (whole.into(), part.into())
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct DateFormat {
    locale: Option<String>,
    zone: Option<String>,
    date_style: usize,
    time_style: usize,
    weekday: usize,
    year: usize,
    month: usize,
    day: usize,
    hour: usize,
    minute: usize,
    second: usize,
    cycle: usize,
}

fn pattern(list: usize, place: usize) -> &'static str {
    &DATA.patterns[DATA.lists[list][place]]
}

fn place_in(names: &[&str], name: impl Js) -> usize {
    let name = name.to_text();
    let place = names.iter().position(|own| *own == name);
    place.map_or(0, |place| place + 1)
}

const COUNTS: &[&str] = &["numeric", "2-digit"];
const STYLES: &[&str] = &["full", "long", "medium", "short"];

impl DateFormat {
    pub fn new(locale: impl Js) -> Self {
        Self {
            locale: Some(locale.to_text()),
            ..Self::default()
        }
    }

    pub fn date_style(mut self, style: impl Js) -> Self {
        self.date_style = place_in(STYLES, style);
        self
    }

    pub fn time_style(mut self, style: impl Js) -> Self {
        self.time_style = place_in(STYLES, style);
        self
    }

    pub fn with_date(self) -> Self {
        self.year("numeric").month("numeric").day("numeric")
    }

    pub fn with_time(self) -> Self {
        self.hour("numeric").minute("numeric").second("numeric")
    }

    pub fn weekday(mut self, length: impl Js) -> Self {
        self.weekday = place_in(&["long", "short"], length);
        self
    }

    pub fn year(mut self, length: impl Js) -> Self {
        self.year = place_in(COUNTS, length);
        self
    }

    pub fn month(mut self, length: impl Js) -> Self {
        self.month = place_in(&["numeric", "2-digit", "long", "short"], length);
        self
    }

    pub fn day(mut self, length: impl Js) -> Self {
        self.day = place_in(COUNTS, length);
        self
    }

    pub fn hour(mut self, length: impl Js) -> Self {
        self.hour = place_in(COUNTS, length);
        self
    }

    pub fn minute(mut self, length: impl Js) -> Self {
        self.minute = place_in(COUNTS, length);
        self
    }

    pub fn second(mut self, length: impl Js) -> Self {
        self.second = place_in(COUNTS, length);
        self
    }

    pub fn hour12(mut self, is_half: impl Js) -> Self {
        self.cycle = if is_half.is_truthy() { 1 } else { 2 };
        self
    }

    pub fn time_zone(mut self, name: impl Js) -> Self {
        self.zone = Some(name.to_text());
        self
    }

    pub fn try_time_zone(self, name: impl Js) -> Result<Self> {
        if name.is_undefined() {
            return Ok(self);
        }
        let zone = name.to_text();
        match is_known_time_zone(&zone) {
            true => Ok(self.time_zone(zone)),
            false => {
                let message = format!("Invalid time zone specified: {zone}");
                Err(Error::internal(message).with_name("RangeError"))
            }
        }
    }

    pub fn kept(&self) -> Value {
        json!({ KEPT_DATES: self })
    }

    pub fn format(&self, time: f64) -> String {
        let parts = self.parts(time);
        parts.map_or("Invalid Date".into(), |parts| {
            let text: String = parts.into_iter().map(|(_, text)| text).collect();
            text.replace('\u{202f}', " ")
        })
    }

    pub fn try_format(&self, time: f64) -> Result<String> {
        self.parts(time)
            .map(|_| self.format(time))
            .ok_or_else(invalid_time)
    }

    pub fn format_to_parts(&self, time: f64) -> Result<Value> {
        let parts = self.parts(time).ok_or_else(invalid_time)?;
        let parts = parts.into_iter();
        Ok(parts
            .map(|(kind, text)| json!({ "type": kind, "value": text }))
            .collect())
    }

    fn parts(&self, time: f64) -> Option<Vec<(&'static str, String)>> {
        let locale = Locale::named(&self.locale.as_deref().unwrap_or(USUAL_LOCALE));
        let dates = locale.dates.or(DATA.locales["en"].dates).unwrap_or(0);
        let dates = &DATA.dates[dates];
        let zone = self.zone.as_ref();
        let zone = zone.and_then(|zone| TimeZone::get(zone).ok());
        let clock = time + offset_in(time, &zone.unwrap_or_else(TimeZone::system));
        if clock.is_nan() {
            return None;
        }
        let date = self.date_place().map(|place| pattern(dates.dates, place));
        let hours = self.time_place().map(|place| pattern(dates.times, place));
        let pattern = match (date, hours) {
            (Some(_), Some(_)) if self.has_only_weekday() => {
                let place = self.time_place().unwrap_or(0);
                pattern(dates.times, self.weekday * WEEKDAY_TIMES * 3 + place).into()
            }
            _ if self.date_style > 0 && self.time_style > 0 => {
                let place = (self.date_style * 2 - 2 + self.time_style / 4) * 3 + self.cycle;
                pattern(dates.styles, place).into()
            }
            (Some(date), Some(hours)) => {
                let join = match self.month {
                    3 if self.weekday > 0 => 0,
                    3 => 1,
                    4 => 2,
                    _ => 3,
                };
                let join = &DATA.patterns[dates.joins[join]];
                join.replace("{d}", date).replace("{t}", hours)
            }
            (date, hours) => date.or(hours).unwrap_or_default().into(),
        };
        Some(locale.dated(dates, &pattern, clock, self.cycle))
    }

    fn has_only_weekday(&self) -> bool {
        self.weekday > 0 && self.year + self.month + self.day + self.date_style == 0
    }

    fn date_place(&self) -> Option<usize> {
        let place = ((self.weekday * 3 + self.year) * 5 + self.month) * 3 + self.day;
        match (self.date_style, place) {
            (0, 0) if self.time_place().is_some() => None,
            (0, 0) => Some(19),
            (0, place) => Some(place),
            (style, _) => Some(DATE_COUNT + style - 1),
        }
    }

    fn time_place(&self) -> Option<usize> {
        let place = match (self.time_style, self.hour) {
            (0, 0) => return None,
            (0, hour) => {
                let rest = self.minute.checked_sub(1);
                (hour - 1) * 7 + rest.map_or(0, |minute| minute * 3 + self.second + 1)
            }
            (4, _) => WEEKDAY_TIMES * 3 + 1,
            _ => WEEKDAY_TIMES * 3,
        };
        Some(place * 3 + self.cycle)
    }
}

impl Locale {
    fn dated(
        &self,
        dates: &Dates,
        pattern: &str,
        clock: f64,
        cycle: usize,
    ) -> Vec<(&'static str, String)> {
        let [year, month, day, hour, minute, second, _] = fields(clock).map(|field| field as i64);
        let name = |lists: &[usize], place: char, at: i64| {
            let list = place
                .to_digit(10)
                .and_then(|place| lists.get(place as usize));
            let names = list.map(|list| &DATA.names[*list]);
            let name = names.and_then(|names| names.get(at as usize)?.as_deref());
            name.unwrap_or_default().to_string()
        };
        let (count, first) = dates.cycles[cycle].split_once('-').unwrap_or_default();
        let hour_shown = match hour % count.parse().unwrap_or(24) {
            0 => first.parse().unwrap_or(0),
            hour => hour,
        };
        let mut parts = Vec::new();
        let mut rest = pattern;
        while let Some((start, end)) = rest.split_once('{') {
            let (token, next) = end.split_once('}').unwrap_or((end, ""));
            rest = next;
            let mut letters = token.chars();
            let (kind, length) = (letters.next(), letters.next().unwrap_or('0'));
            let written = |number: i64| {
                self.written(match length {
                    '2' => format!("{number:02}"),
                    _ => number.to_string(),
                })
            };
            let year = year + dates.years;
            let (kind, text) = match kind {
                Some('y') if length == '2' => ("year", written(year.rem_euclid(100))),
                Some('y') => ("year", written(year)),
                Some('M') => ("month", written(month + 1)),
                Some('d') => ("day", written(day)),
                Some('h') => ("hour", written(hour_shown)),
                Some('m') => ("minute", written(minute)),
                Some('s') => ("second", written(second)),
                Some('L') => ("month", name(&dates.months, length, month)),
                Some('E') => {
                    let day = get_utc_day(clock) as i64;
                    ("weekday", name(&dates.weekdays, length, day))
                }
                _ => ("dayPeriod", name(&dates.periods, length, hour)),
            };
            match start.split_once(THAI_ERA) {
                Some((before, after)) => parts.extend([
                    ("literal", before.to_string()),
                    ("era", THAI_ERA.to_string()),
                    ("literal", after.to_string()),
                ]),
                None => parts.push(("literal", start.to_string())),
            }
            parts.push((kind, text));
        }
        parts.push(("literal", rest.to_string()));
        parts.retain(|(_, text)| !text.is_empty());
        parts
    }
}

fn invalid_time() -> Error {
    Error::internal("Invalid time value").with_name("RangeError")
}

fn no_format() -> Error {
    Error::internal("format is not a function").with_name("TypeError")
}

pub enum KeptFormat {
    Date(DateFormat),
    Number(NumberFormat),
}

impl KeptFormat {
    pub fn of(value: impl Js) -> Result<Self> {
        let View::Object(value) = value.view() else {
            return Err(no_format());
        };
        let dates = value.get(KEPT_DATES).map(DateFormat::deserialize);
        let numbers = value.get(KEPT_NUMBERS).map(NumberFormat::deserialize);
        match (dates, numbers) {
            (Some(Ok(own)), _) => Ok(Self::Date(own)),
            (_, Some(Ok(own))) => Ok(Self::Number(own)),
            _ => Err(no_format()),
        }
    }

    pub fn format(&self, value: f64) -> Result<String> {
        match self {
            Self::Date(own) => own.try_format(value),
            Self::Number(own) => Ok(own.format(value)),
        }
    }

    pub fn format_to_parts(&self, value: f64) -> Result<Value> {
        match self {
            Self::Date(own) => own.format_to_parts(value),
            Self::Number(_) => Err(Error::internal("the parts of numbers are not written yet")),
        }
    }
}
