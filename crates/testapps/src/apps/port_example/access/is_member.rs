use cargohold::{
    AccessArgs, Count, LocalApi, Result, Where, field,
    js::{Js, Prop},
};

pub async fn is_member(args: AccessArgs) -> Result<bool> {
    if args.req.user.is_none() {
        return Ok(false);
    }
    if args.req.user.prop("roles").includes("admin") {
        return Ok(true);
    }
    let source = args
        .req
        .cms
        .count(Count::new("customers").filter(Where::all_of([
            field("members").equals(args.req.user.prop("id").cloned()),
            field("id").equals(args.id.to_json()),
        ])))
        .await?;
    Ok(source.total_docs > 0)
}
