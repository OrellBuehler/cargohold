use cargohold::{
    Access, AccessArgs, AfterChangeArgs, Api, BeforeChangeArgs, BeforeValidateArgs, Block,
    Collection, CollectionAdmin, CollectionVersions, Drafts, FieldHookArgs, FilterOptions,
    FilterOptionsArgs, Label, SchedulePublish, SelectOption, Where, blocks, checkbox, document,
    field,
    js::{Js, method_of},
    radio, relationship, select, text, textarea, unnamed_group,
};

use crate::apps::versions::draft_hook_calls::record_draft_hook;

pub fn draft_posts() -> Collection {
    Collection::new("draft-posts")
        .read_access(draft_posts_read_access)
        .read_versions_access(|args: AccessArgs| args.req.user.is_some())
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
                .filter_options(FilterOptions::function(|args: FilterOptionsArgs| {
                    args.req.api != Api::Rest || method_of(&args.req).is("POST")
                }))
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

fn draft_posts_read_access(args: AccessArgs) -> Access {
    if args.req.context.get("draftAccessDescription").type_of() == "string" {
        return Access::Where(
            field("description").equals(args.req.context.get("draftAccessDescription")),
        );
    }
    if args.req.user.is_some() {
        return Access::Allow;
    }
    Access::Where(Where::any_of([
        field("_status").equals("published"),
        field("_status").exists(false),
    ]))
}

fn draft_posts_update_access(args: AccessArgs) -> Access {
    let mut constraints = vec![field("restrictedToUpdate").not_equals(true)];
    let user = args.req.user.as_ref();
    if user.is_some_and(|user| user.collection() == "secondary-admin-users") {
        constraints.push(field("restrictedToSecondaryCollection").not_equals(true));
    }
    Access::Where(Where::all_of(constraints))
}

fn draft_posts_before_validate(args: BeforeValidateArgs) {
    record_draft_hook(&args.req, args.draft, "collection.beforeValidate");
}

fn draft_posts_before_change(args: BeforeChangeArgs) {
    record_draft_hook(&args.req, args.draft, "collection.beforeChange");
}

fn draft_posts_after_change(args: AfterChangeArgs) {
    record_draft_hook(&args.req, args.draft, "collection.afterChange");
}

fn title_before_validate(args: FieldHookArgs) {
    record_draft_hook(&args.req, args.draft, "field.beforeValidate");
}

fn title_before_change(args: FieldHookArgs) {
    record_draft_hook(&args.req, args.draft, "field.beforeChange");
}

fn title_after_change(args: FieldHookArgs) {
    record_draft_hook(&args.req, args.draft, "field.afterChange");
}

fn block() -> Block {
    Block::new("block")
        .field(text("text"))
        .field(text("localized").localized())
}
