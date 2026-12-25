use cargohold::{
    AccessArgs, Collection, CollectionAdmin,
    js::{Js, Prop},
    relationship, select, text, textarea,
};

pub fn tickets() -> Collection {
    Collection::new("tickets")
        .read_access(|args: AccessArgs| {
            args.req.user.is_some()
                && !args
                    .req
                    .user
                    .prop("email")
                    .is("pins-restricted@payloadcms.com")
        })
        .admin(
            CollectionAdmin::new()
                .group("Dashboard Data")
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(textarea("description"))
        .field(
            select(
                "status",
                [
                    ("open", "Open"),
                    ("in-progress", "In Progress"),
                    ("closed", "Closed"),
                ],
            )
            .required()
            .default_value("open"),
        )
        .field(
            select(
                "priority",
                [
                    ("low", "Low"),
                    ("medium", "Medium"),
                    ("high", "High"),
                    ("critical", "Critical"),
                ],
            )
            .required()
            .default_value("medium"),
        )
        .field(relationship("assignee", "users"))
        .versions(false)
}
