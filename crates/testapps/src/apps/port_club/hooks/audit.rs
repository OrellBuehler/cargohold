use std::sync::LazyLock;

use cargohold::{
    AfterChangeArgs, AfterDeleteArgs, BeforeDeleteArgs, Count, Create, Document, Error, LocalApi,
    LoginHookArgs, Operation, Req, Result, Value, document, field,
    http::StatusCode,
    js::{
        Assign, Header, Js, Prop, Set, has_headers, keys, method_of, part_of, request_copy,
        stringify,
    },
    json,
};

fn ignored() -> &'static Set {
    static IGNORED: LazyLock<Set> =
        LazyLock::new(|| Set::new(json!(["createdAt", "id", "updatedAt"])));
    &IGNORED
}

fn changed_fields(before: Option<&Document>, after: &Document) -> Option<Value> {
    keys(after)
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|key| !ignored().contains(key))
                .cloned()
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|key| {
                    !stringify(before.prop(&key.to_text()))
                        .is(stringify(after.prop(&key.to_text())))
                })
                .cloned()
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .map(|key| {
                    Some(Value::from(
                        Document::new()
                            .with("field", key)
                            .with("from", before.prop(&key.to_text()).defined_or(Value::Null))
                            .with("to", after.prop(&key.to_text()).defined_or(Value::Null)),
                    ))
                })
                .collect::<Value>()
        })
}

pub async fn audit(args: AfterChangeArgs) -> Result<Option<Document>> {
    if args.req.context.get("skipAudit").is_truthy() {
        return Ok(Some(args.doc));
    }
    let changes = if args.operation == Operation::Update {
        changed_fields(args.previous_doc.as_deref(), &args.doc)
    } else {
        Some(json!([]))
    };
    if args.operation == Operation::Update && changes.length().is(0) {
        return Ok(Some(args.doc));
    }
    args.req
        .cms
        .create(
            Create::new(
                "audit-log",
                Document::new()
                    .with("action", args.operation)
                    .with("changes", &changes)
                    .with("document", args.doc.prop("id").to_text())
                    .with(
                        "ip",
                        Js::split(&args.req.headers.header("x-forwarded-for"), ",")
                            .prop(0)
                            .trimmed()
                            .defined_or(Value::Null),
                    )
                    .with("slug", &args.collection.slug)
                    .with("user", args.req.user.prop("id")),
            )
            .context(document! { "skipAudit": true })
            .req(&args.req)
            .override_access(true),
        )
        .await?;
    Ok(Some(args.doc))
}

pub async fn audit_delete(args: AfterDeleteArgs) -> Result<Option<Document>> {
    args.req
        .cms
        .create(
            Create::new(
                "audit-log",
                Document::new()
                    .with("action", "delete")
                    .with(
                        "changes",
                        json!([Some(Value::from(
                            Document::new()
                                .with("field", "title")
                                .with(
                                    "from",
                                    args.doc
                                        .prop("title")
                                        .defined_or(args.doc.prop("name"))
                                        .defined_or(args.doc.prop("email"))
                                )
                                .with("to", Value::Null)
                        ))]),
                    )
                    .with("document", args.id.to_text())
                    .with("slug", &args.collection.slug)
                    .with("user", args.req.user.prop("id")),
            )
            .req(&args.req)
            .override_access(true),
        )
        .await?;
    Ok(None)
}

pub async fn keep_used_teams(args: BeforeDeleteArgs) -> Result<()> {
    let events = args
        .req
        .cms
        .count(
            Count::new("events")
                .req(&args.req)
                .filter(field("team").equals(args.id.to_json()))
                .override_access(true),
        )
        .await?;
    let members = args
        .req
        .cms
        .count(
            Count::new("users")
                .req(&args.req)
                .filter(field("teams").contains(args.id.to_json()))
                .override_access(true),
        )
        .await?;
    let total = (events.total_docs as f64) + (members.total_docs as f64);
    if total > 0.0 {
        let parts = json!([
            events.total_docs.truthy_and(format!(
                "{} event{}",
                events.total_docs,
                (if events.total_docs == 1 { "" } else { "s" })
            )),
            members.total_docs.truthy_and(format!(
                "{} member{}",
                members.total_docs,
                (if members.total_docs == 1 { "" } else { "s" })
            ))
        ])
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_truthy())
                .cloned()
                .collect::<Value>()
        });
        return Err(Error::api(
            format!(
                "This team is still used by {}.",
                parts.join(" and ").to_text()
            ),
            StatusCode::CONFLICT,
        ));
    }
    Ok(())
}

fn source_of(req: &Req) -> Option<Value> {
    if !has_headers(req) {
        return Some(Value::from(format!("copied {}", method_of(req).to_text())));
    }
    Some(Value::from(format!(
        "sent with {}",
        method_of(req).to_text()
    )))
}

async fn note(
    req: &Req,
    action: Option<&Value>,
    slug: Option<&Value>,
    title: Option<&Value>,
) -> Result<()> {
    req.cms
        .create(
            Create::new(
                "audit-log",
                Document::new()
                    .with("action", action)
                    .with(
                        "changes",
                        json!([Some(Value::from(Document::new().with("title", title)))]),
                    )
                    .with("ip", source_of(req))
                    .with("slug", slug)
                    .with(
                        "user",
                        if !req.user.prop("id").is_nullish() {
                            req.user.prop("id").cloned()
                        } else {
                            Some(Value::Null)
                        },
                    ),
            )
            .req(req)
            .override_access(true),
        )
        .await?;
    Ok(())
}

pub async fn audit_login(args: LoginHookArgs) -> Result<Option<Document>> {
    let signed_in = request_copy(&args.req).with(|parts| {
        parts.user = Some(
            args.user
                .clone()
                .with("collection", &args.collection.slug)
                .into(),
        );
    });
    note(
        &signed_in,
        Some(&Value::from("login")),
        Some(&Value::from(args.collection.slug.clone())),
        args.user.prop("email"),
    )
    .await?;
    Ok(Some(args.user))
}

pub async fn audit_shape(args: AfterChangeArgs) -> Result<Option<Document>> {
    if args.operation != Operation::Create {
        return Ok(Some(args.doc));
    }
    let title = part_of(&args.collection.admin).prop("useAsTitle").cloned();
    let people = part_of(&args.collection.flattened_fields)
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|field| field.prop("type").is("relationship"))
                .cloned()
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .map(|field| field.prop("name").cloned())
                .collect::<Value>()
        });
    note(
        &args.req,
        Some(&Value::from("shape")),
        Some(&Value::from(args.collection.slug.clone())),
        Some(&Value::from(format!(
            "{} without {}",
            (if title.is_truthy() {
                args.doc.prop(&title.to_text()).cloned()
            } else {
                args.doc.prop("id").cloned()
            })
            .to_text(),
            people.join(" and ").to_text()
        ))),
    )
    .await?;
    Ok(Some(args.doc))
}
