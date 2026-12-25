use cargohold::{
    AfterChangeArgs, Collection, Document, Error, FieldAdmin, Operation, Result, Upload, checkbox,
    js::{Js, Prop},
    text,
};

pub fn media_with_throwing_hook() -> Collection {
    Collection::new("media-with-throwing-hook")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt"))
        .field(
            checkbox("shouldThrow")
                .admin(FieldAdmin::new().description(
                    "When enabled, the afterChange hook throws during updates. Used \
        to test upload cleanup after a hook failure.",
                ))
                .default_value(false),
        )
        .after_change(media_with_throwing_hook_after_change)
        .upload(Upload::new().disable_local_storage(true))
        .versions(false)
}

fn media_with_throwing_hook_after_change(args: AfterChangeArgs) -> Result<Option<Document>> {
    if args.operation == Operation::Update && args.doc.prop("shouldThrow").is_truthy() {
        return Err(Error::internal("User afterChange hook throws error").public(true));
    }
    Ok(Some(args.doc))
}
