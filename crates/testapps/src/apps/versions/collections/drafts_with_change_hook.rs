use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, Drafts, Error, FieldHookArgs, FieldHookOutput,
    Result, SchedulePublish, text, textarea,
};

pub fn draft_with_change_hook_posts() -> Collection {
    Collection::new("draft-posts-with-change-hook")
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "description", "createdAt", "_status"])
                .use_as_title("title"),
        )
        .field(
            text("title")
                .label("Title")
                .localized()
                .required()
                .unique()
                .before_change(title_before_change),
        )
        .field(textarea("description").label("Description").required())
        .versions(
            CollectionVersions::new()
                .drafts(Drafts::new().schedule_publish(SchedulePublish {
                    time_format: Some("HH:mm".into()),
                    ..SchedulePublish::default()
                }))
                .max_per_doc(0),
        )
}

// Not ported yet: versions/collections/DraftsWithChangeHook.ts:21
//
// (args) => {
//   if (args?.data?.title?.includes('Invalid')) {
//     throw new APIError('beforeChange hook threw APIError 422', 422)
//   }
// }
fn title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "versions/collections/DraftsWithChangeHook.ts:21",
    ))
}
