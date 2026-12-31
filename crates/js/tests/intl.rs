use cargohold_contracts::Value;
use cargohold_js::{DateFormat, Js, KeptFormat, NumberFormat, Prop};

fn number_format(locale: &str, options: &Value) -> NumberFormat {
    let mut format = NumberFormat::new(locale);
    let count = |name: &str| {
        let count = options.prop(name);
        count.is_number().then_some(count)
    };
    if options.prop("style").is("currency") {
        format = format.currency(options.prop("currency"));
    }
    if options.prop("style").is("percent") {
        format = format.percent();
    }
    if options.prop("currencyDisplay").is("code") {
        format = format.with_code();
    }
    if options.prop("currencyDisplay").is("narrowSymbol") {
        format = format.with_narrow_symbol();
    }
    if options.prop("useGrouping").is(true) {
        format = format.grouped();
    }
    if options.prop("useGrouping").is(false) {
        format = format.ungrouped();
    }
    if let Some(count) = count("minimumFractionDigits") {
        format = format.min_digits(count);
    }
    if let Some(count) = count("maximumFractionDigits") {
        format = format.max_digits(count);
    }
    if let Some(count) = count("minimumIntegerDigits") {
        format = format.min_whole_digits(count);
    }
    if let Some(count) = count("maximumSignificantDigits") {
        format = format.max_significant_digits(count);
    }
    format
}

fn date_format(locale: &str, options: &Value) -> DateFormat {
    let mut format = DateFormat::new(locale);
    for (name, value) in options.as_object().into_iter().flatten() {
        format = match name.as_str() {
            "dateStyle" => format.date_style(value),
            "day" => format.day(value),
            "hour" => format.hour(value),
            "hour12" => format.hour12(value),
            "minute" => format.minute(value),
            "month" => format.month(value),
            "second" => format.second(value),
            "timeStyle" => format.time_style(value),
            "timeZone" => format.time_zone(value),
            "weekday" => format.weekday(value),
            "year" => format.year(value),
            name => panic!("unknown option {name}"),
        };
    }
    format
}

#[test]
fn numbers_and_dates_look_like_in_node() {
    let own = std::env::var("CARGOHOLD_INTL_CASES").ok();
    let own = own.map(|path| std::fs::read_to_string(path).unwrap());
    let cases = own.as_deref().unwrap_or(include_str!("intl.jsonl"));
    let mut wrong = Vec::new();
    for line in cases.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let locale = case[1].as_str().unwrap();
        let answer = match case[0].is("number") {
            true => number_format(locale, &case[2]).format(&case[3]),
            false => date_format(locale, &case[2]).format(case[3].to_number()),
        };
        if case[4] != answer.as_str() {
            wrong.push(format!("{line}\n  {answer:?}"));
        }
        if case[0].is("date") {
            let kept = KeptFormat::of(date_format(locale, &case[2]).kept()).unwrap();
            let parts = kept.format_to_parts(case[3].to_number()).unwrap();
            let parts = parts.as_array().into_iter().flatten().map(|part| {
                let (kind, text) = (part["type"].to_text(), part["value"].to_text());
                let length = text.encode_utf16().count();
                match text.as_str().contains('\u{202f}') {
                    true => format!("{length} {kind}!"),
                    false => format!("{length} {kind}"),
                }
            });
            let parts = parts.collect::<Vec<_>>().join(", ");
            if case[5] != parts.as_str() {
                wrong.push(format!("{line}\n  {parts}"));
            }
        }
    }
    let count = wrong.len();
    wrong.truncate(20);
    assert!(wrong.is_empty(), "{count} are wrong:\n{}", wrong.join("\n"));
}
