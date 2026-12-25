use cargohold::{Collection, FieldAdmin, email, relationship, text};

use crate::apps::port_example::src::{
    access::is_member,
    hooks::{add_token, welcome},
};

pub fn customers() -> Collection {
    Collection::new("customers")
        .read_access(is_member::is_member)
        .update_access(is_member::is_member)
        .field(text("name").required())
        .field(email("email").required())
        .field(relationship("members", "users").has_many(true))
        .field(text("token").admin(FieldAdmin::new().hidden(true)))
        .field(relationship("createdBy", "users"))
        .after_change(welcome::welcome)
        .before_change(add_token::add_token)
}
