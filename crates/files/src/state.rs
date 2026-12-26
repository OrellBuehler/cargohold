use std::sync::Arc;

use cargohold_contracts::{
    Document, Entity, Error, FieldError, PathSegment, Req, Result, TransformValidateArgs,
    UploadTransformer, ValidateArgs, Validity, Value, json,
};
use cargohold_fields::check_schema;

use crate::edits::size_of;

pub type Problem = (String, String);

pub const BUILT_IN: &[&str] = &[
    "clip",
    "crop",
    "encoding",
    "flip",
    "focalPoint",
    "metadataPolicy",
    "pageRange",
    "posterFrame",
    "resize",
    "rotate",
];

pub fn is_claim_required(key: &str) -> bool {
    key != "focalPoint" && BUILT_IN.contains(&key)
}

pub fn path_of(key: Option<&str>) -> String {
    match key {
        Some(key) => format!("_transforms.{key}"),
        None => "_transforms".into(),
    }
}

pub fn invalid(req: &Req, collection: &str, problems: impl IntoIterator<Item = Problem>) -> Error {
    let errors = problems.into_iter().map(|(path, message)| FieldError {
        label: None,
        locale: None,
        message,
        path,
        table_name: None,
    });
    let collection = Some(Entity::Collection(collection));
    Error::validation(&req.i18n, collection, None, errors.collect())
}

pub fn invalid_field(req: &Req, collection: &str, message: String) -> Error {
    let error = FieldError {
        label: Some("Transforms".into()),
        locale: None,
        message,
        path: path_of(None),
        table_name: None,
    };
    let collection = Some(Entity::Collection(collection));
    Error::validation(&req.i18n, collection, None, vec![error])
}

pub fn is_same(left: Option<&Value>, right: Option<&Value>) -> bool {
    match (left, right) {
        (Some(Value::Number(left)), Some(Value::Number(right))) => left.as_f64() == right.as_f64(),
        (Some(Value::Array(left)), Some(Value::Array(right))) => {
            let mut pairs = left.iter().zip(right);
            left.len() == right.len() && pairs.all(|(left, right)| is_same(Some(left), Some(right)))
        }
        (Some(Value::Object(left)), Some(Value::Object(right))) => {
            left.len() == right.len()
                && left
                    .iter()
                    .all(|(key, left)| is_same(Some(left), right.get(key)))
        }
        (left, right) => left == right,
    }
}

pub fn changed_keys(next: &Value, previous: &Value) -> Vec<String> {
    let (next, previous) = (next.as_object(), previous.as_object());
    let get =
        |object: Option<&Document>, key: &str| object.and_then(|object| object.get(key).cloned());
    let mut keys: Vec<&String> = next.into_iter().flat_map(Document::keys).collect();
    for key in previous.into_iter().flat_map(Document::keys) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys.into_iter()
        .filter(|key| !is_same(get(previous, key).as_ref(), get(next, key).as_ref()))
        .cloned()
        .collect()
}

pub fn transform_schema(transformers: &[UploadTransformer]) -> Value {
    let position = || json!({ "type": "integer", "minimum": 0 });
    let size = || json!({ "type": "integer", "minimum": 1 });
    let percentage = || json!({ "type": "number", "maximum": 100, "minimum": 0 });
    let strict = |description: &str, properties: Value, required: &[&str]| {
        let mut schema = json!({
            "type": "object",
            "additionalProperties": false,
            "description": description,
            "properties": properties,
        });
        if !required.is_empty() {
            schema["required"] = json!(required);
        }
        schema
    };
    let mut schema = json!({
        "type": "object",
        "additionalProperties": true,
        "properties": {
            "clip": strict(
                "Time range on the original, in milliseconds. Start inclusive, end exclusive.",
                json!({ "endMs": size(), "startMs": position() }),
                &["startMs", "endMs"],
            ),
            "crop": strict(
                "Rectangle in original-file pixels, applied before resize and encoding.",
                json!({ "height": size(), "width": size(), "x": position(), "y": position() }),
                &["x", "y", "width", "height"],
            ),
            "encoding": {
                "type": "object",
                "description": "Encoding settings for the output format. Does not select the format.",
            },
            "flip": strict(
                "Mirror the image on one or both axes.",
                json!({ "horizontal": { "type": "boolean" }, "vertical": { "type": "boolean" } }),
                &[],
            ),
            "focalPoint": strict(
                "Preferred point as percentages of the original, from 0 to 100.",
                json!({ "x": percentage(), "y": percentage() }),
                &["x", "y"],
            ),
            "metadataPolicy": strict(
                "Keep or remove metadata embedded in the output file.",
                json!({ "mode": { "type": "string", "enum": ["preserve", "strip"] } }),
                &["mode"],
            ),
            "pageRange": strict(
                "One-based, inclusive page range on the original document.",
                json!({ "endPage": size(), "startPage": size() }),
                &["startPage", "endPage"],
            ),
            "posterFrame": strict(
                "Video frame to use as the poster, in milliseconds on the original.",
                json!({ "timestampMs": position() }),
                &["timestampMs"],
            ),
            "resize": strict(
                "Target size for visual media.",
                json!({
                    "fit": { "type": "string", "enum": ["contain", "cover", "fill", "inside", "outside"] },
                    "height": size(),
                    "width": size(),
                    "withoutEnlargement": { "type": "boolean" },
                }),
                &[],
            ),
            "rotate": strict(
                "Clockwise rotation in degrees.",
                json!({ "angle": { "type": "number" } }),
                &["angle"],
            ),
        },
    });
    let definitions = transformers
        .iter()
        .flat_map(|one| &one.transform_definitions);
    for definition in definitions {
        schema["properties"][&definition.key] = definition.schema.clone();
    }
    schema
}

