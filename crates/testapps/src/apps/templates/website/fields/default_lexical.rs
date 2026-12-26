use cargohold::{
    ConditionArgs, FieldAdmin, I18n, Label, ValidateArgs, Validity,
    js::{Js, Prop},
    richtext::{
        Lexical, bold_feature, italic_feature, lexical, link_feature, paragraph_feature,
        underline_feature,
    },
    text,
};

pub fn default_lexical() -> Lexical {
    lexical()
        .feature(paragraph_feature())
        .feature(underline_feature())
        .feature(bold_feature())
        .feature(italic_feature())
        .feature(
            link_feature()
                .enabled_collections(["pages", "posts"])
                .fields(|args| {
                    let mut fields = args.default_fields;
                    fields.retain(|field| field.name() != Some("url"));
                    fields.push(
                        text("url")
                            .admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                                !args.sibling_data.prop("linkType").is("internal")
                            }))
                            .label(Label::new(|i18n: I18n| i18n.t("fields:enterURL")))
                            .required()
                            .validate(url_validate)
                            .into(),
                    );
                    fields
                }),
        )
}

fn url_validate(args: ValidateArgs) -> Validity {
    if args.sibling_data.prop("linkType").is("internal") {
        return Validity::Valid;
    }
    if args.value.is_truthy() {
        Validity::Valid
    } else {
        Validity::from("URL is required")
    }
}
