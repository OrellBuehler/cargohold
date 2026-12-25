use cargohold_contracts::{
    AdminThumbnail, Document, FieldKind, Populate, Req, SanitizedCollection, Select, Value, json,
};

const IMAGES: [&str; 7] = [
    "image/jpeg",
    "image/png",
    "image/gif",
    "image/svg+xml",
    "image/webp",
    "image/avif",
    "image/jxl",
];

pub(crate) fn add_upload_fields(collection: &SanitizedCollection, select: &mut Document) {
    let Some(upload) = collection.upload.get() else {
        return;
    };
    for name in ["filename", "mimeType", "thumbnailURL"] {
        select.insert(name.into(), true.into());
    }
    if upload.cache_tags {
        select.insert("updatedAt".into(), true.into());
    }
    if upload.variants.is_empty() {
        select.insert("url".into(), true.into());
        return;
    }
    let variants: Document = match &upload.admin_thumbnail {
        Some(AdminThumbnail::Variant(name)) => {
            Document::from_iter([(name.clone(), json!({ "filename": true }))])
        }
        _ => {
            let size = json!({ "filename": true, "url": true, "width": true });
            let variants = upload.variants.iter();
            variants
                .map(|variant| (variant.name.clone(), size.clone()))
                .collect()
        }
    };
    select.insert("variants".into(), variants.into());
}

pub(crate) fn select(collection: &SanitizedCollection, mut select: Document) -> Select {
    add_upload_fields(collection, &mut select);
    if let Some(upload) = collection.upload.get() {
        select.insert("url".into(), true.into());
        if let Some(AdminThumbnail::Function(_)) = &upload.admin_thumbnail {
            for field in collection.fields.iter().filter_map(|field| field.name()) {
                select.insert(field.into(), true.into());
            }
        }
    }
    Select(select)
}

pub(crate) fn populate(req: &Req, collection: &SanitizedCollection) -> Option<Populate> {
    let name = collection.admin.use_as_thumbnail.as_deref()?;
    let field = collection
        .flattened_fields
        .iter()
        .find(|field| field.name() == Some(name))?;
    let FieldKind::Upload(upload) = &field.kind else {
        return None;
    };
    let slugs = upload.relation_to.collections().iter();
    let related = slugs.filter_map(|slug| {
        let collection = req.cms.config.collection(slug)?;
        Some((slug.clone(), select(collection, Document::new())))
    });
    Some(related.collect())
}

fn best_fit(upload: &Document, url: &str) -> Option<String> {
    const MIN: f64 = 40.0;
    const MAX: f64 = 180.0;
    let mut best = (
        true,
        Some(url.to_owned()),
        upload.get("width").and_then(Value::as_f64),
    );
    let sizes = upload.get("variants").and_then(Value::as_object);
    for size in sizes.into_iter().flatten().map(|(_, size)| size) {
        let Some(width) = size.get("width").and_then(Value::as_f64) else {
            continue;
        };
        if width < MIN {
            continue;
        }
        let closest = best.2.filter(|width| *width != 0.0);
        let is_better = match closest {
            None => true,
            Some(closest) if width <= MAX => width < closest || closest < MIN || closest > MAX,
            Some(closest) => {
                (!best.0 && closest < MIN && width > closest) || (closest > MAX && width < closest)
            }
        };
        if is_better {
            let url = size.get("url").and_then(Value::as_str).map(str::to_owned);
            best = (false, url, Some(width));
        }
    }
    best.1
        .filter(|url| !url.is_empty())
        .or_else(|| Some(url.to_owned()))
        .filter(|url| !url.is_empty())
}

pub(crate) fn url(doc: &Document, use_as_thumbnail: Option<&str>) -> Option<String> {
    let chosen = use_as_thumbnail.and_then(|name| doc.get(name));
    let candidate = match chosen {
        Some(Value::Array(items)) => items.first()?.as_object()?,
        Some(Value::Object(upload)) => upload,
        _ => doc,
    };
    let upload = match candidate.get("value") {
        Some(value) if candidate.contains_key("relationTo") => value.as_object()?,
        _ => candidate,
    };
    let text = |key: &str| upload.get(key).and_then(Value::as_str);
    let thumbnail = text("thumbnailURL").filter(|url| !url.is_empty());
    let is_image = text("mimeType").is_some_and(|mime_type| IMAGES.contains(&mime_type));
    match thumbnail {
        Some(url) => Some(url.into()),
        None if is_image => best_fit(upload, text("url").unwrap_or_default()),
        None => None,
    }
}
