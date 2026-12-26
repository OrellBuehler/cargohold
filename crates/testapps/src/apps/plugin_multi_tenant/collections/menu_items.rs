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

fn is_admin(args: &AccessArgs) -> bool {
    args.req.user.prop("roles").includes("admin")
}

fn assigned_tenants(args: &AccessArgs) -> Option<Where> {
    let tenants = get_user_tenant_ids(args.req.user.as_ref(), &Tenancy::default());
    (!tenants.is_empty()).then(|| field("tenant").is_in(json!(tenants)))
}

fn collection_tenant_read_access(args: AccessArgs) -> Access {
    if is_admin(&args) {
        return Access::Allow;
    }
    let is_public = field("tenant.isPublic").equals(true);
    match assigned_tenants(&args) {
        Some(is_assigned) => Where::any_of([is_assigned, is_public]).into(),
        None => is_public.into(),
    }
}

fn collection_tenant_update_and_delete_access(args: AccessArgs) -> Access {
    if is_admin(&args) {
        return Access::Allow;
    }
    assigned_tenants(&args).map_or(Access::Deny, Into::into)
}

pub fn menu_items() -> Collection {
    Collection::new("food-items")
        .read_access(collection_tenant_read_access)
        .create_access(|args: AccessArgs| {
            is_admin(&args) || args.req.user.prop("tenants").length().is_truthy()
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
