mod blocks;
mod emails;
mod forms;
mod html;
mod payment;
mod submissions;
mod uploads;

use std::sync::Arc;

use cargohold_contracts::{
    AfterChangeArgs, BeforeChangeArgs, Block, Collection, Config, Document, EmailMessage,
    IntoOutput, Plugin, Result,
};
use indexmap::IndexMap;

pub use blocks::{
    checkbox_block, country_block, date_block, email_block, message_block, number_block,
    payment_block, radio_block, select_block, state_block, text_block, textarea_block,
    upload_block,
};
pub use payment::payment_total;

use crate::{options::options, translations::add_translations_of_languages};

macro_rules! t {
    ($key:literal) => {
        $crate::translations::translated(concat!("plugin-form-builder:", $key))
    };
}
use t;

options! {
    pub struct FormBuilderOptions {
        before_email: async fn(BeforeEmailArgs) -> Emails,
        default_to_email: Option<String>,
        fields: IndexMap<String, FormField>,
        form_overrides: fn(Collection) -> Collection,
        form_submission_overrides: fn(Collection) -> Collection,
        handle_payment: async fn(BeforeChangeArgs) -> Option<Document>,
        redirect_relationships: Vec<String>,
        upload_collections: Vec<String>,
    }
}

#[derive(Clone, Debug)]
pub enum FormField {
    Enabled(bool),
    Block(Box<Block>),
}

impl From<bool> for FormField {
    fn from(enabled: bool) -> Self {
        Self::Enabled(enabled)
    }
}

impl From<Block> for FormField {
    fn from(block: Block) -> Self {
        Self::Block(Box::new(block))
    }
}

#[derive(Clone, Debug)]
pub struct BeforeEmailArgs {
    pub emails: Vec<EmailMessage>,
    pub submission: AfterChangeArgs,
}

#[derive(Clone, Debug)]
pub struct Emails(pub Vec<EmailMessage>);

impl IntoOutput<Self> for Emails {
    fn into_output(self) -> Result<Self> {
        Ok(self)
    }
}

impl IntoOutput<Emails> for Vec<EmailMessage> {
    fn into_output(self) -> Result<Emails> {
        Ok(Emails(self))
    }
}

impl FormBuilderOptions {
    pub fn field(mut self, name: impl Into<String>, field: impl Into<FormField>) -> Self {
        self.fields.insert(name.into(), field.into());
        self
    }

    fn with_default_fields(&self) -> IndexMap<String, FormField> {
        let defaults = [
            ("checkbox", true),
            ("country", true),
            ("email", true),
            ("message", true),
            ("number", true),
            ("payment", false),
            ("select", true),
            ("state", true),
            ("text", true),
            ("textarea", true),
            ("upload", false),
        ];
        let defaults = defaults.map(|(name, enabled)| (name.to_owned(), enabled.into()));
        let mut fields = IndexMap::from(defaults);
        fields.extend(self.fields.clone());
        fields
    }

    fn has(&self, field: &str) -> bool {
        let field = self.fields.get(field);
        field.is_some_and(|field| !matches!(field, FormField::Enabled(false)))
    }
}

pub fn form_builder_plugin(mut options: FormBuilderOptions) -> Plugin {
    options.fields = options.with_default_fields();
    let options = Arc::new(options);
    Plugin::new(move |mut config: Config| {
        if options.has("upload") && options.upload_collections.is_empty() {
            tracing::warn!(
                "[plugin-form-builder] The upload field is enabled but upload_collections is \
                 empty. Set upload_collections to a list of upload-enabled collection slugs."
            );
        }
        add_translations_of_languages(
            &mut config,
            include_str!("../../translations/form-builder.json"),
        );
        let forms = forms::forms(&options, &config.collections);
        let submissions = submissions::submissions(&options, &forms.slug);
        config.collection(forms).collection(submissions)
    })
    .slug("@payloadcms/plugin-form-builder")
}
