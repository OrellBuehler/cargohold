use cargohold::{
    Value,
    js::{Held, Shared},
    json,
};

pub fn lock_hook_events() -> Held<Option<Value>> {
    static HOOK_EVENTS: Shared<Option<Value>> = Shared::new(|| Some(json!([])));
    HOOK_EVENTS.lock()
}
