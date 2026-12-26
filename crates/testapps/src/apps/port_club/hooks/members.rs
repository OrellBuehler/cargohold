use cargohold::{
    AfterChangeArgs, Api, BeforeChangeArgs, BeforeValidateArgs, Document, EmailMessage, Entity,
    Error, FieldHookArgs, Find, LocalApi, LoginHookArgs, Operation, ReadHookArgs, Result,
    UpdateById, Value, Where, document,
    js::{
        Assign, Fetch, Header, Js, Prop, add, addresses, fetch, field_error, get_date,
        get_full_year, get_month, join_lists, log, now_ms, parse_int, pattern, random_bytes,
        run_async, search_params, text_of, time_of, without,
    },
    json, now_iso,
};

use crate::apps::port_club::lib::{list, tokens};

pub async fn welcome(args: AfterChangeArgs) -> Result<Option<Document>> {
    if args.operation != Operation::Create {
        return Ok(Some(args.doc));
    }
    let locale = if args.doc.prop("language").is("en") {
        "en"
    } else {
        "de"
    };
    if let Err(error) = run_async(async {
        args.req
            .cms
            .send_email(EmailMessage {
                subject: json!({ "de": "Willkommen im Club", "en": "Welcome to the club" })
                    .prop(locale)
                    .cloned()
                    .string(),
                ..EmailMessage::default()
                    .html(format!(
                        "<p>{}</p>",
                        (match locale {
                            "de" => Some(Value::from(format!(
                                "Hallo {}, schön bist du da!",
                                args.doc.prop("name").to_text()
                            ))),
                            "en" => Some(Value::from(format!(
                                "Hi {}, great to have you!",
                                args.doc.prop("name").to_text()
                            ))),
                            _ => return Err(Error::internal("text is not a function")),
                        })
                        .to_text()
                    ))
                    .to(addresses(args.doc.prop("email")))
            })
            .await?;
        Ok(())
    })
    .await
    {
        log::error(format!(
            "Could not greet {}: {}",
            args.doc.prop("email").to_text(),
            error
        ));
    }
    Ok(Some(args.doc))
}

pub async fn member_number(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    if args.operation != Operation::Create || args.data.prop("number").is_truthy() {
        return Ok(Some(args.data));
    }
    let source = args
        .req
        .cms
        .find(
            Find::new("users")
                .limit(1)
                .req(&args.req)
                .sort("-number")
                .override_access(true),
        )
        .await?;
    let last = parse_int(
        source
            .docs
            .first()
            .prop("number")
            .replaced(pattern!(r"\D", "g"), "")
            .truthy_or("0"),
        10,
    );
    args.data.assign(
        "number",
        format!("M-{}", (last + 1.0).to_text().pad_start(5, "0").to_text()),
    );
    let value = args
        .data
        .prop("calendarToken")
        .defined_or(text_of(&random_bytes(32), "base64url"));
    args.data.assign("calendarToken", value);
    Ok(Some(args.data))
}

pub async fn locate(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let is_same = args
        .data
        .prop("address")
        .prop("street")
        .is(args.original_doc.prop("address").prop("street"))
        && args
            .data
            .prop("address")
            .prop("zip")
            .is(args.original_doc.prop("address").prop("zip"))
        && args
            .data
            .prop("address")
            .prop("city")
            .is(args.original_doc.prop("address").prop("city"));
    if is_same || !args.data.prop("address").prop("city").is_truthy() {
        return Ok(Some(args.data));
    }
    let query = search_params(
        Document::new()
            .with("format", "json")
            .with("limit", "1")
            .with(
                "q",
                json!([
                    args.data.prop("address").prop("street").cloned(),
                    format!(
                        "{} {}",
                        args.data
                            .prop("address")
                            .prop("zip")
                            .defined_or("")
                            .to_text(),
                        args.data.prop("address").prop("city").to_text()
                    )
                    .trimmed()
                    .to_json()
                ])
                .list()
                .map(|items| {
                    items
                        .iter()
                        .filter(|item| item.is_truthy())
                        .cloned()
                        .collect::<Value>()
                })
                .join(", "),
            ),
    );
    if let Err(error) = run_async(async {
        let source = list::retry(
            || {
                let query = &query;
                Box::pin(async move {
                    let response = fetch(
                        Fetch::new(format!(
                            "https://nominatim.openstreetmap.org/search?{}",
                            query
                        ))
                        .set("User-Agent", "club")
                        .timeout(3000),
                    )
                    .await?;
                    if !response.is_ok() {
                        return Err(Error::internal(format!("Status {}", response.status))
                            .with_name("Error"));
                    }
                    Ok(Some(response.json()?))
                })
            },
            None,
            None,
        )
        .await?;
        if source.prop(0).is_truthy() {
            args.data.assign(
                "location",
                json!([
                    source.prop(0).prop("lon").to_number(),
                    source.prop(0).prop("lat").to_number()
                ]),
            );
        }
        Ok(())
    })
    .await
    {
        log::warn(format!(
            "No place for {}: {}",
            args.data.prop("address").prop("city").to_text(),
            error.message
        ));
    }
    Ok(Some(args.data))
}

