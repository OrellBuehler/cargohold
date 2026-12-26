use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    js::{Append, Assign, Held, Js, Map, Prop, Shared, Take, add, keys, now_ms},
    json,
};
use http::StatusCode;

use crate::apps::port_samples::memory;

fn lock_attempts() -> Held<Map> {
    static ATTEMPTS: Shared<Map> = Shared::new(Map::default);
    ATTEMPTS.lock()
}

fn lock_hits() -> Held<Map> {
    static HITS: Shared<Map> = Shared::new(Map::default);
    HITS.lock()
}

fn lock_cache() -> Held<Map> {
    static CACHE: Shared<Map> =
        Shared::new(|| Map::new(json!([["b", { "hits": 0, "value": "first" }]])));
    CACHE.lock()
}

fn lock_totals() -> Held<Option<Value>> {
    static TOTALS: Shared<Option<Value>> = Shared::new(|| Some(json!({})));
    TOTALS.lock()
}

fn lock_last() -> Held<Option<Value>> {
    static LAST: Shared<Option<Value>> = Shared::new(|| Some(json!({ "names": [] })));
    LAST.lock()
}

fn lock_queue() -> Held<Option<Value>> {
    static QUEUE: Shared<Option<Value>> = Shared::new(|| Some(json!(["first"])));
    QUEUE.lock()
}

fn lock_latest() -> Held<Option<Value>> {
    static LATEST: Shared<Option<Value>> = Shared::new(|| Some(Value::Null));
    LATEST.lock()
}

fn lock_calls() -> Held<Option<Value>> {
    static CALLS: Shared<Option<Value>> = Shared::new(|| Some(json!(0)));
    CALLS.lock()
}

fn lock_is_open() -> Held<Option<Value>> {
    static IS_OPEN: Shared<Option<Value>> = Shared::new(|| Some(json!(true)));
    IS_OPEN.lock()
}

fn lock_label() -> Held<Option<Value>> {
    static LABEL: Shared<Option<Value>> = Shared::new(|| None);
    LABEL.lock()
}

fn is_limited(attempts: &mut Map, key: Option<&Value>) -> bool {
    let now = now_ms();
    if !attempts.get(key).is_truthy() || attempts.get(key).prop("until").to_number() < now {
        attempts.set(
            key,
            Document::new()
                .with("count", 1)
                .with("until", now + 60000.0),
        );
        return false;
    }
    if attempts.get(key).prop("count").to_number() >= 3.0 {
        return true;
    }
    let value = add(attempts.get(key).prop("count"), 1);
    attempts.get_mut(key).assign("count", value);
    false
}

fn remember(hits: &mut Map, key: Option<&Value>, time: Option<&Value>) -> Option<Value> {
    let now = now_ms();
    let mut recent: Option<Value> = hits.get(key).defined_or(json!([])).list().map(|items| {
        items
            .iter()
            .filter(|own| (now - own.to_number()) < 60000.0)
            .cloned()
            .collect::<Value>()
    });
    recent.append(time);
    hits.set(key, &recent);
    recent.length().to_json()
}

fn read(cache: &mut Map, key: Option<&Value>) -> Option<Value> {
    if cache.get(key).is_truthy() {
        let value = add(cache.get(key).prop("hits"), 1);
        cache.get_mut(key).assign("hits", value);
        return cache.get(key).prop("value").cloned();
    }
    if cache.len() >= 2 {
        let value = cache.keys().at(0);
        cache.delete(value);
    }
    cache.set(
        key,
        Document::new()
            .with("hits", 0)
            .with("value", format!("{}!", key.to_text())),
    );
    Some(Value::Null)
}

pub fn kept_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut count = memory::lock_count();
    let mut calls = lock_calls();
    *calls = Some(add(&*calls, 1));
    args.data.assign("calls", &*calls);
    args.data.assign("number", memory::next_number(&mut count));
    args.data.assign("count", &*count);
    Some(args.data)
}

pub fn kept_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    let mut attempts = lock_attempts();
    Some(
        Document::new()
            .with(
                "limited",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .map(|item| Some(Value::from(is_limited(&mut attempts, item.prop("name")))))
                        .collect::<Value>()
                }),
            )
            .with("size", attempts.len())
            .with("keys", attempts.keys()),
    )
}

pub fn kept_before_change_3(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut attempts = lock_attempts();
    if is_limited(&mut attempts, args.data.prop("name")) {
        return Err(Error::api(
            "Too many requests",
            StatusCode::TOO_MANY_REQUESTS,
        ));
    }
    Ok(Some(Document::new().with(
        "count",
        attempts.get(args.data.prop("name")).prop("count"),
    )))
}

