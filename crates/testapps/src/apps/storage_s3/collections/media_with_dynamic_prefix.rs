use cargohold::{
    BeforeOperationArgs, Collection, DocumentExt, OperationArgs, Result, Upload, text,
};

pub fn media_with_dynamic_prefix() -> Collection {
    Collection::new("media-with-dynamic-prefix")
        .field(text("tenant").required())
        .field(text("prefix"))
        .before_operation(media_with_dynamic_prefix_before_operation)
        .upload(
            Upload::new()
                .disable_local_storage(false)
                .filename_compound_index(["filename", "prefix"]),
        )
        .versions(false)
}

fn media_with_dynamic_prefix_before_operation(
    args: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    let OperationArgs::Create(mut create) = args.args else {
        return Ok(None);
    };
    let tenant = create.data.text("tenant").unwrap_or("undefined");
    let prefix = format!("tenant-{tenant}");
    create.data.insert("prefix".into(), prefix.into());
    Ok(Some(OperationArgs::Create(create)))
}
