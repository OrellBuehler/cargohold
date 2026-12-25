use cargohold_contracts::{Result, TimezoneOption};

use crate::invalid;

const REGIONS: &str = include_str!("timezones.txt");

const TIMEZONES: [(&str, &str); 47] = [
    ("Pacific/Midway", "(UTC-11:00) Midway Island, Samoa"),
    ("Pacific/Niue", "(UTC-11:00) Niue"),
    ("Pacific/Honolulu", "(UTC-10:00) Hawaii"),
    ("Pacific/Rarotonga", "(UTC-10:00) Cook Islands"),
    ("America/Anchorage", "(UTC-09:00) Alaska"),
    ("Pacific/Gambier", "(UTC-09:00) Gambier Islands"),
    (
        "America/Los_Angeles",
        "(UTC-08:00) Pacific Time (US & Canada)",
    ),
    ("America/Tijuana", "(UTC-08:00) Tijuana, Baja California"),
    ("America/Denver", "(UTC-07:00) Mountain Time (US & Canada)"),
    ("America/Phoenix", "(UTC-07:00) Arizona (No DST)"),
    ("America/Chicago", "(UTC-06:00) Central Time (US & Canada)"),
    ("America/Guatemala", "(UTC-06:00) Central America"),
    ("America/New_York", "(UTC-05:00) Eastern Time (US & Canada)"),
    ("America/Bogota", "(UTC-05:00) Bogota, Lima, Quito"),
    ("America/Caracas", "(UTC-04:00) Caracas"),
    ("America/Santiago", "(UTC-04:00) Santiago"),
    ("America/Buenos_Aires", "(UTC-03:00) Buenos Aires"),
    ("America/Sao_Paulo", "(UTC-03:00) Brasilia"),
    ("Atlantic/South_Georgia", "(UTC-02:00) South Georgia"),
    ("Atlantic/Azores", "(UTC-01:00) Azores"),
    ("Atlantic/Cape_Verde", "(UTC-01:00) Cape Verde"),
    ("Europe/London", "(UTC+00:00) London (GMT)"),
    ("Europe/Berlin", "(UTC+01:00) Berlin, Paris"),
    ("Africa/Lagos", "(UTC+01:00) Lagos"),
    ("Europe/Athens", "(UTC+02:00) Athens, Bucharest"),
    ("Africa/Cairo", "(UTC+02:00) Cairo"),
    ("Europe/Moscow", "(UTC+03:00) Moscow, St. Petersburg"),
    ("Asia/Riyadh", "(UTC+03:00) Riyadh"),
    ("Asia/Dubai", "(UTC+04:00) Dubai"),
    ("Asia/Baku", "(UTC+04:00) Baku"),
    ("Asia/Karachi", "(UTC+05:00) Islamabad, Karachi"),
    ("Asia/Tashkent", "(UTC+05:00) Tashkent"),
    (
        "Asia/Calcutta",
        "(UTC+05:30) Chennai, Kolkata, Mumbai, New Delhi",
    ),
    ("Asia/Dhaka", "(UTC+06:00) Dhaka"),
    ("Asia/Almaty", "(UTC+06:00) Almaty"),
    ("Asia/Jakarta", "(UTC+07:00) Jakarta"),
    ("Asia/Bangkok", "(UTC+07:00) Bangkok"),
    ("Asia/Shanghai", "(UTC+08:00) Beijing, Shanghai"),
    ("Asia/Singapore", "(UTC+08:00) Singapore"),
    ("Asia/Tokyo", "(UTC+09:00) Tokyo, Osaka, Sapporo"),
    ("Asia/Seoul", "(UTC+09:00) Seoul"),
    ("Australia/Brisbane", "(UTC+10:00) Brisbane"),
    ("Australia/Sydney", "(UTC+10:00) Sydney, Melbourne"),
    ("Pacific/Guam", "(UTC+10:00) Guam, Port Moresby"),
    ("Pacific/Noumea", "(UTC+11:00) New Caledonia"),
    ("Pacific/Auckland", "(UTC+12:00) Auckland, Wellington"),
    ("Pacific/Fiji", "(UTC+12:00) Fiji"),
];

pub(crate) fn default_timezones() -> Vec<TimezoneOption> {
    TIMEZONES
        .iter()
        .map(|(value, label)| TimezoneOption {
            label: (*label).into(),
            value: (*value).into(),
        })
        .collect()
}

pub(crate) fn check_timezones(timezones: &[TimezoneOption], source: &str) -> Result<()> {
    match timezones.iter().find(|timezone| !is_known(&timezone.value)) {
        Some(timezone) => Err(invalid(format!(
            "Timezone {} in {source} is not supported by the current runtime via the Intl API.",
            timezone.value
        ))),
        None => Ok(()),
    }
}

fn is_known(name: &str) -> bool {
    name == "UTC"
        || is_offset(name)
        || TIMEZONES.iter().any(|(value, _)| *value == name)
        || REGIONS
            .lines()
            .any(|region| region.eq_ignore_ascii_case(name))
}

fn is_offset(name: &str) -> bool {
    let (sign, rest) = match name.split_at_checked(1) {
        Some(("+", rest)) => (1, rest),
        Some(("-", rest)) => (-1, rest),
        _ => return false,
    };
    let Some((hours, minutes)) = rest.split_once(':') else {
        return false;
    };
    let number = |text: &str| {
        (text.len() == 2)
            .then(|| text.parse::<i32>().ok())
            .flatten()
            .filter(|_| text.bytes().all(|byte| byte.is_ascii_digit()))
    };
    let (Some(hours), Some(minutes)) = (number(hours), number(minutes)) else {
        return false;
    };
    let offset = sign * (hours * 60 + minutes);
    minutes < 60 && (-12 * 60..=14 * 60).contains(&offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_timezones_of_a_javascript_runtime() {
        for name in [
            "UTC",
            "Europe/Zurich",
            "US/Pacific",
            "europe/zurich",
            "+05:30",
            "-12:00",
            "+14:00",
        ] {
            assert!(is_known(name), "{name}");
        }
        for name in ["Mars/Base", "+15:00", "-12:30", "+5:30", "+05:60", ""] {
            assert!(!is_known(name), "{name}");
        }
    }
}
