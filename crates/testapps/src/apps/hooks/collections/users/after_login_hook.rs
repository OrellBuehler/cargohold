use cargohold::{Document, DocumentExt, LocalApi, LoginHookArgs, Result, UpdateById, document};

pub async fn after_login_hook(args: LoginHookArgs) -> Result<Document> {
    let data = document! { "afterLoginHook": true };
    let id = args.user.id().unwrap_or_default();
    let update = UpdateById::new("hooks-users", id, data)
        .req(&args.req)
        .override_access(true);
    args.req.cms.update_by_id(update).await
}
