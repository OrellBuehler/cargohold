use std::env;

use cargohold::{
    Collection, FieldAdmin, FieldHookArgs, FieldKind, FieldOperation, Plugin, Position, Value,
    js::{Js, Prop, random_uuid},
    plugins::{
        ecommerce::{
            EcommerceAccess, EcommerceOptions, OrdersOptions, ProductsOptions,
            StripeAdapterOptions, ecommerce_plugin, stripe_adapter,
        },
        form_builder::{FormBuilderOptions, form_builder_plugin},
        seo::{GenerateArgs, SeoOptions, seo_plugin},
    },
    richtext::{FeaturesArgs, fixed_toolbar_feature, heading_feature, lexical},
    text,
};

use crate::apps::templates::ecommerce::src::{
    access::{
        admin_only_field_access::admin_only_field_access,
        admin_or_published_status::admin_or_published_status,
        customer_only_field_access::customer_only_field_access, is_admin::is_admin,
        is_document_owner::is_document_owner,
    },
    collections::products::products_collection,
};

fn generate_title(args: GenerateArgs) -> String {
    let title = args.doc.prop("title");
    if title.is_truthy() {
        format!("{} | Payload Ecommerce Template", title.to_text())
    } else {
        "Payload Ecommerce Template".to_string()
    }
}

fn form_submission_overrides(mut collection: Collection) -> Collection {
    collection.admin.group = Some("Content".into());
    collection
        .delete_access(is_admin)
        .read_access(is_admin)
        .update_access(is_admin)
}

fn form_overrides(mut collection: Collection) -> Collection {
    collection.admin.group = Some("Content".into());
    for field in &mut collection.fields {
        if field.name() == Some("confirmationMessage") {
            let editor = lexical().features_with(|args: FeaturesArgs| {
                let mut features = args.root_features;
                features.push(fixed_toolbar_feature().into());
                features.push(
                    heading_feature()
                        .enabled_heading_sizes(["h1", "h2", "h3", "h4"])
                        .into(),
                );
                features
            });
            if let FieldKind::RichText(rich_text) = &mut field.kind {
                rich_text.editor = Some(editor.into());
            }
        }
    }
    collection
        .create_access(is_admin)
        .delete_access(is_admin)
        .read_access(is_admin)
        .update_access(is_admin)
}

fn with_access_token(collection: Collection) -> Collection {
    let own = |args: FieldHookArgs| {
        let is_new = args.operation == Some(FieldOperation::Create);
        if is_new || !args.value.is_truthy() {
            return Some(Value::from(random_uuid()));
        }
        args.value
    };
    collection.field(
        text("accessToken")
            .admin(
                FieldAdmin::new()
                    .position(Position::Sidebar)
                    .read_only(true),
            )
            .before_validate(own)
            .index()
            .unique(),
    )
}

pub fn plugins() -> [Plugin; 3] {
    let env = |name: &str| env::var(name).unwrap_or_default();
    [
        seo_plugin(SeoOptions::new().generate_title(generate_title)),
        form_builder_plugin(
            FormBuilderOptions::new()
                .field("payment", false)
                .form_overrides(form_overrides)
                .form_submission_overrides(form_submission_overrides),
        ),
        ecommerce_plugin(
            EcommerceOptions::new()
                .access(
                    EcommerceAccess::new()
                        .admin_only_field_access(admin_only_field_access)
                        .admin_or_published_status(admin_or_published_status)
                        .customer_only_field_access(customer_only_field_access)
                        .is_admin(is_admin)
                        .is_document_owner(is_document_owner),
                )
                .customers_slug("users")
                .orders(OrdersOptions::new().orders_collection_override(with_access_token))
                .payment_methods([stripe_adapter(
                    StripeAdapterOptions::new()
                        .secret_key(env("STRIPE_SECRET_KEY"))
                        .webhook_secret(env("STRIPE_WEBHOOKS_SIGNING_SECRET")),
                )])
                .products(ProductsOptions::new().products_collection_override(products_collection)),
        ),
    ]
}
