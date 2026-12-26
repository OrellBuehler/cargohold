use cargohold::{
    Collection, FieldAdmin, FieldBuilder, RichTextField, TextField,
    js::{Js, Prop, change_field},
    plugins::{nested_docs::BreadcrumbArgs, seo::GenerateArgs},
    richtext::{fixed_toolbar_feature, heading_feature, lexical},
};

use crate::apps::templates::website::{hooks::revalidate_redirects, search::field_overrides};

pub fn generate_title(args: GenerateArgs) -> String {
    if args.doc.prop("title").is_truthy() {
        format!(
            "{} | Payload Website Template",
            args.doc.prop("title").to_text()
        )
    } else {
        "Payload Website Template".into()
    }
}

pub fn redirects_overrides(mut collection: Collection) -> Collection {
    change_field(
        &mut collection.fields,
        "from",
        |field: FieldBuilder<TextField>| {
            field.admin(
                FieldAdmin::new()
                    .description("You will need to rebuild the website when changing this field."),
            )
        },
    );
    collection.after_change(revalidate_redirects::revalidate_redirects)
}

pub fn generate_url(args: BreadcrumbArgs) -> String {
    let mut url = String::new();
    for doc in &args.docs {
        url = format!("{}/{}", url, doc.prop("slug").to_text());
    }
    url
}

pub fn forms_overrides(mut collection: Collection) -> Collection {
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
}

pub fn search_overrides(collection: Collection) -> Collection {
    collection
        .field(field_overrides::slug_field())
        .field(field_overrides::meta())
        .field(field_overrides::categories())
}
