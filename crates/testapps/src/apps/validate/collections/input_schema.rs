use cargohold::{
    Block, Collection, Field, JsonSchema, array, group, json, rich_text,
    richtext::{blocks_feature, lexical, link_feature, upload_feature},
    text,
};

pub fn input_schema_collection() -> Collection {
    Collection::new("input-schema-items")
        .field(array("rows").field(text("label").required()))
        .field(json("metadata").json_schema(JsonSchema {
            file_match: vec!["a://settings.json".into()],
            schema: Some(json!({ "type": "object", "properties": { "count": { "type": "number" } } })),
            uri: "a://settings.json".into(),
        }))
        .field(json("coordinates").json_schema(JsonSchema {
            file_match: vec!["a://coordinates.json".into()],
            schema: Some(json!({
                "type": "array",
                "items": [
                    { "type": "number", "maximum": 180, "minimum": -180 },
                    { "type": "number", "maximum": 90, "minimum": -90 },
                ],
                "maxItems": 2,
                "minItems": 2,
            })),
            uri: "a://coordinates.json".into(),
        }))
        .field(json("nullableCoordinates").json_schema(JsonSchema {
            file_match: vec!["a://nullable-coordinates.json".into()],
            schema: Some(json!({
                "anyOf": [
                    {
                        "type": "array",
                        "items": [
                            { "type": "number", "maximum": 180, "minimum": -180 },
                            { "type": "number", "maximum": 90, "minimum": -90 },
                        ],
                        "maxItems": 2,
                        "minItems": 2,
                    },
                    { "type": "null" },
                ],
            })),
            uri: "a://nullable-coordinates.json".into(),
        }))
        .field(json("location").json_schema(JsonSchema {
            file_match: vec!["a://location.json".into()],
            schema: Some(json!({
                "anyOf": [
                    {
                        "type": "object",
                        "properties": {
                            "coords": {
                                "type": "array",
                                "items": [
                                    {
                                        "type": "number",
                                        "maximum": 180,
                                        "minimum": -180,
                                    },
                                    {
                                        "type": "number",
                                        "maximum": 90,
                                        "minimum": -90,
                                    },
                                ],
                                "maxItems": 2,
                                "minItems": 2,
                                "description": "Longitude and latitude",
                            },
                        },
                    },
                    { "type": "null" },
                ],
            })),
            uri: "a://location.json".into(),
        }))
        .field(json("exclusive").json_schema(JsonSchema {
            file_match: vec!["a://exclusive.json".into()],
            schema: Some(json!({ "oneOf": [{ "type": ["object", "null"] }, { "type": "null" }] })),
            uri: "a://exclusive.json".into(),
        }))
        .field(
            json("settings")
                .interface_name("Settings")
                .json_schema(JsonSchema {
                    file_match: vec!["a://settings.json".into()],
                    schema: Some(json!({ "type": "object", "properties": { "count": { "type": "number" } } })),
                    uri: "a://settings.json".into(),
                }),
        )
        .field(
            json("requiredSettings")
                .interface_name("Settings")
                .json_schema(JsonSchema {
                    file_match: vec!["a://settings.json".into()],
                    schema: Some(json!({ "type": "object", "properties": { "count": { "type": "number" } } })),
                    uri: "a://settings.json".into(),
                })
                .required(),
        )
        .field(rich_text("content"))
        .field(rich_text("requiredContent").required())
        .field(
            group("meta")
                .interface_name("InputMeta")
                .field(json("details").json_schema(JsonSchema {
                    file_match: vec!["a://details.json".into()],
                    schema: Some(json!({ "type": "object" })),
                    uri: "a://details.json".into(),
                })),
        )
        .field(
            rich_text("body").editor(
                lexical()
                    .feature(blocks_feature().block(card()))
                    .feature(link_feature().fields(|args| {
                        let mut fields = args.default_fields;
                        fields.push(
                            group("meta")
                                .interface_name("InputMeta")
                                .field(json("details").json_schema(JsonSchema {
                                    file_match: vec!["a://details.json".into()],
                                    schema: Some(json!({ "type": "object" })),
                                    uri: "a://details.json".into(),
                                }))
                                .into(),
                        );
                        fields
                    }))
                    .feature(upload_feature().collection("validation-uploads", input_schema_items_fields())),
            ),
        )
}

fn card() -> Block {
    Block::new("card").field(group("meta").interface_name("InputMeta").field(
        json("details").json_schema(JsonSchema {
            file_match: vec!["a://details.json".into()],
            schema: Some(json!({ "type": "object" })),
            uri: "a://details.json".into(),
        }),
    ))
}

fn input_schema_items_fields() -> Vec<Field> {
    vec![
        group("meta")
            .interface_name("InputMeta")
            .field(json("details").json_schema(JsonSchema {
                file_match: vec!["a://details.json".into()],
                schema: Some(json!({ "type": "object" })),
                uri: "a://details.json".into(),
            }))
            .into(),
    ]
}
