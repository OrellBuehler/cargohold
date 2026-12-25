use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, Drafts, Error, FieldHookArgs, Result,
    SchedulePublish, Value,
    js::{Js, Prop},
    text, textarea,
};
use http::StatusCode;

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

fn title_before_change(args: FieldHookArgs) -> Result<Option<Value>> {
    if args.data.prop("title").includes("Invalid") {
        return Err(Error::api(
            "beforeChange hook threw APIError 422",
            StatusCode::UNPROCESSABLE_ENTITY,
        ));
    }
    Ok(None)
}
