use cargohold::{
    BeforeChangeArgs, BoxFuture, Document, Error, Result, Value,
    js::{
        Append, Assign, Common, Js, Prop, add, entries, join_lists, pattern, run, run_async, sleep,
    },
    json,
};

fn extract_text(node: Option<&Value>) -> Option<Value> {
    if !node.is_truthy() {
        return Some(Value::from(""));
    }
    if node.prop("text").is_truthy() {
        return node.prop("text").cloned();
    }
    if node.prop("children").is_array() {
        return node
            .prop("children")
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item| extract_text(Some(item)))
                    .collect::<Value>()
            })
            .join(" ")
            .to_json();
    }
    Some(Value::from(""))
}

fn flatten(nodes: Option<&Value>, level: Option<&Value>) -> Option<Value> {
    let level = level.given_or(0);
    nodes
        .list()
        .map(|items| {
            items
                .iter()
                .map(|node| {
                    Some(join_lists([
                        Some(json!([Some(Value::from(
                            Document::new()
                                .with("type", node.prop("type"))
                                .with("level", &level)
                        ))])),
                        flatten(
                            node.prop("children").defined_or(json!([])).as_ref(),
                            Some(&add(&level, 1)),
                        ),
                    ]))
                })
                .collect::<Value>()
        })
        .flat()
}

fn factorial(n: Option<&Value>) -> Option<Value> {
    if n.to_number() <= 1.0 {
        return Some(json!(1));
    }
    (n.to_number()
        * factorial((n.to_number() - 1.0).to_json().as_ref())
            .kept_number()
            .to_number())
    .to_json()
}

fn find_block(nodes: Option<&Value>, type_: Option<&Value>) -> Option<Value> {
    for node in nodes.each().iter() {
        if node.prop("type").is(type_) {
            return node.to_json();
        }
        let found = find_block(node.prop("children").truthy_or(json!([])).as_ref(), type_);
        if found.is_truthy() {
            return found;
        }
    }
    Some(Value::Null)
}

fn outline(node: Option<&Value>, level: Option<&Value>) -> Option<Value> {
    if !node.prop("children").is_truthy() {
        return Some(Value::from(Document::new().with("type", node.prop("type"))));
    }
    Some(Value::from(
        Document::new().with("type", node.prop("type")).with(
            "inside",
            outline_all(node.prop("children"), Some(&add(level, 1))),
        ),
    ))
}

fn outline_all(nodes: Option<&Value>, level: Option<&Value>) -> Option<Value> {
    if level.to_number() > 3.0 {
        return Some(json!([]));
    }
    let kept = nodes.list().map(|items| {
        items
            .iter()
            .filter(|node| node.prop("type").is_truthy())
            .cloned()
            .collect::<Value>()
    });
    kept.list().map(|items| {
        items
            .iter()
            .map(|node| outline(Some(node), level))
            .collect::<Value>()
    })
}

fn is_even(n: Option<&Value>) -> Option<Value> {
    if n.kept_number().is(0) {
        return Some(Value::from(true));
    }
    is_odd((n.kept_number().to_number() - 1.0).to_json().as_ref())
}

fn is_odd(n: Option<&Value>) -> Option<Value> {
    if n.kept_number().is(0) {
        return Some(Value::from(false));
    }
    is_even((n.kept_number().to_number() - 1.0).to_json().as_ref())
}

fn check_node(node: Option<&Value>, depth: Option<&Value>) -> Result<Option<Value>> {
    if depth.to_number() > 2.0 {
        return Err(
            Error::internal(format!("too deep at {}", node.prop("type").to_text()))
                .with_name("Error"),
        );
    }
    check_nodes(
        node.prop("children").defined_or(json!([])).as_ref(),
        Some(&add(depth, 1)),
    )
}

fn check_nodes(nodes: Option<&Value>, depth: Option<&Value>) -> Result<Option<Value>> {
    let mut checked: Option<Value> = nodes.length().to_json();
    for node in nodes.each().iter() {
        checked = Some(add(&checked, check_node(Some(node), depth)?));
    }
    Ok(checked)
}

