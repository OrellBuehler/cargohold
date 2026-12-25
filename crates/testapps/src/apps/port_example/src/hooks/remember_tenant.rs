use cargohold::{
    Document, LoginHookArgs, Result,
    js::{Assign, Js, Prop, add_response_headers, generate_cookie, headers, iso_date, now_ms},
};

pub fn remember_tenant(args: LoginHookArgs) -> Result<Option<Document>> {
    if !args.user.prop("tenant").is_truthy() {
        return Ok(Some(args.user));
    }
    let cookie = generate_cookie(
        Document::new()
            .with("name", "tenant")
            .with("expires", iso_date(now_ms() + 7200.0 * 1000.0))
            .with("path", "/")
            .with("returnCookieAsObject", false)
            .with("value", args.user.prop("tenant").to_text()),
    );
    let headers = headers(Document::new().with("Set-Cookie", &cookie))?;
    add_response_headers(&args.req, &headers);
    Ok(Some(args.user))
}
