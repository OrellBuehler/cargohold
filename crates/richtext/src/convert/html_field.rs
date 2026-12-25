use cargohold_contracts::{
    CodeField, Field, FieldAdmin, FieldBuilder, FieldHookArgs, FieldHookOutput, Load, Result,
    Value, code, document,
};
use cargohold_fields::js::is_truthy;

use super::html::{HtmlConverters, HtmlOptions, populate_from, to_html};

#[derive(Clone, Debug)]
pub struct HtmlField {
    name: String,
    rich_text: String,
    converters: HtmlConverters,
    is_hidden: bool,
    is_stored: bool,
}

pub fn html_field(name: impl Into<String>, rich_text: impl Into<String>) -> HtmlField {
    HtmlField {
        name: name.into(),
        rich_text: rich_text.into(),
        converters: HtmlConverters::default(),
        is_hidden: true,
        is_stored: false,
    }
}

impl HtmlField {
    pub fn converters(mut self, converters: HtmlConverters) -> Self {
        self.converters = converters;
        self
    }

    pub fn hidden(mut self, is_hidden: bool) -> Self {
        self.is_hidden = is_hidden;
        self
    }

    pub fn store_in_db(mut self, is_stored: bool) -> Self {
        self.is_stored = is_stored;
        self
    }
}

async fn read(
    rich_text: String,
    converters: HtmlConverters,
    args: FieldHookArgs,
) -> Result<FieldHookOutput> {
    let value = args.sibling_data.get(&rich_text);
    let Some(value) = value.filter(|value| is_truthy(Some(value))) else {
        return Ok(FieldHookOutput::value(""));
    };
    let depth = args.depth.unwrap_or(args.req.cms.config.default_depth);
    let load = Load {
        current_depth: Some(args.current_depth.unwrap_or(0)),
        depth: Some(depth),
        draft: args.draft,
        override_access: args.override_access,
        show_hidden_fields: args.show_hidden_fields,
        ..Load::new("", 0)
    };
    let options = HtmlOptions {
        converters,
        populate: Some(populate_from(&args.req, load)),
        ..HtmlOptions::default()
    };
    Ok(FieldHookOutput::value(to_html(value, options).await))
}

impl From<HtmlField> for FieldBuilder<CodeField> {
    fn from(options: HtmlField) -> Self {
        let admin = FieldAdmin::new()
            .editor_options(document! { "language": "html" })
            .hidden(options.is_hidden);
        let field = code(options.name).admin(admin).after_read({
            let HtmlField {
                rich_text,
                converters,
                ..
            } = options;
            move |args| read(rich_text.clone(), converters.clone(), args)
        });
        if options.is_stored {
            field
        } else {
            field.before_change(|_| FieldHookOutput::value(Value::Null))
        }
    }
}

impl From<HtmlField> for Field {
    fn from(field: HtmlField) -> Self {
        FieldBuilder::<CodeField>::from(field).into()
    }
}