fn weigh<'f>(
    node: Option<&'f Value>,
    allowed: Option<&'f Value>,
) -> BoxFuture<'f, Result<Option<Value>>> {
    Box::pin(async move {
        sleep(1).await;
        if !allowed.includes(node.prop("type")) {
            return Err(
                Error::internal(format!("{} is not allowed", node.prop("type").to_text()))
                    .with_name("Error"),
            );
        }
        Ok(Some(add(
            1,
            weigh_all(node.prop("children"), allowed).await?,
        )))
    })
}

async fn weigh_all(nodes: Option<&Value>, allowed: Option<&Value>) -> Result<Option<Value>> {
    let mut sum: Option<Value> = Some(json!(0));
    for node in nodes.truthy_or(json!([])).each().iter() {
        sum = Some(add(&sum, weigh(Some(node), allowed).await?));
    }
    Ok(sum)
}

fn visit_all(
    node: Option<&Value>,
    visit: &dyn Fn(Option<&Value>) -> Result<Option<Value>>,
) -> Result<()> {
    visit(node)?;
    for child in node.prop("children").defined_or(json!([])).each().iter() {
        visit_all(Some(child), visit)?;
    }
    Ok(())
}

fn visit_each<'f, 'w: 'f>(
    node: Option<&'f Value>,
    visit: &'f (dyn Fn(Option<Value>) -> BoxFuture<'w, Result<Option<Value>>> + Send + Sync + 'w),
) -> BoxFuture<'f, Result<()>> {
    Box::pin(async move {
        visit(node.cloned()).await?;
        for child in node.prop("children").defined_or(json!([])).each().iter() {
            visit_each(Some(child), visit).await?;
        }
        Ok(())
    })
}

fn visit_late<'f, 'w: 'f>(
    node: Option<&'f Value>,
    visit: &'f (dyn Fn(Option<&Value>) -> Option<Value> + Send + Sync + 'w),
) -> BoxFuture<'f, Result<()>> {
    Box::pin(async move {
        sleep(1).await;
        visit(node);
        for child in node.prop("children").defined_or(json!([])).each().iter() {
            visit_late(Some(child), visit).await?;
        }
        Ok(())
    })
}

async fn visit_twice<'f>(
    node: Option<&Value>,
    visit: impl Fn(Option<Value>) -> BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f,
) -> Result<()> {
    visit_each(node, &visit).await?;
    visit(Some(json!({ "type": "end" }))).await?;
    Ok(())
}

fn visit_named(
    node: Option<&Value>,
    path: Option<&Value>,
    visit: &dyn Fn(Option<&Value>) -> Result<Option<Value>>,
) -> Result<Option<Value>> {
    if !node.prop("children").is_truthy() {
        return visit(Some(&Value::from(format!(
            "{}/{}",
            path.to_text(),
            node.prop("text").to_text()
        ))));
    }
    for child in node.prop("children").each().iter() {
        visit_named(Some(child), node.prop("type"), &|own| {
            visit(Some(&Value::from(format!(
                "{}/{}",
                path.to_text(),
                own.to_text()
            ))))
        })?;
    }
    Ok(None)
}

fn visit_even(
    node: Option<&Value>,
    visit: &dyn Fn(Option<&Value>) -> Result<Option<Value>>,
) -> Result<()> {
    visit(node)?;
    for child in node.prop("children").defined_or(json!([])).each().iter() {
        visit_odd(Some(child), visit)?;
    }
    Ok(())
}

fn visit_odd(
    node: Option<&Value>,
    visit: &dyn Fn(Option<&Value>) -> Result<Option<Value>>,
) -> Result<()> {
    visit(Some(&Value::from(Document::new().with(
        "type",
        format!("odd {}", node.prop("type").to_text()),
    ))))?;
    for child in node.prop("children").defined_or(json!([])).each().iter() {
        visit_even(Some(child), visit)?;
    }
    Ok(())
}

fn change_all(
    node: Option<&Value>,
    change: &dyn Fn(Option<&Value>) -> Option<Value>,
) -> Option<Value> {
    Some(Value::from(
        Document::new().with_all(change(node)).with(
            "children",
            node.prop("children")
                .defined_or(json!([]))
                .list()
                .map(|items| {
                    items
                        .iter()
                        .map(|child| change_all(Some(child), change))
                        .collect::<Value>()
                }),
        ),
    ))
}

