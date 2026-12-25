pub mod custom_jsx_label;

use cargohold::{
    Collection, Error, FieldAdmin, Label, Result, SelectFilterOptionsArgs, SelectOption, array,
    checkbox, group, select,
};

pub fn select_fields() -> Collection {
    Collection::new("select-fields")
        .field(
            select(
                "select",
                [
                    ("one", "Value One"),
                    ("two", "Value Two"),
                    ("three", "Value Three"),
                ],
            )
            .admin(FieldAdmin::new().is_clearable(true)),
        )
        .field(
            select(
                "selectReadOnly",
                [
                    ("one", "Value One"),
                    ("two", "Value Two"),
                    ("three", "Value Three"),
                ],
            )
            .admin(FieldAdmin::new().read_only(true)),
        )
        .field(
            select(
                "selectHasMany",
                [
                    ("one", "Value One"),
                    ("two", "Value Two"),
                    ("three", "Value Three"),
                    ("four", "Value Four"),
                    ("five", "Value Five"),
                    ("six", "Value Six"),
                ],
            )
            .has_many(true)
            .admin(FieldAdmin::new().is_clearable(true).is_sortable(true)),
        )
        .field(
            array("array")
                .field(
                    select(
                        "selectHasMany",
                        [
                            ("one", "Value One"),
                            ("two", "Value Two"),
                            ("three", "Value Three"),
                            ("four", "Value Four"),
                            ("five", "Value Five"),
                            ("six", "Value Six"),
                        ],
                    )
                    .has_many(true)
                    .admin(FieldAdmin::new().is_clearable(true).is_sortable(true)),
                )
                .field(
                    group("group").field(
                        select(
                            "selectHasMany",
                            [
                                ("one", "Value One"),
                                ("two", "Value Two"),
                                ("three", "Value Three"),
                                ("four", "Value Four"),
                                ("five", "Value Five"),
                                ("six", "Value Six"),
                            ],
                        )
                        .has_many(true)
                        .admin(FieldAdmin::new().is_clearable(true).is_sortable(true)),
                    ),
                ),
        )
        .field(
            select(
                "selectHasManyLocalized",
                [("one", "Value One"), ("two", "Value Two")],
            )
            .has_many(true)
            .localized(),
        )
        .field(
            select(
                "selectI18n",
                [
                    SelectOption::from(("one", Label::languages([("en", "One"), ("es", "Uno")]))),
                    SelectOption::from(("two", Label::languages([("en", "Two"), ("es", "Dos")]))),
                    SelectOption::from((
                        "three",
                        Label::languages([("en", "Three"), ("es", "Tres")]),
                    )),
                ],
            )
            .admin(FieldAdmin::new().is_clearable(true)),
        )
        .field(select("simple", ["One", "Two", "Three"]))
        .field(group("settings").field(select("category", [("a", "A"), ("b", "B")]).has_many(true)))
        .field(
            select(
                "selectWithJsxLabelOption",
                [
                    SelectOption::from(("one", "Value One")),
                    SelectOption::from(("two", "Value Two")),
                    SelectOption::from(("three", Label::new(custom_jsx_label::custom_jsx_label))),
                ],
            )
            .label("Select with JSX label option")
            .default_value("three"),
        )
        .field(checkbox("disallowOption1"))
        .field(
            select(
                "selectWithFilteredOptions",
                [
                    ("one", "Value One"),
                    ("two", "Value Two"),
                    ("three", "Value Three"),
                ],
            )
            .label("Select with filtered options")
            .default_value("one")
            .filter_options(select_with_filtered_options_filter_options),
        )
        .field(checkbox("disallowOption2"))
        .field(
            select(
                "selectAsyncFilterOptions",
                [
                    ("one", "Value One"),
                    ("two", "Value Two"),
                    ("three", "Value Three"),
                ],
            )
            .label("Select with async filtered options")
            .default_value("one")
            .filter_options(select_async_filter_options_filter_options),
        )
}

// Not ported yet: fields/collections/Select/index.ts:268
//
// ({ options, data }) =>
// data.disallowOption1
//   ? options.filter(
//       (option) => (typeof option === 'string' ? options : option.value) !== 'one',
//     )
//   : options
fn select_with_filtered_options_filter_options(
    _: SelectFilterOptionsArgs,
) -> Result<Vec<SelectOption>> {
    Err(Error::not_implemented(
        "fields/collections/Select/index.ts:268",
    ))
}

// Not ported yet: fields/collections/Select/index.ts:298
//
// async ({ options, data, req }) => {
//   // real async lookup, e.g. checking another collection to decide which options are allowed
//   await req.payload.find({
//     collection: selectFieldsSlug,
//     limit: 0,
//     req,
//     overrideAccess: true,
//   })
//
//   return data.disallowOption2
//     ? options.filter(
//         (option) => (typeof option === 'string' ? options : option.value) !== 'one',
//       )
//     : options
// }
fn select_async_filter_options_filter_options(
    _: SelectFilterOptionsArgs,
) -> Result<Vec<SelectOption>> {
    Err(Error::not_implemented(
        "fields/collections/Select/index.ts:298",
    ))
}
