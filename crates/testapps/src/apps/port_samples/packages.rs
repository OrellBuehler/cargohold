use cargohold::{
    BeforeChangeArgs, Document, Result, Value,
    js::{
        Assign, Js, Prop, date_fns, escaped_html, iso_date, lodash, time_of, valid_iso_date,
        without,
    },
    json,
};

pub fn packages_before_change(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let start = date_fns::parse_iso(args.data.prop("start"));
    let end = date_fns::add_months(start, 1.0);
    args.data
        .assign("isLater", end > start && !end.is_below(start));
    args.data
        .assign("days", date_fns::difference_in_calendar_days(end, start));
    let value = date_fns::difference_in_hours(
        time_of(args.data.prop("start")),
        date_fns::sub_hours(start, 5.0),
    );
    args.data.assign("hours", value);
    args.data.assign(
        "label",
        format!(
            "{} - {}",
            date_fns::format(start, "dd.MM.yyyy HH:mm")?,
            date_fns::format(end, "PPP")?
        ),
    );
    args.data.assign("end", valid_iso_date(end)?);
    Ok(Some(args.data))
}

pub fn packages_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    if time_of(args.data.prop("start")).is_nan() || time_of(args.data.prop("name")).is_nan() {
        args.data.assign("reason", "Not a date");
        return Some(args.data);
    }
    let value = date_fns::is_weekend(time_of(args.data.prop("start")));
    args.data.assign("isWeekend", value);
    Some(args.data)
}

pub fn packages_before_change_3(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = date_fns::format_in(time_of(args.data.prop("start")), "d. MMMM yyyy", "de")?;
    args.data.assign("month", value);
    let value = date_fns::format_in(
        time_of(args.data.prop("start")),
        "EEEE",
        if args.data.prop("name").is_truthy() {
            "de"
        } else {
            "enUS"
        },
    )?;
    args.data.assign("weekday", value);
    let value = date_fns::format_in(time_of(args.data.prop("start")), "PPPP", "fr")?;
    args.data.assign("french", value);
    let value = date_fns::format(
        date_fns::start_of_week(time_of(args.data.prop("start")), date_fns::first_day("de")),
        "yyyy-MM-dd",
    )?;
    args.data.assign("week", value);
    let value = date_fns::format_iso(date_fns::start_of_week(
        time_of(args.data.prop("start")),
        1.0,
    ))?;
    args.data.assign("monday", value);
    Ok(Some(args.data))
}

pub fn packages_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let last = date_fns::latest([time_of(args.data.prop("start")), time_of("2026-02-01")]);
    let value = iso_date(date_fns::add(
        last,
        date_fns::Duration {
            days: 1.0,
            hours: args.data.prop("items").length().to_number(),
            ..Default::default()
        },
    ));
    args.data.assign("last", value);
    let value = date_fns::is_within_interval(
        time_of(args.data.prop("start")),
        time_of("2026-01-01"),
        date_fns::end_of_month(time_of("2026-01-01")),
    );
    args.data.assign("isInside", value);
    let value = date_fns::is_same_month(last, time_of(args.data.prop("start")));
    args.data.assign("isSameMonth", value);
    Some(args.data)
}

pub fn packages_before_change_5(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = {
        let mut items = Vec::new();
        for (_, index) in args
            .data
            .prop("items")
            .list()
            .into_iter()
            .flatten()
            .zip(0i64..)
        {
            items.push(Value::from(date_fns::format(
                date_fns::add_days(time_of(args.data.prop("start")), index as f64),
                "P",
            )?));
        }
        Value::Array(items)
    };
    args.data.assign("dates", value);
    let value = {
        let mut items_2 = Vec::new();
        for item_2 in json!([args.data.prop("start").cloned(), "2026-05-01"])
            .list()
            .into_iter()
            .flatten()
        {
            items_2.push(Value::from(date_fns::format(
                time_of(item_2),
                "dd.MM.yyyy",
            )?));
        }
        Value::Array(items_2)
    };
    args.data.assign("labels", value);
    let value = json!([args.data.prop("start").cloned(), "2026-05-01", "2025-05-01"])
        .sorted(|a, b| date_fns::compare_desc(time_of(a), time_of(b)));
    args.data.assign("sorted", value);
    Ok(Some(args.data))
}

pub fn packages_before_change_6(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = if args.data.prop("lines").is_nullish() {
        None
    } else {
        Some({
            let mut items = Vec::new();
            for line in args.data.prop("lines").list().into_iter().flatten() {
                items.push(Value::from(date_fns::format(
                    time_of(line.prop("date")),
                    "yyyy",
                )?));
            }
            Value::Array(items)
        })
    };
    args.data.assign("lines", value);
    Ok(Some(args.data))
}

pub fn packages_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = format!(
        "<p>{}</p>",
        escaped_html(format!("{} & \"more\"", args.data.prop("name").to_text()))
    );
    args.data.assign("html", value);
    let value = lodash::kebab_case(args.data.prop("name"));
    args.data.assign("slug", value);
    let value = lodash::start_case(format!("{} is-a name", args.data.prop("name").to_text()));
    args.data.assign("title", value);
    let value = lodash::truncate(
        format!("{}, which is a long name", args.data.prop("name").to_text()),
        12,
        "...",
    );
    args.data.assign("short", value);
    let value = lodash::words(args.data.prop("name")).length();
    args.data.assign("words", value);
    Some(args.data)
}

pub fn packages_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = lodash::uniq_by(args.data.prop("items"), "id");
    args.data.assign("unique", value);
    let value = Some(Value::from(lodash::group_by(
        args.data.prop("items"),
        "name",
    )));
    args.data.assign("groups", value);
    let value = Some(Value::from(lodash::key_by(args.data.prop("items"), "id")));
    args.data.assign("byId", value);
    let value = lodash::sum_by(args.data.prop("items"), "price");
    args.data.assign("total", value);
    let value = lodash::order_by(
        args.data.prop("items"),
        &["name", "price"],
        &["desc", "asc"],
    );
    args.data.assign("order", value);
    let value = lodash::sort_by(args.data.prop("items"), &["price"]);
    args.data.assign("cheap", value);
    let value = lodash::chunk(args.data.prop("tags"), 2);
    args.data.assign("pairs", value);
    Some(args.data)
}

pub fn packages_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = lodash::get(&args.data, "items[0].names[0]").defined_or("none");
    args.data.assign("first", value);
    let value = args
        .data
        .prop("content")
        .prop("root")
        .prop("children")
        .prop(0)
        .prop("text")
        .defined_or("none");
    args.data.assign("text", value);
    let value = lodash::get(&args.data, json!(["a", "b"])).defined_or(Value::Null);
    args.data.assign("missing", value);
    let value =
        lodash::is_empty(args.data.prop("tags")) || lodash::is_empty(args.data.prop("lines"));
    args.data.assign("isEmpty", value);
    let value = Some(Value::from(without(
        lodash::pick(&args.data, &["name", "vat", "password"]),
        &["password"],
    )));
    args.data.assign("plain", value);
    Some(args.data)
}

pub fn packages_before_change_10(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut copy: Option<Value> = args.data.prop("items").prop(0).cloned();
    copy.assign("price", 3);
    let value = lodash::is_equal(&copy, args.data.prop("items").prop(0));
    args.data.assign("isSame", value);
    let value = args.data.prop("name").type_of() == "string" && !args.data.prop("vat").is_nullish();
    args.data.assign("isNamed", value);
    let value = lodash::compact(args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| item.prop("quantity").cloned())
            .collect::<Value>()
    }));
    args.data.assign("items", value);
    Some(args.data)
}
