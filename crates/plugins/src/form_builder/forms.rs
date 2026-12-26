use cargohold_contracts::{
    Block, Collection, CollectionAdmin, ConditionArgs, DocumentExt, Field, FieldAccessArgs,
    FieldAdmin, Label, Labels, SelectOption, array, blocks, document, group, radio, relationship,
    rich_text, row, text,
};

use super::{FormBuilderOptions, FormField, blocks as form_blocks, t};

pub(super) fn forms(options: &FormBuilderOptions, collections: &[Collection]) -> Collection {
    let collection = Collection::new("forms")
        .admin(
            CollectionAdmin::new()
                .enable_rich_text_relationship(false)
                .use_as_title("title"),
        )
        .read_access(|_| true)
        .field(text("title").label(t!("title")).required())
        .field(
            blocks("fields")
                .blocks(form_fields(options, collections))
                .label(t!("fields"))
                .labels(Labels::new(t!("field"), t!("fields"))),
        )
        .field(
            text("submitButtonLabel")
                .label(t!("submitButton"))
                .localized(),
        )
        .field(
            radio(
                "confirmationType",
                [("message", t!("message")), ("redirect", t!("redirect"))],
            )
            .admin(
                FieldAdmin::new()
                    .description(t!("chooseConfirmationType"))
                    .layout("horizontal"),
            )
            .default_value("message")
            .label(t!("confirmationType")),
        )
        .field(
            rich_text("confirmationMessage")
                .admin(FieldAdmin::new().condition(is("confirmationType", "message")))
                .label(t!("confirmationMessage"))
                .localized()
                .required(),
        )
        .field(redirect(options))
        .field(emails());
    match &options.form_overrides {
        Some(change) => change.call(collection),
        None => collection,
    }
}

fn is(name: &'static str, value: &'static str) -> impl Fn(ConditionArgs) -> bool {
    move |args| args.sibling_data.text(name) == Some(value)
}

fn form_fields(options: &FormBuilderOptions, collections: &[Collection]) -> Vec<Block> {
    let block = |(name, field): (&String, &FormField)| match field {
        FormField::Block(block) => Some(block.as_ref().clone()),
        FormField::Enabled(false) => None,
        FormField::Enabled(true) => Some(match name.as_str() {
            "checkbox" => form_blocks::checkbox_block(),
            "country" => form_blocks::country_block(),
            "date" => form_blocks::date_block(),
            "email" => form_blocks::email_block(),
            "message" => form_blocks::message_block(),
            "number" => form_blocks::number_block(),
            "payment" => form_blocks::payment_block(None),
            "radio" => form_blocks::radio_block(),
            "select" => form_blocks::select_block(),
            "state" => form_blocks::state_block(),
            "text" => form_blocks::text_block(),
            "textarea" => form_blocks::textarea_block(),
            "upload" => form_blocks::upload_block(upload_options(options, collections)),
            _ => return None,
        }),
    };
    options.fields.iter().filter_map(block).collect()
}

fn upload_options<'a>(
    options: &'a FormBuilderOptions,
    collections: &'a [Collection],
) -> impl Iterator<Item = SelectOption> {
    options.upload_collections.iter().map(|slug| {
        let collection = collections
            .iter()
            .find(|collection| collection.slug == *slug);
        let labels = collection.and_then(|collection| collection.labels.as_ref());
        let label = labels.map(|labels| labels.singular.clone());
        SelectOption::Labeled {
            label: label.unwrap_or_else(|| Label::from(slug.as_str())),
            value: slug.clone(),
        }
    })
}

fn redirect(options: &FormBuilderOptions) -> Field {
    let mut url = text("url").label(t!("urlToRedirectTo")).required();
    let mut redirect = group("redirect")
        .admin(
            FieldAdmin::new()
                .condition(is("confirmationType", "redirect"))
                .hide_gutter(true),
        )
        .label(t!("redirect"));
    if !options.redirect_relationships.is_empty() {
        redirect = redirect
            .field(
                radio(
                    "type",
                    [
                        ("reference", t!("internalLink")),
                        ("custom", t!("customURL")),
                    ],
                )
                .admin(FieldAdmin::new().layout("horizontal"))
                .default_value("reference"),
            )
            .field(
                relationship("reference", options.redirect_relationships.clone())
                    .admin(FieldAdmin::new().condition(is("type", "reference")))
                    .label(t!("documentToLinkTo"))
                    .max_depth(2)
                    .required(),
            );
        url = url
            .admin(FieldAdmin::new().condition(is("type", "custom")))
            .label(t!("customURL"));
    }
    redirect.field(url).into()
}

pub(super) fn is_admin(args: FieldAccessArgs) -> bool {
    super::submissions::is_admin_user(&args.req)
}

fn emails() -> Field {
    let half = || FieldAdmin::new().style(document! { "maxWidth": "50%" });
    let address =
        |placeholder: &str, width: &str| FieldAdmin::new().placeholder(placeholder).width(width);
    array("emails")
        .read_access(is_admin)
        .admin(FieldAdmin::new().description(t!("emailsDescription")))
        .field(
            row()
                .field(
                    text("emailTo")
                        .admin(address("\"Email Sender\" <sender@email.com>", "100%"))
                        .label(t!("emailTo")),
                )
                .field(text("cc").admin(half()).label(t!("cc")))
                .field(text("bcc").admin(half()).label(t!("bcc"))),
        )
        .field(
            row()
                .field(
                    text("replyTo")
                        .admin(address("\"Reply To\" <reply-to@email.com>", "50%"))
                        .label(t!("replyTo")),
                )
                .field(
                    text("emailFrom")
                        .admin(address("\"Email From\" <email-from@email.com>", "50%"))
                        .label(t!("emailFrom")),
                ),
        )
        .field(
            text("subject")
                .default_value("You've received a new message.")
                .label(t!("subject"))
                .localized()
                .required(),
        )
        .field(
            rich_text("message")
                .admin(FieldAdmin::new().description(t!("messageDescription")))
                .label(t!("message"))
                .localized(),
        )
        .into()
}
