use std::sync::LazyLock;

use cargohold::{
    BeforeChangeArgs, BoxFuture, Document, Result, Value,
    js::{Append, Assign, Common, Js, Prop, Url, time_of, valid_iso_date},
    json,
};

fn parents() -> &'static Value {
    static PARENTS: LazyLock<Value> =
        LazyLock::new(|| json!({ "abc": "bcd", "bcd": "cde", "cde": "abc", "b": "a" }));
    &PARENTS
}

fn stored(text: Option<&Value>) -> Option<Value> {
    Some(Value::from(
        Document::new()
            .with("text", text)
            .with("size", text.length()),
    ))
}

fn parent_of(value: Option<&Value>) -> Option<Value> {
    if value.type_of() != "string" {
        return Some(Value::Null);
    }
    parents().prop(&value.to_text()).defined_or(Value::Null)
}

fn link(route: Option<&Value>, name: Option<&Value>) -> Option<Value> {
    let own = format!("{}/{}", route.to_text(), name.to_text());
    Some(Value::from(
        Document::new()
            .with("own", &own)
            .with("upper", own.upper_case()),
    ))
}

fn embedded(value: Option<&Value>) -> Option<Value> {
    let Ok(mut url) = Url::new(value) else {
        return value.cloned();
    };
    if url.hostname() == "example.com" {
        url.set_pathname("/embed");
        return Some(Value::from(url.to_string()));
    }
    url.delete_param("t");
    url.set_hash("");
    Some(Value::from(url.href()))
}

async fn each<'f>(
    work: impl Fn(Option<Value>) -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
) -> Result<()> {
    for at in json!([1, 2]).each().iter() {
        work(at.to_json()).await?;
    }
    Ok(())
}

pub fn moves_before_change(args: BeforeChangeArgs) -> Option<Document> {
    let name = format!("{}-1", args.data.prop("name").to_text());
    let row = stored(Some(&Value::from(name.clone())));
    Some(args.data.with("name", &name).with("row", &row).with(
        "more",
        json!([name, Some(Value::from(Document::new().with("name", &name)))]),
    ))
}

pub fn moves_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    let name = args.data.prop("name").defined_or("none").to_text();
    let mut rows: Option<Value> = Some(json!([]));
    for at in 0..3 {
        let row = stored(Some(&Value::from(name.clone())));
        rows.append(
            Document::new()
                .with("at", at)
                .with("name", &name)
                .with("row", &row),
        );
    }
    Some(args.data.with("rows", &rows))
}

pub fn moves_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let first = parent_of(args.data.prop("name"));
    let mut seen: Option<Value> = Some(json!([]));
    let mut own: Option<Value> = first.clone();
    while !own.is_null() {
        if seen.includes(&own) {
            break;
        }
        seen.append(&own);
        own = parent_of(own.as_ref());
    }
    Some(args.data.with("first", &first).with("seen", &seen))
}

pub fn moves_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        args.data.clone().with(
            "links",
            json!([
                "https://example.com/a?t=1",
                "https://example.org/watch?t=1&v=2#x",
                "no address",
                args.data.prop("name").to_text()
            ])
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item| embedded(Some(item)))
                    .collect::<Value>()
            }),
        ),
    )
}

pub async fn moves_before_change_5(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let rows_lock: Common<Option<Value>> = Common::new(Some(json!([])));
    let name = format!("{}!", args.data.prop("name").to_text());
    let at = time_of(1700000000000_i64);
    for round in json!(["a", "b"]).each().iter() {
        each(|count| {
            let rows_lock = &rows_lock;
            let name = &name;
            let round = &round;
            Box::pin(async move {
                let mut rows = rows_lock.lock();
                rows.append(
                    Document::new()
                        .with("count", &count)
                        .with("name", name)
                        .with("round", round)
                        .with("time", valid_iso_date(at)?),
                );
                Ok(None)
            })
        })
        .await?;
    }
    let rows = rows_lock.lock();
    Ok(Some(
        args.data
            .with_all(link(Some(&Value::from(name)), Some(&Value::from("x"))))
            .with("rows", &*rows)
            .with("most", 5000000000_i64),
    ))
}
