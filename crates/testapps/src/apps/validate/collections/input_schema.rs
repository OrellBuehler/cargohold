use cargohold::{Collection, JsonSchema, array, group, json, rich_text, text};

// Not ported yet: body: editor (lexicalEditor), validate/collections/InputSchema.ts:41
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
        .field(rich_text("body"))
}
