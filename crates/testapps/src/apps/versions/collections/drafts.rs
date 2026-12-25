use cargohold::{
    Access, AccessArgs, AfterChangeArgs, BeforeChangeArgs, BeforeValidateArgs, Block, Collection,
    CollectionAdmin, CollectionVersions, Document, Drafts, Error, FieldHookArgs, FieldHookOutput,
    FilterOptions, FilterOptionsArgs, Label, Result, SchedulePublish, SelectOption, blocks,
    checkbox, document, radio, relationship, select, text, textarea, unnamed_group,
};

pub fn draft_posts() -> Collection {
    Collection::new("draft-posts")
        .read_access(draft_posts_read_access)
        .read_versions_access(draft_posts_read_versions_access)
        .update_access(draft_posts_update_access)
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
        .before_validate(draft_posts_before_validate)
        .before_change(draft_posts_before_change)
        .after_change(draft_posts_after_change)
        .field(
            unnamed_group().field(
                text("title")
                    .label("Title")
                    .before_validate(title_before_validate)
                    .before_change(title_before_change)
                    .after_change(title_after_change)
                    .localized()
                    .required()
                    .unique(),
            ),
        )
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
        .field(relationship("relation", "draft-posts"))
        .field(
            relationship("relationWithFilterOptions", "draft-posts")
                .filter_options(FilterOptions::function(
                    relation_with_filter_options_filter_options,
                ))
                .has_many(true),
        )
        .field(checkbox("restrictedToUpdate"))
        .field(checkbox("restrictedToSecondaryCollection"))
        .versions(
            CollectionVersions::new()
                .drafts(Drafts::new().schedule_publish(SchedulePublish {
                    time_format: Some("HH:mm".into()),
                    ..SchedulePublish::default()
                }))
                .max_per_doc(0),
        )
}

// Not ported yet: versions/collections/Drafts.ts:9
//
// ({ req }) => {
//   if (typeof req.context.draftAccessDescription === 'string') {
//     return {
//       description: {
//         equals: req.context.draftAccessDescription,
//       },
//     }
//   }
//
//   const { user } = req
//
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
fn draft_posts_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:9"))
}

// Not ported yet: versions/collections/Drafts.ts:39
//
// ({ req: { user } }) => Boolean(user)
fn draft_posts_read_versions_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:39"))
}

// Not ported yet: versions/collections/Drafts.ts:40
//
// ({ req: { user } }) => {
//   const constraints: Where[] = [{ restrictedToUpdate: { not_equals: true } }]
//
//   if (user && user.collection === secondaryAdminUserCollectionSlug) {
//     constraints.push({ restrictedToSecondaryCollection: { not_equals: true } })
//   }
//
//   return { and: constraints }
// }
fn draft_posts_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:40"))
}

// Not ported yet: versions/collections/Drafts.ts:71
//
// ({ context, draft }) =>
// recordDraftHook({ context, draft, stage: 'collection.beforeValidate' })
fn draft_posts_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:71"))
}

// Not ported yet: versions/collections/Drafts.ts:75
//
// ({ context, draft }) => recordDraftHook({ context, draft, stage: 'collection.beforeChange' })
fn draft_posts_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:75"))
}

// Not ported yet: versions/collections/Drafts.ts:78
//
// ({ context, draft }) => recordDraftHook({ context, draft, stage: 'collection.afterChange' })
fn draft_posts_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:78"))
}

// Not ported yet: versions/collections/Drafts.ts:91
//
// ({ context, draft, value }) => {
//   recordDraftHook({ context, draft, stage: 'field.beforeValidate' })
//   return value
// }
fn title_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:91"))
}

// Not ported yet: versions/collections/Drafts.ts:97
//
// ({ context, draft, value }) => {
//   recordDraftHook({ context, draft, stage: 'field.beforeChange' })
//   return value
// }
fn title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:97"))
}

// Not ported yet: versions/collections/Drafts.ts:103
//
// ({ context, draft, value }) => {
//   recordDraftHook({ context, draft, stage: 'field.afterChange' })
//   return value
// }
fn title_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:103"))
}

fn block() -> Block {
    Block::new("block")
        .field(text("text"))
        .field(text("localized").localized())
}

// Not ported yet: versions/collections/Drafts.ts:174
//
// ({ req }) => {
//   // Verify validation preserves access to native Request properties.
//   return req.payloadAPI === 'REST' ? req.method === 'POST' : true
// }
fn relation_with_filter_options_filter_options(_: FilterOptionsArgs) -> Result<Access> {
    Err(Error::not_implemented("versions/collections/Drafts.ts:174"))
}
