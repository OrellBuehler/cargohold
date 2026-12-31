use cargohold_contracts::{Error, Result, js_date_string};
use cargohold_fields::parse_date;
use jiff::{Timestamp, tz::TimeZone};

use crate::{Js, View};

const LAST: f64 = 8.64e15;
const LAST_KNOWN: f64 = 2.5e14;
const CYCLE: f64 = 146_097.0 * DAY;
const DAY: f64 = 86_400_000.0;
const HOUR: f64 = 3_600_000.0;
const MINUTE: f64 = 60_000.0;
const SECOND: f64 = 1000.0;

pub(crate) type Fields = [f64; 7];

#[derive(Clone, Copy)]
enum Zone {
    Local,
    Utc,
}

pub fn time_of(date: impl Js) -> f64 {
    let time = match date.view() {
        View::Text(text) => match parse_date(&text) {
            Some(time) if is_local(&text, time) => Zone::Local.time_at(time as f64),
            Some(time) => time as f64,
            None => f64::NAN,
        },
        _ => date.to_number().trunc(),
    };
    clip(time)
}

pub fn date_of(date: impl Js) -> Option<f64> {
    (!date.is_nullish()).then(|| time_of(date))
}

pub fn date_parse(text: impl Js) -> f64 {
    time_of(text.to_text())
}

pub fn iso_date(time: f64) -> Option<String> {
    (time.abs() <= LAST).then(|| js_date_string(time as i64))
}

pub fn valid_iso_date(time: f64) -> Result<String> {
    iso_date(time).ok_or_else(|| Error::internal("Invalid time value").with_name("RangeError"))
}

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn date_text(time: f64) -> Option<String> {
    let clock = Zone::Local.clock_at(time);
    let [year, month, day, ..] = fields(clock);
    let month = MONTHS.get(month as usize)?;
    let sign = if year < 0.0 { "-" } else { "" };
    time.is_finite().then(|| {
        let name = DAYS[get_utc_day(clock) as usize];
        format!("{name} {month} {day:02} {sign}{:04}", year.abs())
    })
}

pub fn utc_text(time: f64) -> Option<String> {
    let [year, month, day, hour, minute, second, ..] = fields(time);
    let month = MONTHS.get(month as usize)?;
    let sign = if year < 0.0 { "-" } else { "" };
    time.is_finite().then(|| {
        let name = DAYS[get_utc_day(time) as usize];
        let year = format!("{sign}{:04}", year.abs());
        format!("{name}, {day:02} {month} {year} {hour:02}:{minute:02}:{second:02} GMT")
    })
}

pub fn local_time<const N: usize>(fields: [f64; N]) -> f64 {
    clip(Zone::Local.time_at(from_start(fields)))
}

pub fn utc_time<const N: usize>(fields: [f64; N]) -> f64 {
    clip(from_start(fields))
}

pub fn get_timezone_offset(time: f64) -> f64 {
    -(offset(time) / MINUTE).trunc()
}

macro_rules! fields {
    ($($get:ident $get_utc:ident $set:ident $set_utc:ident $at:literal)+) => {
        $(pub fn $get(time: f64) -> f64 {
            fields(Zone::Local.clock_at(time))[$at]
        }

        pub fn $get_utc(time: f64) -> f64 {
            fields(time)[$at]
        }

        pub fn $set<const N: usize>(time: f64, values: [f64; N]) -> f64 {
            changed(Zone::Local, time, $at, values)
        }

        pub fn $set_utc<const N: usize>(time: f64, values: [f64; N]) -> f64 {
            changed(Zone::Utc, time, $at, values)
        })+
    };
}

fields! {
    get_full_year get_utc_full_year set_full_year set_utc_full_year 0
    get_month get_utc_month set_month set_utc_month 1
    get_date get_utc_date set_date set_utc_date 2
    get_hours get_utc_hours set_hours set_utc_hours 3
    get_minutes get_utc_minutes set_minutes set_utc_minutes 4
    get_seconds get_utc_seconds set_seconds set_utc_seconds 5
    get_milliseconds get_utc_milliseconds set_milliseconds set_utc_milliseconds 6
}

pub fn get_day(time: f64) -> f64 {
    get_utc_day(Zone::Local.clock_at(time))
}

pub fn get_utc_day(time: f64) -> f64 {
    ((time / DAY).floor() + 4.0).rem_euclid(7.0)
}

impl Zone {
    fn clock_at(self, time: f64) -> f64 {
        match self {
            Self::Local => time + offset(time),
            Self::Utc => time,
        }
    }

