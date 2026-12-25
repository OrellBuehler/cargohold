use cargohold::{
    Collection, Field, rich_text,
    richtext::{lexical, upload_feature},
};

pub fn lexical_object_reference_bug_collection() -> Collection {
    Collection::new("lexicalObjectReferenceBug")
        .field(rich_text("lexicalDefault"))
        .field(rich_text("lexicalEditor").editor(
            lexical().feature(
                upload_feature().collection("media", lexical_object_reference_bug_fields()),
            ),
        ))
        .versions(false)
}

fn lexical_object_reference_bug_fields() -> Vec<Field> {
    vec![rich_text("caption").into()]
}
