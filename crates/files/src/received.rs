use std::sync::Arc;

use bytes::Bytes;
use cargohold_contracts::{
    Document, DocumentExt, File, ProviderOriginal, Req, Result, SanitizedCollection, Upload, Value,
};

use crate::{
    checks::is_box_type,
    content::{Content, is_complete},
    edits::Edits,
    instructions::staged_file,
    names::{base_name, can_resize, essence, is_image, is_svg, is_xml},
    output::Names,
    prefix::{join, sanitize_prefix},
    probe::dimensions,
    provider::ProviderUpload,
    receipt::{Receipt, invalid_reference},
    sessions::hold,
    stored::is_safe_key,
    variants::hook_owners,
};

const ANIMATED: &[&str] = &["image/gif", "image/tiff", "image/webp"];
const HEADER: u64 = 1024 * 1024;
const RESERVED: &[&str] = &[
    "_objectKey",
    "adapterData",
    "clientData",
    "prefix",
    "signedReceipt",
];
const SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Needs {
    Everything,
    Header,
    Nothing,
}

pub fn can_check_by_ranges(name: &str, mime_type: &str) -> Result<bool> {
    if is_svg(name, mime_type)? || is_xml(name, mime_type)? {
        return Ok(false);
    }
    let mime_type = essence(mime_type);
    let is_image = mime_type.starts_with("image/");
    Ok(mime_type.starts_with("video/") || is_box_type(&mime_type) && !is_image)
}

pub fn provider_reference(file: &File) -> Option<&Value> {
    let reference = file.upload_reference.as_ref()?;
    let is_stored = reference.is_object() && reference.get("uploadId").is_none();
    is_stored.then_some(reference)
}

pub fn can_read_by_ranges(file: &File) -> Result<bool> {
    let is_probe = provider_reference(file).is_some() && !is_complete(file);
    Ok(is_probe && can_check_by_ranges(&file.name, &file.mimetype)?)
}

pub fn waits_for_check(upload: &Upload, file: &File) -> Result<bool> {
    Ok(!upload.mime_types.is_empty() && can_read_by_ranges(file)?)
}

fn needs(req: &Req, upload: &Upload, name: &str, mime_type: &str) -> Result<Needs> {
    if !upload.disable_local_storage
        || is_svg(name, mime_type)?
        || !upload.mime_types.is_empty() && !can_check_by_ranges(name, mime_type)?
    {
        return Ok(Needs::Everything);
    }
    let transformers = &req.cms.config.upload.transformers;
    let mut owners = hook_owners(upload, mime_type, transformers);
    let has_adjustments = upload.has_image_adjustments == Some(true)
        || !upload.variants.is_empty() && owners.next().is_some();
    Ok(
        if Edits::query_changes_size(&req.query)
            || can_resize(mime_type) && has_adjustments
            || ANIMATED.contains(&mime_type)
        {
            Needs::Everything
        } else if is_image(mime_type) {
            Needs::Header
        } else {
            Needs::Nothing
        },
    )
}

struct Given {
    filename: String,
    mime_type: String,
    reference: Document,
    size: u64,
}

fn read(file: Value) -> Option<Given> {
    let Value::Object(mut file) = file else {
        return None;
    };
    let size = file.get("size")?.as_f64()?;
    let is_size = size.fract() == 0.0 && (0.0..=SAFE_INTEGER).contains(&size);
    Some(Given {
        filename: file.text("filename")?.into(),
        mime_type: file.text("mimeType")?.into(),
        reference: match file.shift_remove("uploadReference")? {
            Value::Object(reference) => reference,
            _ => return None,
        },
        size: is_size.then_some(size as u64)?,
    })
}

fn client_data(reference: &Document) -> Option<Value> {
    let own = reference
        .iter()
        .filter(|(name, _)| !RESERVED.contains(&name.as_str()));
    let data: Document = own
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    (!data.is_empty()).then_some(Value::Object(data))
}

