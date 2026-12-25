use cargohold::{
    Block, ConditionArgs, FieldAdmin, Labels, number, relationship, rich_text, select,
};

// Not ported yet: intro_content: editor (lexicalEditor), live-preview/blocks/ArchiveBlock/index.ts:16
pub fn archive() -> Block {
    Block::new("archive")
        .labels(Labels::new("Archive", "Archives"))
        .field(rich_text("introContent").label("Intro Content"))
        .field(
            select(
                "populateBy",
                [
                    ("collection", "Collection"),
                    ("selection", "Individual Selection"),
                ],
            )
            .default_value("collection"),
        )
        .field(
            select("relationTo", [("posts", "Posts")])
                .label("Collections To Show")
                .default_value("posts")
                .admin(FieldAdmin::new().condition(relation_to_condition)),
        )
        .field(
            relationship("categories", "categories")
                .label("Categories To Show")
                .has_many(true)
                .admin(FieldAdmin::new().condition(categories_condition)),
        )
        .field(
            number("limit")
                .label("Limit")
                .default_value(10)
                .admin(FieldAdmin::new().condition(limit_condition).step(1)),
        )
        .field(
            relationship("selectedDocs", ["posts"])
                .label("Selection")
                .has_many(true)
                .admin(FieldAdmin::new().condition(selected_docs_condition)),
        )
        .field(
            relationship("populatedDocs", ["posts"])
                .label("Populated Docs")
                .has_many(true)
                .admin(
                    FieldAdmin::new()
                        .disabled(true)
                        .description("This field is auto-populated after-read")
                        .condition(populated_docs_condition),
                ),
        )
        .field(
            number("populatedDocsTotal")
                .label("Populated Docs Total")
                .admin(
                    FieldAdmin::new()
                        .step(1)
                        .disabled(true)
                        .description("This field is auto-populated after-read")
                        .condition(populated_docs_total_condition),
                ),
        )
}

// Not ported yet: live-preview/blocks/ArchiveBlock/index.ts:39
//
// (_, siblingData) => siblingData.populateBy === 'collection'
fn relation_to_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: live-preview/blocks/ArchiveBlock/index.ts:55
//
// (_, siblingData) => siblingData.populateBy === 'collection'
fn categories_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: live-preview/blocks/ArchiveBlock/index.ts:64
//
// (_, siblingData) => siblingData.populateBy === 'collection'
fn limit_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: live-preview/blocks/ArchiveBlock/index.ts:75
//
// (_, siblingData) => siblingData.populateBy === 'selection'
fn selected_docs_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: live-preview/blocks/ArchiveBlock/index.ts:87
//
// (_, siblingData) => siblingData.populateBy === 'collection'
fn populated_docs_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: live-preview/blocks/ArchiveBlock/index.ts:98
//
// (_, siblingData) => siblingData.populateBy === 'collection'
fn populated_docs_total_condition(_: ConditionArgs) -> bool {
    true
}
