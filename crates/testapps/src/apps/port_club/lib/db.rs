use cargohold::{
    Error, Req, Result, Value,
    js::{Connections, Drizzle, Js, Prop, sql},
};

fn own_session_of(req: &Req) -> Option<Drizzle> {
    if req.transaction.is_none() {
        None
    } else {
        req.cms.drizzle_session(req.transaction.as_ref())
    }
}

pub fn locked_database(req: &Req) -> Result<Drizzle> {
    let session = own_session_of(req);
    let Some(session) = session else {
        return Err(Error::internal("Stock only changes in a transaction").with_name("Error"));
    };
    Ok(session)
}

pub fn database_of(req: &Req) -> Drizzle {
    let session = own_session_of(req);
    session.clone().unwrap_or_else(|| req.cms.drizzle())
}

pub async fn next_number(req: &Req, key: Option<&Value>) -> Result<Option<Value>> {
    let result = req
        .cms
        .drizzle()
        .execute(sql(
            r#"
    INSERT INTO "numbers" ("key", "value") VALUES ($1, 1)
    ON CONFLICT ("key") DO UPDATE SET "value" = "numbers"."value" + 1
    RETURNING "value""#,
            [key.cloned()],
        ))
        .await?;
    Ok(result
        .prop("rows")
        .prop(0)
        .prop("value")
        .to_number()
        .to_json())
}
