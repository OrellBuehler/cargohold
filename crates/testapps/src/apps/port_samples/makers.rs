use cargohold::{
    BeforeChangeArgs, BoxFuture, Document, Error, Result, Value,
    js::{
        Append, Assign, Common, Js, Prop, Set, Take, add, as_int_n, big_int, big_multiply,
        big_subtract, byte_at, byte_list, byte_part, bytes_of, clz32, error_from, fround, imul,
        join_bytes, join_lists, run, run_async, settled, sha256_hex, sum_of, text_of, to_int32,
    },
    json,
};

async fn attempts<'f>(
    given_run: impl Fn(Option<Value>) -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
    times: Option<&Value>,
    on_fail: impl Fn(Option<&Value>) -> Result<Option<Value>>,
) -> Result<Option<Value>> {
    let times_2 = times.given_or(2);
    let mut last: Option<Error> = None;
    for attempt in 1..=times_2.to_number().floor() as i64 {
        match run_async(async { given_run(Some(Value::from(attempt))).await }).await {
            Ok(value) => return Ok(value),
            Err(error) => {
                last = Some(error);
                on_fail(Some(&Value::from(format!(
                    "{}: {}",
                    attempt,
                    last.as_ref().map(|error| error.message.as_str()).to_text()
                ))))?;
            }
        }
    }
    Err(last.unwrap_or_else(|| Error::internal("undefined")))
}

async fn each_of<'f>(
    items: Option<&Value>,
    on_item: impl Fn(Option<Value>) -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
    skip: Option<&Value>,
) -> Result<Option<Value>> {
    let mut done: Option<Value> = Some(json!(0));
    for item in items.each().iter() {
        if item.prop("name").is(skip) {
            continue;
        }
        on_item(item.to_json()).await?;
        done = Some(add(&done, 1));
    }
    Ok(done)
}

fn checked(item: Option<&Value>) -> Result<Option<Value>> {
    if !item.prop("quantity").is_truthy() {
        return Err(
            Error::internal(format!("None of {}", item.prop("name").to_text())).with_name("Error"),
        );
    }
    Ok(item.prop("quantity").cloned())
}

fn sorted_keys(names: Option<&Value>) -> Result<Option<Value>> {
    {
        let mut items = Vec::new();
        for name in Set::new(names).values().list().into_iter().flatten() {
            items.push(Value::from(
                as_int_n(
                    64,
                    big_int(format!("0x{}", sha256_hex(name).slice(0, 16).to_text()))?,
                )
                .to_string(),
            ));
        }
        Value::Array(items)
    }
    .try_sorted(|a, b| {
        if big_int(a)? < big_int(b)? {
            Ok(-1.0)
        } else {
            if big_int(a)? > big_int(b)? {
                Ok(1.0)
            } else {
                Ok(0.0)
            }
        }
    })
}

fn mix(text: Option<&Value>) -> Option<Value> {
    let mut hash: Option<Value> = Some(json!(2166136261_i64));
    for i in 0..text.length().to_number().ceil() as i64 {
        hash = f64::from(to_int32(hash.kept_number()) ^ to_int32(text.char_code_at(i))).to_json();
        hash = imul(hash.kept_number().to_number(), 16777619.0).to_json();
    }
    f64::from(to_int32(hash.kept_number()) as u32).to_json()
}

pub fn makers_before_change(args: BeforeChangeArgs) -> Option<Document> {
    let items = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .filter(|item| !item.prop("id").is(2))
            .cloned()
            .collect::<Value>()
    });
    Some(
        Document::new()
            .with("n", items.length())
            .with(
                "b",
                items.list().map(|items| {
                    items
                        .iter()
                        .filter(|item| item.prop("name").is("b"))
                        .cloned()
                        .collect::<Value>()
                }),
            )
            .with(
                "first",
                items
                    .list()
                    .and_then(|items| items.iter().find(|item| item.prop("name").is("a")))
                    .defined_or(Value::Null),
            )
            .with(
                "none",
                items
                    .list()
                    .and_then(|items| items.iter().find(|item| item.prop("name").is("q")))
                    .defined_or(Value::Null),
            )
            .with(
                "all",
                args.data.prop("lines").defined_or(json!([])).length(),
            ),
    )
}

pub fn makers_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "sum",
                run(|| {
                    let mut sum: Option<Value> = Some(json!(0));
                    for item in args.data.prop("items").list().into_iter().flatten() {
                        sum = run(|| Some(add(&sum, item.prop("price"))));
                    }
                    sum
                }),
            )
            .with(
                "cheap",
                run(|| {
                    let mut sum: Option<Value> = Some(json!(0));
                    for item in args
                        .data
                        .prop("items")
                        .list()
                        .map(|items| {
                            items
                                .iter()
                                .filter(|item| item.prop("price").to_number() < 3.0)
                                .cloned()
                                .collect::<Value>()
                        })
                        .list()
                        .into_iter()
                        .flatten()
                    {
                        sum = run(|| Some(add(&sum, item.prop("price"))));
                    }
                    sum
                }),
            ),
    )
}

