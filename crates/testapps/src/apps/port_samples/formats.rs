use cargohold::{
    BeforeChangeArgs, Document, Result, Value,
    js::{Assign, DateFormat, Held, Js, KeptFormat, Map, NumberFormat, Prop, Shared, run, time_of},
    json,
};

fn lock_formats() -> Held<Map> {
    static FORMATS: Shared<Map> = Shared::new(Map::default);
    FORMATS.lock()
}

fn format_for(formats: &mut Map, time_zone: Option<&Value>) -> Result<Option<Value>> {
    let mut format: Option<Value> = formats.get(time_zone).cloned();
    if !format.is_truthy() {
        format = Some(
            DateFormat::new("en-CA")
                .try_time_zone(time_zone)?
                .year("numeric")
                .month("2-digit")
                .day("2-digit")
                .kept(),
        );
        formats.set(time_zone, &format);
    }
    Ok(format)
}

fn month_in(
    formats: &mut Map,
    value: Option<&Value>,
    time_zone: Option<&Value>,
) -> Result<Option<Value>> {
    let time_zone = time_zone.given_or("Europe/Paris");
    let parts = KeptFormat::of(format_for(formats, time_zone.as_ref())?)?
        .format_to_parts(time_of(value))?;
    Ok(Some(Value::from(format!(
        "{}-{}",
        parts
            .list()
            .and_then(|items| items.iter().find(|part| part.prop("type").is("year")))
            .prop("value")
            .defined_or("")
            .to_text(),
        parts
            .list()
            .and_then(|items| items.iter().find(|part| part.prop("type").is("month")))
            .prop("value")
            .defined_or("")
            .to_text()
    ))))
}

pub fn formats_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut formats = lock_formats();
    Ok(Some(
        Document::new()
            .with(
                "paris",
                month_in(
                    &mut formats,
                    Some(&Value::from("2027-02-28T23:30:00.000Z")),
                    None,
                )?,
            )
            .with(
                "lima",
                month_in(
                    &mut formats,
                    Some(&Value::from("2027-02-28T23:30:00.000Z")),
                    Some(&Value::from("America/Lima")),
                )?,
            ),
    ))
}

pub fn formats_before_change_2(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Ok(Some(
        Document::new()
            .with(
                "text",
                DateFormat::new("fr")
                    .time_zone("UTC")
                    .date_style("medium")
                    .time_style("short")
                    .try_format(time_of("2027-02-28T23:30:00.000Z"))?,
            )
            .with(
                "parts",
                DateFormat::new("en")
                    .time_zone("UTC")
                    .date_style("medium")
                    .time_style("short")
                    .format_to_parts(time_of("2027-02-28T23:30:00.000Z"))?,
            )
            .with(
                "prices",
                json!(["de", "en"]).list().map(|items| {
                    items
                        .iter()
                        .map(|language| {
                            Some(Value::from(
                                NumberFormat::new(language).currency("EUR").format(1234.5),
                            ))
                        })
                        .collect::<Value>()
                }),
            ),
    ))
}

pub fn formats_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let mut formats = lock_formats();
    match run(|| -> Result<_> {
        Ok(Some(Document::new().with(
            "month",
            month_in(&mut formats, args.data.prop("name"), None)?,
        )))
    }) {
        Ok(value) => value,
        Err(error) => Some(
            Document::new()
                .with("name", error.name.to_string())
                .with("message", &error.message),
        ),
    }
}

pub fn formats_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let mut formats = lock_formats();
    match run(|| -> Result<_> {
        Ok(Some(Document::new().with(
            "month",
            month_in(
                &mut formats,
                Some(&Value::from("2027-02-28T23:30:00.000Z")),
                args.data.prop("name"),
            )?,
        )))
    }) {
        Ok(value) => value,
        Err(error) => Some(
            Document::new()
                .with("name", error.name.to_string())
                .with("message", &error.message),
        ),
    }
}

pub fn formats_before_change_5(_: BeforeChangeArgs) -> Result<Option<Document>> {
    let day = DateFormat::new("en-GB")
        .month("long")
        .day("numeric")
        .time_zone("UTC");
    let types = day
        .format_to_parts(time_of("2027-02-28T23:30:00.000Z"))?
        .list()
        .map(|items| {
            items
                .iter()
                .map(|part| part.prop("type").cloned())
                .collect::<Value>()
        });
    Ok(Some(Document::new().with("types", &types).with("days", {
        let mut items = Vec::new();
        for own in json!(["2027-01-02", "2027-03-04"])
            .list()
            .into_iter()
            .flatten()
        {
            items.push(Value::from(day.try_format(time_of(own))?));
        }
        Value::Array(items)
    })))
}
