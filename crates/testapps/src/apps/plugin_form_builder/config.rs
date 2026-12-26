use cargohold::{
    AccessArgs, AdminConfig, Block, Collection, Config, DateField, EmailMessage, FieldAdmin,
    FieldBuilder, GroupField, Labels, Localization, Timezone, TypescriptConfig, document,
    js::{Js, Prop, change_field},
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

fn before_email(args: BeforeEmailArgs) -> Vec<EmailMessage> {
    args.emails
}

fn date_form_field() -> Block {
    let mut block = date_block();
    change_field(
        &mut block.fields,
        "defaultValue",
        |field: FieldBuilder<DateField>| {
            field
                .admin(FieldAdmin::new().description("This is a date field"))
                .timezone(Timezone::Enabled(true))
        },
    );
    block
}

fn form_submissions_overrides(mut collection: Collection) -> Collection {
    change_field(
        &mut collection.fields,
        "payment",
        |field: FieldBuilder<GroupField>| field.field(text("stripeCheckoutSession")),
    );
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
                .before_email(before_email)
                .field("colorField", color_field())
                .field("date", date_form_field())
                .field("payment", true)
                .field(
                    "text",
                    text_block().labels(Labels::new("Custom Text Field", "Custom Text Fields")),
                )
                .field("upload", true)
                .form_overrides(|collection| collection.field(text("custom")))
                .form_submission_overrides(form_submissions_overrides)
                .redirect_relationships(["pages"])
                .upload_collections(["media", "documents"]),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
