use cargohold::{
    Access, AccessArgs, Document, FieldAccessArgs, Find, LocalApi, Result, Select, Value, Where,
    document, field,
    js::{Assign, Js, Prop, run},
    json, now_iso,
};

pub fn is_admin(args: AccessArgs) -> bool {
    if args.req.user.is_some() {
        if args.req.user.prop("roles").list().is_some_and(|items| {
            items
                .iter()
                .any(|individual_role| individual_role.is("admin"))
        }) {
            return true;
        }
    }
    false
}

pub fn is_editor(args: AccessArgs) -> bool {
    !(args.req.user.is_none() || !args.req.user.has("role"))
        && json!(["user", "editor", "admin"]).index_of(args.req.user.prop("role"))
            >= json!(["user", "editor", "admin"]).index_of("editor")
}

pub fn is_admin_field(args: FieldAccessArgs) -> bool {
    !(args.req.user.is_none() || !args.req.user.has("role"))
        && json!(["user", "editor", "admin"]).index_of(args.req.user.prop("role"))
            >= json!(["user", "editor", "admin"]).index_of("admin")
}

pub fn is_admin_or_self(args: AccessArgs) -> Access {
    if args.req.user.is_none() {
        return Access::Deny;
    }
    if run(|| {
        if args.req.user.is_some() {
            if args.req.user.prop("roles").list().is_some_and(|items| {
                items
                    .iter()
                    .any(|individual_role| individual_role.is("admin"))
            }) {
                return Some(Value::from(true));
            }
        }
        Some(Value::from(false))
    })
    .is_truthy()
    {
        return Access::Allow;
    }
    Access::Where(field("id").equals(args.req.user.prop("id").cloned()))
}

pub async fn by_organization(args: AccessArgs) -> Result<Access> {
    if args.req.user.is_none() {
        return Ok(Access::Deny);
    }
    let memberships = args
        .req
        .cms
        .find(
            Find::new("memberships")
                .filter(Where::all_of([
                    field("user").equals(args.req.user.prop("id").cloned()),
                    field("status").equals("active"),
                ]))
                .pagination(false)
                .depth(0)
                .select(Select(document! { "organization": true })),
        )
        .await?;
    let ids = memberships
        .docs
        .iter()
        .map(|membership| {
            if membership.prop("organization").type_of() == "object" {
                membership.prop("organization").prop("id").cloned()
            } else {
                membership.prop("organization").cloned()
            }
        })
        .collect::<Value>();
    let mut query = Document::new().with("organization", Document::new().with("in", &ids));
    if !args.req.query.prop("archived").is("true") {
        query.assign("archived", json!({ "not_equals": true }));
    }
    Ok(Access::Where(query.into()))
}

pub fn published_only(args: AccessArgs) -> Access {
    if args.req.user.prop("collection").is("users") {
        return Access::Allow;
    }
    let now = now_iso();
    Access::Where(Where::all_of([
        field("_status").equals("published"),
        Where::any_of([
            field("publishedAt").less_than_equal(now.clone()),
            field("publishedAt").exists(false),
        ]),
    ]))
}
