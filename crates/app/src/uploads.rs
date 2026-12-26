use cargohold_contracts::{
    AdminThumbnail, DisabledIn, Document, DocumentExt, Field, FieldAdmin, FieldHookArgs,
    FieldHookOutput, FieldOperation, ImageSize, JsonSchema, Req, SyncFunction, Upload,
    ValidateArgs, Validity, Value, checkbox, group, json, number, text,
};

use crate::{base_fields::translated, fields::disabled_in_bulk_edit};

fn read_only() -> FieldAdmin {
    FieldAdmin::new().hidden(true).read_only(true)
}

fn internal() -> FieldAdmin {
    read_only().disabled(true)
}

fn encode(name: &str) -> String {
    let mut encoded = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn origin(url: &str) -> &str {
    let start = url.find("://").map_or(0, |index| index + 3);
    url[start..]
        .find('/')
        .map_or(url, |index| &url[..start + index])
}

struct FileUrl<'a> {
    collection: &'a str,
    filename: Option<&'a str>,
    is_original: bool,
    is_relative: bool,
    value: Option<&'a str>,
}

impl FileUrl<'_> {
    fn build(self, req: &Req) -> Value {
        let config = &req.cms.config;
        let server = config.server_url.as_str();
        if let Some(value) = self.value.filter(|value| !value.is_empty())
            && !value.starts_with('/')
            && (server.is_empty() || !value.starts_with(server))
        {
            return value.into();
        }
        let Some(filename) = self.filename.filter(|name| !name.is_empty()) else {
            return Value::Null;
        };
        let api = Some(config.routes.api.as_str()).filter(|route| *route != "/");
        let path = format!(
            "{}/{}/file/{}{}",
            api.unwrap_or_default(),
            self.collection,
            encode(filename),
            if self.is_original {
                "?original=true"
            } else {
                ""
            }
        );
        if self.is_relative || server.is_empty() {
            path.into()
        } else {
            format!("{}{path}", origin(server)).into()
        }
    }
}

fn is_original_needed(doc: Option<&Document>) -> bool {
    let Some(doc) = doc else {
        return false;
    };
    let name = doc.at("original.filename").and_then(Value::as_str);
    let key = |path: &str| doc.at(path).filter(|key| !key.is_null());
    name.is_some_and(|name| !name.is_empty())
        && name == doc.text("filename")
        && (doc.get("_stored") == Some(&false.into())
            || key("original._objectKey") != key("_objectKey"))
}

fn url_field(parent: &str, is_original: bool) -> Field {
    let hook = |is_relative: bool| {
        let path = match parent {
            "" => "filename".to_owned(),
            parent => format!("{parent}.filename"),
        };
        move |args: FieldHookArgs| {
            let data = args.data.as_deref();
            let stored = args.original_doc.as_deref();
            let name = |doc: Option<&Document>| {
                let name = doc?.at(&path)?.as_str()?;
                (!name.is_empty()).then(|| name.to_owned())
            };
            let filename = name(data).or_else(|| name(stored));
            FieldHookOutput::value(
                FileUrl {
                    collection: args.entity.slug(),
                    filename: filename.as_deref(),
                    is_original: is_original && is_original_needed(data.or(stored)),
                    is_relative,
                    value: args.value.as_ref().and_then(Value::as_str),
                }
                .build(&args.req),
            )
        }
    };
    text("url")
        .admin(read_only())
        .label("URL")
        .after_read(hook(false))
        .before_change(hook(true))
        .into()
}

fn thumbnail_field(thumbnail: Option<AdminThumbnail>) -> Field {
    text("thumbnailURL")
        .admin(read_only())
        .label("Thumbnail URL")
        .after_read(move |args: FieldHookArgs| {
            let doc = args.original_doc.as_deref().cloned().unwrap_or_default();
            let variant = match &thumbnail {
                Some(AdminThumbnail::Function(function)) => {
                    let url: &SyncFunction<Document, Option<String>> = function;
                    return FieldHookOutput::value(url.call(doc));
                }
                Some(AdminThumbnail::Variant(name)) => doc
                    .at(&format!("variants.{name}"))
                    .and_then(Value::as_object),
                None => None,
            };
            FieldHookOutput::value(
                FileUrl {
                    collection: args.entity.slug(),
                    filename: variant.and_then(|variant| variant.text("filename")),
                    is_original: false,
                    is_relative: false,
                    value: variant.and_then(|variant| variant.text("url")),
                }
                .build(&args.req),
            )
        })
        .into()
}

fn filename_field() -> Field {
    text("filename")
        .admin(read_only().disabled(disabled_in_bulk_edit()))
        .index()
        .label(translated("upload:fileName"))
        .validate(|args: ValidateArgs| {
            let name = args.value.as_ref().and_then(Value::as_str).unwrap_or("");
            let name = name.replace('\\', "/");
            let has_drive = name.as_bytes().get(1) == Some(&b':')
                && name.as_bytes().get(2) == Some(&b'/')
                && name.as_bytes()[0].is_ascii_alphabetic();
            if name.starts_with('/') || has_drive || name.split('/').any(|part| part == "..") {
                return Validity::Invalid("Invalid filename".into());
            }
            Validity::Valid
        })
        .into()
}

