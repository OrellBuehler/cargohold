use cargohold_contracts::{Config, Document, Error, Result, UploadTransformer, Value, document};
use cargohold_fields::check_schema;
use indexmap::IndexMap;

use crate::{mime::is_pattern, state::BUILT_IN};

pub async fn init_transformers(mut config: Config) -> Result<Config> {
    let transformers = config.settings.upload.transformers.clone();
    if transformers.is_empty() {
        return Ok(config);
    }
    validate(&transformers)?;
    for transformer in &transformers {
        if let Some(init) = &transformer.init {
            config = init.call(config).await?;
        }
    }
    validate(&config.settings.upload.transformers)?;
    Ok(config)
}

fn validate(transformers: &[UploadTransformer]) -> Result<()> {
    let mut errors = Vec::new();
    let mut slugs: IndexMap<&str, usize> = IndexMap::new();
    let mut keys: IndexMap<&str, Vec<String>> = IndexMap::new();
    for (index, transformer) in transformers.iter().enumerate() {
        let label = format!("upload.transformers[{index}]");
        let slug = transformer.slug.as_str();
        if slug.trim().is_empty() {
            errors.push(format!("{label} must have a non-empty `slug`."));
        } else {
            *slugs.entry(slug).or_default() += 1;
        }
        let name = match slug {
            "" => label,
            slug => format!("\"{slug}\""),
        };
        if transformer.mime_types.is_empty() {
            errors.push(format!(
                "Transformer {name} must declare at least one MIME type in `mimeTypes`."
            ));
        }
        let patterns = transformer.mime_types.iter();
        errors.extend(patterns.filter(|pattern| !is_pattern(pattern)).map(|pattern| {
            format!(
                "Transformer {name} has an invalid MIME type pattern: \"{pattern}\". Use an exact value \
                 (e.g. \"image/png\"), a category wildcard (e.g. \"image/*\"), or \"*/*\"."
            )
        }));
        for definition in &transformer.transform_definitions {
            let key = definition.key.as_str();
            if key.trim().is_empty() {
                errors.push(format!(
                    "Transformer {name} has a transform definition without a `key`."
                ));
                continue;
            }
            if BUILT_IN.contains(&key) {
                errors.push(format!(
                    "Transformer {name} defines \"{key}\", which is a built-in _transforms key. Choose \
                     another key."
                ));
            }
            keys.entry(key).or_default().push(name.clone());
            if let Some(problem) = schema_problem(key, &definition.schema) {
                errors.push(format!(
                    "Transformer {name}'s definition of \"{key}\" has an invalid schema: {problem}"
                ));
            }
        }
    }
    let keys = keys.iter().filter(|(_, owners)| owners.len() > 1);
    errors.extend(keys.map(|(key, owners)| {
        format!(
            "The _transforms key \"{key}\" is defined by more than one transformer: {}. Only one \
             transformer can define a key.",
            owners.join(", ")
        )
    }));
    let slugs = slugs.iter().filter(|(_, count)| **count > 1);
    errors.extend(slugs.map(|(slug, count)| {
        format!(
            "Duplicate upload transformer slug: \"{slug}\" is used {count} times. Every transformer must \
             have a unique `slug`."
        )
    }));
    if errors.is_empty() {
        return Ok(());
    }
    Err(Error::internal(format!(
        "Invalid `upload.transformers` configuration:\n{}",
        errors.join("\n")
    )))
}

fn schema_problem(key: &str, schema: &Value) -> Option<String> {
    if !schema.is_object() {
        return Some("it must be a JSON Schema object".into());
    }
    let properties = Document::from_iter([(key.to_owned(), schema.clone())]);
    let schema = document! { "type": "object", "properties": properties };
    let checked = check_schema(&schema.into(), None);
    checked.err().map(|error| error.message.clone())
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::{TransformDefinition, json};

    use super::*;

    #[test]
    fn mistakes_are_listed() {
        let message = |transformers: &[UploadTransformer]| {
            let error = validate(transformers).err();
            error.map(|error| error.message.clone()).unwrap_or_default()
        };
        let good = UploadTransformer::new("a").mime_types(["image/*"]);
        assert_eq!(message(std::slice::from_ref(&good)), "");
        let own = |key: &str, schema: Value| {
            let definition = TransformDefinition::new(key, schema);
            good.clone().transform_definitions([definition])
        };
        assert_eq!(
            message(&[
                own("crop", json!({})),
                own("tint", json!({ "$ref": "#/$defs/a" }))
            ]),
            "Invalid `upload.transformers` configuration:\n\
             Transformer \"a\" defines \"crop\", which is a built-in _transforms key. Choose another key.\n\
             Transformer \"a\"'s definition of \"tint\" has an invalid schema: Reference not found: \
             #/$defs/a\n\
             Duplicate upload transformer slug: \"a\" is used 2 times. Every transformer must have a unique \
             `slug`."
        );
        assert_eq!(
            message(&[UploadTransformer::new("").mime_types(["png"])]),
            "Invalid `upload.transformers` configuration:\n\
             upload.transformers[0] must have a non-empty `slug`.\n\
             Transformer upload.transformers[0] has an invalid MIME type pattern: \"png\". Use an exact value \
             (e.g. \"image/png\"), a category wildcard (e.g. \"image/*\"), or \"*/*\"."
        );
    }
}
