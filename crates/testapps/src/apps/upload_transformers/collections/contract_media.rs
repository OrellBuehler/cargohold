use cargohold::{
    BeforeChangeArgs, BeforeValidateArgs, Collection, CollectionVersions, Document, Upload, group,
    text,
};

fn contract_media_before_change(args: BeforeChangeArgs) -> Option<Document> {
    Some(args.data)
}

fn contract_media_before_validate(args: BeforeValidateArgs) -> Option<Document> {
    Some(args.data)
}

pub fn contract_media() -> Collection {
    Collection::new("contract-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("alt"))
        .field(group("details").field(text("caption").required()))
        .before_change(contract_media_before_change)
        .before_validate(contract_media_before_validate)
        .upload(Upload::new().static_dir("contract-media"))
        .versions(CollectionVersions::new().drafts(true))
}
