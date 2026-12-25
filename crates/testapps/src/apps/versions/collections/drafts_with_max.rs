use cargohold::{
    Access, AccessArgs, Block, Collection, CollectionAdmin, CollectionVersions, Label,
    SelectOption, Where, blocks, document, field, radio, relationship, select, text, textarea,
};

pub fn draft_with_max_posts() -> Collection {
    Collection::new("draft-with-max-posts")
        .read_access(draft_with_max_posts_read_access)
        .read_versions_access(|args: AccessArgs| args.req.user.is_some())
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "edit": {
                        "PublishButton": "/elements/CustomSaveButton/index.js#CustomPublishButton",
                    },
                    "views": {
                        "edit": {
                            "version": {
                                "actions": ["/elements/CollectionVersionButton/index.js"],
                            },
                            "versions": {
                                "actions": ["/elements/CollectionVersionsButton/index.js"],
                            },
                        },
                    },
                })
                .default_columns(["title", "description", "createdAt", "_status"])
                .use_as_title("title"),
        )
        .field(text("title").label("Title").localized().required().unique())
        .field(textarea("description").label("Description").required())
        .field(radio(
            "radio",
            [SelectOption::from((
                "test",
                Label::languages([("en", "Test en"), ("es", "Test es")]),
            ))],
        ))
        .field(
            select(
                "select",
                [
                    SelectOption::from((
                        "test1",
                        Label::languages([("en", "Test1 en"), ("es", "Test1 es")]),
                    )),
                    SelectOption::from((
                        "test2",
                        Label::languages([("en", "Test2 en"), ("es", "Test2 es")]),
                    )),
                ],
            )
            .has_many(true),
        )
        .field(blocks("blocksField").block(block()))
        .field(relationship("relation", "draft-with-max-posts"))
        .versions(CollectionVersions::new().drafts(true).max_per_doc(1))
}

fn draft_with_max_posts_read_access(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Allow;
    }
    Access::Where(Where::any_of([
        field("_status").equals("published"),
        field("_status").exists(false),
    ]))
}

fn block() -> Block {
    Block::new("block")
        .field(text("text"))
        .field(text("localized").localized())
}
