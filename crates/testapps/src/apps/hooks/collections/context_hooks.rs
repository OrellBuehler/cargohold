use cargohold::{
    AfterChangeArgs, BeforeChangeArgs, BeforeOperationArgs, Collection, DocumentExt, LocalApi,
    Result, UpdateById, document, text,
};

pub fn context_hooks() -> Collection {
    Collection::new("context-hooks")
        .read_access(|_| true)
        .create_access(|_| true)
        .delete_access(|_| true)
        .update_access(|_| true)
        .before_operation(context_hooks_before_operation)
        .before_change(context_hooks_before_change)
        .after_change(context_hooks_after_change)
        .field(text("value"))
        .versions(false)
}

fn context_hooks_before_operation(args: BeforeOperationArgs) {
    for (key, value) in args.req.query.iter() {
        if let Some(key) = key.strip_prefix("context_") {
            args.req.context.set(key, value.clone());
        }
    }
}

fn context_hooks_before_change(args: BeforeChangeArgs) {
    if args.req.context.get("secretValue").is_none() {
        args.req.context.set("secretValue", "secret");
    }
}

async fn context_hooks_after_change(args: AfterChangeArgs) -> Result<()> {
    let context = &args.req.context;
    if context.get("triggerAfterChange") == Some(false.into()) {
        return Ok(());
    }
    let value = context.get("secretValue").unwrap_or_else(|| "".into());
    let update = UpdateById::new(
        "context-hooks",
        args.doc.id().unwrap_or_default(),
        document! { "value": value },
    )
    .req(&args.req)
    .context(document! { "triggerAfterChange": false })
    .override_access(true);
    args.req.cms.update_by_id(update).await?;
    Ok(())
}
