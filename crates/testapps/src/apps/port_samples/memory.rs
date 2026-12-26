use cargohold::{
    Value,
    js::{Held, Set, Shared, add},
    json,
};

pub fn lock_count() -> Held<Option<Value>> {
    static COUNT: Shared<Option<Value>> = Shared::new(|| Some(json!(10)));
    COUNT.lock()
}

pub fn lock_seen() -> Held<Set> {
    static SEEN: Shared<Set> = Shared::new(|| Set::new(json!(["b"])));
    SEEN.lock()
}

pub fn next_number(count: &mut Option<Value>) -> Option<Value> {
    *count = Some(add(&*count, 1));
    count.clone()
}
