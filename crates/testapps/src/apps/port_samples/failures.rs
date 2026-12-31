use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    http::StatusCode,
    js::{
        Append, Assign, Class, ErrorPart, Js, Prop, WithParts, add, error_from, parse_json, run,
        settled, stringify,
    },
    json,
};

fn lacking(what: Option<&Value>) -> Error {
    let mut error = Error::internal(format!("{} is missing", what.to_text())).with_name("Error");
    error.set_part("status", 404);
    error.set_part("code", "MISSING");
    error
}

fn is_taken(error: Option<&Error>) -> bool {
    if error.is_none() {
        return false;
    }
    if !error.part("code").is("23505") {
        return false;
    }
    if error.part("constraint").type_of() == "string" {
        error.part("constraint").is("names")
    } else {
        error
            .as_ref()
            .map(|error| error.message.as_str())
            .is_truthy()
            && error
                .as_ref()
                .map(|error| error.message.as_str())
                .includes("names")
    }
}

fn refuse(name: Option<&Value>) -> Result<()> {
    if name.is("x") {
        return Err(Error::internal("Key of names exists")
            .with_name("Error")
            .with_parts(json!({ "class": "Refused", "code": "23505" })));
    }
    if name.is_truthy() {
        return Err(Error::internal("Key exists").with_name("Error").with_parts(json!({ "class": "Refused", "code": "23503", "detail": format!("Key (name)=({})", name.to_text()) })));
    }
    Err(Error::api("Empty", StatusCode::BAD_REQUEST))
}

pub fn failures_before_change(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    if let Err(error) = run(|| -> Result<_> {
        refuse(args.data.prop("name"))?;
        Ok(())
    }) {
        if is_taken(Some(&error)) {
            args.data.assign("isKnown", true);
            return Ok(Some(args.data));
        }
        return Err(error);
    }
    Ok(Some(args.data))
}

pub fn failures_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    if let Err(error) = run(|| -> Result<_> {
        refuse(args.data.prop("name"))?;
        Ok(())
    }) {
        args.data.assign("kind", "object");
        args.data.assign("code", error.part("code"));
        args.data
            .assign("detail", error.part("detail").defined_or("none"));
        args.data.assign(
            "hasCode",
            error.part("code").is_truthy() && !error.part("code").is_undefined(),
        );
        args.data.assign("isRefused", error.is_made_by("Refused"));
    }
    Some(args.data)
}

pub fn failures_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    if let Err(error) = run(|| -> Result<_> {
        parse_json(args.data.prop("name"))?;
        Ok(())
    }) {
        args.data.assign("isError", true);
        args.data.assign("code", error.part("code"));
        args.data.assign("cause", error.part("cause").prop("code"));
    }
    Some(args.data)
}

pub fn failures_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let missing = lacking(args.data.prop("name"));
    args.data.assign("missing", stringify(missing.error_json()));
    args.data.assign("status", missing.status.as_u16());
    args.data.assign("text", format!("{}!", missing));
    if let Err(error) = run(|| -> Result<_> {
        refuse(args.data.prop("name"))?;
        Ok(())
    }) {
        let outer = Error::internal("Refused")
            .with_name("Failed")
            .with_parts(json!({ "cause": error.error_cause() }));
        let value = stringify(
            Document::new()
                .with("error", error.error_json())
                .with("name", args.data.prop("name")),
        );
        args.data.assign("written", value);
        args.data.assign("outer", outer.to_string());
        args.data.assign("json", stringify(outer.error_json()));
        args.data.assign("cause", outer.part("cause").prop("code"));
        args.data
            .assign("reason", outer.part("cause").prop("message"));
        args.data
            .assign("line", Js::split(&outer.to_string(), "\n").prop(0));
    }
    Some(args.data)
}

pub fn failures_before_change_5(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let results = json!([
        settled(run(|| {
            Ok({
                refuse(args.data.prop("name"))?;
                None
            })
        })),
        settled(run(|| {
            Ok({
                refuse(Some(&Value::from("x")))?;
                None
            })
        }))
    ]);
    args.data.assign(
        "reasons",
        results.list().map(|items| {
            items
                .iter()
                .map(|one| {
                    Some(Value::from(if one.prop("status").is("rejected") {
                        format!(
                            "{} ({})",
                            error_from(one.prop("reason")).name,
                            error_from(one.prop("reason")).message
                        )
                    } else {
                        "fine".to_string()
                    }))
                })
                .collect::<Value>()
        }),
    );
    if results.prop(0).prop("status").is("rejected") && args.data.prop("name").is_truthy() {
        return Err(error_from(results.prop(0).prop("reason")));
    }
    Ok(Some(args.data))
}

