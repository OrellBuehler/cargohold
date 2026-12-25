use cargohold::{
    BeforeChangeArgs, BeforeValidateArgs, Collection, CollectionVersions, Document, Error, Result,
    Upload, group, text,
};

// Not ported yet: upload-transformers/collections/ContractMedia/index.ts:8
//
// ({ data }) => {
//   contractHookCalls.push({ _transforms: data?._transforms, hook })
//   return data
// }
fn contract_media_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "upload-transformers/collections/ContractMedia/index.ts:8",
    ))
}

// Not ported yet: upload-transformers/collections/ContractMedia/index.ts:8
//
// ({ data }) => {
//   contractHookCalls.push({ _transforms: data?._transforms, hook })
//   return data
// }
fn contract_media_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "upload-transformers/collections/ContractMedia/index.ts:8",
    ))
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
