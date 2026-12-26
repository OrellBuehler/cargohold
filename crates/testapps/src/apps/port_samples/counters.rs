use cargohold::{
    BeforeChangeArgs, Document, Result, Value,
    js::{
        Append, Assign, Held, Js, Map, Prop, Shared, Take, add, clear_timer, from_entries,
        join_lists, now_ms, set_interval, set_timeout, sleep,
    },
    json,
};

fn lock_entries() -> Held<Map> {
    static ENTRIES: Shared<Map> = Shared::new(Map::default);
    ENTRIES.lock()
}

fn lock_buckets() -> Held<Map> {
    static BUCKETS: Shared<Map> = Shared::new(Map::default);
    BUCKETS.lock()
}

fn lock_recent() -> Held<Map> {
    static RECENT: Shared<Map> = Shared::new(Map::default);
    RECENT.lock()
}

fn lock_by_name() -> Held<Option<Value>> {
    static BY_NAME: Shared<Option<Value>> = Shared::new(|| Some(json!({})));
    BY_NAME.lock()
}

fn lock_timers() -> Held<Map> {
    static TIMERS: Shared<Map> = Shared::new(Map::default);
    TIMERS.lock()
}

fn lock_fired() -> Held<Option<Value>> {
    static FIRED: Shared<Option<Value>> = Shared::new(|| Some(json!([])));
    FIRED.lock()
}

fn lock_timer() -> Held<Option<Value>> {
    static TIMER: Shared<Option<Value>> = Shared::new(|| None);
    TIMER.lock()
}

fn take(buckets: &mut Map, key: Option<&Value>) -> bool {
    let mut bucket: Option<Value> = buckets
        .get(key)
        .defined_or(json!({ "left": 2, "names": [] }));
    let value = bucket.prop("left").to_number() - 1.0;
    bucket.assign("left", value);
    bucket.append_at(&["names"], key);
    buckets.set(key, &bucket);
    bucket.prop("left").to_number() >= 0.0
}

fn is_allowed(recent: &mut Map, key: Option<&Value>) -> bool {
    let now = now_ms();
    let mut times: Option<Value> = recent.get(key).defined_or(json!([])).list().map(|items| {
        items
            .iter()
            .filter(|time| (now - time.to_number()) < 60000.0)
            .cloned()
            .collect::<Value>()
    });
    if times.length().to_number() >= 2.0 {
        return false;
    }
    times.append(now);
    recent.set(key, &times);
    true
}

pub fn counters_before_change(args: BeforeChangeArgs) -> Option<Document> {
    let mut entries = lock_entries();
    if !entries.get(args.data.prop("name")).is_truthy() {
        entries.set(args.data.prop("name"), json!({ "count": 0, "names": [] }));
    }
    let value = add(entries.get(args.data.prop("name")).prop("count"), 1);
    entries
        .get_mut(args.data.prop("name"))
        .assign("count", value);
    entries
        .get_mut(args.data.prop("name"))
        .append_at(&["names"], args.data.prop("tags").prop(0));
    Some(
        Document::new()
            .with("count", entries.get(args.data.prop("name")).prop("count"))
            .with("all", entries.values()),
    )
}

pub fn counters_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    let mut entries = lock_entries();
    if !entries.get(args.data.prop("name")).is_truthy()
        || entries
            .get(args.data.prop("name"))
            .prop("count")
            .to_number()
            > 1.0
    {
        entries.set(args.data.prop("name"), json!({ "count": 10 }));
    }
    let value = add(
        entries.get(args.data.prop("name")).prop("count"),
        args.data.prop("tags").length(),
    );
    entries
        .get_mut(args.data.prop("name"))
        .assign("count", value);
    Some(
        Document::new()
            .with("entry", entries.get(args.data.prop("name")))
            .with("kept", entries.get(args.data.prop("name")).prop("count")),
    )
}

pub fn counters_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let mut buckets = lock_buckets();
    Some(
        Document::new()
            .with("isAllowed", take(&mut buckets, args.data.prop("name")))
            .with("again", take(&mut buckets, Some(&Value::from("x"))))
            .with("left", buckets.get("x").prop("left")),
    )
}

