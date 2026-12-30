use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    js::{
        Assign, Js, Prop, Take, date_of, get_utc_date, get_utc_full_year, get_utc_month, iso_date,
        run, time_of, valid_iso_date,
    },
};

fn latest(values: Option<&Value>) -> Option<f64> {
    let mut last: Option<f64> = None;
    for value in values.each().iter() {
        let date = time_of(value);
        if last.is_none() || date > last.unwrap_or_default() {
            last = Some(date);
        }
    }
    last
}

pub fn moments_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let start = if args.data.prop("name").is_truthy() {
        Some(time_of(args.data.prop("start")))
    } else {
        None
    };
    let end = if args.data.prop("vat").is_truthy() {
        Some(time_of("2026-04-10"))
    } else {
        None
    };
    args.data
        .assign("start", start.and_then(iso_date).or_null());
    args.data.assign("end", end.and_then(iso_date));
    args.data.assign("hasEnd", end.is_some());
    args.data.assign(
        "isEarly",
        start.is_some() && start.unwrap_or_default() < time_of("2024-02-15T00:00:00Z"),
    );
    args.data.assign(
        "isLate",
        if end.is_some() {
            end.unwrap_or(f64::NAN) >= time_of("2024-02-15T00:00:00Z")
        } else {
            false
        },
    );
    args.data.assign(
        "isOpen",
        if start.is_some() && (end.is_none() || end.unwrap_or(f64::NAN) > start.unwrap_or_default())
        {
            "open"
        } else {
            "closed"
        },
    );
    Some(args.data)
}

pub fn moments_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    let start = if args.data.prop("name").is_truthy() {
        Some(time_of(args.data.prop("start")))
    } else {
        None
    };
    Some(
        args.data
            .with("time", start.defined_or(0))
            .with(
                "iso",
                if start.is_some() {
                    iso_date(start.unwrap_or(f64::NAN)).to_json()
                } else {
                    Some(Value::Null)
                },
            )
            .with("chained", start.and_then(iso_date))
            .with("year", start.map(get_utc_full_year))
            .with(
                "day",
                start.and_then(iso_date).slice(0, 10).defined_or("none"),
            )
            .with(
                "safe",
                start.unwrap_or_else(|| time_of("2024-02-15T00:00:00Z")),
            )
            .with(
                "other",
                iso_date(start.unwrap_or_else(|| time_of("2024-02-15T00:00:00Z"))),
            ),
    )
}

pub fn moments_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let times = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    Some(Value::from(format!(
                        "2024-0{}-1{}",
                        (item.prop("id").to_number() + 1.0).to_text(),
                        item.prop("names").length().defined_or(5).to_text()
                    )))
                })
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .map(|day| iso_date(time_of(day)).to_json())
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .map(|date| time_of(date).to_json())
                .collect::<Value>()
        });
    let mut dates: Option<Value> = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    Some(Value::from(format!(
                        "2024-0{}-1{}",
                        (item.prop("id").to_number() + 1.0).to_text(),
                        item.prop("names").length().defined_or(5).to_text()
                    )))
                })
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .map(|day| iso_date(time_of(day)).to_json())
                .collect::<Value>()
        });
    dates.rearrange(|list| list.sorted(|one, two| time_of(two) - time_of(one)));
    Some(
        args.data
            .with("times", &times)
            .with("dates", &dates)
            .with("first", date_of(dates.prop(0)).map(get_utc_date))
            .with(
                "months",
                dates.list().map(|items| {
                    items
                        .iter()
                        .map(|date| (get_utc_month(time_of(date)) + 1.0).to_json())
                        .collect::<Value>()
                }),
            )
            .with(
                "isos",
                dates
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|date| time_of(date) > time_of("2024-02-15T00:00:00Z"))
                            .cloned()
                            .collect::<Value>()
                    })
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|date| iso_date(time_of(date)).to_json())
                            .collect::<Value>()
                    }),
            ),
    )
}

pub fn moments_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let start = if args
        .data
        .prop("name")
        .truthy_and(args.data.prop("start"))
        .is_truthy()
    {
        Some(time_of(
            args.data.prop("name").truthy_and(args.data.prop("start")),
        ))
    } else {
        None
    };
    let end = if (if args.data.prop("vat").is_truthy() {
        Some(Value::from("2026-04-10"))
    } else {
        Some(Value::Null)
    })
    .is_truthy()
    {
        Some(time_of(if args.data.prop("vat").is_truthy() {
            Some(Value::from("2026-04-10"))
        } else {
            Some(Value::Null)
        }))
    } else {
        None
    };
    let Some(start) = start else {
        return Some(args.data.with("span", Value::Null));
    };
    Some(
        args.data
            .with(
                "span",
                run(|| {
                    let Some(end) = end else {
                        return Some(Value::from("open"));
                    };
                    let days = (((end - start) / 86400000.0) + 0.5).floor();
                    Some(Value::from(format!("{} days", days.to_text())))
                }),
            )
            .with(
                "late",
                end.is_some() && end.unwrap_or(f64::NAN) > time_of("2024-02-15T00:00:00Z"),
            )
            .with("start", iso_date(start)),
    )
}

pub fn moments_before_change_5(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let last = latest(
        args.data
            .prop("items")
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        Some(Value::from(format!(
                            "2024-0{}-1{}",
                            (item.prop("id").to_number() + 1.0).to_text(),
                            item.prop("names").length().defined_or(5).to_text()
                        )))
                    })
                    .collect::<Value>()
            })
            .as_ref(),
    );
    let Some(last) = last else {
        return Err(Error::internal("No days").with_name("Error"));
    };
    args.data.assign("last", valid_iso_date(last)?);
    args.data
        .assign("next", iso_date(time_of(last + 86400000.0)));
    Ok(Some(args.data))
}

pub fn moments_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut next: Option<f64> = None;
    if args.data.prop("name").is_truthy() {
        next = Some(time_of(args.data.prop("start")));
    }
    if args.data.prop("tags").length().is_truthy() && next.is_none() {
        next = Some(time_of(
            args.data
                .prop("items")
                .list()
                .map(|items| {
                    items
                        .iter()
                        .map(|item| {
                            Some(Value::from(format!(
                                "2024-0{}-1{}",
                                (item.prop("id").to_number() + 1.0).to_text(),
                                item.prop("names").length().defined_or(5).to_text()
                            )))
                        })
                        .collect::<Value>()
                })
                .prop(0),
        ));
    }
    if next.is_some() && next.unwrap_or(f64::NAN) < time_of("2024-02-15T00:00:00Z") {
        next = None;
    }
    args.data.assign("next", next.and_then(iso_date));
    args.data.assign("month", next.map(get_utc_month));
    Some(args.data)
}

pub fn moments_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let plan = Document::new()
        .with(
            "at",
            iso_date(if args.data.prop("name").is_truthy() {
                time_of(args.data.prop("start"))
            } else {
                time_of(0)
            }),
        )
        .with(
            "until",
            args.data
                .prop("vat")
                .truthy_and(iso_date(time_of("2026-04-10"))),
        );
    args.data.assign("at", time_of(plan.prop("at")));
    args.data.assign(
        "until",
        if plan.prop("until").is_truthy() {
            iso_date(time_of(plan.prop("until"))).to_json()
        } else {
            Some(Value::from("never"))
        },
    );
    Some(args.data)
}
