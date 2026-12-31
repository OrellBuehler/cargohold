use cargohold::{
    BeforeChangeArgs, BoxFuture, Document, Error, Result, Value,
    http::StatusCode,
    js::{
        Append, Assign, Common, Js, Map, Prop, Set, Take, add, from_entries, join_lists, largest,
        run, run_async,
    },
    json,
};

fn twice(work: impl Fn(Option<&Value>) -> Option<Value>) {
    work(Some(&json!(1)));
    work(Some(&json!(2)));
}

fn picked(
    items: Option<&Value>,
    is_right: impl Fn(Option<&Value>) -> Option<Value>,
) -> Option<Value> {
    let mut found: Option<Value> = Some(json!([]));
    for item in items.each().iter() {
        if is_right(Some(item)).is_truthy() {
            found.append(item);
        }
    }
    found
}

async fn in_batches<'f>(
    items: Option<&Value>,
    size: Option<&Value>,
    work: impl Fn(Option<Value>, Option<Value>) -> BoxFuture<'f, Result<Option<Value>>>
    + Send
    + Sync
    + 'f,
) -> Result<()> {
    let mut start: Option<Value> = Some(json!(0));
    while start.is_below(items.length()) {
        for (item, at) in items
            .slice(&start, add(&start, size))
            .list()
            .into_iter()
            .flatten()
            .zip(0i64..)
        {
            work(item.to_json(), Some(add(&start, at))).await?;
        }
        start = Some(add(&start, size));
    }
    Ok(())
}

async fn later<'f>(
    work: impl Fn() -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
) -> Result<Option<Value>> {
    work().await
}

fn price_of(row: Option<&Value>) -> Result<Option<Value>> {
    if row.prop("price").to_number() < 0.0 {
        return Err(Error::api(
            format!("{} is too cheap", row.prop("name").to_text()),
            StatusCode::BAD_REQUEST,
        ));
    }
    Ok((row.prop("price").to_number() * row.prop("quantity").defined_or(1).to_number()).to_json())
}

fn names_in(rows: Option<&Value>) -> Set {
    let mut names = Set::default();
    for row in rows.each().iter() {
        names.add(row.prop("name"));
    }
    names
}

fn count_into(counts: &mut Map, name: Option<&Value>) {
    let value = add(counts.get(name).defined_or(0), 1);
    counts.set(name, value);
}

pub fn callers_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let sum_lock: Common<Option<Value>> = Common::new(Some(json!(0)));
    let seen_lock: Common<Set> = Common::new(Set::default());
    twice(|at| {
        let mut sum = sum_lock.lock();
        *sum = Some(add(sum.kept_number(), at));
        None
    });
    let mut sum_2 = sum_lock.lock();
    *sum_2 = (sum_2.to_number() * 10.0).to_json();
    drop(sum_2);
    twice(|at| {
        if at.to_number() > 1.0 {
            return None;
        }
        let mut sum = sum_lock.lock();
        *sum = Some(add(&*sum, at.to_number() * sum.to_number()));
        None
    });
    let sum_2 = sum_lock.lock();
    args.data.assign("sum", &*sum_2);
    drop(sum_2);
    let value = picked(args.data.prop("tags"), |tag| {
        let name = tag.trimmed().lower_case();
        let mut seen = seen_lock.lock();
        if seen.contains(&name) {
            return Some(Value::from(false));
        }
        seen.add(&name);
        Some(Value::from(true))
    });
    args.data.assign("own", value);
    let seen_2 = seen_lock.lock();
    args.data.assign("seen", seen_2.len());
    Some(args.data)
}

pub async fn callers_before_change_2(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let total_lock: Common<Option<Value>> = Common::new(Some(json!(0)));
    let names_lock: Common<Option<Value>> = Common::new(Some(json!([])));
    let by_name_lock: Common<Option<Value>> = Common::new(Some(Value::from(Document::new())));
    in_batches(args.data.prop("items"), Some(&json!(2)), |row, at| {
        let total_lock = &total_lock;
        let names_lock = &names_lock;
        let by_name_lock = &by_name_lock;
        Box::pin(async move {
            let price = price_of(row.as_ref())?;
            let mut total = total_lock.lock();
            let mut names = names_lock.lock();
            let mut by_name = by_name_lock.lock();
            *total = Some(add(&*total, price.kept_number()));
            names.append(format!("{}{}", at.to_text(), row.prop("name").to_text()));
            let value = add(
                by_name.prop(&row.prop("name").to_text()).defined_or(0),
                price.kept_number(),
            );
            by_name.assign(&row.prop("name").to_text(), value);
            Ok(None)
        })
    })
    .await?;
    let total = total_lock.lock();
    let names = names_lock.lock();
    let by_name = by_name_lock.lock();
    args.data.assign(
        "total",
        ((total.kept_number().to_number() * 100.0) + 0.5).floor() / 100.0,
    );
    args.data.assign("names", &*names);
    args.data.assign("byName", &*by_name);
    Ok(Some(args.data))
}

pub async fn callers_before_change_3(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let last_lock: Common<Option<Value>> = Common::new(Some(Value::Null));
    let mut message: Option<Value> = Some(Value::from("fine"));
    if let Err(error) = run_async(async {
        later(|| {
            let last_lock = &last_lock;
            let data = &args.data;
            Box::pin(async move {
                let mut last = last_lock.lock();
                for row in data.prop("items").each().iter() {
                    if price_of(Some(row))?.kept_number().to_number() > 5.0 {
                        *last = row.to_json();
                    }
                }
                if !last.is_truthy() {
                    return Err(Error::internal("Nothing is dear").with_name("Error"));
                }
                Ok(None)
            })
        })
        .await?;
        Ok(())
    })
    .await
    {
        message = Some(Value::from(error.message.clone()));
    }
    let last = last_lock.lock();
    args.data.assign("last", &*last);
    args.data.assign("message", &message);
    Ok(Some(args.data))
}

