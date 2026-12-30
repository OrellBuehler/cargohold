use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    js::{
        Append, Assign, Held, Js, Map, Prop, Set, Shared, Take, add, parse_json, run, run_async,
        sleep,
    },
    json,
};

fn lock_loaded() -> Held<Map> {
    static LOADED: Shared<Map> = Shared::new(Map::default);
    LOADED.lock()
}

fn lock_pending() -> Held<Set> {
    static PENDING: Shared<Set> = Shared::new(Set::default);
    PENDING.lock()
}

fn lock_line() -> Held<Option<Value>> {
    static LINE: Shared<Option<Value>> = Shared::new(|| Some(json!([])));
    LINE.lock()
}

fn lock_is_running() -> Held<Option<Value>> {
    static IS_RUNNING: Shared<Option<Value>> = Shared::new(|| Some(json!(false)));
    IS_RUNNING.lock()
}

fn lock_runs() -> Held<Option<Value>> {
    static RUNS: Shared<Option<Value>> = Shared::new(|| Some(json!(0)));
    RUNS.lock()
}

fn lock_first() -> Held<Option<Value>> {
    static FIRST: Shared<Option<Value>> = Shared::new(|| None);
    FIRST.lock()
}

fn lock_steps() -> Held<Option<Value>> {
    static STEPS: Shared<Option<Value>> = Shared::new(|| Some(json!("")));
    STEPS.lock()
}

async fn load(name: Option<&Value>) -> Result<Option<Value>> {
    let mut loaded = lock_loaded();
    if loaded.get(name).is_truthy() {
        let value = add(loaded.get(name).prop("uses"), 1);
        loaded.get_mut(name).assign("uses", value);
        return Ok(Some(Value::from(format!(
            "{} {}",
            name.to_text(),
            loaded.get(name).prop("uses").to_text()
        ))));
    }
    drop(loaded);
    sleep(1).await;
    let mut loaded = lock_loaded();
    let value = Some(Value::from(
        Document::new().with("at", loaded.len()).with("uses", 1),
    ));
    loaded.set(name, value);
    Ok(Some(Value::from(format!("new {}", name.to_text()))))
}

async fn name_of(name: Option<&Value>) -> Result<Option<Value>> {
    let mut runs = lock_runs();
    *runs = Some(add(&*runs, 1));
    drop(runs);
    sleep(1).await;
    Ok(name.trimmed().lower_case().to_json())
}

async fn run_2(names: Option<&Value>) -> Result<Option<Value>> {
    let mut is_running = lock_is_running();
    if is_running.is_truthy() {
        return Err(Error::internal("Runs already").with_name("Error"));
    }
    *is_running = Some(Value::from(true));
    drop(is_running);
    let result = run_async(async {
        for name in names.each().iter() {
            sleep(1).await;
            if name.is("z") {
                return Err(Error::internal("Not z").with_name("Error"));
            }
            let mut line = lock_line();
            line.append(name);
        }
        let line = lock_line();
        Ok(line.length().to_json())
    })
    .await;
    let mut is_running = lock_is_running();
    *is_running = Some(Value::from(false));
    result
}

fn lock_noted() -> Held<Option<Value>> {
    static NOTED: Shared<Option<Value>> = Shared::new(|| Some(json!([])));
    NOTED.lock()
}

pub async fn waiting_before_change(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut names: Option<Value> = Some(json!([]));
    for item in args.data.prop("items").each().iter() {
        names.append(load(item.prop("name")).await?);
    }
    let loaded = lock_loaded();
    Ok(Some(
        Document::new()
            .with("names", &names)
            .with("size", loaded.len()),
    ))
}

pub async fn waiting_before_change_2(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let first = lock_first();
    let first_now = first.clone();
    drop(first);
    let value = match first_now {
        value if !value.is_nullish() => value,
        _ => name_of(args.data.prop("name")).await?,
    };
    let mut first = lock_first();
    *first = value;
    let first_now = first.clone();
    drop(first);
    let own = match first_now {
        value if value.is_truthy() => value,
        _ => name_of(Some(&Value::from("None"))).await?,
    };
    let runs = lock_runs();
    let first = lock_first();
    Ok(Some(
        Document::new()
            .with("first", &*first)
            .with("own", &own)
            .with("runs", &*runs),
    ))
}

