use cargohold::{
    FieldHookArgs, FieldOperation, Find, LocalApi, Result, Value,
    js::{Js, join_lists},
    json,
};

pub async fn ensure_first_user_is_admin(args: FieldHookArgs) -> Result<Option<Value>> {
    if args.operation == Some(FieldOperation::Create) {
        let users = args
            .req
            .cms
            .find(Find::new("users").depth(0).limit(0).override_access(true))
            .await?;
        if users.info.total_docs == 0 {
            if !args.value.truthy_or(json!([])).includes("admin") {
                return Ok(Some(join_lists([
                    args.value.truthy_or(json!([])),
                    Some(json!(["admin"])),
                ])));
            }
        }
    }
    Ok(args.value)
}