pub async fn callers_before_change_4(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut sizes: Option<Value> = Some(json!([1, 2]));
    if args.data.prop("tags").length().to_number() > 2.0 {
        sizes = Some(json!([3]));
    }
    let value = later(|| {
        let data = &args.data;
        let sizes = &sizes;
        Box::pin(async move {
            Ok(sizes.list().map(|items| {
                items
                    .iter()
                    .map(|size| {
                        (size.to_number() * data.prop("items").length().to_number()).to_json()
                    })
                    .collect::<Value>()
            }))
        })
    })
    .await?;
    args.data.assign("sizes", value);
    let mut counts = Map::default();
    for row in args.data.prop("items").each().iter() {
        count_into(&mut counts, row.prop("name"));
    }
    args.data.assign("counts", from_entries(counts.entries()));
    let value = names_in(args.data.prop("items")).values().join(",");
    args.data.assign("known", value);
    Ok(Some(args.data))
}

pub fn callers_before_change_5(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = args.data.prop("tags").try_filter(|tag, _| {
        if tag.is("C") {
            return Err(Error::api("No C", StatusCode::BAD_REQUEST));
        }
        Ok(tag.length().to_number() > 1.0)
    })?;
    args.data.assign("kept", value);
    Ok(Some(args.data))
}

pub fn callers_before_change_6(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let found = args.data.prop("items").try_find(|row, _| {
        if row.prop("price").to_number() < 0.0 {
            return Err(Error::api(
                format!("No price: {}", row.prop("name").to_text()),
                StatusCode::BAD_REQUEST,
            ));
        }
        Ok(row.prop("price").to_number() > 1.0)
    })?;
    args.data.assign("found", found.prop("name"));
    let value = args.data.prop("items").try_find_index(|row, _| {
        if row.prop("price").is(12) {
            return Err(Error::internal("Twelve").with_name("Error"));
        }
        Ok(row.prop("name").is("a"))
    })?;
    args.data.assign("at", value);
    Ok(Some(args.data))
}

pub fn callers_before_change_7(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = args.data.prop("items").try_all(|row, _| {
        if row.prop("id").is(0) {
            return Err(Error::internal("No id").with_name("Error"));
        }
        Ok(row.prop("price").to_number() > 0.0)
    })?;
    args.data.assign("areFine", value);
    let value = args.data.prop("items").try_any(|row, _| {
        if !row.prop("name").is_truthy() {
            return Err(Error::internal("No name").with_name("Error"));
        }
        Ok(row.prop("quantity").is(4))
    })?;
    args.data.assign("isSome", value);
    Ok(Some(args.data))
}

pub fn callers_before_change_8(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = {
        let mut sum: Option<Value> = Some(json!(0));
        for row in args.data.prop("items").list().into_iter().flatten() {
            sum = run(|| -> Result<Option<Value>> {
                if row.prop("price").to_number() < 0.0 {
                    return Err(Error::api("Too cheap", StatusCode::BAD_REQUEST));
                }
                if row.prop("price").is(0) {
                    return Ok(sum);
                }
                Ok(Some(add(&sum, row.prop("price"))))
            })?;
        }
        sum
    };
    args.data.assign("sum", value);
    let value = run(|| {
        let mut groups: Option<Value> = Some(json!({}));
        for (row_2, at) in args
            .data
            .prop("items")
            .list()
            .into_iter()
            .flatten()
            .zip(0i64..)
        {
            groups = run(|| {
                let value = groups
                    .prop(&row_2.prop("name").to_text())
                    .defined_or(json!([]));
                groups.assign(&row_2.prop("name").to_text(), value);
                groups.append_at(&[&row_2.prop("name").to_text()], at);
                groups
            });
        }
        groups
    });
    args.data.assign("groups", value);
    Ok(Some(args.data))
}

pub fn callers_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut queue: Option<Value> = Some(json!([1, 2]));
    let mut seen: Option<Value> = Some(json!([]));
    let mut at = 0;
    while queue.prop(at).is_some() {
        let item = queue.prop(at).cloned();
        at += 1;
        seen.append(&item);
        if item.to_number() < 6.0 {
            queue.append(add(&item, 2));
        }
    }
    args.data.assign("seen", &seen);
    let mut list: Option<Value> = Some(join_lists([args.data.prop("tags").cloned()]));
    for at_2 in (0..=(list.length().to_number() - 1.0).max(-1.0) as i64).rev() {
        if list.prop(at_2).length().to_number() > 1.0 {
            list.splice(at_2, 1, Value::Null);
        }
    }
    args.data.assign("list", &list);
    Some(args.data)
}

pub fn callers_before_change_10(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = run(|| {
        if args.data.prop("items").length().is(1) {
            Some(Value::from("one"))
        } else if args.data.prop("items").length().is(3) {
            Some(Value::from("three"))
        } else {
            Some(Value::from(format!(
                "{} items",
                args.data.prop("items").length().to_text()
            )))
        }
    });
    args.data.assign("kind", value);
    let mut dear: Option<Value> = Some(Value::from("none"));
    let value = run(|| -> Result<_> {
        let mut total: Option<Value> = Some(json!(0));
        for row in args.data.prop("items").each().iter() {
            total = Some(add(total.kept_number(), price_of(Some(row))?.kept_number()));
            if row.prop("price").to_number() > 5.0 {
                dear = row.prop("name").cloned();
            }
        }
        Ok(largest([total.kept_number().to_number(), 3.0]).to_json())
    })?;
    args.data.assign("total", value);
    args.data.assign("dear", &dear);
    Ok(Some(args.data))
}
