use cargohold::{
    Cms, Document, Value,
    js::{Assign, Held, Js, Map, Prop, Shared, add, now_ms},
    json,
};

pub fn lock_store() -> Held<Map> {
    static STORE: Shared<Map> = Shared::new(Map::default);
    STORE.lock()
}

pub fn timer(_: Cms) {
    let now = now_ms();
    let mut store = lock_store();
    for item in store.entries().list().into_iter().flatten() {
        if item.prop(1).prop("resetTime").to_number() < now {
            store.delete(item.prop(0));
        }
    }
}

pub fn rate_limit(
    store: &mut Map,
    address: Option<&Value>,
    limit: Option<&Value>,
    window_ms: Option<&Value>,
) -> Option<Value> {
    let limit = limit.defined_or(5);
    let window_ms = window_ms.defined_or(60000);
    let now = now_ms();
    if store.len() > 10000 {
        for item in store.entries().list().into_iter().flatten() {
            if item.prop(1).prop("resetTime").to_number() < now {
                store.delete(item.prop(0));
            }
        }
    }
    if !store.get(address).is_truthy() || now > store.get(address).prop("resetTime").to_number() {
        store.set(
            address,
            Document::new()
                .with("count", 1)
                .with("resetTime", add(now, &window_ms)),
        );
        return Some(Value::from(
            Document::new()
                .with("success", true)
                .with("remaining", limit.to_number() - 1.0),
        ));
    }
    if store.get(address).prop("count").is_at_least(&limit) {
        return Some(json!({ "success": false, "remaining": 0 }));
    }
    let value = add(store.get(address).prop("count"), 1);
    store.get_mut(address).assign("count", value);
    Some(Value::from(Document::new().with("success", true).with(
        "remaining",
        limit.to_number() - store.get(address).prop("count").to_number(),
    )))
}