    fn time_at(self, local: f64) -> f64 {
        match self {
            Self::Local if local.is_finite() => {
                let later = beyond(local);
                let time = Timestamp::from_millisecond((local - later) as i64).and_then(|local| {
                    let clock = TimeZone::UTC.to_datetime(local);
                    TimeZone::system()
                        .to_ambiguous_timestamp(clock)
                        .compatible()
                });
                time.map_or_else(
                    |_| local - offset(local),
                    |time| time.as_millisecond() as f64 + later,
                )
            }
            _ => local,
        }
    }
}

fn beyond(time: f64) -> f64 {
    ((time - LAST_KNOWN) / CYCLE).ceil().max(0.0) * CYCLE
}

fn offset(time: f64) -> f64 {
    offset_in(time, &TimeZone::system())
}

pub(crate) fn offset_in(time: f64, zone: &TimeZone) -> f64 {
    if !time.is_finite() {
        return f64::NAN;
    }
    let time = Timestamp::from_millisecond((time - beyond(time)) as i64);
    let offset = zone.to_offset(time.unwrap_or(Timestamp::MIN));
    f64::from(offset.seconds()) * SECOND
}

fn is_local(text: &str, time: i64) -> bool {
    let is_date_only = text
        .chars()
        .all(|letter| letter.is_ascii_digit() || matches!(letter, '-' | '+'))
        && text
            .trim_start_matches(['-', '+'])
            .split('-')
            .all(|part| part.len() != 1);
    !is_date_only && parse_date(&format!("{text}Z")) == Some(time)
}

fn clip(time: f64) -> f64 {
    match time.abs() <= LAST {
        true => time.trunc() + 0.0,
        false => f64::NAN,
    }
}

fn from_start<const N: usize>(given: [f64; N]) -> f64 {
    let mut fields = [f64::NAN, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    for (field, value) in fields.iter_mut().zip(given) {
        *field = value;
    }
    if (0.0..100.0).contains(&fields[0].trunc()) {
        fields[0] = fields[0].trunc() + 1900.0;
    }
    time_from(fields)
}

fn changed<const N: usize>(zone: Zone, time: f64, first: usize, values: [f64; N]) -> f64 {
    let own = match (time.is_nan(), first) {
        (true, 0) => 0.0,
        _ => zone.clock_at(time),
    };
    let mut fields = fields(own);
    for (field, value) in fields[first..].iter_mut().zip(values) {
        *field = value;
    }
    clip(zone.time_at(time_from(fields)))
}

pub(crate) fn fields(time: f64) -> Fields {
    let days = (time / DAY).floor() + 719_468.0;
    let era = (days / 146_097.0).floor();
    let day_of_era = days - era * 146_097.0;
    let year_of_era = ((day_of_era - (day_of_era / 1460.0).floor()
        + (day_of_era / 36_524.0).floor()
        - (day_of_era / 146_096.0).floor())
        / 365.0)
        .floor();
    let day_of_year = day_of_era
        - (365.0 * year_of_era + (year_of_era / 4.0).floor() - (year_of_era / 100.0).floor());
    let month = ((5.0 * day_of_year + 2.0) / 153.0).floor();
    let day = day_of_year - ((153.0 * month + 2.0) / 5.0).floor() + 1.0;
    let month = (month + 2.0) % 12.0;
    let year = year_of_era + era * 400.0 + f64::from(u8::from(month < 2.0));
    let part = |size: f64, count: f64| (time / size).floor().rem_euclid(count);
    [
        year,
        month,
        day,
        part(HOUR, 24.0),
        part(MINUTE, 60.0),
        part(SECOND, 60.0),
        part(1.0, 1000.0),
    ]
}

fn time_from(fields: Fields) -> f64 {
    let [year, month, day, hours, minutes, seconds, milliseconds] = fields.map(f64::trunc);
    let year = year + (month / 12.0).floor();
    let month = month.rem_euclid(12.0);
    let year = year - f64::from(u8::from(month < 2.0));
    let era = (year / 400.0).floor();
    let year_of_era = year - era * 400.0;
    let day_of_year = ((153.0 * ((month + 10.0) % 12.0) + 2.0) / 5.0).floor();
    let day_of_era = year_of_era * 365.0 + (year_of_era / 4.0).floor()
        - (year_of_era / 100.0).floor()
        + day_of_year;
    let days = era * 146_097.0 + day_of_era - 719_468.0 + day - 1.0;
    days * DAY + hours * HOUR + minutes * MINUTE + seconds * SECOND + milliseconds
}
