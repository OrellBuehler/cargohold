use cargohold::{
    CanTransformArgs, Result, TransformDefinition, TransformFileArgs, TransformOperation,
    TransformPlan, TransformPurpose, TransformRequestArgs, TransformValidateArgs, TransformedFile,
    TransformedRequest, UploadTransformer, Validity, Value, json,
};

use crate::apps::upload_transformers::transformers::{answer, param};

fn keys(stages: &Value, name: &str) -> Option<Vec<String>> {
    serde_json::from_value(stages.get(name)?.clone()).ok()
}

fn can_transform(args: CanTransformArgs) -> TransformPlan {
    let stages = args.req.context.get("contractStages");
    if args.operation == TransformOperation::Request {
        let is_default = args.purpose == Some(TransformPurpose::PersistedDefault);
        let claims = stages.and_then(|stages| keys(&stages, "requestClaims"));
        if let Some(claims) = claims.filter(|_| is_default) {
            return TransformPlan {
                can_transform: true,
                handled_transform_keys: claims,
                options: Some(json!({})),
            };
        }
        let purpose = match is_default {
            true => "persisted-default",
            false => "request-override",
        };
        return TransformPlan {
            can_transform: param(&args.req, "contract").is_some(),
            options: Some(json!({ "purpose": purpose })),
            ..TransformPlan::default()
        };
    }
    let Some(stages) = stages else {
        return false.into();
    };
    let mut claims = keys(&stages, "handledTransformKeys").unwrap_or_default();
    if args.variant_name.is_some() {
        claims.extend(keys(&stages, "variantClaims").unwrap_or_default());
    }
    TransformPlan {
        can_transform: true,
        handled_transform_keys: claims,
        options: Some(json!({ "stage": "first" })),
    }
}

async fn handle_request(args: TransformRequestArgs) -> Result<TransformedRequest> {
    let purpose = args
        .options
        .as_ref()
        .and_then(|options| options.get("purpose"));
    if purpose.is_some_and(|purpose| purpose == "persisted-default") {
        return Ok(answer(args.source_file.call(()).await?, false));
    }
    Ok(TransformedRequest::default())
}

fn validate(args: TransformValidateArgs) -> Validity {
    match args.value["text"].as_str() {
        Some("forbidden") => "watermark: this text is not allowed".into(),
        _ => Validity::Valid,
    }
}

pub fn transformer() -> UploadTransformer {
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "description": "Text drawn over the file.",
        "properties": {
            "opacity": { "type": "number", "maximum": 1, "minimum": 0 },
            "text": { "type": "string", "minLength": 1 },
        },
        "required": ["text"],
    });
    UploadTransformer::new("contract-first")
        .can_transform(can_transform)
        .handle_request(handle_request)
        .mime_types(["text/markdown", "image/*"])
        .transform_definitions([TransformDefinition::new("watermark", schema).validate(validate)])
        .transform_file(|_: TransformFileArgs| TransformedFile::default())
}
