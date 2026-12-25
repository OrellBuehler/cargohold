use cargohold_contracts::{
    Document, DocumentExt, Error, File, Req, Result, SanitizedCollection, Value,
};
use http::StatusCode;

use crate::names::is_outside;

const IDENTITY: &[&str] = &["_objectKey", "filename", "original", "prefix", "url"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalFile {
    pub filename: String,
    pub url: String,
}

fn check_name(data: &Document) -> Result<()> {
    match data.text("filename") {
        Some(name) if is_outside(name) => {
            Err(Error::api("Invalid filename.", StatusCode::BAD_REQUEST))
        }
        _ => Ok(()),
    }
}

pub fn take_upload_data(
    data: &mut Document,
    file: Option<&File>,
    is_create: bool,
) -> Result<Option<ExternalFile>> {
    let external = data
        .text("filename")
        .zip(data.text("url"))
        .map(|(filename, url)| ExternalFile {
            filename: filename.into(),
            url: url.into(),
        });
    check_name(data)?;
    if let Some(Value::Object(variants)) = data.get("variants") {
        for variant in variants.values().filter_map(Value::as_object) {
            check_name(variant)?;
        }
    }
    for name in [
        "filename",
        "variants",
        "url",
        "_objectKey",
        "_stored",
        "original",
    ] {
        data.shift_remove(name);
    }
    let prefix = if is_create {
        data.get("prefix").cloned()
    } else {
        data.shift_remove("prefix")
    };
    let Some(file) = file else {
        return Ok(external);
    };
    let reference = file.upload_reference.as_ref().and_then(Value::as_object);
    let reference = reference.filter(|reference| !reference.contains_key("uploadId"));
    let destination = match reference {
        Some(reference) => [
            reference.get("prefix").cloned(),
            reference.get("_objectKey").cloned(),
        ],
        None => [prefix, None],
    };
    for (name, value) in ["prefix", "_objectKey"].into_iter().zip(destination) {
        if let Some(value) = value.filter(Value::is_string) {
            data.insert(name.into(), value);
        }
    }
    Ok(external)
}

pub fn merge_stored_data(
    req: &Req,
    collection: &SanitizedCollection,
    data: &mut Document,
    doc: &Document,
) {
    let locale = req.locale.as_ref().and_then(|locale| locale.code());
    let localization = req.cms.config.localization.as_ref();
    let locale = locale.or(localization.map(|options| options.default_locale.as_str()));
    let stored = |name: &str| {
        let value = doc.get(name)?;
        let is_localized = collection
            .flattened_fields
            .iter()
            .any(|field| field.name.as_deref() == Some(name) && field.localized);
        Some(match (value, locale) {
            (Value::Object(locales), Some(locale)) if is_localized => {
                locales.get(locale).cloned().unwrap_or_default()
            }
            (value, _) => value.clone(),
        })
    };
    for name in IDENTITY {
        if !data.contains_key(*name) {
            data.extend(stored(name).map(|value| ((*name).into(), value)));
        }
    }
    match (data.get_mut("variants"), stored("variants")) {
        (None, Some(variants)) => {
            data.insert("variants".into(), variants);
        }
        (Some(Value::Object(variants)), Some(Value::Object(mut merged))) => {
            for (name, variant) in std::mem::take(variants) {
                match (merged.get_mut(&name), variant) {
                    (Some(Value::Object(stored)), Value::Object(variant)) => stored.extend(variant),
                    (_, variant) => {
                        merged.insert(name, variant);
                    }
                }
            }
            *variants = merged;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::document;

    use super::*;

    #[test]
    fn callers_cannot_choose_where_files_are_stored() {
        let mut data = document! {
            "filename": "a.png", "url": "https://example.com/a.png", "prefix": "own", "alt": "A",
            "original": { "filename": "b.png" }, "_objectKey": "x", "_stored": false,
            "variants": { "small": { "filename": "c.png" } },
        };
        let external = take_upload_data(&mut data, None, true).unwrap().unwrap();
        assert_eq!(external.filename, "a.png");
        assert_eq!(data, document! { "alt": "A", "prefix": "own" });

        let mut changed = document! { "alt": "A", "prefix": "own" };
        let file = File::default();
        assert_eq!(
            take_upload_data(&mut changed.clone(), Some(&file), false).unwrap(),
            None
        );
        take_upload_data(&mut changed, None, false).unwrap();
        assert_eq!(changed, document! { "alt": "A" });

        for mut data in [
            document! { "filename": "../a.png" },
            document! { "variants": { "small": { "filename": "/a.png" } } },
        ] {
            let error = take_upload_data(&mut data, None, true).unwrap_err();
            assert_eq!(error.message, "Invalid filename.");
        }
    }
}
