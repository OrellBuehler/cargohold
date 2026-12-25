use cargohold::{
    Collection, CollectionVersions, FieldAdmin, FieldComponents, JsonSchema, group, json,
};

pub fn json_fields() -> Collection {
    Collection::new("json-fields")
        .read_access(|_| true)
        .field(
            json("json")
                .admin(FieldAdmin::new().max_height(542))
                .json_schema(JsonSchema {
                    file_match: vec!["a://b/foo.json".into()],
                    schema: Some(json!({
                        "type": "object",
                        "properties": {
                            "array": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "additionalProperties": false,
                                    "properties": {
                                        "object": {
                                            "type": "object",
                                            "additionalProperties": false,
                                            "properties": {
                                                "array": {
                                                    "type": "array",
                                                    "items": { "type": "number" },
                                                },
                                                "text": { "type": "string" },
                                            },
                                        },
                                        "text": { "type": "string" },
                                    },
                                },
                            },
                            "foo": { "enum": ["bar", "foobar"] },
                            "number": { "enum": [10, 5] },
                        },
                    })),
                    uri: "a://b/foo.json".into(),
                }),
        )
        .field(group("group").field(json("jsonWithinGroup")))
        .field(
            json("customJSON")
                .admin(FieldAdmin::new().components(FieldComponents {
                    after_input: vec!["./collections/JSON/AfterField.js#AfterField".into()],
                    ..FieldComponents::default()
                }))
                .label("Custom Json"),
        )
        .versions(CollectionVersions::new().max_per_doc(1))
}
