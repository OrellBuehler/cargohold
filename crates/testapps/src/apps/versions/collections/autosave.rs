use cargohold::{
    Access, AccessArgs, Autosave, Collection, CollectionAdmin, CollectionVersions, Drafts, Error,
    FieldAdmin, FieldComponents, FieldHookArgs, FieldHookOutput, Labels, Result, array, json,
    relationship, rich_text, text, textarea,
};

pub fn autosave_posts() -> Collection {
    Collection::new("autosave-posts")
        .labels(Labels::new("Autosave Post", "Autosave Posts"))
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["title", "description", "createdAt", "_status"]),
        )
        .versions(
            CollectionVersions::new().max_per_doc(35).drafts(
                Drafts::new()
                    .autosave(Autosave {
                        interval: Some(100),
                        ..Autosave::default()
                    })
                    .schedule_publish(true),
            ),
        )
        .read_access(autosave_posts_read_access)
        .read_versions_access(autosave_posts_read_versions_access)
        .field(text("title").label("Title").required().unique().localized())
        .field(
            relationship("relationship", "posts").admin(FieldAdmin::new().components(
                FieldComponents {
                    label: Some("./elements/CustomFieldLabel/index.tsx#CustomFieldLabel".into()),
                    ..FieldComponents::default()
                },
            )),
        )
        .field(
            text("computedTitle")
                .label("Computed Title")
                .before_change(computed_title_before_change),
        )
        .field(rich_text("richText"))
        .field(json("json"))
        .field(textarea("description").label("Description").required())
        .field(array("array").field(text("text")))
}

// Not ported yet: versions/collections/Autosave.ts:25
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
fn autosave_posts_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/Autosave.ts:25",
    ))
}

// Not ported yet: versions/collections/Autosave.ts:45
//
// ({ req: { user } }) => Boolean(user)
fn autosave_posts_read_versions_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/Autosave.ts:45",
    ))
}

// Not ported yet: versions/collections/Autosave.ts:71
//
// ({ data }) => data?.title
fn computed_title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "versions/collections/Autosave.ts:71",
    ))
}
