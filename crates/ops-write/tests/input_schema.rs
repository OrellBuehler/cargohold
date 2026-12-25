use cargohold::{
    Cms, Collection, Component, Config, Document, Editor, EditorComponents, EntityConfig, Field,
    FieldBuilder, Global, IdType, JsonField, JsonSchema, JsonSchemas, Memory, Result,
    RichTextEditor, ValidateArgs, Validity, Value, array, document, group, json, rich_text, start,
    text,
};
use cargohold_app::check_input;

struct Lexical;

#[async_trait::async_trait]
impl RichTextEditor for Lexical {
    fn name(&self) -> &str {
        "lexical"
    }

    fn components(&self) -> EditorComponents {
        EditorComponents {
            cell: Component::Disabled,
            diff: None,
            field: Component::Disabled,
        }
    }

    fn json_schema(
        &self,
        schemas: &mut dyn JsonSchemas,
        _: &Field,
        is_required: bool,
    ) -> Result<Value> {
        let node = json!({
            "type": "object",
            "properties": { "type": { "type": "string" }, "text": { "type": "string" } },
            "required": ["type"],
        });
        schemas.definitions().insert("LexicalNodes".into(), node);
        let kind = if is_required {
            json!("object")
        } else {
            json!(["object", "null"])
        };
        Ok(json!({
            "type": kind,
            "additionalProperties": false,
            "properties": {
                "root": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "children": {
                            "type": "array",
                            "items": { "$ref": "#/$defs/LexicalNodes" },
                        },
                        "type": { "type": "string", "const": "root" },
                    },
                    "required": ["children", "type"],
                },
            },
            "required": ["root"],
        }))
    }

    async fn validate(&self, _: ValidateArgs) -> Result<Validity> {
        Ok(Validity::Valid)
    }
}

fn typed(name: &str, schema: Value) -> FieldBuilder<JsonField> {
    let uri = format!("a://{name}.json");
    json(name).json_schema(JsonSchema {
        file_match: vec![uri.clone()],
        schema: Some(schema),
        uri,
    })
}

fn fields() -> Vec<Field> {
    let count = json!({ "type": "object", "properties": { "count": { "type": "number" } } });
    let coordinates = json!({
        "type": "array",
        "items": [
            { "type": "number", "maximum": 180, "minimum": -180 },
            { "type": "number", "maximum": 90, "minimum": -90 },
        ],
        "maxItems": 2,
        "minItems": 2,
    });
    let nullable = json!({ "anyOf": [coordinates.clone(), { "type": "null" }] });
    let location = json!({
        "anyOf": [
            { "type": "object", "properties": { "coords": coordinates.clone() } },
            { "type": "null" },
        ],
    });
    let exclusive = json!({ "oneOf": [{ "type": ["object", "null"] }, { "type": "null" }] });
    let settings = |name| typed(name, count.clone()).interface_name("Settings");
    vec![
        array("rows").field(text("label").required()).into(),
        typed("metadata", count.clone()).into(),
        typed("coordinates", coordinates).into(),
        typed("nullableCoordinates", nullable).into(),
        typed("location", location).into(),
        typed("exclusive", exclusive).into(),
        settings("settings").into(),
        settings("requiredSettings").required().into(),
        rich_text("content").into(),
        rich_text("requiredContent").required().into(),
    ]
}

fn entities() -> (Cms, [EntityConfig; 2]) {
    let meta = group("meta")
        .interface_name("InputMeta")
        .field(typed("details", json!({ "type": "object" })));
    let config = Config::new("secret", Memory)
        .editor(Editor::from(Lexical))
        .collection(Collection::new("items").fields(fields()).field(meta))
        .global(Global::new("item").fields(fields()));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let cms = runtime.block_on(start(config)).unwrap();
    let collection = EntityConfig::Collection(cms.collection("items").unwrap().clone());
    let global = EntityConfig::Global(cms.global("item").unwrap().clone());
    (cms, [collection, global])
}

