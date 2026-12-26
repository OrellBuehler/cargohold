use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Assign, DateFormat, Js, NumberFormat, Prop, add, local_time, run, time_of},
    json,
};

pub fn country_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = NumberFormat::new("de-CH").currency("CHF").format(run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item in args.data.prop("items").list().into_iter().flatten() {
            sum = run(|| Some(add(&sum, item.prop("price"))));
        }
        sum
    }));
    args.data.assign("total", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item_2| {
                Some(Value::from(
                    NumberFormat::new("de-CH")
                        .currency("CHF")
                        .format(item_2.prop("price").to_number() * 1234.5),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("prices", value);
    Some(args.data)
}

pub fn country_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = json!(["de-CH", "fr-CH", "en-GB", "ja", "pt-BR"])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|language| {
                    Some(Value::from(
                        NumberFormat::new(language).currency("EUR").format(
                            args.data.prop("items").prop(0).prop("price").to_number() * 1500.0,
                        ),
                    ))
                })
                .collect::<Value>()
        });
    args.data.assign("prices", value);
    Some(args.data)
}

pub fn country_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = NumberFormat::default().shown(args.data.prop("items").prop(0).prop("quantity"));
    args.data.assign("count", value);
    let value = NumberFormat::new("de").shown(args.data.prop("name"));
    args.data.assign("name", value);
    let value = NumberFormat::new("de-DE")
        .format(args.data.prop("items").length().to_number() * 1234567.891);
    args.data.assign("large", value);
    let value = NumberFormat::new("fr")
        .percent()
        .min_digits(1)
        .format(args.data.prop("items").prop(0).prop("price").to_number() / 7.0);
    args.data.assign("part", value);
    let value = NumberFormat::new("en-US")
        .max_significant_digits(3)
        .format(args.data.prop("items").prop(0).prop("price").to_number() * 987.654);
    args.data.assign("short", value);
    Some(args.data)
}

pub fn country_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let is_whole = args.data.prop("items").prop(0).prop("price").is_whole();
    let format = NumberFormat::new("en-US")
        .currency(if args.data.prop("vat").is_truthy() {
            "USD"
        } else {
            "JPY"
        })
        .min_digits(if is_whole {
            Some(json!(0))
        } else {
            Some(json!(2))
        })
        .max_digits(2);
    let value = format!(
        "{} ({})",
        format.format(args.data.prop("items").prop(0).prop("price")),
        format.format(-5)
    );
    args.data.assign("label", value);
    Some(args.data)
}

pub fn country_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = json!(["de-CH", "fr-CH", "en-GB", "ja", "pt-BR"])
        .list()
        .map(|items| {
            items
                .iter()
                .map(|language| {
                    Some(Value::from(
                        DateFormat::new(language)
                            .day("numeric")
                            .month("long")
                            .year("numeric")
                            .weekday("long")
                            .time_zone("UTC")
                            .format(time_of(args.data.prop("start"))),
                    ))
                })
                .collect::<Value>()
        });
    args.data.assign("dates", value);
    Some(args.data)
}

pub fn country_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let start = time_of(args.data.prop("start"));
    args.data.assign(
        "day",
        DateFormat::new("de-CH")
            .time_zone("Europe/Zurich")
            .format(start),
    );
    args.data.assign(
        "time",
        DateFormat::new("en-US")
            .with_time()
            .time_zone("America/New_York")
            .format(start),
    );
    args.data.assign(
        "both",
        DateFormat::new("en-GB")
            .with_date()
            .with_time()
            .time_zone("Asia/Kolkata")
            .format(start),
    );
    args.data.assign(
        "usual",
        format!(
            "{} {}",
            DateFormat::default().format(start),
            DateFormat::default()
                .hour("2-digit")
                .minute("2-digit")
                .format(start)
        ),
    );
    Some(args.data)
}

pub fn country_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let start = time_of(args.data.prop("start"));
    args.data.assign(
        "long",
        DateFormat::new("de")
            .date_style("full")
            .time_style("short")
            .time_zone("UTC")
            .format(start),
    );
    args.data.assign(
        "short",
        DateFormat::new("en-US")
            .date_style("medium")
            .time_zone("UTC")
            .format(start),
    );
    args.data.assign(
        "mixed",
        DateFormat::new("en-US")
            .with_date()
            .hour("numeric")
            .minute("2-digit")
            .time_zone("UTC")
            .format(start),
    );
    args.data.assign(
        "hour",
        DateFormat::new("en-US")
            .hour("numeric")
            .hour12(false)
            .time_zone("UTC")
            .format(start)
            .to_number(),
    );
    Some(args.data)
}

pub fn country_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .zip(0i64..)
            .map(|(_, index)| {
                DateFormat::new("it")
                    .month("long")
                    .format(local_time([2026.0, (index as f64) * 5.0, 1.0]))
                    .upper_case()
                    .to_json()
            })
            .collect::<Value>()
    });
    args.data.assign("months", value);
    let value = DateFormat::new("en-US")
        .weekday("short")
        .format(time_of(args.data.prop("name")));
    args.data.assign("weekday", value);
    Some(args.data)
}
