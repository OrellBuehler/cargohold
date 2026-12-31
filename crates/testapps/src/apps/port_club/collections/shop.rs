use cargohold::{
    BeforeChangeArgs, BeforeOperationArgs, Collection, CollectionVersions, Document, Error,
    FieldAdmin, HookOperation, Operation, OperationArgs, ReadHookArgs, Result, ValidateArgs,
    Validity, Value,
    http::StatusCode,
    js::{
        Assign, AssignShared, DefaultValidators, Header, Js, OperationParts, Prop, sql, validity,
    },
    json, number, relationship, text, textarea,
};

use crate::apps::port_club::{
    endpoints::{kinds, notes, shelves, shop, stock},
    lib::db,
    plugins,
};

pub fn numbers_collection() -> Collection {
    Collection::new("numbers")
        .read_access(|_| true)
        .field(text("key").required().unique())
        .field(number("value").required())
}

pub fn goods() -> Collection {
    Collection::new("goods")
        .read_access(|_| true)
        .endpoint(notes::counts())
        .endpoint(shelves::free_goods())
        .endpoint(stock::keys_endpoint())
        .endpoint(kinds::look_around())
        .endpoint(stock::move_endpoint())
        .endpoint(stock::move_all())
        .endpoint(notes::note_all())
        .endpoint(notes::notes())
        .endpoint(kinds::of_no_kind())
        .endpoint(notes::raw())
        .endpoint(shelves::shelf_items())
        .endpoint(stock::try_move())
        .field(
            text("name")
                .max_length(12)
                .required()
                .validate(name_validate),
        )
        .field(number("stock").min(0).validate(|args: ValidateArgs| {
            if args.value.is(13) {
                Validity::from("Not 13")
            } else {
                validity(args.valid_number(&args.value))
            }
        }))
        .field(text("contact").validate(|args: ValidateArgs| {
            if args.value.is_truthy() {
                validity(args.valid_email(&args.value))
            } else {
                Validity::Valid
            }
        }))
        .field(
            textarea("note")
                .min_length(3)
                .validate(|args: ValidateArgs| validity(args.valid_textarea(args.value.trimmed()))),
        )
        .field(text("link"))
        .field(
            text("plain")
                .max_length(5)
                .validate(|args: ValidateArgs| validity(args.valid_text(&args.value))),
        )
        .field(relationship("madeBy", "users").admin(FieldAdmin::new().read_only(true)))
        .field(relationship("changedBy", "users").admin(FieldAdmin::new().read_only(true)))
        .before_validate(kinds::valid_link)
        .before_change(plugins::signed)
}

fn name_validate(args: ValidateArgs) -> Validity {
    let valid = args.valid_text(&args.value);
    if !valid.is(true) {
        return validity(&valid);
    }
    if args.value.starts_with("x") {
        Validity::from("Not x")
    } else {
        Validity::Valid
    }
}

pub fn orders() -> Collection {
    Collection::new("orders")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .endpoint(shop::by_team())
        .endpoint(shop::count_reads())
        .endpoint(shop::details())
        .endpoint(shop::draft_only())
        .endpoint(shop::errors())
        .endpoint(shop::extremes())
        .endpoint(shop::refused())
        .endpoint(shop::types())
        .field(text("title"))
        .field(relationship("good", "goods"))
        .field(relationship("team", "teams"))
        .field(number("number"))
        .field(number("left"))
        .field(json("seen").virtual_field())
        .after_read(orders_after_read)
        .before_change(orders_before_change)
        .before_change(orders_before_change_2)
        .before_change(orders_before_change_3)
        .before_operation(orders_before_operation)
        .before_operation(orders_before_operation_2)
        .before_operation(orders_before_operation_3)
        .versions(CollectionVersions::new().drafts(true))
}

fn orders_after_read(mut args: ReadHookArgs) -> Option<Document> {
    if args.collection.upload.get().is_some() || args.collection.versions.get().is_none() {
        return Some(args.doc);
    }
    args.doc.assign(
        "seen",
        Document::new()
            .with(
                "count",
                args.req.context.get("count").defined_or(Value::Null),
            )
            .with("isAuth", args.collection.auth.get().is_some()),
    );
    Some(args.doc)
}

async fn orders_before_change(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let db = db::locked_database(&args.req)?;
    db.execute(sql(
        "SELECT pg_advisory_xact_lock($1::int, $2::int)",
        [Some(json!(2)), args.original_doc.prop("id").defined_or(0)],
    ))
    .await?;
    Ok(Some(args.data))
}

async fn orders_before_change_2(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    if args.operation != Operation::Create {
        return Ok(Some(args.data));
    }
    args.data.assign(
        "number",
        db::next_number(&args.req, Some(&Value::from("orders"))).await?,
    );
    Ok(Some(args.data))
}

async fn orders_before_change_3(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    if args.operation != Operation::Create || !args.data.prop("good").is_truthy() {
        return Ok(Some(args.data));
    }
    let db = db::locked_database(&args.req)?;
    let source = db
        .execute(sql(
            r#"UPDATE "goods" SET "stock" = "stock" - 1 WHERE "id" = $1 AND "stock" > 0 RETURNING "stock""#,
            [args.data.prop("good").cloned()],
        ))
        .await?;
    if !source.prop("rows").length().is_truthy() {
        return Err(Error::api("Sold out", StatusCode::CONFLICT)
            .with_data(Document::new().with("good", args.data.prop("good"))));
    }
    args.data.assign(
        "left",
        source.prop("rows").prop(0).prop("stock").to_number(),
    );
    Ok(Some(args.data))
}

fn orders_before_operation(mut args: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    let team = args.req.headers.header("x-team");
    if args.operation == HookOperation::Read && team.is_truthy() {
        let value = Some(Value::from(Document::new().with(
            "and",
            json!([
                args.args.arg("where").defined_or(json!({})),
                Some(Value::from(Document::new().with(
                    "team",
                    Document::new().with("equals", team.to_number())
                )))
            ]),
        )));
        args.args.set_arg("where", value)?;
    }
    if args.operation == HookOperation::Update
        && !args.args.arg("draft").is(true)
        && args.req.headers.header("x-draft").is_truthy()
    {
        args.args.set_arg("draft", true)?;
    }
    Ok(Some(args.args))
}

fn orders_before_operation_2(mut args: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    if !args.req.headers.header("x-short").is_truthy() {
        return Ok(Some(args.args));
    }
    args.req
        .context
        .assign("old", args.args.arg("limit").defined_or(Value::Null));
    args.args.set_arg("limit", 1)?;
    args.args.set_arg("sort", None::<Value>)?;
    let value = args.args.arg("where").defined_or(json!({}));
    args.args.set_arg("where", value)?;
    args.args
        .set_arg_at(&["where", "title"], json!({ "not_equals": "Hidden" }))?;
    Ok(Some(args.args))
}

fn orders_before_operation_3(args: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    let key = format!("count:{}", args.operation.to_text());
    args.req.context.assign(
        &key,
        args.req.context.get(&key).defined_or(0).to_number() + 1.0,
    );
    args.req.context.assign("count", args.req.context.get(&key));
    if !args.req.headers.header("x-flat").is_truthy() {
        return Ok(None);
    }
    Ok(Some(args.args.with_arg("depth", 0)?.with_arg(
        "select",
        json!({ "title": true, "good": true, "seen": true }),
    )?))
}
