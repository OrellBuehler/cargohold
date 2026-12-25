use cargohold::{
    Block, Collection, CollectionAdmin, Field, FieldAdmin, FieldComponents, Timezone,
    TimezoneConfig, TimezoneOption, array, blocks, date, document, group, ui,
};

pub fn date_fields() -> Collection {
    Collection::new("date-fields")
        .admin(
            CollectionAdmin::new()
                .use_as_title("default")
                .default_columns([
                    "default",
                    "timeOnly",
                    "dayAndTimeWithTimezone",
                    "timezoneGroup.dayAndTime",
                    "dayAndTimeWithTimezoneFixed",
                    "dateWithTimezoneWithDisabledColumns",
                ]),
        )
        .field(
            ui("dateRange").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/collections/Date/components/RangePicker/index.js#RangePicker".into()),
                ..FieldComponents::default()
            })),
        )
        .field(date("default").required())
        .field(
            date("timeOnly")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "timeOnly" })),
        )
        .field(date("timeOnlyWithMiliseconds").admin(
            FieldAdmin::new().date(
                document! { "pickerAppearance": "timeOnly", "displayFormat": "h:mm.ss.SSS aa" },
            ),
        ))
        .field(
            date("timeOnlyWithCustomFormat").admin(
                FieldAdmin::new().date(
                    document! { "pickerAppearance": "timeOnly", "displayFormat": "d MMM yyy" },
                ),
            ),
        )
        .field(
            date("dayOnly")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayOnly" })),
        )
        .field(
            date("dayAndTime")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" })),
        )
        .field(
            date("monthOnly")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "monthOnly" })),
        )
        .field(
            date("defaultWithTimezone")
                .admin(FieldAdmin::new().date(document! { "overrides": { "isClearable": true } }))
                .timezone(Timezone::Config(Box::new(
                    TimezoneConfig::new().default_timezone("Europe/London"),
                ))),
        )
        .field(
            date("dayAndTimeWithTimezone")
                .required()
                .admin(
                    FieldAdmin::new()
                        .date(document! { "pickerAppearance": "dayAndTime" })
                        .description("This date here should be required."),
                )
                .timezone(Timezone::Enabled(true)),
        )
        .field(
            date("dayAndTimeWithTimezoneFixed")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }))
                .timezone(Timezone::Config(Box::new(
                    TimezoneConfig::new()
                        .default_timezone("Europe/London")
                        .supported_timezones([TimezoneOption {
                            label: "London".into(),
                            value: "Europe/London".into(),
                        }]),
                ))),
        )
        .field(
            date("dayAndTimeWithTimezoneRequired")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }))
                .timezone(Timezone::Config(Box::new(
                    TimezoneConfig::new()
                        .default_timezone("America/New_York")
                        .required(true),
                ))),
        )
        .field(
            date("dayAndTimeWithTimezoneReadOnly")
                .admin(
                    FieldAdmin::new()
                        .date(document! { "pickerAppearance": "dayAndTime" })
                        .read_only(true),
                )
                .timezone(Timezone::Enabled(true)),
        )
        .field(blocks("timezoneBlocks").block(date_block()))
        .field(
            array("timezoneArray").field(
                date("dayAndTime")
                    .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }))
                    .timezone(Timezone::Enabled(true)),
            ),
        )
        .field(
            group("timezoneGroup").field(
                date("dayAndTime")
                    .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }))
                    .timezone(Timezone::Enabled(true)),
            ),
        )
        .field(array("array").field(date("date")))
        .field(
            date("dateWithOffsetTimezone")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }))
                .timezone(Timezone::Config(Box::new(
                    TimezoneConfig::new()
                        .default_timezone("+05:30")
                        .supported_timezones([
                            TimezoneOption {
                                label: "UTC+5:30 (India)".into(),
                                value: "+05:30".into(),
                            },
                            TimezoneOption {
                                label: "UTC-8 (PST)".into(),
                                value: "-08:00".into(),
                            },
                            TimezoneOption {
                                label: "UTC+0".into(),
                                value: "+00:00".into(),
                            },
                        ]),
                ))),
        )
        .field(
            date("dateWithMixedTimezones")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }))
                .timezone(Timezone::Config(Box::new(
                    TimezoneConfig::new()
                        .default_timezone("America/New_York")
                        .supported_timezones([
                            TimezoneOption {
                                label: "New York".into(),
                                value: "America/New_York".into(),
                            },
                            TimezoneOption {
                                label: "UTC+5:30".into(),
                                value: "+05:30".into(),
                            },
                            TimezoneOption {
                                label: "UTC".into(),
                                value: "UTC".into(),
                            },
                        ]),
                ))),
        )
        .field(
            date("dateWithTimezoneNoDefault")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }))
                .timezone(Timezone::Config(Box::new(
                    TimezoneConfig::new().supported_timezones([
                        TimezoneOption {
                            label: "New York".into(),
                            value: "America/New_York".into(),
                        },
                        TimezoneOption {
                            label: "London".into(),
                            value: "Europe/London".into(),
                        },
                        TimezoneOption {
                            label: "UTC".into(),
                            value: "UTC".into(),
                        },
                    ]),
                ))),
        )
        .field(
            date("dateWithTimezoneWithDisabledColumns")
                .timezone(Timezone::Config(Box::new(
                    TimezoneConfig::new()
                        .override_field(date_with_timezone_with_disabled_columns_override_field),
                )))
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" })),
        )
        .versions(false)
}

fn date_block() -> Block {
    Block::new("dateBlock").field(
        date("dayAndTime")
            .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }))
            .timezone(Timezone::Enabled(true)),
    )
}

// Not ported yet: fields/collections/Date/index.ts:269
//
// ({ baseField }) => ({
//   ...baseField,
//   admin: {
//     ...baseField.admin,
//     disabled: { column: true },
//     description: 'This timezone field was customized via override',
//   },
// })
fn date_with_timezone_with_disabled_columns_override_field(args: Field) -> Field {
    args
}