pub fn number_problem(value: &Value) -> Option<Problem> {
    fn find(value: &Value) -> Option<Vec<String>> {
        let (key, mut path) = match value {
            Value::Array(items) => {
                let mut items = items.iter().enumerate();
                items.find_map(|(index, item)| Some((index.to_string(), find(item)?)))?
            }
            Value::Object(object) if object.len() == 1 && object.contains_key("$number") => {
                return Some(Vec::new());
            }
            Value::Object(object) => {
                let mut items = object.iter();
                items.find_map(|(key, item)| Some((key.clone(), find(item)?)))?
            }
            _ => return None,
        };
        path.insert(0, key);
        Some(path)
    }
    let path = find(value)?;
    let message = format!("{}: must be a finite number", path.join("."));
    Some((path_of(path.first().map(String::as_str)), message))
}

pub fn problem(
    transformers: &[UploadTransformer],
    value: &Value,
    original: Option<(f64, f64)>,
) -> Result<Option<Problem>> {
    if value.is_null() {
        return Ok(None);
    }
    let checked = check_schema(&transform_schema(transformers), Some(value))?;
    if let Some(first) = checked.issues.first() {
        let messages: Vec<_> = checked.issues.iter().map(ToString::to_string).collect();
        let key = first.path.first().map(PathSegment::to_string);
        return Ok(Some((path_of(key.as_deref()), messages.join(", "))));
    }
    let side = |name: &str| value.get("crop")?.get(name)?.as_f64();
    let crop = (side("x"), side("width"), side("y"), side("height"));
    if let (Some((width, height)), (Some(x), Some(wide), Some(y), Some(high))) = (original, crop)
        && (x + wide > width || y + high > height)
    {
        let message = format!("crop: must fit inside the original ({width} x {height})");
        return Ok(Some((path_of(Some("crop")), message)));
    }
    Ok(None)
}

pub fn validate_transforms(args: ValidateArgs) -> Result<Validity> {
    let value = args.value.as_ref();
    let transformers = &args.req.cms.config.upload.transformers;
    let (Some(value), false) = (value, is_same(value, args.previous_value.as_ref())) else {
        return Ok(Validity::Valid);
    };
    let original = args.data.get("original").and_then(Value::as_object);
    let problem = problem(transformers, value, original.and_then(size_of))?;
    Ok(problem.map_or(Validity::Valid, |(_, message)| Validity::Invalid(message)))
}

pub struct Checked<'a> {
    pub req: &'a Req,
    pub collection: &'a str,
    pub doc: Arc<Document>,
    pub original_doc: Arc<Document>,
}

impl Checked<'_> {
    pub async fn check_definitions(&self, keys: Option<&[String]>) -> Result<()> {
        let Some(Value::Object(transforms)) = self.doc.get("_transforms") else {
            return Ok(());
        };
        let transformers = &self.req.cms.config.upload.transformers;
        let definitions = transformers
            .iter()
            .flat_map(|one| &one.transform_definitions);
        for definition in definitions {
            let is_checked = keys.is_none_or(|keys| keys.contains(&definition.key));
            let (Some(validate), Some(value)) =
                (&definition.validate, transforms.get(&definition.key))
            else {
                continue;
            };
            if !is_checked {
                continue;
            }
            let args = TransformValidateArgs {
                req: self.req.clone(),
                collection_slug: self.collection.into(),
                doc: self.doc.clone(),
                original_doc: self.original_doc.clone(),
                transforms: Arc::new(transforms.clone()),
                value: value.clone(),
            };
            if let Validity::Invalid(message) = validate.call(args).await? {
                let problem = (path_of(Some(&definition.key)), message);
                return Err(invalid(self.req, self.collection, [problem]));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transforms_are_checked_like_payload() {
        let check = |value: Value| {
            let found = problem(&[], &value, Some((100.0, 50.0))).unwrap();
            found.unwrap_or_default()
        };
        let none = Problem::default();
        assert_eq!(check(json!(null)), none);
        assert_eq!(
            check(json!({ "own": 1, "focalPoint": { "x": 1.5, "y": 2 } })),
            none
        );
        assert_eq!(
            check(json!({ "crop": { "x": 0, "y": 0, "width": 0, "height": 10 } })),
            (
                "_transforms.crop".into(),
                "crop.width: Too small: expected number to be >=1".into()
            )
        );
        assert_eq!(
            check(json!({ "crop": { "x": 1, "y": 0, "width": 100, "height": 10 } })),
            (
                "_transforms.crop".into(),
                "crop: must fit inside the original (100 x 50)".into()
            )
        );
        assert_eq!(
            check(json!("a")),
            (
                "_transforms".into(),
                "Invalid input: expected object, received string".into()
            )
        );
        assert_eq!(
            number_problem(&json!({ "a": [1, { "$number": "NaN" }] })),
            Some((
                "_transforms.a".into(),
                "a.1: must be a finite number".into()
            ))
        );
    }

    #[test]
    fn changes_are_found_by_key() {
        let next = json!({ "a": 1, "b": 2.0, "c": 3 });
        assert_eq!(
            changed_keys(&next, &json!({ "a": 1.0, "b": 3, "d": 1 })),
            ["b", "c", "d"]
        );
        assert!(changed_keys(&Value::Null, &json!({})).is_empty());
    }
}