pub fn recursion_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    fn depth(n: Option<&Value>) -> Option<Value> {
        if n.kept_number().to_number() <= 0.0 {
            Some(json!(0))
        } else {
            Some(add(
                1,
                depth((n.kept_number().to_number() - 1.0).to_json().as_ref()),
            ))
        }
    }
    args.data.assign("depth", depth(Some(&json!(3))));
    Some(args.data)
}

pub fn recursion_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = extract_text(args.data.prop("content").prop("root")).slice(0, 200);
    args.data.assign("excerpt", value);
    let value = extract_text(args.data.prop("content").prop("root"))
        .split(pattern!(r"\s+"))
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_truthy())
                .cloned()
                .collect::<Value>()
        })
        .length();
    args.data.assign("words", value);
    Some(args.data)
}

pub fn recursion_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    fn walk(ids: &mut Option<Value>, nodes: Option<&Value>) {
        for node in nodes.truthy_or(json!([])).each().iter() {
            ids.append(node.prop("type"));
            if node.prop("children").is_truthy() {
                walk(ids, node.prop("children"));
            }
        }
    }
    let mut ids: Option<Value> = Some(json!([]));
    walk(
        &mut ids,
        args.data.prop("content").prop("root").prop("children"),
    );
    args.data.assign("types", &ids);
    Some(args.data)
}

pub fn recursion_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    fn visit(count: &mut Option<Value>, node: Option<&Value>) {
        *count = Some(add(&count, 1));
        for child in node.prop("children").list().into_iter().flatten() {
            visit(count, Some(child));
        }
    }
    let mut count: Option<Value> = Some(json!(0));
    visit(&mut count, args.data.prop("content").prop("root"));
    args.data.assign("count", &count);
    Some(args.data)
}

pub fn recursion_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = flatten(
        args.data.prop("content").prop("root").prop("children"),
        None,
    );
    args.data.assign("flat", value);
    Some(args.data)
}

pub fn recursion_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    fn strip(value: Option<&Value>) -> Option<Value> {
        if value.is_array() {
            return value.list().map(|items| {
                items
                    .iter()
                    .map(|item| strip(Some(item)))
                    .collect::<Value>()
            });
        }
        if value.is_truthy() && value.type_of() == "object" {
            let mut result = Document::new();
            for item in entries(value).each().iter() {
                if item.prop(0).is("price") {
                    continue;
                }
                result.assign(&item.prop(0).to_text(), strip(item.prop(1)));
            }
            return Some(Value::from(result));
        }
        value.cloned()
    }
    let value = strip(args.data.prop("items"));
    args.data.assign("items", value);
    Some(args.data)
}

pub fn recursion_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    fn count(seen: &mut Document, type_: Option<&Value>, children: Option<&Value>) {
        let value = add(seen.prop(&type_.to_text()).truthy_or(0), 1);
        seen.assign(&type_.to_text(), value);
        if children.is_truthy() {
            for item in children.list().into_iter().flatten() {
                count(seen, item.prop("type"), item.prop("children"));
            }
        }
    }
    let mut seen = Document::new();
    count(
        &mut seen,
        args.data.prop("content").prop("root").prop("type"),
        args.data.prop("content").prop("root").prop("children"),
    );
    args.data.assign("seen", &seen);
    Some(args.data)
}

pub fn recursion_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(Document::new().with_all(item).with(
                    "value",
                    factorial(item.prop("quantity").truthy_or(1).as_ref()),
                )))
            })
            .collect::<Value>()
    });
    args.data.assign("items", value);
    Some(args.data)
}

pub fn recursion_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = find_block(
        args.data.prop("content").prop("root").prop("children"),
        Some(&Value::from("item")),
    );
    args.data.assign("block", value);
    let value = find_block(
        args.data.prop("content").prop("root").prop("children"),
        Some(&Value::from("zz")),
    );
    args.data.assign("none", value);
    Some(args.data)
}

pub fn recursion_before_change_10(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = outline(args.data.prop("content").prop("root"), Some(&json!(0)));
    args.data.assign("outline", value);
    args.data.assign(
        "even",
        json!([
            is_even(Some(&json!(4))),
            is_even(Some(&json!(7))),
            is_odd(Some(&json!(3)))
        ]),
    );
    Some(args.data)
}

