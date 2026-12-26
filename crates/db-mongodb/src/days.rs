use cargohold_contracts::{DateField, Field, FieldKind, Operator, SanitizedConfig, Timezone};
use jiff::{
    civil::Date,
    tz::{Offset, TimeZone},
};
use mongodb::bson::{Document, doc};

use crate::values::date;

const PICKERS_OF_DAYS: [&str; 2] = ["dayOnly", "default"];

pub(crate) fn whole_days(
    config: &SanitizedConfig,
    field: &Field,
    operator: Operator,
    value: &str,
) -> Option<Document> {
    let FieldKind::Date(kind) = &field.kind else {
        return None;
    };
    let appearance = field.admin.date.as_ref();
    let appearance = appearance.and_then(|date| date.get("pickerAppearance")?.as_str());
    if !PICKERS_OF_DAYS.contains(&appearance.unwrap_or("default")) {
        return None;
    }
    let day = calendar_day(value)?;
    let zone = time_zone(&zone_name(config, kind));
    let start = day_start(day, &zone)?;
    let next = day_start(day.tomorrow().ok()?, &zone)?;
    let (start, next) = (date(start), date(next));
    Some(match operator {
        Operator::Equals => doc! { "$gte": start, "$lt": next },
        Operator::NotEquals => doc! { "$not": { "$gte": start, "$lt": next } },
        Operator::GreaterThan => doc! { "$gte": next },
        Operator::GreaterThanEqual => doc! { "$gte": start },
        Operator::LessThan => doc! { "$lt": start },
        Operator::LessThanEqual => doc! { "$lt": next },
        _ => return None,
    })
}

fn calendar_day(text: &str) -> Option<Date> {
    let is_day = text.len() == 10
        && text.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    if !is_day {
        return None;
    }
    let month = text[5..7].parse().ok()?;
    let day = text[8..].parse().ok()?;
    Date::new(text[..4].parse().ok()?, month, day).ok()
}

fn zone_name(config: &SanitizedConfig, field: &DateField) -> String {
    let shared = &config.admin.timezones;
    let (default, supported) = match &field.timezone {
        Some(Timezone::Enabled(true)) => (&shared.default_timezone, &shared.supported_timezones),
        Some(Timezone::Config(own)) if own.supported_timezones.is_empty() => {
            (&own.default_timezone, &shared.supported_timezones)
        }
        Some(Timezone::Config(own)) => (&own.default_timezone, &own.supported_timezones),
        _ => return "UTC".into(),
    };
    let only = match supported.as_slice() {
        [only] => Some(&only.value),
        _ => None,
    };
    only.or(default.as_ref()).map_or("UTC".into(), Clone::clone)
}

fn time_zone(name: &str) -> TimeZone {
    let offset = || {
        let (sign, time) = match name.split_at_checked(1)? {
            ("+", time) => (1, time),
            ("-", time) => (-1, time),
            _ => return None,
        };
        let (hours, minutes) = time.split_once(':')?;
        let (hours, minutes): (i32, i32) = (hours.parse().ok()?, minutes.parse().ok()?);
        let offset = Offset::from_seconds(sign * (hours * 60 + minutes) * 60);
        Some(TimeZone::fixed(offset.ok()?))
    };
    offset()
        .or_else(|| TimeZone::get(name).ok())
        .unwrap_or(TimeZone::UTC)
}

fn day_start(day: Date, zone: &TimeZone) -> Option<i64> {
    let start = day.to_zoned_datetime(zone.clone()).ok()?;
    Some(start.timestamp().as_millisecond())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_start_at_midnight_of_the_time_zone() {
        for (day, zone, start) in [
            ("2024-07-01", "UTC", "2024-07-01T00:00:00Z"),
            ("2024-07-01", "Europe/Zurich", "2024-06-30T22:00:00Z"),
            ("2024-07-01", "+05:30", "2024-06-30T18:30:00Z"),
            ("2024-07-01", "-03:00", "2024-07-01T03:00:00Z"),
            ("2011-12-30", "Pacific/Apia", "2011-12-30T10:00:00Z"),
        ] {
            let start: jiff::Timestamp = start.parse().unwrap();
            let day = calendar_day(day).unwrap();
            let zone_name = zone;
            assert_eq!(
                day_start(day, &time_zone(zone)),
                Some(start.as_millisecond()),
                "{zone_name}"
            );
        }
        assert_eq!(calendar_day("2024-02-30"), None);
        assert_eq!(calendar_day("2024-2-3"), None);
    }
}
