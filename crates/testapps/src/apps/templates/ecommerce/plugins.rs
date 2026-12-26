use cargohold::{
    Collection, FieldAdmin, FieldBuilder, FieldHookArgs, FieldOperation, Position, RichTextField,
    Value,
    js::{Js, Prop, change_field, random_uuid},
    plugins::seo::GenerateArgs,
    richtext::{fixed_toolbar_feature, heading_feature, lexical},
    text,
};

use crate::apps::templates::ecommerce::access::is_admin;

pub fn generate_title(args: GenerateArgs) -> String {
    if args.doc.prop("title").is_truthy() {
        format!(
            "{} | Payload Ecommerce Template",
            args.doc.prop("title").to_text()
        )
    } else {
        "Payload Ecommerce Template".into()
    }
}

pub fn form_submissions_overrides(mut collection: Collection) -> Collection {
    collection.admin = collection.admin.group("Content");
    collection
        .delete_access(is_admin::is_admin)
        .read_access(is_admin::is_admin)
        .update_access(is_admin::is_admin)
}

pub fn forms_overrides(mut collection: Collection) -> Collection {
    collection.admin = collection.admin.group("Content");
    change_field(
        &mut collection.fields,
        "confirmationMessage",
        |field: FieldBuilder<RichTextField>| {
            field.editor(lexical().features_with(|args| {
                let mut features = args.root_features;
                features.extend([
                    fixed_toolbar_feature().into(),
                    heading_feature()
                        .enabled_heading_sizes(["h1", "h2", "h3", "h4"])
                        .into(),
                ]);
                features
            }))
        },
    );
    collection
        .delete_access(is_admin::is_admin)
        .read_access(is_admin::is_admin)
        .update_access(is_admin::is_admin)
        .create_access(is_admin::is_admin)
}

pub fn orders_overrides(collection: Collection) -> Collection {
    collection.field(
        text("accessToken")
            .unique()
            .index()
            .admin(
                FieldAdmin::new()
                    .position(Position::Sidebar)
                    .read_only(true),
            )
            .before_validate(access_token_before_validate),
    )
}

fn access_token_before_validate(args: FieldHookArgs) -> Option<Value> {
    if args.operation == Some(FieldOperation::Create) || !args.value.is_truthy() {
        return Some(Value::from(random_uuid()));
    }
    args.value
}