pub fn recursion_before_change_11(mut args: BeforeChangeArgs) -> Option<Document> {
    if let Err(error) = run(|| -> Result<_> {
        let value = check_node(args.data.prop("content").prop("root"), Some(&json!(0)))?;
        args.data.assign("checked", value);
        let value = check_nodes(
            Some(&json!([args.data.prop("content").prop("root").cloned()])),
            Some(&json!(1)),
        )?;
        args.data.assign("unchecked", value);
        Ok(())
    }) {
        args.data.assign("failed", &error.message);
    }
    Some(args.data)
}

pub async fn recursion_before_change_12(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = weigh(
        args.data.prop("content").prop("root"),
        Some(&join_lists([
            Some(json!(["root", "paragraph", "list", "item"])),
            Some(json!(["text"])),
        ])),
    )
    .await?;
    args.data.assign("weight", value);
    if let Err(error) = run_async(async {
        let value = weigh_all(
            args.data.prop("content").prop("root").prop("children"),
            Some(&json!(["root", "paragraph", "list", "item"])),
        )
        .await?;
        args.data.assign("others", value);
        Ok(())
    })
    .await
    {
        args.data.assign("others", &error.message);
    }
    Ok(Some(args.data))
}

pub fn recursion_before_change_13(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let types_lock: Common<Option<Value>> = Common::new(Some(json!([])));
    let names_lock: Common<Option<Value>> = Common::new(Some(json!([])));
    let paths_lock: Common<Option<Value>> = Common::new(Some(json!([])));
    visit_all(args.data.prop("content").prop("root"), &|node| {
        let mut types = types_lock.lock();
        types.append(node.prop("type"));
        Ok(None)
    })?;
    visit_even(args.data.prop("content").prop("root"), &|node| {
        let mut names = names_lock.lock();
        names.append(node.prop("type"));
        Ok(None)
    })?;
    visit_named(
        args.data.prop("content").prop("root"),
        Some(&Value::from("")),
        &|path| {
            let mut paths = paths_lock.lock();
            paths.append(path);
            Ok(None)
        },
    )?;
    let types_2 = types_lock.lock();
    let names_2 = names_lock.lock();
    let paths_2 = paths_lock.lock();
    Ok(Some(
        Document::new()
            .with("types", &*types_2)
            .with("names", &*names_2)
            .with("paths", &*paths_2),
    ))
}

pub async fn recursion_before_change_14(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let types_lock: Common<Option<Value>> = Common::new(Some(json!([])));
    let count_lock: Common<Option<Value>> = Common::new(Some(json!(0)));
    visit_twice(args.data.prop("content").prop("root"), |node| {
        let types_lock = &types_lock;
        Box::pin(async move {
            sleep(1).await;
            let mut types = types_lock.lock();
            types.append(node.prop("type"));
            Ok(None)
        })
    })
    .await?;
    visit_late(args.data.prop("content").prop("root"), &|_| {
        let mut count = count_lock.lock();
        *count = Some(add(&*count, 1));
        None
    })
    .await?;
    let types = types_lock.lock();
    let count_2 = count_lock.lock();
    Ok(Some(
        Document::new()
            .with("types", &*types)
            .with("count", &*count_2),
    ))
}

pub fn recursion_before_change_15(args: BeforeChangeArgs) -> Option<Document> {
    fn local(
        nodes: Option<&Value>,
        test: &dyn Fn(Option<&Value>) -> Option<Value>,
    ) -> Option<Value> {
        Some(Value::from(nodes.list().is_some_and(|items| {
            items.iter().any(|node| {
                test(Some(node)).is_truthy()
                    || local(node.prop("children").defined_or(json!([])).as_ref(), test).is_truthy()
            })
        })))
    }
    Some(
        Document::new()
            .with(
                "tree",
                change_all(args.data.prop("content").prop("root"), &|node| {
                    Some(Value::from(
                        Document::new()
                            .with("kind", node.prop("type"))
                            .with("size", node.prop("text").length()),
                    ))
                }),
            )
            .with(
                "hasList",
                local(
                    args.data.prop("content").prop("root").prop("children"),
                    &|node| Some(Value::from(node.prop("type").is("list"))),
                ),
            )
            .with(
                "hasNone",
                local(
                    args.data.prop("content").prop("root").prop("children"),
                    &|node| Some(Value::from(node.prop("type").is("none"))),
                ),
            ),
    )
}
