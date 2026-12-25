use cargohold::{
    AccessArgs, Collection, Upload, document,
    js::{Header, Js},
    text,
};

pub fn images_transformed() -> Collection {
    Collection::new("images-transformed")
        .create_access(images_transformed_create_access)
        .field(text("title"))
        .field(text("caption").localized())
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .mime_types(["image/*"])
                .transfer(
                    document! { "multipartThreshold": 6291456, "preferredSegmentSize": 5242880 },
                ),
        )
        .versions(false)
}

fn images_transformed_create_access(args: AccessArgs) -> bool {
    let required_locale = args.req.headers.header("x-required-locale");
    args.req.user.is_some() && (!required_locale.is_truthy() || args.req.locale.is(required_locale))
}