pub async fn waiting_before_change_3(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut error: Option<Value> = Some(Value::Null);
    let mut count: Option<Value> = Some(json!(0));
    if let Err(failure) = run_async(async {
        count = run_2(args.data.prop("tags")).await?;
        Ok(())
    })
    .await
    {
        error = Some(Value::from(failure.message.clone()));
    }
    let line = lock_line();
    let is_running = lock_is_running();
    Ok(Some(
        Document::new()
            .with("count", &count)
            .with("error", &error)
            .with("isRunning", &*is_running)
            .with("line", &*line),
    ))
}

pub async fn waiting_before_change_4(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut done: Option<Value> = Some(json!([]));
    loop {
        let mut line = lock_line();
        if !line.length().to_number().is_above(1.0) {
            break;
        }
        let name = line.take_first();
        drop(line);
        sleep(1).await;
        done.append(&name);
        if done.length().to_number() > 3.0 {
            break;
        }
    }
    let line = lock_line();
    Ok(Some(
        Document::new()
            .with("done", &done)
            .with("left", line.length())
            .with("name", args.data.prop("name")),
    ))
}

pub async fn waiting_before_change_5(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut pending = lock_pending();
    for item in args.data.prop("items").each().iter() {
        pending.add(item.prop("name"));
    }
    let mut all: Option<Value> = Some(json!([]));
    let pending_now = pending.values();
    drop(pending);
    for name in pending_now.each().iter() {
        sleep(1).await;
        all.append(name_of(Some(name)).await?);
        let mut pending = lock_pending();
        pending.delete(name);
    }
    let pending = lock_pending();
    let runs = lock_runs();
    Ok(Some(
        Document::new()
            .with("all", &all)
            .with("left", pending.len())
            .with("runs", &*runs),
    ))
}

pub async fn waiting_before_change_6(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut is_running = lock_is_running();
    let mut steps = lock_steps();
    if !is_running.is_truthy() {
        *is_running = Some(Value::from(true));
        *steps = Some(add(&*steps, "a"));
        drop(is_running);
        drop(steps);
        sleep(1).await;
        let mut is_running = lock_is_running();
        let mut steps = lock_steps();
        *steps = Some(add(&*steps, "b"));
        *is_running = Some(Value::from(false));
    } else if args.data.prop("name").is_truthy() {
        *steps = Some(add(&*steps, "c"));
        drop(is_running);
        drop(steps);
    } else {
        drop(is_running);
        drop(steps);
    }
    let mut steps = lock_steps();
    if steps.length().to_number() > 4.0 {
        let all = steps.clone();
        *steps = Some(Value::from(""));
        drop(steps);
        sleep(1).await;
        let steps = lock_steps();
        return Ok(Some(
            Document::new().with("all", &all).with("steps", &*steps),
        ));
    }
    Ok(Some(Document::new().with("steps", &*steps)))
}

pub async fn waiting_before_change_7(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut loaded = lock_loaded();
    let last = loaded.keys().at(-1);
    if args.data.prop("name").is_truthy() {
        drop(loaded);
        sleep(1).await;
        let mut loaded = lock_loaded();
        loaded.delete(&last);
    } else {
        loaded.clear();
        drop(loaded);
    }
    let loaded = lock_loaded();
    Ok(Some(
        Document::new()
            .with("last", &last)
            .with("size", loaded.len())
            .with(
                "all",
                loaded.entries().list().map(|items| {
                    items
                        .iter()
                        .map(|item| {
                            Some(Value::from(format!(
                                "{}{}",
                                item.prop(0).to_text(),
                                item.prop(1).prop("uses").to_text()
                            )))
                        })
                        .collect::<Value>()
                }),
            ),
    ))
}

pub async fn waiting_before_change_8(args: BeforeChangeArgs) -> Result<Option<Document>> {
    match run_async(async {
        let mut runs = lock_runs();
        *runs = args.data.prop("items").length().to_json();
        if args.data.prop("name").is("x") {
            return Ok(Some(Some(
                Document::new().with("runs", &*runs).with("isEarly", true),
            )));
        }
        drop(runs);
        sleep(1).await;
        let runs = lock_runs();
        if runs.to_number() > 2.0 {
            return Err(
                Error::internal(format!("{} are too many", runs.to_text())).with_name("Error")
            );
        }
        Ok(None)
    })
    .await
    {
        Ok(Some(value)) => {
            let mut runs = lock_runs();
            *runs = Some(add(&*runs, 1));
            return Ok(value);
        }
        Ok(None) => {}
        Err(error) => {
            let mut runs = lock_runs();
            *runs = Some(json!(100));
            let value = Ok(Some(
                Document::new()
                    .with("runs", &*runs)
                    .with("error", &error.message),
            ));
            *runs = Some(add(&*runs, 1));
            return value;
        }
    }
    let mut runs = lock_runs();
    *runs = Some(add(&*runs, 1));
    Ok(Some(Document::new().with("runs", &*runs)))
}

