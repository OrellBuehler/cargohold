use cargohold::{Collection, array, checkbox, date, json, number, relationship, text};

use crate::apps::port_example::src::hooks::{
    plan_project, sync_members, tidy_project, welcome_members,
};

pub fn projects() -> Collection {
    Collection::new("projects")
        .field(text("title").required())
        .field(number("number"))
        .field(text("reference"))
        .field(relationship("parent", "projects"))
        .field(relationship("members", "users").has_many(true))
        .field(text("labels").has_many(true))
        .field(date("start"))
        .field(date("due"))
        .field(date("review"))
        .field(number("rate"))
        .field(
            array("steps")
                .field(text("title"))
                .field(number("hours"))
                .field(number("cost"))
                .field(number("position"))
                .field(checkbox("isMain")),
        )
        .field(array("links").field(text("url")).field(checkbox("checked")))
        .field(text("summary"))
        .field(text("lastStep"))
        .field(number("mainStep"))
        .field(text("code"))
        .field(json("counts"))
        .field(checkbox("hasChild"))
        .after_change(sync_members::sync_members)
        .after_change(welcome_members::welcome_members)
        .before_change(tidy_project::tidy_project)
        .before_validate(plan_project::plan_project)
}