pub async fn one_email(args: BeforeValidateArgs) -> Result<Option<Document>> {
    if !args.data.prop("email").is_truthy() {
        return Ok(Some(args.data));
    }
    let email = args.data.prop("email").trimmed().lower_case();
    let source = args
        .req
        .cms
        .find(
            Find::new("users")
                .depth(0)
                .limit(1)
                .req(&args.req)
                .filter(Where::from(Document::new().with(
                    "and",
                    join_lists([
                        Some(json!([Some(Value::from(Document::new().with(
                            "otherEmails.email",
                            Document::new().with("equals", email.or_null())
                        )))])),
                        (if args.original_doc.prop("id").is_truthy() {
                            Some(json!([Some(Value::from(
                                Document::new().with(
                                    "id",
                                    Document::new()
                                        .with("not_equals", args.original_doc.prop("id").or_null())
                                )
                            ))]))
                        } else {
                            Some(json!([]))
                        }),
                    ]),
                )))
                .override_access(true),
        )
        .await?;
    if !source.docs.is_empty() {
        return Err(Error::validation(
            &args.req.i18n,
            Some(Entity::Collection("users")),
            None,
            vec![field_error(
                "email",
                args.req.i18n.t("error:userEmailAlreadyRegistered"),
            )],
        ));
    }
    Ok(Some(args.data.with("email", &email)))
}

pub fn avatar(args: FieldHookArgs) -> Option<Value> {
    args.value.truthy_or(tokens::gravatar(
        args.sibling_data
            .prop("email")
            .defined_or(args.data.prop("email"))
            .defined_or("")
            .as_ref(),
        None,
    ))
}

pub fn full_name(args: FieldHookArgs) -> Option<Value> {
    json!([
        args.sibling_data.prop("firstName").cloned(),
        args.sibling_data.prop("lastName").cloned()
    ])
    .list()
    .map(|items| {
        items
            .iter()
            .filter(|item| item.is_truthy())
            .cloned()
            .collect::<Value>()
    })
    .join(" ")
    .truthy_or(Value::Null)
}

pub fn age(args: FieldHookArgs) -> Option<Value> {
    if !args.sibling_data.prop("birthday").is_truthy() {
        return None;
    }
    let born = time_of(args.sibling_data.prop("birthday"));
    let today = now_ms();
    let mut years: Option<Value> = (get_full_year(today) - get_full_year(born)).to_json();
    let month = get_month(today) - get_month(born);
    if month < 0.0 || month.is(0) && get_date(today) < get_date(born) {
        years = Some(add(&years, -1));
    }
    years
}

pub fn hide_for_others(args: ReadHookArgs) -> Option<Document> {
    if args.req.user.prop("id").is(args.doc.prop("id")) || args.req.api == Api::Local {
        return Some(args.doc);
    }
    let visible = without(&args.doc, &["phone", "birthday", "address"]);
    Some(visible.with(
        "address",
        if args.doc.prop("address").prop("city").is_truthy() {
            Some(Value::from(
                Document::new().with("city", args.doc.prop("address").prop("city")),
            ))
        } else {
            None
        },
    ))
}

pub async fn remember_login(args: LoginHookArgs) -> Result<Option<Document>> {
    let agent = args.req.headers.header("user-agent").truthy_or("unknown");
    let logins = join_lists([
        Some(json!([Some(Value::from(
            Document::new().with("agent", &agent).with("at", now_iso())
        ))])),
        args.user.prop("logins").truthy_or(json!([])),
    ])
    .slice(0, 10);
    args.req
        .cms
        .update_by_id(
            UpdateById::new(
                "users",
                args.user.prop("id").to_id(),
                Document::new()
                    .with("lastLogin", logins.prop(0).prop("at"))
                    .with("logins", &logins),
            )
            .context(document! { "skipAudit": true })
            .req(&args.req)
            .override_access(true),
        )
        .await?;
    Ok(Some(args.user))
}
