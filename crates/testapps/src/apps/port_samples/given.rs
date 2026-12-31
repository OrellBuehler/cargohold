use cargohold::{
    BeforeChangeArgs, BoxFuture, Document, Error, Result, Value,
    js::{
        Append, Assign, Js, Map, Prop, Take, add, hmac_sha1, iso_date, join_lists, keys, md5,
        random_hex, run, run_async, sha1, text_of, time_of, to_fixed, utc_text, valid_iso_date,
    },
    json,
};

fn group_by(items: Option<&Value>, key: impl Fn(Option<&Value>) -> Option<Value>) -> Option<Value> {
    let mut groups = Document::new();
    for item in items.each().iter() {
        let own = key(Some(item));
        let value = groups.prop(&own.to_text()).defined_or(json!([]));
        groups.assign(&own.to_text(), value);
        groups.append_at(&[&own.to_text()], item);
    }
    Some(Value::from(groups))
}

async fn retry<'f>(
    work: impl Fn(Option<Value>) -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
    attempts: Option<&Value>,
) -> Result<Option<Value>> {
    let attempts = attempts.given_or(3);
    let mut last_error: Option<Error> = None;
    for attempt in 1..=attempts.to_number().floor() as i64 {
        match run_async(async { work(Some(Value::from(attempt))).await }).await {
            Ok(value) => return Ok(value),
            Err(error) => {
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| Error::internal("undefined")))
}

fn compute(value: Option<&Value>, work: impl Fn(Option<&Value>) -> Option<Value>) -> Option<Value> {
    if value.is_nullish() {
        Some(Value::Null)
    } else {
        work(value)
    }
}

fn twice(text: Option<&Value>) -> Option<Value> {
    Some(Value::from(format!(
        "{}-{}",
        text.to_text(),
        text.to_text()
    )))
}

fn size_of(item: Option<&Value>) -> Option<Value> {
    Some(Value::from(format!(
        "{}x{}x{}",
        item.prop("zip").to_text(),
        item.prop("height").to_text(),
        item.prop("city").to_text()
    )))
}

fn cells_of(line: Option<&Value>) -> Option<Value> {
    let mut cells: Option<Value> = Some(json!([]));
    let mut cell: Option<Value> = Some(Value::from(""));
    let mut quoted: Option<Value> = Some(Value::from(false));
    for letter in line.each().iter() {
        if letter.is("\"") {
            quoted = Some(Value::from(!quoted.is_truthy()));
        } else if letter.is(";") && !quoted.is_truthy() {
            cells.append(cell.trimmed());
            cell = Some(Value::from(""));
        } else {
            cell = Some(add(&cell, letter));
        }
    }
    cells.append(cell.trimmed());
    cells
}

fn check(count: Option<&Value>) -> Result<Option<Value>> {
    if count.to_number() > 2.0 {
        return Err(Error::internal(format!("Too many: {}", count.to_text())).with_name("Error"));
    }
    Ok(Some(Value::from(format!("ok {}", count.to_text()))))
}

pub fn given_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = group_by(args.data.prop("items"), |item| item.prop("name").cloned());
    args.data.assign("byName", value);
    let value = group_by(args.data.prop("items"), |given| {
        if given.prop("price").to_number() > 2.0 {
            Some(Value::from("high"))
        } else {
            Some(Value::from("low"))
        }
    });
    args.data.assign("byPrice", value);
    let value = keys(args.data.prop("byName"));
    args.data.assign("names", value);
    Some(args.data)
}

pub fn given_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = compute(args.data.prop("vat"), |value| {
        (value.to_number() / 2.0).to_json()
    });
    args.data.assign("half", value);
    let value = compute(
        args.data.prop("items").length().to_json().as_ref(),
        |value| {
            (value.to_number() * args.data.prop("items").prop(0).prop("price").to_number())
                .to_json()
        },
    );
    args.data.assign("total", value);
    Some(args.data)
}

pub async fn given_before_change_3(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = retry(
        |_| {
            let data = &args.data;
            Box::pin(async move { check(data.prop("items").length().to_json().as_ref()) })
        },
        None,
    )
    .await?;
    args.data.assign("checked", value);
    Ok(Some(args.data))
}