pub fn kept_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let mut hits = lock_hits();
    Some(Document::new().with(
        "recent",
        args.data.prop("items").list().map(|items| {
            items
                .iter()
                .map(|item| remember(&mut hits, item.prop("name"), now_ms().to_json().as_ref()))
                .collect::<Value>()
        }),
    ))
}

pub fn kept_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let mut cache = lock_cache();
    let values = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| read(&mut cache, item.prop("name")))
            .collect::<Value>()
    });
    Some(Document::new().with("values", &values).with(
        "hits",
        cache.values().list().map(|items| {
            items
                .iter()
                .map(|entry| entry.prop("hits").cloned())
                .collect::<Value>()
        }),
    ))
}

pub fn kept_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let mut totals = lock_totals();
    for item in args.data.prop("items").list().into_iter().flatten() {
        let value = add(
            totals.prop(&item.prop("name").to_text()).defined_or(0),
            item.prop("quantity").defined_or(1),
        );
        totals.assign(&item.prop("name").to_text(), value);
    }
    if totals.has("é") {
        totals.assign_at(&["é"], None::<Value>);
    }
    Some(
        Document::new()
            .with("totals", Document::new().with_all(&*totals))
            .with("names", keys(&*totals)),
    )
}

pub fn kept_before_change_7(args: BeforeChangeArgs) -> Option<Document> {
    let mut last = lock_last();
    let before = last.prop("name").cloned();
    last.assign("name", args.data.prop("name"));
    last.append_at(&["names"], args.data.prop("name"));
    if last.prop("names").length().to_number() > 2.0 {
        last.take_first_at(&["names"]);
    }
    Some(
        Document::new()
            .with("before", &before)
            .with("now", last.prop("name"))
            .with("names", last.prop("names")),
    )
}

pub fn kept_before_change_8(args: BeforeChangeArgs) -> Option<Document> {
    let mut queue = lock_queue();
    queue.append_all(args.data.prop("tags"));
    let mut done: Option<Value> = Some(json!([]));
    while queue.length().to_number() > 2.0 {
        done.append(queue.take_first());
    }
    Some(
        Document::new()
            .with("done", &done)
            .with("left", queue.length()),
    )
}

pub fn kept_before_change_9(args: BeforeChangeArgs) -> Option<Document> {
    let mut latest = lock_latest();
    let mut is_open = lock_is_open();
    let mut label = lock_label();
    let previous = latest.clone();
    *latest = args.data.prop("items").prop(0).cloned();
    *is_open = Some(Value::from(!is_open.is_truthy()));
    *label = label.defined_or(args.data.prop("name"));
    Some(
        Document::new()
            .with("previous", &previous)
            .with("latest", &*latest)
            .with("isOpen", &*is_open)
            .with("label", &*label),
    )
}

pub fn kept_before_change_10(args: BeforeChangeArgs) -> Option<Document> {
    let mut seen = memory::lock_seen();
    let is_new = !seen.contains(args.data.prop("name"));
    seen.add(args.data.prop("name"));
    for name in seen.values().list().into_iter().flatten() {
        if name.length().to_number() > 5.0 {
            seen.delete(name);
        }
    }
    Some(
        Document::new()
            .with("isNew", is_new)
            .with("all", seen.values())
            .with("size", seen.len()),
    )
}

pub fn kept_before_change_11(args: BeforeChangeArgs) -> Option<Document> {
    let mut attempts = lock_attempts();
    for item in attempts.entries().list().into_iter().flatten() {
        if item.prop(1).prop("count").to_number() > 1.0 {
            attempts.delete(item.prop(0));
        }
    }
    for item_2 in attempts.entries().list().into_iter().flatten() {
        if item_2.prop(0).is(args.data.prop("name")) {
            attempts.delete(item_2.prop(0));
        }
    }
    Some(Document::new().with("left", attempts.len()))
}

pub fn kept_before_change_12(_: BeforeChangeArgs) -> Option<Document> {
    let mut calls = lock_calls();
    let mut hits = lock_hits();
    let all = hits.entries().list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(format!(
                    "{}: {}",
                    item.prop(0).to_text(),
                    item.prop(1).length().to_text()
                )))
            })
            .collect::<Value>()
    });
    hits.clear();
    *calls = Some(json!(0));
    Some(Document::new().with("all", &all).with("size", hits.len()))
}
