use std::{collections::HashSet, sync::Arc};

use cargohold_contracts::{
    Document, DocumentExt, Error, FileRole, Id, Req, Result, SanitizedCollection, TransformPurpose,
    Value,
};
use http::StatusCode;

use crate::{
    edits::size_of,
    output::{Names, built_at_request, filename_of},
    plan::{Planner, can_build},
    state::{Checked, invalid, problem},
    stored::{
        Status, api_path, entries, entry, file_url, has_separate_original, is_built_on_request,
        status,
    },
    variants::owner_of,
};

pub struct AtRequest {
    is_main: bool,
    stored: Vec<String>,
    variants: Vec<String>,
}

pub async fn check_transforms(
    req: &Req,
    collection: &SanitizedCollection,
    selected: &Document,
) -> Result<()> {
    let transforms = selected.get("_transforms").unwrap_or(&Value::Null);
    if transforms.is_null() {
        return Ok(());
    }
    let transformers = &req.cms.config.upload.transformers;
    let original = selected.get("original").and_then(Value::as_object);
    if let Some(problem) = problem(transformers, transforms, original.and_then(size_of))? {
        return Err(invalid(req, &collection.slug, [problem]));
    }
    let doc = Arc::new(selected.clone());
    let checked = Checked {
        req,
        collection: &collection.slug,
        doc: doc.clone(),
        original_doc: doc,
    };
    checked.check_definitions(None).await
}

impl AtRequest {
    pub async fn plan(
        req: &Req,
        collection: &SanitizedCollection,
        id: &Id,
        selected: &Document,
    ) -> Result<Option<Self>> {
        let fail = |message: &str| Err(Error::api(message, StatusCode::BAD_REQUEST));
        let api = &api_path(&req.cms.config);
        let mut is_main = false;
        let mut has_original = false;
        let (mut stored, mut unstored) = (Vec::new(), Vec::new());
        for (role, entry) in entries(selected) {
            match (
                status(api, collection, selected, &role, entry, false)?,
                role,
            ) {
                (Some(Status::BuiltOnRequest), FileRole::Default) => is_main = true,
                (Some(Status::BuiltOnRequest), FileRole::Variant(name)) => unstored.push(name),
                (Some(Status::Stored(_)), FileRole::Original) => has_original = true,
                (Some(Status::Stored(_)), FileRole::Variant(name)) => stored.push(name),
                _ => {}
            }
        }
        if !is_main && unstored.is_empty() {
            return Ok(None);
        }
        let original = selected.get("original").and_then(Value::as_object);
        let filled = |name: &str| original?.text(name).filter(|text| !text.is_empty());
        let (Some(original), Some(_), Some(mime_type), true) = (
            original,
            filled("filename"),
            filled("mimeType"),
            has_original,
        ) else {
            return fail("Restoring request-time files requires a retained original.");
        };
        let Some(upload) = collection.upload.get() else {
            return Ok(None);
        };

        let mut doc = selected.clone();
        for name in ["filename", "filesize", "mimeType"] {
            let value = original.get(name).cloned().unwrap_or_default();
            doc.insert(name.into(), value);
        }
        doc.insert("variants".into(), Document::new().into());
        let planner = Planner {
            collection,
            doc: Arc::new(doc),
            document_id: Some(id.clone().into()),
            req,
        };
        let purpose = TransformPurpose::PersistedDefault;
        let transforms = selected.get("_transforms").unwrap_or(&Value::Null);
        let missing = upload.variants.iter().map(|variant| variant.name.clone());
        let missing: Vec<_> = missing.filter(|name| !stored.contains(name)).collect();
        let stages = match is_main || !missing.is_empty() {
            true => planner.request_stages(mime_type, purpose).await?,
            false => Vec::new(),
        };
        if is_main && !can_build(&stages, transforms, None) {
            return fail("No compatible transformer can restore the file at request time.");
        }
        let can_build = |name: &String| {
            let owner = owner_of(upload, mime_type, name);
            owner.is_some_and(|owner| can_build(&stages, transforms, Some(&owner.slug)))
        };
        let (variants, others): (Vec<_>, Vec<_>) = missing.into_iter().partition(can_build);
        if others.iter().any(|name| unstored.contains(name)) {
            return fail("No compatible transformer can restore the configured file variants.");
        }
        Ok(Some(Self {
            is_main,
            stored,
            variants,
        }))
    }

    pub async fn apply(
        self,
        req: &Req,
        collection: &SanitizedCollection,
        id: &Id,
        restored: &mut Document,
    ) -> Result<()> {
        let Some(upload) = collection.upload.get() else {
            return Ok(());
        };
        let original = restored.get("original").and_then(Value::as_object);
        let original = original.cloned().unwrap_or_default();
        if self.is_main {
            let transforms = restored.get("_transforms").cloned().unwrap_or_default();
            restored.extend(built_at_request(&original, &transforms));
        }
        if !self.variants.is_empty() {
            let mut variants = match restored.shift_remove("variants") {
                Some(Value::Object(variants)) => variants,
                _ => Document::new(),
            };
            let names = Names {
                collection,
                own_id: Some(id),
                prefix: original.text("prefix"),
                req,
                upload,
            };
            let stored = self.stored.iter().filter_map(|name| variants.get(name));
            let reserved: HashSet<_> = stored.filter_map(filename_of).collect();
            let filename = restored.text("filename").unwrap_or_default();
            let wanted: Vec<_> = self.variants.iter().map(String::as_str).collect();
            let built = names.variants_at_request(filename, &original, reserved, &wanted);
            variants.extend(built.await?);
            restored.insert("variants".into(), variants.into());
        }
        set_addresses(&api_path(&req.cms.config), collection, restored);
        Ok(())
    }
}

fn set_addresses(api: &str, collection: &SanitizedCollection, doc: &mut Document) {
    let upload = collection.upload.get();
    let is_remote = upload.is_some_and(|upload| upload.file_store.is_some());
    let is_separate = has_separate_original(doc);
    let addresses: Vec<_> = entries(doc)
        .filter(|(_, entry)| !is_remote || is_built_on_request(entry))
        .filter_map(|(role, entry)| {
            let filename = entry.text("filename").filter(|name| !name.is_empty())?;
            let is_original = role == FileRole::Original && is_separate;
            Some((role, file_url(api, &collection.slug, filename, is_original)))
        })
        .collect();
    for (role, url) in addresses {
        if let Some(entry) = entry(doc, &role) {
            entry.insert("url".into(), url.into());
        }
    }
}
