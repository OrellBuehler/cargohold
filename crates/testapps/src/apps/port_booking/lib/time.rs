use std::sync::LazyLock;

use cargohold::{
    Value,
    js::{Append, Js, Prop, get_minutes, iso_date, set_hours, set_minutes, sum_of},
    json,
};

pub fn weekday_names() -> &'static Value {
    static WEEKDAY_NAMES: LazyLock<Value> = LazyLock::new(|| {
        json!([
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ])
    });
    &WEEKDAY_NAMES
}

fn start_of_day(date: f64) -> f64 {
    let mut copy = date;
    copy = set_hours(copy, [0.0, 0.0, 0.0, 0.0]);
    copy
}

fn parse_time(time: Option<&Value>) -> Option<Value> {
    let source = time.split(":").list().map(|items| {
        items
            .iter()
            .map(|item| item.to_number().to_json())
            .collect::<Value>()
    });
    Some(json!([source.prop(0).cloned(), source.prop(1).cloned()]))
}

pub fn slots_of(
    date: f64,
    open: Option<&Value>,
    close: Option<&Value>,
    length: Option<&Value>,
) -> Option<Value> {
    let length = length.given_or(30);
    let mut slots: Option<Value> = Some(json!([]));
    let source = parse_time(open);
    let source_2 = parse_time(close);
    let mut current = start_of_day(date);
    current = set_hours(
        current,
        [
            source.prop(0).kept_number().to_number(),
            source.prop(1).kept_number().to_number(),
        ],
    );
    let mut end = start_of_day(date);
    end = set_hours(
        end,
        [
            source_2.prop(0).kept_number().to_number(),
            source_2.prop(1).kept_number().to_number(),
        ],
    );
    while current < end {
        slots.append(iso_date(current));
        current = set_minutes(current, [sum_of(get_minutes(current), &length)]);
    }
    slots
}
