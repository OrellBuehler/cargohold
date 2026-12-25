use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, Labels, Value, Where, checkbox, field, join,
    js::{Js, Prop},
    json, select, text,
};

fn tenant_access(args: AccessArgs) -> Access {
    if args.req.user.prop("roles").includes("admin") {
        return Access::Allow;
    }
    if args.req.user.is_some() {
        let admin_tenants = args
            .req
            .user
            .prop("tenants")
            .truthy_or(json!([]))
            .list()
            .map(|items| {
                items
                    .iter()
                    .filter(|t| t.prop("tenantRole").is("admin"))
                    .cloned()
                    .collect::<Value>()
            })
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|t| {
                        if t.prop("tenant").type_of() == "string" {
                            t.prop("tenant").cloned()
                        } else {
                            t.prop("tenant").prop("id").cloned()
                        }
                    })
                    .collect::<Value>()
            })
            .list()
            .map(|items| {
                items
                    .iter()
                    .filter(|item| item.is_truthy())
                    .cloned()
                    .collect::<Value>()
            });
        if admin_tenants.length().to_number() > 0.0 {
            return Access::Where(Where::any_of([
                field("id").is_in(admin_tenants.clone()),
                field("isPublic").equals(true),
            ]));
        }
        return Access::Deny;
    }
    Access::Where(field("isPublic").equals(true))
}

pub fn tenants() -> Collection {
    Collection::new("tenants")
        .read_access(tenant_access)
        .create_access(tenant_access)
        .update_access(tenant_access)
        .delete_access(tenant_access)
        .labels(Labels::new("Tenant", "Tenants"))
        .admin(
            CollectionAdmin::new()
                .use_as_title("name")
                .group("Administrative"),
        )
        .field(text("name").label("Name").required())
        .field(text("domain").required())
        .field(join("users", "users", "tenants.tenant"))
        .field(checkbox("isPublic").label("Public Tenant"))
        .field(
            select(
                "selectedLocales",
                [
                    ("allLocales", "All Locales"),
                    ("en", "English"),
                    ("es", "Spanish"),
                    ("fr", "French"),
                ],
            )
            .has_many(true)
            .default_value(json!(["allLocales"])),
        )
        .versions(false)
}
