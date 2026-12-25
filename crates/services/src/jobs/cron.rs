use cargohold_contracts::{Error, Result};
use croner::{
    Cron,
    parser::{CronParser, Seconds, Year},
};
use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};

pub(super) fn parse(pattern: &str) -> Result<Cron> {
    let parser = CronParser::builder()
        .seconds(Seconds::Optional)
        .year(Year::Optional)
        .build();
    let error = |error| Error::internal(format!("The cron pattern {pattern:?} is wrong: {error}"));
    parser.parse(pattern).map_err(error)
}

pub(super) fn next_run(cron: &Cron, after: i64) -> Option<i64> {
    let after = Timestamp::from_millisecond(after).ok()?;
    let after = ZonedDateTime::new(after, TimeZone::system());
    let next = cron.find_next_occurrence(&after, false).ok()?;
    Some(next.timestamp().as_millisecond())
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::js_date_string;
    use cargohold_fields::parse_date;

    use super::*;

    #[test]
    fn the_next_run_is_found() {
        for (pattern, after, expected) in [
            (
                "* * * * * *",
                "2026-01-01T00:00:00.000Z",
                "2026-01-01T00:00:01.000Z",
            ),
            (
                "* * * * * *",
                "2026-01-01T00:00:00.400Z",
                "2026-01-01T00:00:01.000Z",
            ),
            (
                "* * * * *",
                "2026-01-01T00:00:59.999Z",
                "2026-01-01T00:01:00.000Z",
            ),
            (
                "*/5 * * * *",
                "2026-01-01T00:05:00.000Z",
                "2026-01-01T00:10:00.000Z",
            ),
            (
                "30 */5 * * * *",
                "2026-01-01T00:05:31.000Z",
                "2026-01-01T00:10:30.000Z",
            ),
            (
                "0 0 0 1 1 * 2030",
                "2026-01-01T00:00:00.000Z",
                "2030-01-01T00:00:00.000Z",
            ),
        ] {
            let cron = parse(pattern);
            let next = cron.map(|cron| next_run(&cron, parse_date(after).unwrap()));
            let next = next.ok().flatten().map(js_date_string);
            assert_eq!(next.as_deref(), Some(expected), "{pattern}");
        }
        for pattern in ["every day", "0/5 * * * *", "60 * * * *"] {
            assert!(parse(pattern).is_err(), "{pattern}");
        }
    }
}
