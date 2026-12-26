use cargohold::{
    Access, AccessArgs, Block, Collection, CollectionAdmin, FieldAdmin, FieldComponents, Position,
    Where, document, field,
    js::{Js, Prop},
    json,
    plugins::multi_tenant::{Tenancy, get_user_tenant_ids},
    relationship, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

fn collection_tenant_read_access(args: AccessArgs) -> Access {
    if args.req.user.prop("roles").includes("admin") {
        return Access::Allow;
    }
    if args.req.user.is_some() {
        let assigned_tenants = json!(get_user_tenant_ids(
            args.req.user.as_ref(),
            &Tenancy::new()
                .tenants_array_field_name("tenants")
                .tenants_array_tenant_field_name("tenant")
        ));
        if assigned_tenants.length().to_number() > 0.0 {
            return Access::Where(Where::any_of([
                field("tenant").is_in(assigned_tenants.to_json()),
                field("tenant.isPublic").equals(true),
            ]));
        }
    }
    Access::Where(field("tenant.isPublic").equals(true))
}

fn collection_tenant_update_and_delete_access(args: AccessArgs) -> Access {
    if args.req.user.prop("roles").includes("admin") {
        return Access::Allow;
    }
    if args.req.user.is_some() {
        let assigned_tenants = json!(get_user_tenant_ids(
            args.req.user.as_ref(),
            &Tenancy::new()
                .tenants_array_field_name("tenants")
                .tenants_array_tenant_field_name("tenant")
        ));
        if assigned_tenants.length().to_number() > 0.0 {
            return Access::Where(field("tenant").is_in(assigned_tenants.to_json()));
        }
    }
    Access::Deny
}

pub fn menu_items() -> Collection {
    Collection::new("food-items")
        .read_access(collection_tenant_read_access)
        .create_access(|args: AccessArgs| {
            args.req.user.prop("roles").includes("admin")
                || args.req.user.prop("tenants").length().is_truthy()
        })
        .update_access(collection_tenant_update_and_delete_access)
        .delete_access(collection_tenant_update_and_delete_access)
        .admin(
            CollectionAdmin::new()
                .use_as_title("name")
                .group("Tenant Collections"),
        )
        .field(text("name").required())
        .field(text("localizedName").localized())
        .field(rich_text("content").editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.push(blocks_feature().block(block_with_relationship()).into());
            features
        })))
        .field(
            relationship(
                "polymorphicRelationship",
                ["relationships", "food-items", "notTenanted"],
            )
            .admin(FieldAdmin::new().appearance("drawer")),
        )
        .field(
            relationship("_h_folders", "folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .versions(false)
}

fn block_with_relationship() -> Block {
    Block::new("block-with-relationship").field(relationship("relationship", "food-menu"))
}
