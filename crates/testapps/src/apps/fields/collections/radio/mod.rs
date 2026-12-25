pub mod custom_jsx_label;

use cargohold::{Collection, Label, SelectOption, radio};

pub fn radio_fields() -> Collection {
    Collection::new("radio-fields")
        .field(
            radio(
                "radio",
                [
                    SelectOption::from((
                        "one",
                        Label::languages([("en", "Value One"), ("es", "Value Uno")]),
                    )),
                    SelectOption::from(("two", "Value Two")),
                    SelectOption::from(("three", "Value Three")),
                ],
            )
            .label(Label::languages([("en", "Radio en"), ("es", "Radio es")]))
            .required(),
        )
        .field(
            radio(
                "radioWithJsxLabelOption",
                [
                    SelectOption::from(("one", "Value One")),
                    SelectOption::from(("two", "Value Two")),
                    SelectOption::from(("three", Label::new(custom_jsx_label::custom_jsx_label))),
                ],
            )
            .label("Radio with JSX label option")
            .default_value("three"),
        )
        .versions(false)
}