fn check_receipt(
    receipt: &Receipt,
    reference: &Document,
    filename: &str,
) -> Result<Option<ProviderOriginal>> {
    let key = &receipt.storage_file_path;
    if !is_safe_key(key) {
        return Err(invalid_reference());
    }
    let object_key = receipt.object_key.as_deref();
    let ending = join(&[
        &receipt.file_prefix,
        object_key.unwrap_or_default(),
        filename,
    ]);
    let is_own_key = object_key.is_some_and(|key| !key.is_empty())
        && key.rsplit('/').next() == Some(filename)
        && format!("/{key}").ends_with(&format!("/{ending}"));
    let is_same = |name: &str, expected: Option<&str>| {
        let given = reference.get(name);
        given.is_none_or(|given| given.as_str() == expected && expected.is_some())
    };
    if !receipt.allow_overwrite && !is_own_key
        || !is_same("prefix", Some(&receipt.file_prefix))
        || !is_same("_objectKey", object_key)
    {
        return Err(invalid_reference());
    }
    Ok((!receipt.allow_overwrite).then(|| ProviderOriginal {
        object_key: receipt.object_key.clone(),
        filename: filename.into(),
        key: key.clone(),
        prefix: Some(receipt.file_prefix.clone()),
    }))
}

pub async fn received_file(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    file: Value,
) -> Result<File> {
    let Given {
        filename,
        mime_type,
        reference: given,
        size,
    } = read(file).ok_or_else(invalid_reference)?;
    if let Some(id) = given.get("uploadId") {
        return staged_file(req, collection, id).await;
    }
    let upload = collection.upload.get().ok_or_else(invalid_reference)?;
    let mut reference = Document::new();
    let mut set = |name: &str, value: Option<Value>| {
        reference.extend(value.map(|value| (name.to_owned(), value)));
    };
    let instructions = upload.upload_instructions.as_ref();
    let mut provider_original = None;
    let mut can_overwrite = false;
    if instructions.is_some_and(|instructions| instructions.requires_receipt) {
        let signed = given.get("signedReceipt");
        let receipt = Receipt::read(req, signed, Some(&collection.slug), Some(&filename))?;
        provider_original = check_receipt(&receipt, &given, &filename)?;
        can_overwrite = receipt.allow_overwrite;
        if let Some(id) = &receipt.upload_session_id {
            hold(req, id).await?;
        }
        set("_objectKey", receipt.object_key.map(Value::from));
        set("adapterData", receipt.adapter_data.map(Value::from));
        set("clientData", client_data(&given));
        set("prefix", Some(receipt.file_prefix.into()));
        set("signedReceipt", signed.cloned());
    } else {
        set("_objectKey", given.get("_objectKey").cloned());
        set("clientData", client_data(&given));
        set("prefix", given.get("prefix").cloned());
        set("signedReceipt", given.get("signedReceipt").cloned());
    }
    let prefix = reference.text("prefix");
    if base_name(&filename).map_err(|_| invalid_reference())? != filename
        || prefix.is_some_and(|prefix| sanitize_prefix(prefix) != prefix)
    {
        return Err(invalid_reference());
    }
    let names = Names {
        collection,
        own_id: None,
        prefix: None,
        req,
        upload,
    };
    if !can_overwrite && names.is_taken(&filename, false).await? {
        return Err(invalid_reference());
    }

    let needs = needs(req, upload, &filename, &mime_type)?;
    let source = ProviderUpload {
        req: req.clone(),
        collection: collection.clone(),
        filename: filename.clone(),
        reference: Value::Object(reference.clone()),
        size,
    };
    let mut file = File {
        name: filename,
        mimetype: mime_type,
        size,
        provider_original,
        upload_reference: Some(reference.into()),
        ..File::default()
    };
    match needs {
        Needs::Nothing => {
            source.check().await?;
            return Ok(file);
        }
        Needs::Header => {
            let (mime_type, start) = source.start(HEADER).await?;
            if has_dimensions(start.clone()) {
                file.data = start;
                file.mimetype = mime_type.unwrap_or(file.mimetype);
                return Ok(file);
            }
        }
        Needs::Everything => {}
    }
    let downloaded = source.download().await?;
    file.temp_file_path = Some(downloaded.file.keep());
    file.mimetype = downloaded.mime_type.unwrap_or(file.mimetype);
    Ok(file)
}

fn has_dimensions(start: Bytes) -> bool {
    dimensions(&Content::from(start)).is_ok_and(|found| found.is_some())
}