fn mime_type_field(allowed: Vec<String>) -> Field {
    let field = text("mimeType").admin(read_only()).label("MIME Type");
    if allowed.is_empty() {
        return field.into();
    }
    field
        .validate(move |args: ValidateArgs| {
            if args.sibling_data.text("filename").is_none_or(str::is_empty) {
                return Validity::Valid;
            }
            let value = args.value.as_ref().and_then(Value::as_str).unwrap_or("");
            if value.is_empty() {
                return Validity::Invalid("Invalid file type".into());
            }
            let is_allowed = allowed
                .iter()
                .any(|allowed| value.starts_with(&allowed.replace('*', "")));
            if is_allowed {
                Validity::Valid
            } else {
                Validity::Invalid(format!("Invalid file type: '{value}'"))
            }
        })
        .into()
}

fn size_field(name: &str, label: &'static str) -> Field {
    number(name)
        .admin(read_only())
        .label(translated(label))
        .into()
}

fn stored_field() -> Field {
    checkbox("_stored").admin(internal()).into()
}

fn internal_text(name: &str) -> Field {
    text(name).admin(internal()).into()
}

fn transforms_field(schema: &Value) -> Field {
    let mut field: Field = json("_transforms")
        .interface_name("UploadTransforms")
        .json_schema(JsonSchema {
            file_match: vec!["payload://upload-transforms".into()],
            schema: Some(cargohold_contracts::json!({ "anyOf": [schema, { "type": "null" }] })),
            uri: "payload://upload-transforms".into(),
        })
        .label("Transforms")
        .validate(cargohold_files::validate_transforms)
        .before_change(|args: FieldHookArgs| {
            let is_empty = match &args.value {
                None => args.operation == Some(FieldOperation::Create),
                Some(Value::Object(transforms)) => transforms.is_empty(),
                Some(_) => false,
            };
            FieldHookOutput {
                value: if is_empty {
                    Some(Value::Null)
                } else {
                    args.value
                },
                ..FieldHookOutput::default()
            }
        })
        .into();
    field.admin.disabled = true.into();
    field
}

fn variant_field(size: &ImageSize) -> Field {
    let is_disabled = |name: &str| {
        let own = size.admin.get("disabled").and_then(|own| own.get(name));
        Some(own == Some(&true.into()))
    };
    let disabled = DisabledIn {
        column: is_disabled("column"),
        filter: is_disabled("filter"),
        group_by: is_disabled("groupBy"),
        ..DisabledIn::default()
    };
    let mut variant = group(size.name.as_str())
        .label(size.name.as_str())
        .admin(FieldAdmin::new().hidden(true).disabled(disabled.clone()));
    for mut field in [
        url_field(&format!("variants.{}", size.name), false),
        size_field("width", "upload:width"),
        size_field("height", "upload:height"),
        mime_type_field(Vec::new()),
        size_field("filesize", "upload:fileSize"),
        filename_field(),
    ] {
        field.admin.disabled = disabled.clone().into();
        variant = variant.field(field);
    }
    variant
        .field(internal_text("prefix"))
        .field(internal_text("_objectKey"))
        .field(stored_field())
        .into()
}

pub(crate) fn base_fields(upload: &Upload, transforms: &Value) -> Vec<Field> {
    let mut filename = filename_field();
    filename.unique = upload.filename_compound_index.is_empty();
    let sizes = || {
        [
            mime_type_field(upload.mime_types.clone()),
            size_field("filesize", "upload:fileSize"),
            size_field("width", "upload:width"),
            size_field("height", "upload:height"),
        ]
    };
    let mut original = group("original")
        .admin(read_only())
        .field(filename_field())
        .field(url_field("original", true));
    for field in sizes() {
        original = original.field(field);
    }
    let mut fields = vec![
        url_field("", false),
        thumbnail_field(upload.admin_thumbnail.clone()),
        filename,
    ];
    fields.extend(sizes());
    fields.push(stored_field());
    fields.push(transforms_field(transforms));
    fields.push(
        original
            .field(internal_text("prefix"))
            .field(internal_text("_objectKey"))
            .field(stored_field())
            .into(),
    );
    if upload.focal_point != Some(false)
        || !upload.variants.is_empty()
        || upload.has_image_adjustments == Some(true)
    {
        for name in ["focalX", "focalY"] {
            let disabled = DisabledIn {
                column: Some(true),
                filter: Some(true),
                group_by: Some(true),
                ..DisabledIn::default()
            };
            let admin = FieldAdmin::new().hidden(true).disabled(disabled);
            fields.push(number(name).admin(admin).into());
        }
    }
    if !upload.variants.is_empty() {
        let mut variants = group("variants")
            .admin(FieldAdmin::new().hidden(true))
            .label(translated("upload:sizes"));
        for size in &upload.variants {
            variants = variants.field(variant_field(size));
        }
        fields.push(variants.into());
    }
    fields
}