pub async fn given_before_change_4(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    args.data.assign("attempts", 0);
    if let Err(error) = run_async(async {
        let value = retry(
            |attempt| {
                let data = &args.data;
                Box::pin(async move {
                    if attempt.is_below(data.prop("items").length()) {
                        return Err(Error::internal(format!("failed {}", attempt.to_text()))
                            .with_name("Error"));
                    }
                    Ok(attempt)
                })
            },
            Some(&json!(2)),
        )
        .await?;
        args.data.assign("done", value);
        Ok(())
    })
    .await
    {
        args.data.assign("failure", &error.message);
    }
    Ok(Some(args.data))
}

pub fn given_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("missing")
        .if_present(|value| value.to_text())
        .trimmed()
        .defined_or("none");
    args.data.assign("text", value);
    let value = args
        .data
        .prop("name")
        .if_present(|value| value.to_text())
        .trimmed()
        .defined_or("none");
    args.data.assign("name", value);
    let value = args
        .data
        .prop("items")
        .prop(0)
        .prop("price")
        .if_present(|value| to_fixed(value.to_number(), 1));
    args.data.assign("price", value);
    let value = args
        .data
        .prop("items")
        .prop(1)
        .prop("quantity")
        .if_present(|value| to_fixed(value.to_number(), 1));
    args.data.assign("quantity", value);
    let value = args
        .data
        .prop("missing")
        .if_present(|value| value.index_of("a"));
    args.data.assign("at", value);
    Some(args.data)
}

pub fn given_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(
                    item.prop("price").to_number()
                        >= (if !item.prop("quantity").is_nullish() {
                            item.prop("quantity").to_number()
                        } else {
                            f64::INFINITY
                        }),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("isFull", value);
    let value = utc_text(time_of(args.data.prop("start")));
    args.data.assign("start", value);
    Some(args.data)
}

pub fn given_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = text_of(&md5(args.data.prop("name")), "hex");
    args.data.assign("md5", value);
    let value = text_of(&sha1(args.data.prop("name")), "base64");
    args.data.assign("sha1", value);
    let value = text_of(&hmac_sha1("secret", args.data.prop("name")), "base64url");
    args.data.assign("signed", value);
    Some(args.data)
}

pub fn given_before_change_8(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = match run(|| -> Result<_> {
        Ok({
            let text = check(args.data.prop("items").length().to_json().as_ref())?;
            text.upper_case()
        }
        .to_json())
    }) {
        Ok(value) => value,
        Err(_) => Some(Value::from("many")),
    };
    args.data.assign("kind", value);
    Ok(Some(args.data))
}

pub fn given_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = run(|| {
        let others = join_lists([Some(json!(["name"])), Some(json!(["price"]))]);
        join_lists([args.data.prop("items").cloned()]).sorted(|a, b| {
            for key in others.each().iter() {
                if a.prop(&key.to_text()).is_below(b.prop(&key.to_text())) {
                    return -1.0;
                }
                if a.prop(&key.to_text()).is_above(b.prop(&key.to_text())) {
                    return 1.0;
                }
            }
            0.0
        })
    })
    .list()
    .map(|items| {
        items
            .iter()
            .map(|item| item.prop("name").cloned())
            .collect::<Value>()
    });
    args.data.assign("sorted", value);
    Some(args.data)
}

pub fn given_before_change_10(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = cells_of(Some(&Value::from(format!(
        "{};\"a;b\" ;ü😀",
        args.data.prop("name").to_text()
    ))));
    args.data.assign("cells", value);
    args.data.assign("letters", json!([]));
    for letter in args.data.prop("name").each().into_owned() {
        args.data
            .splice_at(&["letters"], 0, 0, json!([letter.to_json()]));
    }
    Some(args.data)
}

pub fn given_before_change_11(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = match check(args.data.prop("items").length().to_json().as_ref()) {
        Ok(value) => value,
        Err(_) => Some(Value::from("many")),
    };
    args.data.assign("key", value);
    let value = valid_iso_date(time_of(format!(
        "2026-0{}-31T00:00:00Z",
        args.data.prop("items").length().to_text()
    )))?;
    args.data.assign("day", value);
    let value = valid_iso_date(time_of(format!(
        "2026-1{}-01T00:00:00Z",
        args.data.prop("items").length().to_text()
    )))?;
    args.data.assign("wrong", value);
    Ok(Some(args.data))
}