pub async fn makers_before_change_3(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let failed_lock: Common<Option<Value>> = Common::new(Some(json!([])));
    if let Err(error) = run_async(async {
        let value = attempts(
            |attempt| {
                let data = &args.data;
                Box::pin(async move {
                    checked(
                        data.prop("items")
                            .prop(data.prop("items").length().to_number() - attempt.to_number()),
                    )
                })
            },
            args.data.prop("items").length().to_json().as_ref(),
            |text| {
                let mut failed = failed_lock.lock();
                failed.append(text);
                Ok(None)
            },
        )
        .await?;
        args.data.assign("done", value);
        Ok(())
    })
    .await
    {
        args.data.assign("failure", &error.message);
    }
    let failed = failed_lock.lock();
    args.data.assign("failed", &*failed);
    Ok(Some(args.data))
}

pub async fn makers_before_change_4(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let names_lock: Common<Option<Value>> = Common::new(Some(json!([])));
    let done = each_of(
        args.data.prop("items"),
        |item| {
            let names_lock = &names_lock;
            Box::pin(async move {
                let mut names = names_lock.lock();
                names.append(item.prop("name"));
                Ok(None)
            })
        },
        Some(&Value::from("a")),
    )
    .await?;
    let all = each_of(
        args.data.prop("items"),
        |item| {
            let names_lock = &names_lock;
            Box::pin(async move {
                let mut names = names_lock.lock();
                names.splice(0, 0, json!([item.prop("id").to_text()]));
                Ok(None)
            })
        },
        None,
    )
    .await?;
    let names = names_lock.lock();
    Ok(Some(
        Document::new()
            .with("all", &all)
            .with("done", &done)
            .with("names", &*names),
    ))
}

pub fn makers_before_change_5(args: BeforeChangeArgs) -> Result<Option<Document>> {
    Ok(Some(
        Document::new()
            .with(
                "keys",
                sorted_keys(Some(&join_lists([
                    args.data.prop("tags").cloned(),
                    args.data.prop("tags").cloned(),
                ])))?,
            )
            .with(
                "down",
                {
                    let mut items = Vec::new();
                    for item in args.data.prop("items").list().into_iter().flatten() {
                        items.push(Value::from(
                            big_multiply(big_int(item.prop("id"))?, 10)?.to_string(),
                        ));
                    }
                    Value::Array(items)
                }
                .try_sorted(|a, b| Ok(big_subtract(big_int(b)?, big_int(a)?)? as f64))?,
            ),
    ))
}

pub fn makers_before_change_6(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let results = {
        let mut items = Vec::new();
        for item in args.data.prop("items").list().into_iter().flatten() {
            items.push(settled(run(|| checked(Some(item)))));
        }
        Value::Array(items)
    };
    for result in results.each().iter() {
        if result.prop("status").is("rejected") {
            return Err(error_from(result.prop("reason")));
        }
    }
    Ok(Some(Document::new().with(
        "sum",
        results.list().map(|items| {
            items
                .iter()
                .map(|result_2| {
                    if result_2.prop("status").is("fulfilled") {
                        result_2.prop("value").cloned()
                    } else {
                        Some(json!(0))
                    }
                })
                .collect::<Value>()
        }),
    )))
}

pub fn makers_before_change_7(args: BeforeChangeArgs) -> Result<Option<Document>> {
    if args.data.prop("items").length().to_number() > 1.0 {
        return Err(
            Error::internal(format!("Problem with {}", args.data.prop("name").to_text()))
                .with_name("Error"),
        );
    }
    Ok(Some(args.data))
}

pub fn makers_before_change_8(args: BeforeChangeArgs) -> Option<Document> {
    let bytes = bytes_of(args.data.prop("name"), "utf8");
    let both = join_bytes([bytes_of(json!([1, 2, 255]), "utf8"), bytes.clone()]);
    Some(
        Document::new()
            .with("hex", text_of(&both, "hex"))
            .with("size", both.len())
            .with("third", byte_at(&both, 2))
            .with("none", byte_at(&both, 99))
            .with("part", text_of(&byte_part(&both, 1, 4), "hex"))
            .with(
                "end",
                text_of(&byte_part(&both, -2, None::<Value>), "base64"),
            )
            .with("ascii", text_of(&bytes, "ascii"))
            .with("isTruck", byte_at(&bytes, 0).is(120))
            .with(
                "letters",
                byte_list(&bytes)
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|byte| {
                                "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
                                    .to_json()
                                    .prop(byte.to_number() % 32.0)
                                    .cloned()
                            })
                            .collect::<Value>()
                    })
                    .join(""),
            ),
    )
}

pub fn makers_before_change_9(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with("mix", mix(args.data.prop("name")))
            .with("zeros", clz32(args.data.prop("items").length().to_number()))
            .with(
                "single",
                fround(sum_of(args.data.prop("items").prop(0).prop("price"), 0.1)),
            )
            .with(
                "letter",
                "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
                    .to_json()
                    .prop(mix(args.data.prop("name")).to_number() % 32.0)
                    .cloned(),
            )
            .with("from", "ABCDEFGHJKLMNPQRSTUVWXYZ23456789".index_of("Z"))
            .with(
                "note",
                "A long text that is used in more than one place, so that it is \
        worth a name of its own in the code that is written"
                    .slice(0, add(6, args.data.prop("items").length())),
            )
            .with(
                "isNote",
                args.data.prop("name").is(
                    "A long text that is used in more than one place, so that it is \
        worth a name of its own in the code that is written",
                ),
            ),
    )
}
