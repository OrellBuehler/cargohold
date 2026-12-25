use cargohold::{Collection, FieldAccessArgs, FieldHookArgs, Value, group, json, rich_text, text};

fn is_document_owner(args: FieldAccessArgs) -> bool {
    let owner = args.doc.as_ref().and_then(|doc| doc.get("owner"));
    let user = args.req.user.as_ref();
    user.is_some_and(|user| user.get("email") == owner)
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

fn owner_before_duplicate(args: FieldHookArgs) -> Option<Value> {
    args.req.user.as_ref()?.get("email").cloned()
}

fn details_read_access(args: FieldAccessArgs) -> bool {
    args.req.user.is_some()
}
