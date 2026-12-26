use cargohold::{
    Access, AccessArgs, Document, FieldAccessArgs, Find, LocalApi, Result, Select, Value, Where,
    document, field,
    js::{Append, Assign, Js, Prop, now_ms, time_of},
    json,
};

pub fn rank_update_access(args: FieldAccessArgs) -> bool {
    json!(["guest", "member", "coach", "board", "admin"])
        .index_of(args.req.user.prop("rank").defined_or("guest"))
        >= json!(["guest", "member", "coach", "board", "admin"]).index_of("admin")
        || args.req.user.is_some() && args.doc.prop("id").is(args.req.user.prop("id"))
}

pub async fn own_teams(args: AccessArgs) -> Result<Access> {
    if args.req.user.is_none() {
        return Ok(Access::Deny);
    }
    if json!(["guest", "member", "coach", "board", "admin"])
        .index_of(args.req.user.prop("rank").defined_or("guest"))
        >= json!(["guest", "member", "coach", "board", "admin"]).index_of("board")
    {
        return Ok(Access::Allow);
    }
    let source = args
        .req
        .cms
        .find(
            Find::new("teams")
                .depth(0)
                .limit(0)
                .pagination(false)
                .req(&args.req)
                .select(Select(document! {}))
                .filter(Where::any_of([
                    field("coaches").contains(args.req.user.prop("id").cloned()),
                    field("members").contains(args.req.user.prop("id").cloned()),
                ]))
                .override_access(true),
        )
        .await?;
    let ids = source
        .docs
        .iter()
        .map(|team| team.prop("id").cloned())
        .collect::<Value>();
    let mut conditions: Option<Value> = Some(json!([{ "visibility": { "equals": "everyone" } }]));
    if ids.length().to_number() > 0.0 {
        conditions.append(Document::new().with("team", Document::new().with("in", &ids)));
    }
    Ok(Access::Where(Where::from(
        Document::new().with("or", &conditions),
    )))
}

pub fn active_members(args: AccessArgs) -> bool {
    if args.req.user.is_none() {
        return false;
    }
    args.req.user.prop("memberUntil").is_truthy()
        && time_of(args.req.user.prop("memberUntil")) > now_ms()
}
