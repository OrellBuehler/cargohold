pub(crate) fn milliseconds(text: &str) -> Option<i64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let numbers = |text: &str, separator: char| {
        let parts = text.split(separator).map(str::parse::<i64>);
        parts.collect::<Result<Vec<_>, _>>().ok()
    };
    let [year, month, day] = numbers(date, '-')?.try_into().ok()?;
    let (time, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let [hour, minute, second] = numbers(time, ':')?.try_into().ok()?;
    let fraction: i64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some((((days * 24 + hour) * 60 + minute) * 60 + second) * 1000 + fraction)
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::js_date_string;

    use super::milliseconds;

    #[test]
    fn dates_are_read_back() {
        for time in [0, 951_782_400_000, 1_798_218_273_823, -1_000] {
            assert_eq!(milliseconds(&js_date_string(time)), Some(time));
        }
        assert_eq!(milliseconds("2026-12-25"), None);
    }
}
