use cargohold::{
    Block, Collection, FieldAccessArgs, FieldHookArgs, RichTextArgs, Value, group, json, rich_text,
    richtext::{Feature, FeaturesArgs, blocks_feature, lexical},
    text,
};

const OWNER_ONLY_TEXT_PREFIX: &str = "Owner only:";

fn is_owner_only_paragraph(node: &Value) -> bool {
    let children = node.get("children").and_then(Value::as_array);
    node.get("type").and_then(Value::as_str) == Some("paragraph")
        && children.into_iter().flatten().any(|child| {
            let text = child.get("text").and_then(Value::as_str);
            text.is_some_and(|text| text.starts_with(OWNER_ONLY_TEXT_PREFIX))
        })
}

fn hide_owner_only_paragraphs(args: RichTextArgs) -> Option<Value> {
    let owner = args.original_doc.as_ref().and_then(|doc| doc.get("owner"));
    let user = args.req.user.as_ref();
    if user.is_some_and(|user| user.get("email") == owner) {
        return None;
    }
    let mut value = args.value?;
    let children = value.get_mut("root")?.get_mut("children")?.as_array_mut()?;
    children.retain(|node| !is_owner_only_paragraph(node));
    Some(value)
}

fn features(args: FeaturesArgs) -> Vec<Feature> {
    let owner_note =
        Block::new("ownerNote").field(text("ownerNotes").read_access(is_document_owner));
    let mut features = args.default_features;
    features.push(Feature::new("ownerOnlyParagraphs").after_read(hide_owner_only_paragraphs));
    features.push(blocks_feature().block(owner_note).into());
    features
}

fn is_document_owner(args: FieldAccessArgs) -> bool {
    let owner = args.doc.as_ref().and_then(|doc| doc.get("owner"));
    let user = args.req.user.as_ref();
    user.is_some_and(|user| user.get("email") == owner)
}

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
        .field(rich_text("content").editor(lexical().features_with(features)))
        .field(json("metadata"))
}

fn owner_before_duplicate(args: FieldHookArgs) -> Option<Value> {
    args.req.user.as_ref()?.get("email").cloned()
}
