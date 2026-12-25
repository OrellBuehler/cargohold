use cargohold_contracts::js_date_string;
use cargohold_fields::parse_date;

use crate::{Js, View};

const LAST: f64 = 8.64e15;

pub fn time_of(date: impl Js) -> f64 {
    let time = match date.view() {
        View::Text(text) => parse_date(&text).map_or(f64::NAN, |time| time as f64),
        _ => date.to_number().trunc(),
    };
    match time.abs() <= LAST {
        true => time,
        false => f64::NAN,
    }
}

pub fn iso_date(time: f64) -> Option<String> {
    (time.abs() <= LAST).then(|| js_date_string(time as i64))
}