pub fn waiting_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    match run(|| -> Result<_> {
        if args.data.prop("tags").length().is(0) {
            return Ok(Some(Some(args.data.clone())));
        }
        let value = parse_json(args.data.prop("tags").prop(0))?;
        args.data.assign("first", value);
        Ok(None)
    }) {
        Ok(Some(value)) => return value,
        Ok(None) => {}
        Err(_) => {
            args.data.assign("first", Value::Null);
        }
    }
    args.data.assign("isRead", true);
    Some(args.data)
}

pub fn waiting_before_change_10(mut args: BeforeChangeArgs) -> Option<Document> {
    let result = match run(|| -> Result<_> {
        let value = parse_json(args.data.prop("name"))?;
        args.data.assign("value", value);
        Ok(Some(args.data.clone()))
    }) {
        Ok(value) => value,
        Err(_) => {
            args.data.assign("isWrong", true);
            Some(args.data.clone())
        }
    };
    let mut runs = lock_runs();
    *runs = args.data.prop("tags").length().to_json();
    result
}

pub async fn waiting_before_change_11(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut names: Option<Value> = Some(json!([]));
    let result = run_async(async {
        for item in args.data.prop("items").each().iter() {
            if item.prop("name").is("a") {
                return Ok(Some(Some(
                    Document::new().with("names", &names).with("isEarly", true),
                )));
            }
            sleep(1).await;
            names.append(item.prop("name"));
        }
        if names.length().to_number() > 1.0 {
            return Ok(Some(Some(Document::new().with("names", &names))));
        }
        Ok(None)
    })
    .await;
    let mut runs = lock_runs();
    *runs = Some(add(&*runs, names.length()));
    if let Some(value) = result? {
        return Ok(value);
    }
    Ok(Some(
        Document::new().with("all", &names).with("runs", &*runs),
    ))
}

pub async fn waiting_before_change_12(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut noted = lock_noted();
    noted.append("first");
    {
        drop(noted);
        sleep(1).await;
        let mut noted = lock_noted();
        noted.append("second");
        let _ = noted.length();
    }
    let third = run_async(async {
        sleep(1).await;
        let mut noted = lock_noted();
        noted.append("third");
        Ok(noted.length().to_json())
    })
    .await?;
    {
        sleep(1).await;
        let mut noted = lock_noted();
        noted.append("fourth");
        let _ = noted.length();
    }
    let greeting = run_async(async {
        let _ = run_async(async {
            sleep(1).await;
            let mut noted = lock_noted();
            noted.append("fifth");
            Ok(noted.length().to_json())
        })
        .await?;
        if !args.data.prop("name").is_truthy() {
            return Ok(Some(Value::from("Nobody")));
        }
        Ok(Some(Value::from(format!(
            "Hello {}",
            args.data.prop("name").to_text()
        ))))
    })
    .await?;
    let title = run_async(async {
        let source = run_async(async {
            {
                sleep(1).await;
                let mut noted = lock_noted();
                noted.append("sixth");
                let _ = noted.length();
            }
            Ok(Some(json!({ "name": "sixth", "kind": "made" })))
        })
        .await?;
        if !source.prop("name").is_truthy() {
            return Ok(source.prop("kind").cloned());
        }
        Ok(Some(Value::from(format!(
            "{}, {}",
            source.prop("name").to_text(),
            source.prop("kind").to_text()
        ))))
    })
    .await?;
    let nothing = run_async(async {
        let _ = run_async(async {
            sleep(1).await;
            let mut noted = lock_noted();
            noted.append("seventh");
            Ok(noted.length().to_json())
        })
        .await?;
        let mut noted = lock_noted();
        noted.append("chosen");
        Ok(Some(Value::Null))
    })
    .await?;
    let mut noted = lock_noted();
    let missing = run(|| {
        noted.append("eighth");
        None::<Value>
    })
    .defined_or("missing");
    Ok(Some(
        Document::new()
            .with("third", &third)
            .with("greeting", &greeting)
            .with("title", &title)
            .with("nothing", &nothing)
            .with("missing", &missing)
            .with("notes", noted.join(" ")),
    ))
}
