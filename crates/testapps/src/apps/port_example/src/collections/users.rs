use cargohold::{Collection, array, relationship, select};

use crate::apps::port_example::src::{access::own_tenants, hooks::remember_tenant};

pub fn users() -> Collection {
    Collection::new("users")
        .read_access(own_tenants::own_tenants)
        .auth(true)
        .field(select("roles", ["admin", "editor"]).has_many(true))
        .field(array("tenants").field(relationship("tenant", "customers")))
        .field(relationship("tenant", "customers"))
        .field(relationship("projects", "projects").has_many(true))
        .after_login(remember_tenant::remember_tenant)
}
