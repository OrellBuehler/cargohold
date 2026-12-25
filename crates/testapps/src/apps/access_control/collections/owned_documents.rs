use cargohold::{
    Collection, Error, FieldAccessArgs, FieldHookArgs, FieldHookOutput, Result, group, json,
    rich_text, text,
};

// Not ported yet: access-control/collections/OwnedDocuments/index.ts:11
//
// ({ doc, req: { user } }) =>
// Boolean(user) && doc?.owner === user?.email
fn is_document_owner(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "access-control/collections/OwnedDocuments/index.ts:11",
    ))
}

// Not ported yet: content: editor (lexicalEditor), access-control/collections/OwnedDocuments/index.ts:90
pub fn owned_documents() -> Collection {
    Collection::new("owned-documents")
        .create_access(|_| true)
        .read_access(|_| true)
        .field(text("owner").before_duplicate(owner_before_duplicate))
        .field(text("ownerNotes").read_access(is_document_owner))
        .field(
            group("details")
                .read_access(details_read_access)
                .field(text("ownerNotes").read_access(is_document_owner)),
        )
        .field(rich_text("content"))
        .field(json("metadata"))
}

// Not ported yet: access-control/collections/OwnedDocuments/index.ts:61
//
// ({ req: { user } }) => user?.email
fn owner_before_duplicate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "access-control/collections/OwnedDocuments/index.ts:61",
    ))
}

// Not ported yet: access-control/collections/OwnedDocuments/index.ts:75
//
// ({ req: { user } }) => Boolean(user)
fn details_read_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "access-control/collections/OwnedDocuments/index.ts:75",
    ))
}
