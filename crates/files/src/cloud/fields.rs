use std::sync::Arc;

use cargohold_contracts::{
    DisabledIn, DocumentExt, Field, FieldAdmin, FieldHook, FieldHookArgs, FieldHookOutput,
    FieldKind, FileRole, Function, ImageSize, Result, Upload, Value, group, text,
};
use percent_encoding::percent_decode_str;

use super::{CloudCollection, CloudFolder, Location, folder::object_folder};
use crate::{
    names::encode,
    prefix::is_supplied,
    stored::{entry_at, is_built_on_request},
};

fn hidden() -> FieldAdmin {
    FieldAdmin::new().hidden(true).read_only(true)
}

fn internal(name: &str) -> Field {
    let disabled = DisabledIn {
        bulk_edit: Some(true),
        column: Some(true),
        filter: Some(true),
        group_by: Some(true),
        ..DisabledIn::default()
    };
    text(name).admin(hidden().disabled(disabled)).into()
}

fn url_field() -> Field {
    text("url").label("URL").admin(hidden()).into()
}

fn take(fields: &mut Vec<Field>, name: &str) -> Option<Field> {
    let position = fields.iter().position(|field| field.name() == Some(name))?;
    Some(fields.remove(position))
}

fn with_defaults(own: Option<Field>, base: Field) -> Field {
    let Some(mut own) = own else {
        return base;
    };
    own.label = own.label.take().or_else(|| base.label.clone());
    if own.admin.is_default() {
        own.admin = base.admin.clone();
    }
    own
}

fn before(field: &mut Field, location: &Location, role: &Role) {
    let hooks = std::mem::take(&mut field.hooks);
    let (read, change) = (location.clone(), location.clone());
    let (read_role, change_role) = (role.clone(), role.clone());
    field.hooks.after_read = vec![Function::new(move |args| {
        let (location, role) = (read.clone(), read_role.clone());
        async move { url_when_read(&location, &role, args).await }
    })];
    field.hooks.before_change = vec![Function::new(move |args| {
        let (location, role) = (change.clone(), change_role.clone());
        async move { url_when_changed(&location, &role, args).await }
    })];
    field.hooks.after_read.extend(hooks.after_read);
    field.hooks.before_change.extend(hooks.before_change);
}

#[derive(Clone)]
struct Role {
    role: FileRole,
    variant: Option<ImageSize>,
}

impl Role {
    fn new(role: FileRole) -> Self {
        Self {
            role,
            variant: None,
        }
    }

    fn of(variant: &ImageSize) -> Self {
        Self {
            role: FileRole::Variant(variant.name.clone()),
            variant: Some(variant.clone()),
        }
    }
}

async fn url_when_read(
    location: &Location,
    role: &Role,
    args: FieldHookArgs,
) -> Result<FieldHookOutput> {
    let unchanged = Ok(FieldHookOutput::default());
    let Some(doc) = &args.data else {
        return unchanged;
    };
    let Some(entry) = entry_at(doc, &role.role) else {
        return unchanged;
    };
    let Some(filename) = entry.text("filename").filter(|name| !name.is_empty()) else {
        return unchanged;
    };
    let original = doc.at("original.filename").and_then(Value::as_str);
    let is_legacy = role.variant.is_some() && original.is_none_or(str::is_empty);
    let get = |name: &str| {
        let shared = doc.text(name).filter(|_| is_legacy);
        entry.text(name).or(shared)
    };
    if !is_built_on_request(entry) {
        let folder = object_folder(get("_objectKey"), get("prefix"));
        let variant = role.variant.clone();
        if let Some(url) = location.url(doc, filename, folder, variant).await? {
            return Ok(FieldHookOutput::value(url));
        }
    }
    let url = args.value.as_ref().and_then(Value::as_str);
    let url = url.filter(|url| !url.is_empty());
    let prefix = get("prefix").filter(|prefix| !prefix.is_empty());
    Ok(match url.zip(prefix) {
        Some((url, prefix)) => FieldHookOutput::value(with_prefix(url, prefix)),
        None => FieldHookOutput::default(),
    })
}

pub(super) fn with_prefix(url: &str, prefix: &str) -> String {
    let (_, query) = url.split_once('?').unwrap_or_default();
    let mut names = query
        .split('&')
        .map(|pair| pair.split('=').next().unwrap_or_default());
    if names.any(|name| percent_decode_str(name).eq(b"prefix".iter().copied())) {
        return url.into();
    }
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}prefix={}", encode(prefix))
}