pub fn failures_before_change_6(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut last: Option<Error> = None;
    for name in json!([args.data.prop("name").cloned(), "y"]).each().iter() {
        if let Err(error) = run(|| -> Result<_> {
            refuse(Some(name))?;
            Ok(())
        }) {
            last = Some(error);
        }
    }
    if last.is_none() {
        return Err(Error::internal("Nothing failed").with_name("Error"));
    }
    last.set_part(
        "message",
        format!(
            "Last: {}",
            last.as_ref().map(|error| error.message.as_str()).to_text()
        ),
    );
    Err(Error::api(
        last.as_ref().map(|error| error.message.as_str()).to_text(),
        StatusCode::CONFLICT,
    )
    .with_name("Failed")
    .with_parts(json!({ "code": "LAST" })))
}

pub fn failures_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut done: Option<Value> = Some(json!([]));
    let mut count: Option<Value> = Some(json!(0));
    for item in args.data.prop("items").each().iter() {
        match run(|| -> Result<_> {
            if !item.prop("price").is_truthy() {
                return Ok(true);
            }
            if item.prop("name").is("b") {
                {
                    refuse(item.prop("name"))?;
                    None::<Value>
                };
            }
            done.append(item.prop("name"));
            count = Some(add(&count, 1));
            Ok(false)
        }) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => {
                done.append(format!("{} ({})", error.name, error.message));
            }
        }
        done.append("next");
    }
    args.data.assign(
        "done",
        Document::new().with("count", &count).with("done", &done),
    );
    Some(args.data)
}

pub fn failures_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut done: Option<Value> = Some(json!([]));
    let mut at: Option<Value> = Some(json!(0));
    loop {
        at = Some(add(&at, 1));
        match run(|| -> Result<_> {
            if (at.to_number() % 2.0).is_truthy() {
                return Ok(false);
            }
            if at.to_number() > 7.0 {
                return Ok(true);
            }
            if at.is(4) {
                refuse(Some(&Value::from("four")))?;
            }
            done.append(&at);
            Ok(false)
        }) {
            Ok(true) => break,
            Ok(false) => {}
            Err(error) => {
                done.append(format!("{} ({})", error.name, error.message));
            }
        }
    }
    args.data.assign(
        "done",
        Document::new().with("done", &done).with(
            "firsts",
            json!([
                run(|| {
                    for name in json!(["", "x", "long"]).each().iter() {
                        match run(|| -> Result<_> {
                            if !name.is_truthy() {
                                return Ok(None);
                            }
                            if name.length().to_number() > 1.0 {
                                return Ok(Some(name.to_json()));
                            }
                            if name.is("x") {
                                refuse(Some(name))?;
                            }
                            Ok(None)
                        }) {
                            Ok(Some(value)) => return value,
                            Ok(None) => {}
                            Err(error_2) => {
                                return Some(Value::from(format!(
                                    "{} ({})",
                                    error_2.name, error_2.message
                                )));
                            }
                        }
                    }
                    Some(Value::from("none"))
                }),
                run(|| {
                    for name in json!(["", "long", "x"]).each().iter() {
                        match run(|| -> Result<_> {
                            if !name.is_truthy() {
                                return Ok(None);
                            }
                            if name.length().to_number() > 1.0 {
                                return Ok(Some(name.to_json()));
                            }
                            if name.is("x") {
                                refuse(Some(name))?;
                            }
                            Ok(None)
                        }) {
                            Ok(Some(value)) => return value,
                            Ok(None) => {}
                            Err(error_2) => {
                                return Some(Value::from(format!(
                                    "{} ({})",
                                    error_2.name, error_2.message
                                )));
                            }
                        }
                    }
                    Some(Value::from("none"))
                }),
                run(|| {
                    for name in json!([""]).each().iter() {
                        match run(|| -> Result<_> {
                            if !name.is_truthy() {
                                return Ok(None);
                            }
                            if name.length().to_number() > 1.0 {
                                return Ok(Some(name.to_json()));
                            }
                            if name.is("x") {
                                refuse(Some(name))?;
                            }
                            Ok(None)
                        }) {
                            Ok(Some(value)) => return value,
                            Ok(None) => {}
                            Err(error_2) => {
                                return Some(Value::from(format!(
                                    "{} ({})",
                                    error_2.name, error_2.message
                                )));
                            }
                        }
                    }
                    Some(Value::from("none"))
                })
            ]),
        ),
    );
    Some(args.data)
}