pub fn counters_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let mut recent = lock_recent();
    Some(
        Document::new()
            .with("first", is_allowed(&mut recent, args.data.prop("name")))
            .with(
                "others",
                args.data.prop("tags").list().map(|items| {
                    items
                        .iter()
                        .map(|tag| Some(Value::from(is_allowed(&mut recent, Some(tag)))))
                        .collect::<Value>()
                }),
            ),
    )
}

pub fn counters_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let mut by_name = lock_by_name();
    for item in args.data.prop("items").list().into_iter().flatten() {
        if !by_name.prop(&item.prop("name").to_text()).is_truthy() {
            by_name.assign(&item.prop("name").to_text(), json!({ "count": 0 }));
        }
        let value = add(
            by_name.prop(&item.prop("name").to_text()).prop("count"),
            item.prop("price"),
        );
        by_name.assign_at(&[&item.prop("name").to_text(), "count"], value);
    }
    Some(Document::new().with_all(&*by_name))
}

pub fn counters_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let mut groups = Map::default();
    for item in args.data.prop("items").list().into_iter().flatten() {
        if !groups.get(item.prop("name")).is_truthy() {
            groups.set(item.prop("name"), json!({ "names": [], "total": 0 }));
        }
        let value = add(
            groups.get(item.prop("name")).prop("total"),
            item.prop("price"),
        );
        groups.get_mut(item.prop("name")).assign("total", value);
        groups
            .get_mut(item.prop("name"))
            .append_at(&["names"], item.prop("name"));
    }
    Some(Document::new().with("groups", from_entries(groups.entries())))
}

pub fn counters_before_change_7(args: BeforeChangeArgs) -> Option<Document> {
    let mut lengths = Map::default();
    for tag in args.data.prop("tags").list().into_iter().flatten() {
        let mut same: Option<Value> = lengths.get(tag.length()).truthy_or(json!([]));
        same.append(tag);
        lengths.set(tag.length(), &same);
    }
    Some(Document::new().with("lengths", lengths.entries()))
}

pub fn counters_before_change_8(args: BeforeChangeArgs) -> Option<Document> {
    let mut kept: Option<Value> = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .filter(|item| item.prop("price").to_number() > 0.0)
            .cloned()
            .collect::<Value>()
    });
    kept.append(json!({ "name": "new" }));
    Some(
        Document::new()
            .with("count", args.data.prop("items").length())
            .with("kept", kept.length()),
    )
}

pub async fn counters_before_change_9(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut timers = lock_timers();
    for tag in join_lists([
        args.data.prop("tags").cloned(),
        args.data.prop("tags").cloned(),
    ])
    .list()
    .into_iter()
    .flatten()
    {
        clear_timer(timers.get(tag));
        let value = {
            let tag = tag.clone();
            set_timeout(1, async move {
                let tag = &tag;
                let mut timers = lock_timers();
                let mut fired = lock_fired();
                timers.delete(tag);
                fired.append(tag);
                Ok(())
            })
        };
        timers.set(tag, value);
    }
    drop(timers);
    sleep(20).await;
    let timers = lock_timers();
    let mut fired = lock_fired();
    let names: Option<Value> = fired.splice(0, None::<Value>, Value::Null);
    Ok(Some(
        Document::new()
            .with("left", timers.len())
            .with("names", names.sorted_as_texts()),
    ))
}

pub async fn counters_before_change_10(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut timer = lock_timer();
    if timer.is_truthy() {
        clear_timer(&*timer);
    }
    *timer = Some(Value::from({
        let data = args.data.clone();
        set_timeout(5, async move {
            let mut fired = lock_fired();
            fired.append(data.prop("name"));
            Ok(())
        })
    }));
    if args.data.prop("name").is_truthy() {
        clear_timer(&*timer);
    }
    drop(timer);
    sleep(20).await;
    let mut fired = lock_fired();
    Ok(Some(Document::new().with(
        "names",
        fired.splice(0, None::<Value>, Value::Null),
    )))
}

pub async fn counters_before_change_11(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let every = {
        let data = args.data.clone();
        set_interval(2, move || {
            let data = data.clone();
            async move {
                let mut fired = lock_fired();
                fired.append(data.prop("name"));
                Ok(())
            }
        })
    };
    sleep(60).await;
    clear_timer(every);
    let mut fired = lock_fired();
    let source = fired.clone();
    fired.assign("length", 0);
    Ok(Some(
        Document::new().with("isRepeated", source.length().to_number() > 2.0),
    ))
}
