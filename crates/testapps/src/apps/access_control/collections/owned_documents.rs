use cargohold::{
    Block, Collection, FieldAccessArgs, FieldHookArgs, Value, group, json, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

fn is_document_owner(args: FieldAccessArgs) -> bool {
    let owner = args.doc.as_ref().and_then(|doc| doc.get("owner"));
    let user = args.req.user.as_ref();
    user.is_some_and(|user| user.get("email") == owner)
}

// Not ported yet: content: editor.features, access-control/collections/OwnedDocuments/index.ts:90
pub fn owned_documents() -> Collection {
    Collection::new("owned-documents")
        .create_access(|_| true)
        .read_access(|_| true)
        .field(text("owner").before_duplicate(owner_before_duplicate))
        .field(text("ownerNotes").read_access(is_document_owner))
        .field(
            group("details")
                .read_access(|args: FieldAccessArgs| args.req.user.is_some())
                .field(text("ownerNotes").read_access(is_document_owner)),
        )
        .field(rich_text("content").editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.push(blocks_feature().block(owner_note()).into());
            features
        })))
        .field(json("metadata"))
}

fn owner_before_duplicate(args: FieldHookArgs) -> Option<Value> {
    args.req.user.as_ref()?.get("email").cloned()
}

fn owner_note() -> Block {
    Block::new("ownerNote").field(text("ownerNotes").read_access(is_document_owner))
}
