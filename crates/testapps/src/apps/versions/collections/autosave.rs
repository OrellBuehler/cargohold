use cargohold::{
    Access, AccessArgs, Autosave, Collection, CollectionAdmin, CollectionVersions, Drafts,
    FieldAdmin, FieldComponents, FieldHookArgs, Labels, Where, array, field, js::Prop, json,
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
        .read_versions_access(|args: AccessArgs| args.req.user.is_some())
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
                .before_change(|args: FieldHookArgs| args.data.prop("title").cloned()),
        )
        .field(rich_text("richText"))
        .field(json("json"))
        .field(textarea("description").label("Description").required())
        .field(array("array").field(text("text")))
}

fn autosave_posts_read_access(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Allow;
    }
    Access::Where(Where::any_of([
        field("_status").equals("published"),
        field("_status").exists(false),
    ]))
}
