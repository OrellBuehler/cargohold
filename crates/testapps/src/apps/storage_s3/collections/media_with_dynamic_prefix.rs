use cargohold::{
    BeforeOperationArgs, Collection, OperationArgs, Result, Upload,
    js::{Js, Prop},
    text,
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
    let prefix = format!("tenant-{}", create.data.prop("tenant").to_text());
    create.data.insert("prefix".into(), prefix.into());
    Ok(Some(OperationArgs::Create(create)))
}