pub fn given_before_change_12(mut args: BeforeChangeArgs) -> Option<Document> {
    {
        let token = random_hex(8);
        args.data.assign("token", &token);
        args.data
            .assign("link", format!("https://example.com/{}", token));
    }
    let value = match Some(Value::from(
        args.data.prop("link").ends_with(args.data.prop("token")),
    )) {
        value if value.is_truthy() => run(|| {
            let text = twice(Some(&Value::from(random_hex(8))));
            Some(Value::from(
                text.split("-").prop(0).is(text.split("-").prop(1)),
            ))
        }),
        value => value,
    };
    args.data.assign("isSame", value);
    let value = size_of(Some(&Value::from(
        Document::new()
            .with_all(args.data.prop("address"))
            .with("height", 5),
    )));
    args.data.assign("size", value);
    args.data.shift_remove("link");
    args.data.shift_remove("token");
    Some(args.data)
}

pub fn given_before_change_13(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let own = args
        .data
        .clone()
        .with("vat", args.data.prop("vat").truthy_or(Value::Null));
    let missing = own.prop("missing").given_or(2);
    let password = own.prop("password").given_or(args.data.prop("name"));
    let tags = own.prop("tags").given_or(json!([]));
    let vat = own.prop("vat").given_or(5);
    let zip = match own.prop("zip").cloned() {
        None => check(Some(&json!(1)))?,
        value => value,
    };
    Ok(Some(
        Document::new()
            .with(
                "label",
                format!(
                    "{}:{}",
                    own.prop("password").given_or("none").to_text(),
                    own.prop("vat").given_or(2).to_text()
                ),
            )
            .with("missing", &missing)
            .with("password", &password)
            .with("tags", tags.length())
            .with("vat", &vat)
            .with("zip", &zip),
    ))
}

pub fn given_before_change_14(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = iso_date(
        (if args.data.prop("vat").is_truthy() {
            Some(time_of(args.data.prop("start")))
        } else {
            None
        })
        .unwrap_or_else(|| time_of(0)),
    )
    .slice(0, 10);
    args.data.assign("day", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(format!(
                    "{}:{}",
                    item.prop("isMain").given_or(false).to_text(),
                    item.prop("quantity")
                        .given_or(Value::Null)
                        .given_or(2)
                        .to_text()
                )))
            })
            .collect::<Value>()
    });
    args.data.assign("labels", value);
    Some(args.data)
}

pub fn given_before_change_15(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let count = args
        .data
        .prop("count")
        .given_or(args.data.prop("items").length());
    let half = args.data.prop("half").given_or(count.to_number() / 2.0);
    let last = args
        .data
        .prop("last")
        .given_or(args.data.prop("items").at(-1).prop("name"));
    let left = match args.data.prop("left").cloned() {
        None => check(
            (if count.to_number() > 2.0 {
                Some(json!(1))
            } else {
                count.clone()
            })
            .as_ref(),
        )?,
        value => value,
    };
    args.data.take_last_at(&["items"]);
    args.data.assign("name", "new");
    Ok(Some(
        Document::new()
            .with("count", &count)
            .with("half", &half)
            .with("last", &last)
            .with("left", &left)
            .with("now", args.data.prop("items").length())
            .with("twice", json!([left.clone(), left.clone()])),
    ))
}

pub fn given_before_change_16(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut seen = Map::default();
    Some(
        Document::new()
            .with(
                "grown",
                run(|| {
                    let count = args.data.prop("items").length();
                    let names = args
                        .data
                        .prop("items")
                        .list()
                        .map(|items| {
                            items
                                .iter()
                                .map(|item| item.prop("name").cloned())
                                .collect::<Value>()
                        })
                        .join(",");
                    args.data.append_at(&["items"], json!({ "name": "new" }));
                    Some(Value::from(format!(
                        "{}:{}",
                        names.to_text(),
                        count.to_text()
                    )))
                }),
            )
            .with(
                "keys",
                run(|| {
                    let keys_2 = keys(args.data.prop("items").prop(0));
                    args.data.assign_at(&["items", "0", "isNew"], true);
                    Some(join_lists([
                        keys_2.to_json(),
                        Some(json!([keys(args.data.prop("items").prop(0))
                            .length()
                            .to_json()])),
                    ]))
                }),
            )
            .with(
                "sizes",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .map(|item| {
                            run(|| {
                                let size = seen.len();
                                seen.set(item.prop("name"), size);
                                Some(Value::from(size))
                            })
                        })
                        .collect::<Value>()
                }),
            ),
    )
}
