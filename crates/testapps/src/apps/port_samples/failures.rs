use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    http::StatusCode,
    js::{Assign, Class, ErrorPart, Js, Prop, WithParts, parse_json, run},
    json,
};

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
