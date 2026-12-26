use cargohold::{
    Document, Endpoint, Find, LocalApi, Req, Response, Result, Value,
    http::StatusCode,
    js::{
        Append, Assign, Js, Map, Prop, Take, add, from_entries, log, run, set_utc_hours, time_of,
        valid_iso_date,
    },
    json, json_response,
};

pub fn revenue() -> Endpoint {
    Endpoint::get("/revenue", revenue_handler)
}

async fn revenue_handler(req: Req) -> Result<Response> {
    let source = req.cms.find(Find::new("orders").limit(0)).await?;
    let mut by_day = Map::default();
    let mut by_state = Map::default();
    for order in &source.docs {
        let mut day = time_of(order.prop("createdAt"));
        day = set_utc_hours(day, [0.0, 0.0, 0.0, 0.0]);
        let key = valid_iso_date(day)?;
        if !by_day.contains(&key) {
            by_day.set(&key, json!([]));
        }
        by_day.get_mut(&key).append(order.prop("total"));
        let value = add(
            by_state.get(order.prop("state")).truthy_or(0),
            order.prop("total"),
        );
        by_state.set(order.prop("state"), value);
    }
    let mut days: Option<Value> = by_day.entries().list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(Document::new().with("day", item.prop(0)).with(
                    "sum",
                    run(|| {
                        let mut sum: Option<Value> = Some(json!(0));
                        for total in item.prop(1).list().into_iter().flatten() {
                            sum = run(|| Some(add(&sum, total)));
                        }
                        sum
                    }),
                )))
            })
            .collect::<Value>()
    });
    days.rearrange(|list| {
        list.sorted(|a, b| {
            if a.prop("day").is_below(b.prop("day")) {
                -1.0
            } else {
                1.0
            }
        })
    });
    for item in by_state.entries().list().into_iter().flatten() {
        log::info(format!(
            "{}: {}",
            item.prop(0).to_text(),
            item.prop(1).to_text()
        ));
    }
    let others = days.slice(1, None::<Value>);
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("days", &others)
            .with("first", days.prop(0))
            .with("states", from_entries(by_state.entries()))
            .with("total", by_state.len()),
    )
}
