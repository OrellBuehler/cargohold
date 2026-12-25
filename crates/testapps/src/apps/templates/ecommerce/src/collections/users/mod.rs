pub mod hooks;

use cargohold::{
    AdminAccessArgs, Auth, Collection, CollectionAdmin, FieldAdmin, join,
    js::{Js, Prop},
    json, select, text,
};

use crate::apps::templates::ecommerce::src::{
    access::{admin_only, admin_only_field_access, admin_or_self},
    collections::users::hooks::ensure_first_user_is_admin,
};

pub fn users() -> Collection {
    Collection::new("users")
        .admin_access(|args: AdminAccessArgs| {
            args.req.user.is_some()
                && args.req.user.prop("roles").list().is_some_and(|items| {
                    items
                        .iter()
                        .any(|individual_role| individual_role.is("admin"))
                })
        })
        .create_access(|_| true)
        .delete_access(admin_only::admin_only)
        .read_access(admin_or_self::admin_or_self)
        .unlock_access(admin_only::admin_only)
        .update_access(admin_or_self::admin_or_self)
        .admin(
            CollectionAdmin::new()
                .group("Users")
                .default_columns(["name", "email", "roles"])
                .use_as_title("name"),
        )
        .auth(Auth::new().token_expiration(1209600))
        .field(text("name"))
        .field(
            select("roles", [("admin", "admin"), ("customer", "customer")])
                .create_access(admin_only_field_access::admin_only_field_access)
                .read_access(admin_only_field_access::admin_only_field_access)
                .update_access(admin_only_field_access::admin_only_field_access)
                .default_value(json!(["customer"]))
                .has_many(true)
                .before_change(ensure_first_user_is_admin::ensure_first_user_is_admin),
        )
        .field(join("orders", "orders", "customer").admin(
            FieldAdmin::new().allow_create(false).default_columns([
                "id",
                "createdAt",
                "total",
                "currency",
                "items",
            ]),
        ))
        .field(join("cart", "carts", "customer").admin(
            FieldAdmin::new().allow_create(false).default_columns([
                "id",
                "createdAt",
                "total",
                "currency",
                "items",
            ]),
        ))
        .field(
            join("addresses", "addresses", "customer").admin(
                FieldAdmin::new()
                    .allow_create(false)
                    .default_columns(["id"]),
            ),
        )
        .versions(false)
}
