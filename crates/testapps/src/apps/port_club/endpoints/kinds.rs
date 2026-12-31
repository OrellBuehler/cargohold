use cargohold::{
    BeforeValidateArgs, Cms, Document, Endpoint, Entity, Error, Find, FindById, I18n, LocalApi,
    Req, Response, Result, Value, document,
    http::StatusCode,
    js::{
        Append, Assign, Connections, ErrorPart, Js, Prop, Sql, add, field_errors, in_background,
        log, run_async, sql,
    },
    json, json_response,
};

use crate::apps::port_club::lib::kinds;

fn kinds() -> Sql {
    sql("'shirt', 'ball'", [])
}

pub fn of_no_kind() -> Endpoint {
    Endpoint::get("/of-no-kind", of_no_kind_handler)
}

async fn of_no_kind_handler(req: Req) -> Result<Response> {
    let source = req
        .cms
        .drizzle()
        .execute(
            sql(
                r#"SELECT "id", "name" FROM "goods" WHERE "name" NOT IN ("#,
                [],
            )
            .then(kinds())
            .then(sql(r#") ORDER BY "id""#, [])),
        )
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("rows", source.prop("rows"))
            .with("sizes", kinds::kinds().prop("shirt").prop("sizes")),
    )
}

async fn look(
    req: &Req,
    id: Option<&Value>,
    least: Option<&Value>,
    seen: Option<&Value>,
) -> Result<Option<Value>> {
    if seen.prop(&id.to_text()).is_truthy() {
        return Ok(Some(json!({ "note": null })));
    }
    let good = req
        .cms
        .find_by_id(FindById::new("goods", id.to_id()).req(req))
        .await?;
    if good.prop("name").is("Ball") {
        return Err(Error::internal("No balls").with_name("Error"));
    }
    Ok(Some(Value::from(
        Document::new().with(
            "note",
            if good
                .prop("stock")
                .defined_or(0)
                .is_below(least.kept_number())
            {
                Some(Value::from(format!(
                    "few of {}",
                    good.prop("name").to_text()
                )))
            } else {
                Some(Value::Null)
            },
        ),
    )))
}

async fn look_at_all(req: &Req, options: Option<&Value>) -> Result<Option<Value>> {
    let seen: Option<Value> = req
        .cms
        .kv
        .get("seen")
        .await?
        .defined_or(Value::Null)
        .defined_or(json!({}));
    let mut own = Document::new().with_all(options).with("seen", &seen);
    let mut changed: Option<Value> = Some(Value::from(false));
    let mut count: Option<Value> = Some(json!(0));
    let mut failed: Option<Value> = Some(json!([]));
    let source = req
        .cms
        .find(Find::new("goods").limit(5).req(req).sort("id"))
        .await?;
    for item in &source.docs {
        match run_async(async {
            if item.prop("stock").is_null() || item.prop("stock").is_undefined() {
                return Ok(true);
            }
            let source_2 = look(req, item.prop("id"), own.prop("least"), own.prop("seen")).await?;
            if !source_2.prop("note").is_truthy() {
                return Ok(true);
            }
            own.assign_at(&["seen", &item.prop("id").to_text()], source_2.prop("note"));
            changed = Some(Value::from(true));
            Ok(false)
        })
        .await
        {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => {
                failed.append(&error.message);
                if failed.length().to_number() > 1.0 {
                    break;
                }
            }
        }
        count = Some(add(&count, 1));
    }
    if changed.is_truthy() {
        req.cms
            .kv
            .set("seen", own.prop("seen").cloned().unwrap_or_default())
            .await?;
    }
    Ok(Some(Value::from(
        Document::new()
            .with("changed", &changed)
            .with("count", &count)
            .with("failed", &failed)
            .with("seen", own.prop("seen")),
    )))
}

fn clean_later(cms: &Cms, args: Option<&Value>) {
    {
        let args = args.cloned();
        let cms = cms.clone();
        in_background(async move {
            if let Err(error) = cms.kv.delete("unused").await {
                log::warn(format!(
                    "{} could not clean",
                    log::text(
                        Document::new()
                            .with("by", args.prop("by"))
                            .with("error", error.error_text())
                    )
                ));
            }
            Ok(())
        });
    }
}

pub fn look_around() -> Endpoint {
    Endpoint::post("/look-around", look_around_handler)
}

async fn look_around_handler(req: Req) -> Result<Response> {
    clean_later(
        &req.cms,
        Some(&Value::from(Document::new().with(
            "by",
            format!("look:{}", req.user.prop("id").to_text()),
        ))),
    );
    json_response(
        StatusCode::OK,
        &look_at_all(
            &req,
            Some(&Value::from(Document::new().with(
                "least",
                req.query.prop("least").defined_or(3).to_number(),
            ))),
        )
        .await?,
    )
}

fn check_link(link: Option<&Value>) -> Option<Value> {
    let mut result = document! { "errors": [] };
    if link.type_of() == "string" {
        result.assign("link", link.trimmed());
    } else {
        result.append_at(
            &["errors"],
            json!({ "message": "Not a text", "path": "link" }),
        );
    }
    if result.prop("link").is("//") {
        result.append_at(
            &["errors"],
            json!({ "message": "Leads nowhere", "path": "link" }),
        );
    }
    if result.prop("link").includes(" ") {
        result.append_at(
            &["errors"],
            json!({ "message": "Has a space", "path": "link" }),
        );
    }
    Some(Value::from(result))
}

pub fn valid_link(mut args: BeforeValidateArgs) -> Result<Option<Document>> {
    if args.data.prop("link").is_undefined() || args.data.prop("link").is_null() {
        return Ok(Some(args.data));
    }
    let source = check_link(args.data.prop("link"));
    if source.prop("errors").length().to_number() > 0.0 {
        return Err(Error::validation(
            &I18n::default(),
            Some(Entity::Collection(&args.collection.slug)),
            None,
            field_errors(source.prop("errors")),
        ));
    }
    args.data.assign("link", source.prop("link"));
    Ok(Some(args.data))
}
