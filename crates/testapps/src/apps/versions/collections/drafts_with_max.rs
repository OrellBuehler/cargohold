use cargohold::{
    Access, AccessArgs, Block, Collection, CollectionAdmin, CollectionVersions, Error, Label,
    Result, SelectOption, blocks, document, radio, relationship, select, text, textarea,
};

pub fn draft_with_max_posts() -> Collection {
    Collection::new("draft-with-max-posts")
        .read_access(draft_with_max_posts_read_access)
        .read_versions_access(draft_with_max_posts_read_versions_access)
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

// Not ported yet: versions/collections/DraftsWithMax.ts:8
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//
//   return {
//     or: [
//       {
//         _status: {
//           equals: 'published',
//         },
//       },
//       {
//         _status: {
//           exists: false,
//         },
//       },
//     ],
//   }
// }
fn draft_with_max_posts_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/DraftsWithMax.ts:8",
    ))
}

// Not ported yet: versions/collections/DraftsWithMax.ts:28
//
// ({ req: { user } }) => Boolean(user)
fn draft_with_max_posts_read_versions_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/DraftsWithMax.ts:28",
    ))
}

fn block() -> Block {
    Block::new("block")
        .field(text("text"))
        .field(text("localized").localized())
}
