use cargohold::{
    AccessArgs, AdminConfig, Block, Collection, Config, FieldAdmin, FieldKind, Labels,
    Localization, Timezone, TypescriptConfig, document,
    js::{Js, Prop},
    plugins::form_builder::{
        BeforeEmailArgs, FormBuilderOptions, date_block, form_builder_plugin, text_block,
    },
    richtext::lexical,
    text,
};

use crate::apps::plugin_form_builder::collections::{documents, media, pages, users};

fn color_field() -> Block {
    Block::new("color")
        .field(text("value"))
        .labels(Labels::new("Color", "Colors"))
}

fn date_field() -> Block {
    let mut block = date_block();
    for field in &mut block.fields {
        if field.name() != Some("defaultValue") {
            continue;
        }
        field.base.admin = FieldAdmin::new().description("This is a date field");
        if let FieldKind::Date(date) = &mut field.kind {
            date.timezone = Some(Timezone::Enabled(true));
        }
    }
    block
}

fn submission_overrides(mut collection: Collection) -> Collection {
    for field in &mut collection.fields {
        if field.name() == Some("payment")
            && let FieldKind::Group(group) = &mut field.kind
        {
            group.fields.push(text("stripeCheckoutSession").into());
        }
    }
    collection
        .update_access(|args: AccessArgs| args.req.user.prop("roles").includes("admin"))
        .field(text("custom"))
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().components(document! {
            "afterNavLinks": ["/components/AfterNavLinks/index.js#AfterNavLinks"],
            "views": {
                "uploadFormTest": {
                    "Component": "/components/views/UploadFormTest/index.js#UploadFormTestView",
                    "path": "/upload-form-test",
                },
            },
        }))
        .collection(pages::pages())
        .collection(users::users())
        .collection(media::media())
        .collection(documents::documents())
        .editor(lexical())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .plugin(form_builder_plugin(
            FormBuilderOptions::new()
                .before_email(|args: BeforeEmailArgs| args.emails)
                .field("colorField", color_field())
                .field("date", date_field())
                .field("payment", true)
                .field(
                    "text",
                    text_block().labels(Labels::new("Custom Text Field", "Custom Text Fields")),
                )
                .field("upload", true)
                .form_overrides(|collection| collection.field(text("custom")))
                .form_submission_overrides(submission_overrides)
                .redirect_relationships(["pages"])
                .upload_collections(["media", "documents"]),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