fn content(text: &str) -> Value {
    let children = json!([{ "type": "text", "text": text }]);
    json!({ "root": { "type": "root", "children": children } })
}

fn with(field: &str, value: Value) -> Document {
    let mut data = document! {
        "requiredContent": content("Required content"),
        "requiredSettings": { "count": 1 },
    };
    data.insert(field.into(), value);
    data
}

fn wrong_paths(cms: &Cms, entity: &EntityConfig, data: &Document) -> Vec<String> {
    let i18n = cms.request(Default::default()).i18n.clone();
    match check_input(&cms.config, IdType::Number, &i18n, entity, false, data) {
        Ok(()) => Vec::new(),
        Err(error) => {
            assert_eq!(error.name, "ValidationError");
            let errors = json!(error.data)["errors"].clone();
            let errors = errors.as_array().unwrap().iter();
            errors
                .map(|error| error["path"].as_str().unwrap().into())
                .collect()
        }
    }
}

#[test]
fn input_that_fits_the_schema_is_accepted() {
    let (cms, entities) = entities();
    let filled = json!({
        "content": content("Optional content"),
        "exclusive": {},
        "metadata": { "count": 2 },
        "rows": [{ "label": "Category" }],
        "settings": { "count": 3 },
    });
    let mut accepted = vec![with("rows", Value::Null)];
    accepted[0].extend(filled.as_object().unwrap().clone());
    let values = [
        ("coordinates", json!([10, 20])),
        ("coordinates", json!({ "latitude": 20, "longitude": 10 })),
        ("nullableCoordinates", json!([180, -90])),
        (
            "nullableCoordinates",
            json!({ "latitude": -90, "longitude": 180 }),
        ),
        ("location", json!({ "coords": [10, 20] })),
        (
            "location",
            json!({ "coords": { "latitude": 20, "longitude": 10 } }),
        ),
    ];
    accepted.extend(values.map(|(field, value)| with(field, value)));
    let optional = [
        "rows",
        "metadata",
        "settings",
        "content",
        "coordinates",
        "nullableCoordinates",
        "location",
        "exclusive",
    ];
    accepted.extend(optional.map(|field| with(field, Value::Null)));
    for entity in &entities {
        for data in &accepted {
            assert_eq!(wrong_paths(&cms, entity, data), [""; 0], "{data:?}");
        }
    }
}

#[test]
fn input_that_does_not_fit_the_schema_is_refused() {
    let (cms, entities) = entities();
    let refused = [
        ("rows", json!([{ "label": 42 }])),
        ("metadata", json!({ "count": "invalid" })),
        (
            "coordinates",
            json!({ "latitude": 20, "longitude": "invalid" }),
        ),
        ("coordinates", json!([10, "invalid"])),
        ("nullableCoordinates", json!([10])),
        ("nullableCoordinates", json!([10, 91])),
        (
            "nullableCoordinates",
            json!({ "latitude": 91, "longitude": 10 }),
        ),
        ("coordinates", json!({ "latitude": 20, "longitude": -181 })),
        (
            "location",
            json!({ "coords": { "latitude": 91, "longitude": 10 } }),
        ),
        ("location", json!({ "coords": [10, "invalid"] })),
        ("exclusive", json!(42)),
        ("settings", json!({ "count": "invalid" })),
        ("content", json!({ "root": { "children": "invalid" } })),
        ("requiredSettings", Value::Null),
        ("requiredContent", Value::Null),
    ];
    for entity in &entities {
        for (field, value) in &refused {
            let paths = wrong_paths(&cms, entity, &with(field, value.clone()));
            let place = format!("data.{field}");
            assert!(!paths.is_empty(), "{field}: {value}");
            assert!(
                paths.iter().all(|path| path.starts_with(&place)),
                "{paths:?}"
            );
        }
        let missing = wrong_paths(&cms, entity, &Document::new());
        assert_eq!(missing, ["data.requiredSettings", "data.requiredContent"]);
    }
}
