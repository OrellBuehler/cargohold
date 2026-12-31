use cargohold::{
    Access, AccessArgs, BeforeOperationArgs, Document, Global, GlobalReadHookArgs, GlobalVersions,
    HookOperation, OperationArgs, Result, Value, field,
    js::{Assign, Entities, Js, OperationParts, Prop, When, add, db_context, keys},
    json, text, textarea,
};

fn notice_read_access(args: AccessArgs) -> Access {
    if args
        .req
        .marks
        .get("src/globals/notice#publicOnly")
        .is_none()
    {
        return Access::Allow;
    }
    if args.req.user.is_some()
        && args.req.user.has("rank")
        && args.req.user.prop("rank").is("admin")
        || (json!(["guest", "member", "coach", "board", "admin"])
            .index_of(args.req.user.prop("rank").defined_or("guest"))
            >= json!(["guest", "member", "coach", "board", "admin"]).index_of("board"))
    {
        Access::Allow
    } else {
        Access::Where(field("_status").equals("published"))
    }
}

async fn notice_before_operation(args: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    let wants_draft = args.operation == HookOperation::Read
        && !args.override_access
        && args.args.arg("draft").is_truthy();
    if !wants_draft
        || (args.req.user.is_some()
            && args.req.user.has("rank")
            && args.req.user.prop("rank").is("admin")
            || (json!(["guest", "member", "coach", "board", "admin"])
                .index_of(args.req.user.prop("rank").defined_or("guest"))
                >= json!(["guest", "member", "coach", "board", "admin"]).index_of("board")))
    {
        return Ok(None);
    }
    args.req.marks.set("src/globals/notice#publicOnly", true);
    let published = args
        .req
        .cms
        .db
        .find_global(
            &db_context(Some(&args.req)),
            cargohold::db::FindGlobal::new(args.entity.global_slug().to_text()).when_some(
                args.req.locale.defined_or(None::<Value>).string(),
                |query, own| query.locale(own),
            ),
        )
        .await?;
    let is_empty = published.is_none() || keys(&published).length().is(0);
    if is_empty {
        Ok(None)
    } else {
        {
            let data = published.to_object();
            Ok(Some(args.args.with_data_of(data)))
        }
    }
}

fn count_reads(args: GlobalReadHookArgs) -> Option<Document> {
    let count = add(
        args.req.marks.get("src/globals/notice#reads").defined_or(0),
        1,
    );
    args.req
        .marks
        .set("src/globals/notice#reads", count.to_json());
    Some(
        args.doc
            .with(
                "isPublic",
                args.req
                    .marks
                    .get("src/globals/notice#publicOnly")
                    .is_some(),
            )
            .with("reads", &count),
    )
}

pub fn notice() -> Global {
    Global::new("notice")
        .read_access(notice_read_access)
        .update_access(|args: AccessArgs| {
            json!(["guest", "member", "coach", "board", "admin"])
                .index_of(args.req.user.prop("rank").defined_or("guest"))
                >= json!(["guest", "member", "coach", "board", "admin"]).index_of("board")
        })
        .field(text("title").localized())
        .field(textarea("text"))
        .after_read(count_reads)
        .before_operation(notice_before_operation)
        .versions(GlobalVersions::new().drafts(true))
}
