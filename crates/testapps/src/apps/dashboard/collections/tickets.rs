use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, Error, Result, relationship, select, text,
    textarea,
};

pub fn tickets() -> Collection {
    Collection::new("tickets")
        .read_access(tickets_read_access)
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

// Not ported yet: dashboard/collections/Tickets.ts:6
//
// ({ req: { user } }) => Boolean(user) && user.email !== 'pins-restricted@payloadcms.com'
fn tickets_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("dashboard/collections/Tickets.ts:6"))
}