async fn url_when_changed(
    location: &Location,
    role: &Role,
    args: FieldHookArgs,
) -> Result<FieldHookOutput> {
    let unchanged = Ok(FieldHookOutput::default());
    let docs = [args.data.as_ref(), args.original_doc.as_ref()];
    let entries = docs.map(|doc| entry_at(doc?, &role.role));
    let Some(entry) = entries.into_iter().flatten().next() else {
        return unchanged;
    };
    let mut filenames = entries
        .into_iter()
        .filter_map(|entry| entry?.text("filename"));
    let Some(filename) = filenames.find(|name| !name.is_empty()) else {
        return unchanged;
    };
    let empty = Arc::default();
    let doc = docs.into_iter().flatten().next().unwrap_or(&empty);
    if is_built_on_request(entry) {
        return unchanged;
    }
    let folder = object_folder(entry.text("_objectKey"), entry.text("prefix"));
    let url = location.url(doc, filename, folder, role.variant.clone());
    let url = url.await?;
    Ok(url.map(FieldHookOutput::value).unwrap_or_default())
}

fn prefix_when_changed(folder: CloudFolder) -> FieldHook {
    Function::new(move |args: FieldHookArgs| {
        let value = args.value.as_ref();
        if args.req.file.is_none() && !is_supplied(value, args.previous_value.as_ref()) {
            return FieldHookOutput::default();
        }
        let prefix = value.and_then(Value::as_str).unwrap_or_default();
        FieldHookOutput::value(folder.doc_prefix(prefix))
    })
}

fn default_prefix(prefix: &str) -> String {
    let mut normal = String::new();
    for char in prefix.chars() {
        if char != '/' || !normal.ends_with('/') {
            normal.push(char);
        }
    }
    normal
}

pub(super) fn cloud_fields(
    mut fields: Vec<Field>,
    upload: Option<&Upload>,
    location: Option<&Location>,
    options: &CloudCollection,
    is_composite: bool,
) -> Vec<Field> {
    let own = location.map(|location| location.adapter.fields());
    let own = own.unwrap_or_default();
    fields.extend(own.iter().cloned());

    let mut url = with_defaults(take(&mut fields, "url"), url_field());
    if let Some(location) = location {
        before(&mut url, location, &Role::new(FileRole::Default));
    }
    fields.push(url);

    if let Some(location) = location {
        let is_original = |field: &&mut Field| {
            field.name() == Some("original") && matches!(field.kind, FieldKind::Group(_))
        };
        if fields.iter_mut().find(is_original).is_none() {
            fields.push(group("original").field(url_field()).into());
        }
        let original = fields.iter_mut().find(is_original);
        let inner = original.and_then(Field::fields_mut);
        let inner = inner.into_iter().flatten();
        for field in inner.filter(|field| field.name() == Some("url")) {
            *field = with_defaults(Some(field.clone()), url_field());
            before(field, location, &Role::new(FileRole::Original));
        }
    }

    let variants = upload.map(|upload| &upload.variants);
    if let Some(variants) = variants.filter(|variants| !variants.is_empty()) {
        let existing = take(&mut fields, "variants");
        let own: Vec<Field> = own
            .into_iter()
            .filter(|field| !matches!(field.name(), Some("_objectKey" | "prefix")))
            .collect();
        let mut merged: Vec<Field> = Vec::new();
        for variant in variants {
            let find = |fields: &[Field], name: &str| {
                fields
                    .iter()
                    .find(|field| field.name() == Some(name))
                    .cloned()
            };
            let known = existing.as_ref();
            let known = known.and_then(|field| find(field.fields(), &variant.name));
            let mut url = known.as_ref().and_then(|field| find(field.fields(), "url"));
            if let Some(url) = &mut url {
                url.label = url_field().label.clone();
                url.admin = url_field().admin.clone();
            }
            let mut url = url.unwrap_or_else(url_field);
            if let Some(location) = location {
                before(&mut url, location, &Role::of(variant));
            }
            let mut prefix = internal("prefix");
            prefix.admin.disabled = true.into();
            let mut field = known.unwrap_or_else(|| group(variant.name.as_str()).into());
            if let Some(inner) = field.fields_mut() {
                *inner = own.clone();
                inner.extend([url, prefix, internal("_objectKey")]);
            }
            merged.push(field);
        }
        let mut field = existing.unwrap_or_else(|| group("variants").into());
        field.admin = FieldAdmin::new().hidden(true);
        if let Some(inner) = field.fields_mut() {
            *inner = merged;
        }
        fields.push(field);
    }

    let mut prefix = with_defaults(take(&mut fields, "prefix"), internal("prefix"));
    if prefix.default_value.is_none() {
        let default = match is_composite {
            true => String::new(),
            false => default_prefix(&options.prefix),
        };
        prefix.default_value = Some(Value::from(default).into());
    }
    let folder = CloudFolder::new(options.prefix.as_str(), is_composite);
    prefix.hooks.before_change.push(prefix_when_changed(folder));
    fields.push(prefix);
    take(&mut fields, "_objectKey");
    fields.push(internal("_objectKey"));
    fields
}
